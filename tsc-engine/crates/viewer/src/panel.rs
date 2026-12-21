//! A control panel in the browser: a small web server inside the viewer.
//!
//! The page polls `GET /state` for a JSON reading and sends levers as `POST /do?name=value`.
//! Nothing but the standard library is involved, and it only listens on this machine.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

const PAGE: &str = include_str!("panel.html");

/// Something the page asked for.
#[derive(Debug, PartialEq)]
pub enum Command {
    Throttle(f32),
    Reverser(f32),
    Chase(bool),
    /// Look from the driver's seat.
    Cab(bool),
    /// Move the camera to `[x, y, z, yaw degrees, pitch degrees]`; the height is above the ground.
    Camera([f64; 5]),
}

#[derive(Default)]
struct Shared {
    state: String,
    commands: Vec<Command>,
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
            ..Default::default()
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

    /// What the page has asked for since last time.
    pub fn take(&self) -> Vec<Command> {
        std::mem::take(&mut lock(&self.shared).commands)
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
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let (status, kind, body) = match (method, path) {
        ("GET", "/") => ("200 OK", "text/html; charset=utf-8", PAGE.to_owned()),
        ("GET", "/state") => ("200 OK", "application/json", lock(shared).state.clone()),
        ("POST", "/do") => match command(query) {
            Some(command) => {
                lock(shared).commands.push(command);
                ("200 OK", "text/plain", "ok".to_owned())
            }
            None => (
                "400 Bad Request",
                "text/plain",
                "unknown command".to_owned(),
            ),
        },
        _ => ("404 Not Found", "text/plain", "not found".to_owned()),
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// `throttle=0.5`, `reverser=-1`, `chase=1`, `cab=1` or `camera=x,y,z,yaw,pitch`.
fn command(query: &str) -> Option<Command> {
    let (name, value) = query.split_once('=')?;
    let number = || value.parse::<f32>().ok().filter(|n| n.is_finite());
    Some(match name {
        "throttle" => Command::Throttle(number()?),
        "reverser" => Command::Reverser(number()?),
        "chase" => Command::Chase(value == "1"),
        "cab" => Command::Cab(value == "1"),
        "camera" => {
            let numbers: Vec<f64> = value
                .split(',')
                .map(|n| n.parse().ok().filter(|n: &f64| n.is_finite()))
                .collect::<Option<_>>()?;
            Command::Camera(numbers.try_into().ok()?)
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_commands() {
        assert_eq!(command("throttle=0.5"), Some(Command::Throttle(0.5)));
        assert_eq!(command("reverser=-1"), Some(Command::Reverser(-1.0)));
        assert_eq!(command("chase=1"), Some(Command::Chase(true)));
        assert_eq!(
            command("camera=1,2,3,90,-10"),
            Some(Command::Camera([1.0, 2.0, 3.0, 90.0, -10.0]))
        );
    }

    #[test]
    fn rejects_nonsense() {
        for query in [
            "",
            "throttle",
            "throttle=fast",
            "throttle=NaN",
            "camera=1,2",
            "x=1",
        ] {
            assert_eq!(command(query), None, "{query}");
        }
    }
}
