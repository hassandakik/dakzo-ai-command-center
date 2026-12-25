//! Streaming client for the fixed loopback Ollama chat route.
//! No DNS, proxy, redirect or remote endpoint. Cancellation is observed at
//! least every 100 ms, including while the model is still loading.
use serde_json::Value;
use std::{io::{Read, Write}, net::{Ipv4Addr, SocketAddrV4, TcpStream}, time::{Duration, Instant}};

pub(crate) const ENDPOINT: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 11434);
const MAX_REQUEST: usize = 48 * 1024 * 1024;
const MAX_LINE: usize = 4 * 1024 * 1024;
const MAX_TOTAL: usize = 32 * 1024 * 1024;
const FIRST_TOKEN: Duration = Duration::from_secs(15 * 60);
const IDLE: Duration = Duration::from_secs(3 * 60);
const TOTAL: Duration = Duration::from_secs(60 * 60);
const TICK: Duration = Duration::from_millis(100);

#[derive(Default)]
struct Dechunk { state: Chunk, raw: Vec<u8> }
#[derive(Default)]
enum Chunk { #[default] Size, Data(usize), End(usize), Done }
impl Dechunk {
    fn push(&mut self, bytes: &[u8], out: &mut Vec<u8>) -> Result<(), &'static str> {
        self.raw.extend_from_slice(bytes);
        let mut at = 0;
        loop {
            match self.state {
                Chunk::Size => {
                    let Some(end) = self.raw[at..].windows(2).position(|w| w == b"\r\n") else {
                        if self.raw.len() - at > 32 { return Err("HTTP_PROTOCOL_REJECTED") }
                        break;
                    };
                    let size = std::str::from_utf8(&self.raw[at..at + end]).ok()
                        .and_then(|s| usize::from_str_radix(s.trim(), 16).ok()).ok_or("HTTP_PROTOCOL_REJECTED")?;
                    at += end + 2;
                    self.state = if size == 0 { Chunk::Done } else { Chunk::Data(size) };
                }
                Chunk::Data(left) => {
                    let take = left.min(self.raw.len() - at);
                    if take == 0 { break }
                    out.extend_from_slice(&self.raw[at..at + take]);
                    at += take;
                    self.state = if take == left { Chunk::End(2) } else { Chunk::Data(left - take) };
                }
                Chunk::End(left) => {
                    if at == self.raw.len() { break }
                    if self.raw[at] != if left == 2 { b'\r' } else { b'\n' } { return Err("HTTP_PROTOCOL_REJECTED") }
                    at += 1;
                    self.state = if left == 2 { Chunk::End(1) } else { Chunk::Size };
                }
                Chunk::Done => break,
            }
        }
        self.raw.drain(..at);
        Ok(())
    }
}

/// Calls `on` for every JSON line. `stop` returns a code to abort immediately.
/// A stream that ends without `"done":true` is an error, never a success.
pub(crate) fn stream(endpoint: SocketAddrV4, body: &Value, stop: &dyn Fn() -> Option<&'static str>, on: &mut dyn FnMut(&Value)) -> Result<Value, &'static str> { exchange(endpoint, "/api/chat", body, stop, on) }
/// Numbers for texts from the fixed loopback embedding route.
pub(crate) fn embed(endpoint: SocketAddrV4, body: &Value, stop: &dyn Fn() -> Option<&'static str>) -> Result<Vec<Vec<f32>>, &'static str> {
    let v = exchange(endpoint, "/api/embed", body, stop, &mut |_| {})?;
    v["embeddings"].as_array().and_then(|all| all.iter().map(|one| one.as_array().filter(|n| (1..=8192).contains(&n.len()))?.iter().map(|x| x.as_f64().map(|x| x as f32)).collect()).collect()).ok_or("RESPONSE_INCOMPLETE")
}
/// Takes one model off the local server. The answer has no content.
pub(crate) fn remove(endpoint: SocketAddrV4, model: &str) -> Result<(), &'static str> {
    if !endpoint.ip().is_loopback() { return Err("HTTP_PROTOCOL_REJECTED") }
    let body = serde_json::json!({"model":model}).to_string();
    let mut socket = TcpStream::connect_timeout(&endpoint.into(), Duration::from_secs(2)).map_err(|_| "LOCAL_SERVER_UNAVAILABLE")?;
    socket.set_read_timeout(Some(Duration::from_secs(60))).and_then(|_| socket.set_write_timeout(Some(Duration::from_secs(5)))).map_err(|_| "TRANSPORT_ERROR")?;
    socket.write_all(format!("DELETE /api/delete HTTP/1.1\r\nHost: 127.0.0.1:11434\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).as_bytes()).map_err(|_| "TRANSPORT_ERROR")?;
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n") && head.len() < 200 { match socket.read(&mut byte) { Ok(1) => head.push(byte[0]), _ => return Err("TRANSPORT_ERROR") } }
    match String::from_utf8_lossy(&head).split(' ').nth(1) { Some("200") => Ok(()), Some("404") => Err("MODEL_UNAVAILABLE"), _ => Err("MODEL_NOT_REMOVED") }
}
/// Lets Ollama download one model from its own registry.
pub(crate) fn pull(endpoint: SocketAddrV4, model: &str, stop: &dyn Fn() -> Option<&'static str>, on: &mut dyn FnMut(&Value)) -> Result<(), &'static str> { exchange(endpoint, "/api/pull", &serde_json::json!({"model":model,"stream":true}), stop, on).map(|_| ()) }
/// A second name for an installed model. Ollama answers without any text.
pub(crate) fn copy_model(endpoint: SocketAddrV4, from: &str, to: &str) -> Result<(), &'static str> {
    if !endpoint.ip().is_loopback() { return Err("HTTP_PROTOCOL_REJECTED") }
    let body = serde_json::json!({"source":from,"destination":to}).to_string();
    let mut s = TcpStream::connect_timeout(&endpoint.into(), Duration::from_secs(2)).map_err(|_| "LOCAL_SERVER_UNAVAILABLE")?;
    s.set_read_timeout(Some(Duration::from_secs(30))).map_err(|_| "TRANSPORT_ERROR")?;
    s.write_all(format!("POST /api/copy HTTP/1.1\r\nHost: 127.0.0.1:11434\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).as_bytes()).map_err(|_| "TRANSPORT_ERROR")?;
    let mut first = [0; 12];
    s.read_exact(&mut first).map_err(|_| "TRANSPORT_ERROR")?;
    if first.starts_with(b"HTTP/1.") && first.ends_with(b"200") { Ok(()) } else { Err("MODEL_UNAVAILABLE") }
}
fn exchange(endpoint: SocketAddrV4, path: &str, body: &Value, stop: &dyn Fn() -> Option<&'static str>, on: &mut dyn FnMut(&Value)) -> Result<Value, &'static str> {
    if !endpoint.ip().is_loopback() { return Err("HTTP_PROTOCOL_REJECTED") }
    if let Some(code) = stop() { return Err(code) }
    let bytes = serde_json::to_vec(body).map_err(|_| "INVALID_JSON")?;
    if bytes.len() > MAX_REQUEST { return Err("REQUEST_TOO_LARGE") }
    let mut socket = TcpStream::connect_timeout(&endpoint.into(), Duration::from_secs(2)).map_err(|_| "LOCAL_SERVER_UNAVAILABLE")?;
    socket.set_read_timeout(Some(TICK)).and_then(|_| socket.set_write_timeout(Some(TICK))).map_err(|_| "TRANSPORT_ERROR")?;
    let mut request = format!("POST {path} HTTP/1.1\r\nHost: 127.0.0.1:11434\r\nConnection: close\r\nAccept: application/x-ndjson\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n", bytes.len()).into_bytes();
    request.extend_from_slice(&bytes);
    let retry = |e: &std::io::Error| matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut | std::io::ErrorKind::Interrupted);
    let started = Instant::now();
    let mut at = 0;
    while at < request.len() {
        if let Some(code) = stop() { return Err(code) }
        if started.elapsed() > IDLE { return Err("TIMEOUT") }
        match socket.write(&request[at..]) {
            Ok(0) => return Err("TRANSPORT_ERROR"),
            Ok(n) => at += n,
            Err(e) if retry(&e) => {}
            Err(_) => return Err("TRANSPORT_ERROR"),
        }
    }
    let mut head = Vec::new();
    let mut lines = Vec::new();
    let mut chunks: Option<Option<Dechunk>> = None; // outer: headers parsed, inner: chunked
    let mut ok = false;
    let mut total = 0;
    let mut last = Instant::now();
    let mut any = false;
    let mut buffer = [0u8; 16 * 1024];
    loop {
        if let Some(code) = stop() { return Err(code) }
        if started.elapsed() > TOTAL || last.elapsed() > if any { IDLE } else { FIRST_TOKEN } { return Err("TIMEOUT") }
        let n = match socket.read(&mut buffer) {
            Ok(n) => n,
            Err(e) if retry(&e) => continue,
            Err(_) => return Err("TRANSPORT_ERROR"),
        };
        if n == 0 { break }
        last = Instant::now();
        total += n;
        if total > MAX_TOTAL { return Err("RESPONSE_LIMIT") }
        let mut fresh = &buffer[..n];
        let rest;
        if chunks.is_none() {
            head.extend_from_slice(fresh);
            let Some(end) = head.windows(4).position(|w| w == b"\r\n\r\n") else {
                if head.len() > 16 * 1024 { return Err("HTTP_PROTOCOL_REJECTED") }
                continue;
            };
            let text = std::str::from_utf8(&head[..end]).map_err(|_| "HTTP_PROTOCOL_REJECTED")?;
            ok = text.split(' ').nth(1) == Some("200") && text.starts_with("HTTP/1.");
            let chunked = text.lines().any(|l| l.to_ascii_lowercase().replace(' ', "") == "transfer-encoding:chunked");
            chunks = Some(chunked.then(Dechunk::default));
            rest = head[end + 4..].to_vec();
            fresh = &rest;
        }
        match chunks.as_mut() {
            Some(Some(d)) => d.push(fresh, &mut lines)?,
            _ => lines.extend_from_slice(fresh),
        }
        while let Some(end) = lines.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = lines.drain(..=end).collect();
            if line.iter().all(u8::is_ascii_whitespace) { continue }
            let value: Value = serde_json::from_slice(&line).map_err(|_| "INVALID_JSON")?;
            if !ok || value.get("error").is_some() { return Err(server_error(&value)) }
            any = true;
            on(&value);
            if finished(&value) { return Ok(value) }
        }
        if lines.len() > MAX_LINE { return Err("RESPONSE_LIMIT") }
    }
    if !ok || !lines.is_empty() {
        if let Ok(value) = serde_json::from_slice::<Value>(&lines) {
            if ok && finished(&value) { on(&value); return Ok(value) }
            return Err(server_error(&value));
        }
    }
    Err("RESPONSE_INCOMPLETE")
}
fn finished(value: &Value) -> bool { value["done"] == true || value["embeddings"].is_array() || value["status"] == "success" }
fn server_error(value: &Value) -> &'static str {
    let text = value["error"].as_str().unwrap_or("").to_ascii_lowercase();
    if text.contains("not found") { "MODEL_UNAVAILABLE" }
    else if text.contains("memory") { "MODEL_OUT_OF_MEMORY" }
    else if text.contains("does not support tools") { "MODEL_TOOLS_UNSUPPORTED" }
    else { "SERVER_REJECTED" }
}

/// Removes `<think>…</think>` even when tags are split across deltas.
#[derive(Default)]
pub(crate) struct ThinkFilter { hidden: bool, held: String }
impl ThinkFilter {
    pub(crate) fn push(&mut self, delta: &str) -> String {
        self.held.push_str(delta);
        let mut out = String::new();
        loop {
            let tag = if self.hidden { "</think>" } else { "<think>" };
            if let Some(at) = self.held.find(tag) {
                if !self.hidden { out.push_str(&self.held[..at]) }
                self.held.drain(..at + tag.len());
                self.hidden = !self.hidden;
                continue;
            }
            let keep = (1..tag.len()).rev().find(|n| self.held.ends_with(&tag[..*n])).unwrap_or(0);
            let ready = self.held.len() - keep;
            if !self.hidden { out.push_str(&self.held[..ready]) }
            self.held.drain(..ready);
            return out;
        }
    }
    pub(crate) fn finish(&mut self) -> String {
        if self.hidden { self.held.clear() }
        std::mem::take(&mut self.held)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{net::TcpListener, thread};
    fn serve(parts: Vec<&'static [u8]>) -> SocketAddrV4 {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut b = [0u8; 4096];
            let _ = s.read(&mut b);
            for p in parts { let _ = s.write_all(p); let _ = s.flush(); thread::sleep(Duration::from_millis(20)); }
        });
        SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)
    }
    #[test]
    fn streams_chunked_lines_split_at_arbitrary_boundaries() {
        let at = serve(vec![b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chu", b"nked\r\n\r\n1", b"0\r\n{\"message\":{\"con", b"\r", b"\n16\r\ntent\":\"hi\"},\"done\":0}\n\r\n", b"e\r\n{\"done\":true}\n\r\n0\r\n\r\n"]);
        let mut seen = Vec::new();
        let last = stream(at, &serde_json::json!({}), &|| None, &mut |v| seen.push(v.clone())).unwrap();
        assert_eq!(seen[0]["message"]["content"], "hi");
        assert_eq!(last["done"], true);
    }
    #[test]
    fn truncated_stream_is_never_success_and_stop_interrupts_waiting() {
        let at = serve(vec![b"HTTP/1.1 200 OK\r\n\r\n{\"message\":{\"content\":\"x\"},\"done\":false}\n"]);
        assert_eq!(stream(at, &serde_json::json!({}), &|| None, &mut |_| {}), Err("RESPONSE_INCOMPLETE"));
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let at = SocketAddrV4::new(Ipv4Addr::LOCALHOST, listener.local_addr().unwrap().port());
        let start = Instant::now();
        let stop = || (start.elapsed() > Duration::from_millis(200)).then_some("CANCELLED");
        assert_eq!(stream(at, &serde_json::json!({}), &stop, &mut |_| {}), Err("CANCELLED"));
        assert!(start.elapsed() < Duration::from_secs(1));
    }
    #[test]
    fn server_errors_are_classified() {
        let at = serve(vec![b"HTTP/1.1 404 Not Found\r\nContent-Length: 30\r\n\r\n{\"error\":\"model 'x' not found\"}"]);
        assert_eq!(stream(at, &serde_json::json!({}), &|| None, &mut |_| {}), Err("MODEL_UNAVAILABLE"));
    }
    #[test]
    fn hidden_reasoning_is_removed_across_deltas() {
        let mut f = ThinkFilter::default();
        let mut out = String::new();
        for d in ["a<th", "ink>secret</thi", "nk>b <", "c"] { out.push_str(&f.push(d)) }
        out.push_str(&f.finish());
        assert_eq!(out, "ab <c");
    }
}
