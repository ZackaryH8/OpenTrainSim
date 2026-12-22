//! A control panel in the browser: a small web server inside the viewer.
//!
//! The page polls `GET /state` for a JSON reading; it only shows, and controls nothing.
//! Nothing but the standard library is involved, and it only listens on this machine.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

const PAGE: &str = include_str!("panel.html");

#[derive(Default)]
struct Shared {
    state: String,
}

pub struct Panel {
    shared: Arc<Mutex<Shared>>,
}

impl Panel {
    /// Starts listening. The port is `0` for none.
    pub fn start(port: u16) -> Option<Self> {
        if port == 0 {
            return None;
        }
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .inspect_err(|error| eprintln!("no control panel on port {port}: {error}"))
            .ok()?;
        println!("control panel: http://localhost:{port}/");
        let shared = Arc::new(Mutex::new(Shared {
            state: "{}".to_owned(),
        }));
        let server = shared.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let shared = server.clone();
                thread::spawn(move || {
                    let _ = serve(stream, &shared);
                });
            }
        });
        Some(Self { shared })
    }

    /// Replaces the reading the page sees.
    pub fn publish(&self, state: String) {
        lock(&self.shared).state = state;
    }
}

fn lock(shared: &Mutex<Shared>) -> std::sync::MutexGuard<'_, Shared> {
    shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn serve(mut stream: TcpStream, shared: &Mutex<Shared>) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    // The headers and any body are of no use.
    let mut header = String::new();
    while reader.read_line(&mut header)? > 2 {
        header.clear();
    }
    let mut parts = line.split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let path = target.split_once('?').map_or(target, |(path, _)| path);
    let (status, kind, body) = match (method, path) {
        ("GET", "/") => ("200 OK", "text/html; charset=utf-8", PAGE.to_owned()),
        ("GET", "/state") => ("200 OK", "application/json", lock(shared).state.clone()),
        _ => ("404 Not Found", "text/plain", "not found".to_owned()),
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}
