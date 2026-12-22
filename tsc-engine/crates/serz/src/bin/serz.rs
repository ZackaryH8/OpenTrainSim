//! Command-line tool for SERZ files.
//!
//! ```text
//! serz dump FILE              print a file as XML
//! serz pack IN.xml OUT        convert XML to a SERZ file
//! serz check PATH...          read every SERZ file under the paths, report those that fail, and check they write back
//! ```

use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["dump", file] => dump(Path::new(file)),
        ["pack", input, output] => pack(Path::new(input), Path::new(output)),
        ["check", paths @ ..] if !paths.is_empty() => check(paths),
        _ => {
            eprintln!(
                "usage: serz dump FILE\n       serz pack IN.xml OUT\n       serz check [--no-roundtrip] PATH..."
            );
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("serz: {message}");
            ExitCode::FAILURE
        }
    }
}

fn dump(file: &Path) -> Result<bool, String> {
    let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let document = serz::read(&bytes).map_err(|e| format!("{}: {e}", file.display()))?;
    if let Some(document) = document {
        print!("{}", serz::write_xml(&document));
    }
    Ok(true)
}

fn pack(input: &Path, output: &Path) -> Result<bool, String> {
    let text = std::fs::read_to_string(input).map_err(|e| format!("{}: {e}", input.display()))?;
    let document = serz::read_xml(&text).map_err(|e| format!("{}: {e}", input.display()))?;
    let bytes = match document {
        Some(document) => serz::write(&document).map_err(|e| e.to_string())?,
        None => Vec::new(),
    };
    std::fs::write(output, bytes).map_err(|e| format!("{}: {e}", output.display()))?;
    Ok(true)
}

/// Reads every file that has the SERZ magic or a `.bin` extension, and checks that writing
/// the tree and reading it back gives the same tree. True when nothing failed.
fn check(paths: &[&str]) -> Result<bool, String> {
    let (roundtrip, paths) = match paths {
        ["--no-roundtrip", rest @ ..] => (false, rest),
        _ => (true, paths),
    };
    let mut files = Vec::new();
    for path in paths {
        collect(Path::new(path), &mut files).map_err(|e| format!("{path}: {e}"))?;
    }
    files.sort();
    let (mut ok, mut empty, mut bad, mut different) = (0, 0, 0, 0);
    for file in &files {
        let Ok(bytes) = std::fs::read(file) else {
            println!("{}: unreadable", file.display());
            bad += 1;
            continue;
        };
        let is_bin = file
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("bin"));
        if (!is_bin || bytes.is_empty()) && !bytes.starts_with(b"SERZ") {
            if bytes.is_empty() && is_bin {
                empty += 1;
            }
            continue;
        }
        match serz::read(&bytes) {
            Err(e) => {
                println!("{}: {e}", file.display());
                bad += 1;
            }
            Ok(None) => empty += 1,
            Ok(Some(document)) => {
                if !roundtrip {
                    ok += 1;
                    continue;
                }
                match serz::write(&document) {
                    Ok(written) if !reads_back(&written) => {
                        println!("{}: written file reads back differently", file.display());
                        bad += 1;
                    }
                    Ok(written) => {
                        ok += 1;
                        // The game sometimes writes a record in full where a repeat would do.
                        different += usize::from(written != bytes);
                    }
                    Err(e) => {
                        println!("{}: cannot write: {e}", file.display());
                        bad += 1;
                    }
                }
            }
        }
    }
    println!(
        "{ok} ok ({different} of them re-encode to different bytes), {empty} empty, {bad} failed"
    );
    Ok(bad == 0)
}

fn collect(path: &Path, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
    if path.is_dir() {
        for entry in std::fs::read_dir(path)? {
            collect(&entry?.path(), files)?;
        }
    } else {
        files.push(path.to_path_buf());
    }
    Ok(())
}

/// Compares as bytes, because a tree holding a NaN is never equal to itself.
fn reads_back(written: &[u8]) -> bool {
    matches!(serz::read(written), Ok(Some(d)) if serz::write(&d).as_deref() == Ok(written))
}
