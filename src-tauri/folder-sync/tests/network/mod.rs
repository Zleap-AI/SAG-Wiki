//! Test-only loopback transport. Requests still go to the real test relay.
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex},
    thread,
};
pub struct Relay {
    pub origin: String,
    pub owners: Arc<Mutex<Vec<String>>>,
    trace: Arc<Mutex<Vec<(String, i64)>>>,
    worker: Option<thread::JoinHandle<()>>,
}
pub enum Fault {
    LoseReply,
    Disconnect,
    Retry,
    Corrupt,
    Expired,
}
impl Relay {
    pub fn new(target: &'static str, n: usize, fault: Fault) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let upstream = std::env::var("SAG_SYNC_TEST_URL").unwrap();
        let server = upstream
            .strip_prefix("http://127.0.0.1:")
            .unwrap()
            .parse::<u16>()
            .unwrap();
        let trace = Arc::new(Mutex::new(Vec::new()));
        let seen = trace.clone();
        let owners = Arc::new(Mutex::new(Vec::new()));
        let created = owners.clone();
        let worker = std::thread::spawn(move || {
            let mut calls = 0;
            for sock in listener.incoming() {
                let mut sock = sock.unwrap();
                let mut r = BufReader::new(&sock);
                let mut header = String::new();
                if r.read_line(&mut header).unwrap() == 0 {
                    break;
                }
                let route = header
                    .split_whitespace()
                    .nth(1)
                    .unwrap()
                    .rsplit('/')
                    .next()
                    .unwrap()
                    .to_owned();
                let mut size = 0;
                loop {
                    let mut line = String::new();
                    r.read_line(&mut line).unwrap();
                    if line == "\r\n" || line.is_empty() {
                        break;
                    }
                    let (k, v) = line.split_once(':').unwrap();
                    match k.to_ascii_lowercase().as_str() {
                        "connection" | "host" => continue,
                        "content-length" => size = v.trim().parse::<usize>().unwrap(),
                        _ => {}
                    }
                    header.push_str(&line);
                }
                let mut raw = vec![0; size];
                r.read_exact(&mut raw).unwrap();
                let json: Value = serde_json::from_slice(&raw).unwrap();
                let op = json["op"].as_str().unwrap_or(&route);
                seen.lock()
                    .unwrap()
                    .push((op.to_owned(), json["part"].as_i64().unwrap_or(-1)));
                if op == "create" {
                    created
                        .lock()
                        .unwrap()
                        .push(json["owner"].as_str().unwrap().to_string());
                }
                if op == target {
                    calls += 1
                }
                let trigger = op == target && calls == n;
                if trigger && matches!(fault, Fault::Disconnect) {
                    continue;
                }
                if trigger && matches!(fault, Fault::Retry) {
                    sock.write_all(b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 1\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").unwrap();
                    continue;
                }
                if matches!(fault, Fault::Expired) && matches!(op, "pull" | "snapshot") {
                    let (code, body) = if op == "pull" {
                        ("409 Conflict", r#"{"error":"snapshot_required"}"#)
                    } else {
                        ("200 OK", r#"{"head":2,"entries":[],"more":false,"next":0}"#)
                    };
                    write!(
                        sock,
                        "HTTP/1.1 {code}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                        body.len()
                    )
                    .unwrap();
                    continue;
                }
                let mut out = TcpStream::connect(("127.0.0.1", server)).unwrap();
                write!(
                    out,
                    "{}Host: 127.0.0.1:{}\r\nConnection: close\r\n\r\n",
                    header, server
                )
                .unwrap();
                out.write_all(&raw).unwrap();
                let mut bytes = Vec::new();
                out.read_to_end(&mut bytes).unwrap();
                // A real relay throttle is neither a delivered request nor the injected failure.
                // Forward it unchanged, and apply the fault to the re-signed retry.
                if bytes.starts_with(b"HTTP/1.1 429 ") {
                    seen.lock().unwrap().pop();
                    if op == target {
                        calls -= 1;
                    }
                    if op == "create" {
                        created.lock().unwrap().pop();
                    }
                    sock.write_all(&bytes).unwrap();
                    continue;
                }
                if trigger && matches!(fault, Fault::LoseReply) {
                    continue;
                }
                if trigger && matches!(fault, Fault::Corrupt) {
                    let at = bytes.windows(8).position(|p| p == b"\"data\":\"").unwrap() + 8;
                    bytes[at] = if bytes[at] == b'x' { b'y' } else { b'x' };
                }
                sock.write_all(&bytes).unwrap();
            }
        });
        Self {
            origin,
            trace,
            owners,
            worker: Some(worker),
        }
    }
    pub fn calls(&self, op: &str) -> Vec<i64> {
        self.trace
            .lock()
            .unwrap()
            .iter()
            .filter(|(k, _)| k == op)
            .map(|(_, v)| *v)
            .collect()
    }
}
impl Drop for Relay {
    fn drop(&mut self) {
        if TcpStream::connect(self.origin.trim_start_matches("http://")).is_ok() {
            self.worker.take().unwrap().join().unwrap();
        }
    }
}
