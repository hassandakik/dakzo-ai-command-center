//! Minimal bounded HTTP client for the fixed local Ollama endpoint.
//! No DNS, proxies, redirects, arbitrary methods/URLs or TLS downgrade.
use serde_json::Value;
use std::{io::{Read,Write},net::{Ipv4Addr,SocketAddrV4,TcpStream},sync::atomic::{AtomicBool,Ordering},time::{Duration,Instant}};

const HEADER_LIMIT:usize=16*1024;
const BODY_LIMIT:usize=256*1024;
const WIRE_LIMIT:usize=BODY_LIMIT+64*1024;
const ENDPOINT:SocketAddrV4=SocketAddrV4::new(Ipv4Addr::LOCALHOST,11434);
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub(crate) enum Fault{Cancelled,CancelledInFlight,Timeout,Unavailable,Transport,Protocol,TooLarge,ServerRejected,InvalidJson}
impl Fault{pub(crate) fn code(self)->&'static str{match self{
 Self::Cancelled=>"CANCELLED",Self::CancelledInFlight=>"CANCELLED_IN_FLIGHT",Self::Timeout=>"TIMEOUT",Self::Unavailable=>"LOCAL_SERVER_UNAVAILABLE",
 Self::Transport=>"TRANSPORT_ERROR",Self::Protocol=>"HTTP_PROTOCOL_REJECTED",
 Self::TooLarge=>"RESPONSE_LIMIT",Self::ServerRejected=>"SERVER_REJECTED",Self::InvalidJson=>"INVALID_JSON"
}}}
type R<T>=Result<T,Fault>;
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub(crate) enum Route{Version,Tags,Running,Show,Generate}
impl Route{
 fn path(self)->&'static str{match self{Self::Version=>"/api/version",Self::Tags=>"/api/tags",Self::Running=>"/api/ps",Self::Show=>"/api/show",Self::Generate=>"/api/generate"}}
}
fn check(cancel:&AtomicBool,deadline:Instant)->R<()>{
 if cancel.load(Ordering::Acquire){Err(Fault::Cancelled)}else if Instant::now()>=deadline{Err(Fault::Timeout)}else{Ok(())}
}
fn retry(e:&std::io::Error)->bool{matches!(e.kind(),std::io::ErrorKind::WouldBlock|std::io::ErrorKind::TimedOut|std::io::ErrorKind::Interrupted)}
fn delimiter(bytes:&[u8],needle:&[u8])->Option<usize>{bytes.windows(needle.len()).position(|w|w==needle)}
#[derive(Debug,PartialEq,Eq)]
enum Framing{Length(usize),Chunked,Close}
fn headers(raw:&[u8])->R<(usize,Framing)>{
 let end=delimiter(raw,b"\r\n\r\n").ok_or(Fault::Protocol)?;
 if end>HEADER_LIMIT{return Err(Fault::TooLarge)}
 let h=std::str::from_utf8(&raw[..end]).map_err(|_|Fault::Protocol)?;
 let mut lines=h.split("\r\n");
 let mut status=lines.next().ok_or(Fault::Protocol)?.splitn(3,' ');
 if !matches!(status.next(),Some("HTTP/1.1"|"HTTP/1.0")){return Err(Fault::Protocol)}
 if status.next()!=Some("200"){return Err(Fault::ServerRejected)}
 let mut length=None;let mut transfer=false;let mut content=false;
 for line in lines{
  let (name,value)=line.split_once(':').ok_or(Fault::Protocol)?;
  let value=value.trim();
  if name.eq_ignore_ascii_case("content-length"){
   if length.is_some()||value.is_empty()||!value.bytes().all(|c|c.is_ascii_digit()){return Err(Fault::Protocol)}
   let n=value.parse::<usize>().map_err(|_|Fault::TooLarge)?;
   if n>BODY_LIMIT{return Err(Fault::TooLarge)}length=Some(n);
  }else if name.eq_ignore_ascii_case("transfer-encoding"){
   if transfer||!value.eq_ignore_ascii_case("chunked"){return Err(Fault::Protocol)}transfer=true;
  }else if name.eq_ignore_ascii_case("content-encoding"){
   if !value.eq_ignore_ascii_case("identity"){return Err(Fault::Protocol)}
  }else if name.eq_ignore_ascii_case("content-type"){
   if content||!value.split(';').next().is_some_and(|v|v.trim().eq_ignore_ascii_case("application/json")){return Err(Fault::Protocol)}content=true;
  }
 }
 if !content||transfer&&length.is_some(){return Err(Fault::Protocol)}
 Ok((end+4,if transfer{Framing::Chunked}else if let Some(n)=length{Framing::Length(n)}else{Framing::Close}))
}
fn decode_chunks(wire:&[u8])->R<Vec<u8>>{
 let mut pos=0;let mut out=Vec::new();
 loop{
  let e=delimiter(&wire[pos..],b"\r\n").ok_or(Fault::Protocol)?+pos;
  if e-pos>16{return Err(Fault::Protocol)}
  let s=std::str::from_utf8(&wire[pos..e]).map_err(|_|Fault::Protocol)?;
  // Ollama's Go server uses plain hexadecimal chunk lengths.
  if s.is_empty()||!s.bytes().all(|c|c.is_ascii_hexdigit()){return Err(Fault::Protocol)}
  let n=usize::from_str_radix(s,16).map_err(|_|Fault::TooLarge)?;
  pos=e+2;
  if n==0{
   // No trailers are expected on these fixed JSON routes.
   if &wire[pos..]!=b"\r\n"{return Err(Fault::Protocol)}return Ok(out)
  }
  if n>BODY_LIMIT-out.len(){return Err(Fault::TooLarge)}
  let end=pos.checked_add(n).ok_or(Fault::TooLarge)?;
  if end.checked_add(2).ok_or(Fault::TooLarge)?>wire.len()||&wire[end..end+2]!=b"\r\n"{return Err(Fault::Protocol)}
  out.extend_from_slice(&wire[pos..end]);pos=end+2;
 }
}
fn decode(raw:&[u8])->R<Value>{
 let (offset,framing)=headers(raw)?;
 let wire=&raw[offset..];
 let body=match framing{
  Framing::Length(n)=>{if wire.len()!=n{return Err(Fault::Protocol)}wire.to_vec()},
  Framing::Close=>{if wire.len()>BODY_LIMIT{return Err(Fault::TooLarge)}wire.to_vec()},
  Framing::Chunked=>decode_chunks(wire)?
 };
 serde_json::from_slice(&body).map_err(|_|Fault::InvalidJson)
}
pub(crate) fn request(route:Route,body:Option<&Value>,cancel:&AtomicBool,deadline:Instant,on_sent:Option<&dyn Fn()>)->R<Value>{
 request_at(ENDPOINT,route,body,cancel,deadline,on_sent)
}
pub(crate) fn request_at(endpoint:SocketAddrV4,route:Route,body:Option<&Value>,cancel:&AtomicBool,deadline:Instant,on_sent:Option<&dyn Fn()>)->R<Value>{
 check(cancel,deadline)?;
 if !endpoint.ip().is_loopback(){return Err(Fault::Protocol)}
 if matches!(route,Route::Generate|Route::Show)!=body.is_some(){return Err(Fault::Protocol)}
 let bytes=body.map(serde_json::to_vec).transpose().map_err(|_|Fault::InvalidJson)?.unwrap_or_default();
 if bytes.len()>8192{return Err(Fault::TooLarge)}
 let mut stream=TcpStream::connect_timeout(&endpoint.into(),Duration::from_millis(800).min(deadline.saturating_duration_since(Instant::now()).max(Duration::from_millis(1)))).map_err(|_|Fault::Unavailable)?;
 stream.set_read_timeout(Some(Duration::from_millis(150))).map_err(|_|Fault::Transport)?;
 stream.set_write_timeout(Some(Duration::from_millis(150))).map_err(|_|Fault::Transport)?;
 let head=format!("{} {} HTTP/1.1\r\nHost: 127.0.0.1:11434\r\nConnection: close\r\nAccept: application/json\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",if body.is_some(){"POST"}else{"GET"},route.path(),bytes.len());
 let mut sent=head.into_bytes();sent.extend_from_slice(&bytes);
 let mut at=0;
 while at<sent.len(){
  check(cancel,deadline)?;
  match stream.write(&sent[at..]){Ok(0)=>return Err(Fault::Transport),Ok(n)=>at+=n,Err(e) if retry(&e)=>{},Err(_)=>return Err(Fault::Transport)}
 }
 if let Some(notify)=on_sent{notify()}
 let mut raw=Vec::new();let mut buf=[0u8;4096];let mut parsed=None;
 loop{
  if cancel.load(Ordering::Acquire){return Err(if matches!(route,Route::Generate){Fault::CancelledInFlight}else{Fault::Cancelled})}
  check(cancel,deadline)?;
  match stream.read(&mut buf){
   Ok(0)=>break,
   Ok(n)=>{
    if raw.len()+n>WIRE_LIMIT{return Err(Fault::TooLarge)}
    raw.extend_from_slice(&buf[..n]);
    if parsed.is_none(){
     if delimiter(&raw,b"\r\n\r\n").is_some(){parsed=Some(headers(&raw)?);}
     else if raw.len()>HEADER_LIMIT{return Err(Fault::TooLarge)}
    }
    if let Some((offset,Framing::Length(n)))=parsed.as_ref(){
     if raw.len()>=offset+n{break}
    }
   },
   Err(e) if retry(&e)=>{},Err(_)=>return Err(Fault::Transport)
  }
 }
 check(cancel,deadline)?;
 decode(&raw)
}

#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn model_metadata_uses_fixed_post_route_without_private_prompt(){
  use std::{net::TcpListener,thread};
  let listener=TcpListener::bind((Ipv4Addr::LOCALHOST,0)).unwrap();
  let endpoint=match listener.local_addr().unwrap(){std::net::SocketAddr::V4(a)=>a,_=>panic!("not IPv4")};
  let body=serde_json::json!({"model":"local:3b","verbose":false});
  let expected=serde_json::to_vec(&body).unwrap();
  let server=thread::spawn(move||{
   let (mut stream,_)=listener.accept().unwrap();
   stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
   let mut bytes=Vec::new();let mut buffer=[0u8;1024];
   while !bytes.ends_with(&expected){
    let n=stream.read(&mut buffer).unwrap();assert!(n>0);
    bytes.extend_from_slice(&buffer[..n]);assert!(bytes.len()<8192);
   }
   assert!(bytes.starts_with(b"POST /api/show HTTP/1.1\r\n"));
   let offset=delimiter(&bytes,b"\r\n\r\n").unwrap()+4;
   assert_eq!(&bytes[offset..],&expected);
   stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}").unwrap();
  });
  let result=request_at(endpoint,Route::Show,Some(&body),&AtomicBool::new(false),Instant::now()+Duration::from_secs(3),None);
  server.join().unwrap();
  assert_eq!(result.unwrap(),serde_json::json!({}));
 }
 #[test]fn accepts_bounded_json_and_chunked(){
  let a=b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 7\r\n\r\n{\"a\":1}";
  assert_eq!(decode(a).unwrap()["a"],1);
  let b=b"HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nTransfer-Encoding: chunked\r\n\r\n3\r\n{\"a\r\n4\r\n\":1}\r\n0\r\n\r\n";
  assert_eq!(decode(b).unwrap()["a"],1);
 }
 #[test]fn rejects_redirects_ambiguous_and_truncated(){
  assert_eq!(decode(b"HTTP/1.1 302 Found\r\nLocation: https://example.com\r\n\r\n"),Err(Fault::ServerRejected));
  assert!(decode(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nTransfer-Encoding: chunked\r\n\r\n{}").is_err());
  assert!(decode(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 4\r\n\r\n{}").is_err());
  assert!(decode(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n2\r\n{}\r\n").is_err());
  assert_eq!(decode(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 9999999\r\n\r\n"),Err(Fault::TooLarge));
 }
 #[test]fn cancels_after_request_bytes_sent_to_mock_loopback(){
  use std::{net::TcpListener,sync::{Arc,mpsc},thread};
  let listener=TcpListener::bind((Ipv4Addr::LOCALHOST,0)).unwrap();
  let endpoint=match listener.local_addr().unwrap(){std::net::SocketAddr::V4(a)=>a,_=>panic!("not IPv4")};
  let (received_tx,received_rx)=mpsc::channel();
  let server=thread::spawn(move||{
   let (mut s,_)=listener.accept().unwrap();
   s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
   let mut bytes=Vec::new();let mut b=[0u8;1024];
   while !bytes.ends_with(b"{}"){let n=s.read(&mut b).unwrap();assert!(n>0);bytes.extend_from_slice(&b[..n]);assert!(bytes.len()<8192)}
   received_tx.send(()).unwrap();
   // Do not produce a reply; expect the client to close its connection.
   assert_eq!(s.read(&mut b).unwrap(),0);
  });
  let c=Arc::new(AtomicBool::new(false));let flag=c.clone();
  let client=thread::spawn(move||request_at(endpoint,Route::Generate,Some(&serde_json::json!({})),&flag,Instant::now()+Duration::from_secs(3),None));
  received_rx.recv_timeout(Duration::from_secs(2)).unwrap();
  c.store(true,Ordering::Release);
  assert_eq!(client.join().unwrap(),Err(Fault::CancelledInFlight));
  server.join().unwrap();
 }
 #[test]fn cancellation_and_deadline_precede_connect(){
  let c=AtomicBool::new(true);
  assert_eq!(request(Route::Version,None,&c,Instant::now()+Duration::from_secs(1),None),Err(Fault::Cancelled));
  c.store(false,Ordering::Release);
  assert_eq!(request(Route::Version,None,&c,Instant::now(),None),Err(Fault::Timeout));
 }
}
