//! Reading the manifest, and a whole update from a server on this machine.

use std::io::{Read, Write};
use std::net::TcpListener;

use super::*;

/// SHA-256 of `new program`.
fn sum() -> String {
    Sha256::digest(b"new program")
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Answers each request with the body for its path, or 404.
fn serve(files: Vec<(&'static str, String)>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut request = [0; 4096];
            let read = stream.read(&mut request).unwrap();
            let request = String::from_utf8_lossy(&request[..read]);
            let path = request.split_whitespace().nth(1).unwrap_or_default();
            let found = files.iter().find(|(at, _)| *at == path);
            let (status, body) = found.map_or(("404 Not Found", ""), |(_, body)| ("200 OK", body));
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    address
}

#[test]
fn only_a_newer_build_for_this_platform_is_offered() {
    let manifest = "build=7\nlinux-x64 abc game-linux\nwindows-x64 def game.exe\n";
    let found = newer(manifest, 6, "windows-x64").unwrap();
    assert_eq!((found.build, found.file.as_str()), (7, "game.exe"));
    assert_eq!(newer(manifest, 7, "windows-x64"), None);
    assert_eq!(newer(manifest, 6, "macos-arm64"), None);
    assert_eq!(newer("<html>not found</html>", 0, "linux-x64"), None);
}

#[test]
fn replaces_the_program_only_with_a_download_that_matches() {
    let folder = std::env::temp_dir().join(format!("ots-update-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let program = folder.join("game.exe");
    fs::write(&program, "old program").unwrap();
    let releases = serve(vec![
        (
            "/latest/download/latest.txt",
            format!("build=2\nlinux-x64 {} game\n", sum()),
        ),
        ("/download/build-2/game", "new program".into()),
    ]);

    let release = check(&releases, 1, "linux-x64").unwrap().unwrap();
    let wrong = Release {
        sha256: "00".into(),
        ..release.clone()
    };
    assert!(install(&releases, &wrong, &program).is_err());
    assert_eq!(fs::read_to_string(&program).unwrap(), "old program");

    install(&releases, &release, &program).unwrap();
    assert_eq!(fs::read_to_string(&program).unwrap(), "new program");
    let old = fs::read_to_string(program.with_extension("old")).unwrap();
    assert_eq!(old, "old program");
    fs::remove_dir_all(folder).unwrap();
}
