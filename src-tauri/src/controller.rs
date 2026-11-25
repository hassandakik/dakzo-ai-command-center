//! Private inherited pipes for the synthetic-only preview.
//! Versioned, session-bound and sequenced transport over inherited pipes.
//! Same-user process separation is NOT authentication or an OS sandbox.
use super::{init,list,submit,Task,supervisor,integration};
use rusqlite::Connection;
use serde::{Deserialize,Serialize};
use std::{io::{self,Read,Write},path::Path,process::{Child,ChildStdin,ChildStdout,Command,Stdio},sync::mpsc,thread,time::Duration};

const MAX_FRAME:usize=128*1024;
const DEADLINE:Duration=Duration::from_secs(15);
const PROTOCOL:u32=2;
#[derive(Debug,Serialize,Deserialize)]
#[serde(tag="op",rename_all="snake_case",deny_unknown_fields)]
pub(crate) enum Request { List, Submit{key:String}, Status, Stop, IntegrationHistory }
#[derive(Debug,Serialize,Deserialize)]
#[serde(tag="result",rename_all="snake_case",deny_unknown_fields)]
pub(crate) enum Reply { Ready, Tasks{tasks:Vec<Task>}, Submitted{id:String}, Supervisor{status:supervisor::Status}, IntegrationHistory{runs:Vec<integration::LabResult>}, Rejected }

// No secrets or user-provided commands cross the UI boundary.
#[derive(Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Hello { protocol:u32, session:String }
#[derive(Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Frame<T> { protocol:u32, session:String, sequence:u64, payload:T }

struct Session { id:String, next:u64 }
impl Session {
    fn from_hello(hello:Hello)->io::Result<Self>{
        let parsed=uuid::Uuid::parse_str(&hello.session).map_err(|_|invalid())?;
        if hello.protocol!=PROTOCOL||parsed.get_version_num()!=4||parsed.to_string()!=hello.session{return Err(invalid())}
        Ok(Self{id:hello.session,next:1})
    }
    fn new()->Self{Self{id:uuid::Uuid::new_v4().to_string(),next:1}}
    fn hello(&self)->Hello{Hello{protocol:PROTOCOL,session:self.id.clone()}}
    fn frame<T>(&self,sequence:u64,payload:T)->Frame<T>{Frame{protocol:PROTOCOL,session:self.id.clone(),sequence,payload}}
    fn check<T>(&self,frame:&Frame<T>,sequence:u64)->io::Result<()>{
        if frame.protocol!=PROTOCOL||frame.session!=self.id||frame.sequence!=sequence{return Err(invalid())}
        Ok(())
    }
    fn allocate(&mut self)->io::Result<u64>{
        let sequence=self.next;
        self.next=sequence.checked_add(1).ok_or_else(invalid)?;
        Ok(sequence)
    }
    fn accept<T>(&mut self,frame:Frame<T>)->io::Result<(u64,T)>{
        self.check(&frame,self.next)?;
        let sequence=self.allocate()?;
        Ok((sequence,frame.payload))
    }
}

fn invalid()->io::Error {io::Error::new(io::ErrorKind::InvalidData,"invalid controller frame")}
fn failed()->io::Error {io::Error::new(io::ErrorKind::Other,"controller unavailable")}
fn write_frame<T:Serialize>(w:&mut impl Write,v:&T)->io::Result<()>{
    let bytes=serde_json::to_vec(v).map_err(|_|invalid())?;
    if bytes.is_empty()||bytes.len()>MAX_FRAME{return Err(invalid())}
    w.write_all(&(bytes.len() as u32).to_le_bytes())?;
    w.write_all(&bytes)?;w.flush()
}
fn read_frame<T:serde::de::DeserializeOwned>(r:&mut impl Read)->io::Result<T>{
    let mut header=[0u8;4];
    // EOF before a frame is a clean disconnect. EOF inside a frame is malformed.
    r.read_exact(&mut header[..1])?;r.read_exact(&mut header[1..]).map_err(|_|invalid())?;
    let len=u32::from_le_bytes(header) as usize;
    if len==0||len>MAX_FRAME{return Err(invalid())}
    let mut bytes=vec![0;len];r.read_exact(&mut bytes).map_err(|_|invalid())?;
    serde_json::from_slice(&bytes).map_err(|_|invalid())
}
pub(crate) fn serve(path:&Path)->io::Result<()>{
    let mut input=io::stdin().lock();let mut output=io::stdout().lock();
    // No database access before protocol negotiation. This is session binding,
    // not proof of the caller's Windows identity.
    let session=Session::from_hello(read_frame(&mut input)?)?;
    validate_path(path)?;
    let _guard=supervisor::acquire(&path.with_extension("controller-lock.sqlite")).map_err(|_|failed())?;
    let mut db=Connection::open(path).map_err(|_|failed())?;
    init(&mut db).map_err(|_|failed())?;
    supervisor::recover_startup(&mut db).map_err(|_|failed())?;
    serve_session(path,&mut db,session,&mut input,&mut output)
}

// The preview supports only its fixed app-local database on Windows.
// Environment and path checks do not establish a same-user security boundary.
fn validate_path(path:&Path)->io::Result<()>{
    if !path.is_absolute()||path.file_name().and_then(|n|n.to_str())!=Some("synthetic-preview.sqlite"){return Err(invalid())}
    #[cfg(windows)] {
        use std::os::windows::fs::MetadataExt;
        let base=std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or_else(invalid)?);
        if !base.is_absolute(){return Err(invalid())}
        let expected=base.join("com.dakzo.foundationpreview");
        let parent=path.parent().ok_or_else(invalid)?;
        let meta=std::fs::symlink_metadata(parent)?;
        if !meta.is_dir()||meta.file_attributes()&0x400!=0||parent.canonicalize()?!=expected.canonicalize()?{return Err(invalid())}
        let lock=path.with_extension("controller-lock.sqlite");
        for file in [path,lock.as_path()]{
            match std::fs::symlink_metadata(file){
                Ok(meta) if meta.is_file()&&meta.file_attributes()&0x400==0=>{},
                Err(e) if e.kind()==io::ErrorKind::NotFound=>{},
                _=>return Err(invalid())
            }
        }
    }
    Ok(())
}

fn serve_session(path:&Path,db:&mut Connection,mut session:Session,input:&mut impl Read,output:&mut impl Write)->io::Result<()>{
    write_frame(output,&session.frame(0,Reply::Ready))?;
    loop {
        let frame:Frame<Request>=match read_frame(input){
            Ok(v)=>v,Err(e) if e.kind()==io::ErrorKind::UnexpectedEof=>return Ok(()),Err(e)=>return Err(e)
        };
        // A wrong version, session, replay or skipped sequence closes the
        // connection before any application command can be executed.
        let (sequence,request)=session.accept(frame)?;
        let reply=match request {
            Request::IntegrationHistory=>integration::history(path).map(|runs|Reply::IntegrationHistory{runs}).unwrap_or(Reply::Rejected),
            Request::Status=>supervisor::status(db).map(|status|Reply::Supervisor{status}).unwrap_or(Reply::Rejected),
            Request::Stop=>supervisor::emergency_stop(db).map(|status|Reply::Supervisor{status}).unwrap_or(Reply::Rejected),
            Request::List=>list(db).map(|tasks|Reply::Tasks{tasks}).unwrap_or(Reply::Rejected),
            Request::Submit{key}=>submit(db,&key).map(|id|Reply::Submitted{id}).unwrap_or(Reply::Rejected)
        };
        write_frame(output,&session.frame(sequence,reply))?;
    }
}
pub(crate) struct Client {
    child:Child,
    tx:Option<mpsc::SyncSender<Request>>,
    rx:mpsc::Receiver<io::Result<Reply>>,
    broken:bool,
}
fn pump(mut input:ChildStdin,mut output:ChildStdout,requests:mpsc::Receiver<Request>,replies:mpsc::Sender<io::Result<Reply>>){
    let mut session=Session::new();
    let hello=write_frame(&mut input,&session.hello()).and_then(|_|{
        let frame:Frame<Reply>=read_frame(&mut output)?;
        session.check(&frame,0)?;
        if !matches!(&frame.payload,Reply::Ready){return Err(invalid())}
        Ok(frame.payload)
    });
    let good=hello.is_ok();
    if replies.send(hello).is_err()||!good{return}
    while let Ok(request)=requests.recv(){
        let reply=(||{
            let sequence=session.allocate()?;
            write_frame(&mut input,&session.frame(sequence,request))?;
            let frame:Frame<Reply>=read_frame(&mut output)?;
            session.check(&frame,sequence)?;
            if matches!(&frame.payload,Reply::Ready){return Err(invalid())}
            Ok(frame.payload)
        })();
        let good=reply.is_ok();
        if replies.send(reply).is_err()||!good{return}
    }
}
impl Client {
    pub(crate) fn start(path:&Path)->io::Result<Self>{
        validate_path(path)?;
        let mut cmd=Command::new(std::env::current_exe()?);
        cmd.arg("--synthetic-controller").arg(path).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)] {use std::os::windows::process::CommandExt;cmd.creation_flags(0x08000000);}
        let mut child=cmd.spawn()?;
        let (Some(input),Some(output))=(child.stdin.take(),child.stdout.take()) else {
            let _=child.kill();let _=child.wait();return Err(failed())
        };
        let (tx,requests)=mpsc::sync_channel(1);
        let (replies,rx)=mpsc::channel();
        thread::spawn(move||pump(input,output,requests,replies));
        let mut client=Self{child,tx:Some(tx),rx,broken:false};
        match client.receive(){Ok(Reply::Ready)=>Ok(client),_=>{client.stop();Err(failed())}}
    }
    fn receive(&mut self)->io::Result<Reply>{
        match self.rx.recv_timeout(DEADLINE){Ok(Ok(v))=>Ok(v),_=>{self.stop();Err(failed())}}
    }
    pub(crate) fn call(&mut self,request:Request)->io::Result<Reply>{
        if self.broken{return Err(failed())}
        if self.tx.as_ref().ok_or_else(failed)?.try_send(request).is_err(){self.stop();return Err(failed())}
        self.receive()
    }
    fn stop(&mut self){
        self.broken=true;self.tx.take();let _=self.child.kill();let _=self.child.wait();
    }
}
impl Drop for Client {fn drop(&mut self){self.stop();}}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn round_trip(){let mut bytes=Vec::new();write_frame(&mut bytes,&Request::List).unwrap();assert!(matches!(read_frame::<Request>(&mut bytes.as_slice()).unwrap(),Request::List));}
    #[test]fn oversized(){assert!(read_frame::<Request>(&mut ((MAX_FRAME+1) as u32).to_le_bytes().as_slice()).is_err());}
    #[test]fn unknown_command(){assert!(serde_json::from_str::<Request>(r#"{"op":"execute"}"#).is_err());}
    #[test]fn extra_field(){assert!(serde_json::from_str::<Request>(r#"{"op":"submit","key":"x","path":"C:/"}"#).is_err());}
    #[test]fn truncated(){
        assert_eq!(read_frame::<Request>(&mut [4,0,0,0,123].as_slice()).unwrap_err().kind(),io::ErrorKind::InvalidData);
        assert_eq!(read_frame::<Request>(&mut [4].as_slice()).unwrap_err().kind(),io::ErrorKind::InvalidData);
        assert_eq!(read_frame::<Request>(&mut [].as_slice()).unwrap_err().kind(),io::ErrorKind::UnexpectedEof);
    }
    #[test]fn handshake_rejects_wrong_version_and_bad_session(){
        let s=Session::new();
        assert!(Session::from_hello(Hello{protocol:PROTOCOL+1,session:s.id.clone()}).is_err());
        assert!(Session::from_hello(Hello{protocol:PROTOCOL,session:"invalid".into()}).is_err());
        assert!(Session::from_hello(s.hello()).is_ok());
    }
    #[test]fn session_rejects_replay_skip_and_foreign_session(){
        let mut s=Session::new();let foreign=Session::new();
        assert!(s.accept(foreign.frame(1,Request::Stop)).is_err());
        let skip=s.frame(2,Request::Stop);assert!(s.accept(skip).is_err());
        let first=s.frame(1,Request::List);assert!(s.accept(first).is_ok());
        let replay=s.frame(1,Request::Stop);assert!(s.accept(replay).is_err());
        let mut wrong=s.frame(2,Request::Stop);wrong.protocol+=1;assert!(s.accept(wrong).is_err());
        let next=s.frame(2,Request::Status);assert!(s.accept(next).is_ok());
    }
    #[test]fn reply_must_match_request(){
        let s=Session::new();let foreign=Session::new();
        assert!(s.check(&s.frame(1,Reply::Rejected),1).is_ok());
        assert!(s.check(&s.frame(1,Reply::Rejected),2).is_err());
        assert!(s.check(&foreign.frame(1,Reply::Rejected),1).is_err());
    }
    #[test]fn replay_cannot_repeat_stop_in_server(){
        let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();
        let client=Session::new();let server=Session::from_hello(client.hello()).unwrap();
        let mut wire=Vec::new();
        write_frame(&mut wire,&client.frame(1,Request::Stop)).unwrap();
        write_frame(&mut wire,&client.frame(1,Request::Stop)).unwrap();
        let mut out=Vec::new();
        assert!(serve_session(Path::new("unused"),&mut db,server,&mut wire.as_slice(),&mut out).is_err());
        let mut reader=out.as_slice();
        let ready:Frame<Reply>=read_frame(&mut reader).unwrap();
        client.check(&ready,0).unwrap();assert!(matches!(ready.payload,Reply::Ready));
        let stopped:Frame<Reply>=read_frame(&mut reader).unwrap();
        client.check(&stopped,1).unwrap();assert!(matches!(stopped.payload,Reply::Supervisor{..}));
        assert!(reader.is_empty());
        assert_eq!(supervisor::status(&db).unwrap().stop_generation,1);
    }
    #[test]fn server_rejects_foreign_submit_without_mutation(){
        let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();
        let server=Session::new();let foreign=Session::new();let mut wire=Vec::new();
        write_frame(&mut wire,&foreign.frame(1,Request::Submit{key:uuid::Uuid::new_v4().to_string()})).unwrap();
        assert!(serve_session(Path::new("unused"),&mut db,server,&mut wire.as_slice(),&mut Vec::new()).is_err());
        assert!(list(&db).unwrap().is_empty());
    }
}
