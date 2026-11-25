//! Private inherited pipes for the synthetic-only preview.
//! Same-user process separation is NOT authentication or an OS sandbox.
use super::{init,list,submit,Task,supervisor,integration};
use rusqlite::Connection;
use serde::{Deserialize,Serialize};
use std::{io::{self,Read,Write},path::Path,process::{Child,ChildStdin,ChildStdout,Command,Stdio},sync::mpsc,thread,time::Duration};

const MAX_FRAME:usize=128*1024;
const DEADLINE:Duration=Duration::from_secs(15);
#[derive(Debug,Serialize,Deserialize)]
#[serde(tag="op",rename_all="snake_case",deny_unknown_fields)]
pub(crate) enum Request { List, Submit{key:String}, Status, Stop, IntegrationHistory }
#[derive(Debug,Serialize,Deserialize)]
#[serde(tag="result",rename_all="snake_case",deny_unknown_fields)]
pub(crate) enum Reply { Ready, Tasks{tasks:Vec<Task>}, Submitted{id:String}, Supervisor{status:supervisor::Status}, IntegrationHistory{runs:Vec<integration::LabResult>}, Rejected }

fn invalid()->io::Error {io::Error::new(io::ErrorKind::InvalidData,"invalid controller frame")}
fn failed()->io::Error {io::Error::new(io::ErrorKind::Other,"controller unavailable")}
fn write_frame<T:Serialize>(w:&mut impl Write,v:&T)->io::Result<()>{
    let bytes=serde_json::to_vec(v).map_err(|_|invalid())?;
    if bytes.is_empty()||bytes.len()>MAX_FRAME{return Err(invalid())}
    w.write_all(&(bytes.len() as u32).to_le_bytes())?;
    w.write_all(&bytes)?;w.flush()
}
fn read_frame<T:serde::de::DeserializeOwned>(r:&mut impl Read)->io::Result<T>{
    let mut header=[0u8;4];r.read_exact(&mut header)?;
    let len=u32::from_le_bytes(header) as usize;
    if len==0||len>MAX_FRAME{return Err(invalid())}
    let mut bytes=vec![0;len];r.read_exact(&mut bytes)?;
    serde_json::from_slice(&bytes).map_err(|_|invalid())
}
pub(crate) fn serve(path:&Path)->io::Result<()>{
    let _guard=supervisor::acquire(&path.with_extension("controller-lock.sqlite")).map_err(|_|failed())?;
    let mut db=Connection::open(path).map_err(|_|failed())?;
    init(&mut db).map_err(|_|failed())?;
    let mut input=io::stdin().lock();let mut output=io::stdout().lock();
    write_frame(&mut output,&Reply::Ready)?;
    loop {
        let request:Request=match read_frame(&mut input){
            Ok(v)=>v,Err(e) if e.kind()==io::ErrorKind::UnexpectedEof=>return Ok(()),Err(e)=>return Err(e)
        };
        let reply=match request {
            Request::IntegrationHistory=>integration::history(path).map(|runs|Reply::IntegrationHistory{runs}).unwrap_or(Reply::Rejected),
            Request::Status=>supervisor::status(&db).map(|status|Reply::Supervisor{status}).unwrap_or(Reply::Rejected),
            Request::Stop=>supervisor::emergency_stop(&mut db).map(|status|Reply::Supervisor{status}).unwrap_or(Reply::Rejected),
            Request::List=>list(&db).map(|tasks|Reply::Tasks{tasks}).unwrap_or(Reply::Rejected),
            Request::Submit{key}=>submit(&mut db,&key).map(|id|Reply::Submitted{id}).unwrap_or(Reply::Rejected)
        };
        write_frame(&mut output,&reply)?;
    }
}
pub(crate) struct Client {
    child:Child,
    tx:Option<mpsc::SyncSender<Request>>,
    rx:mpsc::Receiver<io::Result<Reply>>,
    broken:bool,
}
fn pump(mut input:ChildStdin,mut output:ChildStdout,requests:mpsc::Receiver<Request>,replies:mpsc::Sender<io::Result<Reply>>){
    let hello=read_frame(&mut output);
    let good=matches!(&hello,Ok(Reply::Ready));
    if replies.send(hello).is_err()||!good{return}
    while let Ok(request)=requests.recv(){
        let reply=write_frame(&mut input,&request).and_then(|_|read_frame(&mut output));
        let good=reply.is_ok();
        if replies.send(reply).is_err()||!good{return}
    }
}
impl Client {
    pub(crate) fn start(path:&Path)->io::Result<Self>{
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
    #[test]fn truncated(){assert!(read_frame::<Request>(&mut [4,0,0,0,123].as_slice()).is_err());}
}
