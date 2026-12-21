//! Collects the public Lua API names from specs/lua-api/, and sets the DLL's entry
//! point and exports.

use std::{env, fs, path::Path};

const EXPORTS: [&str; 16] = [
    "GetFileVersionInfoA",
    "GetFileVersionInfoExA",
    "GetFileVersionInfoExW",
    "GetFileVersionInfoSizeA",
    "GetFileVersionInfoSizeExA",
    "GetFileVersionInfoSizeExW",
    "GetFileVersionInfoSizeW",
    "GetFileVersionInfoW",
    "VerFindFileA",
    "VerFindFileW",
    "VerInstallFileA",
    "VerInstallFileW",
    "VerLanguageNameA",
    "VerLanguageNameW",
    "VerQueryValueA",
    "VerQueryValueW",
];

fn main() {
    let out = env::var("OUT_DIR").unwrap();
    let api = "../../specs/lua-api";
    println!("cargo:rerun-if-changed={api}");
    println!("cargo:rerun-if-changed=build.rs");
    let mut names: Vec<String> = fs::read_dir(api)
        .expect("specs/lua-api not found")
        .filter_map(|e| {
            Some(
                e.ok()?
                    .file_name()
                    .to_str()?
                    .strip_suffix(".md")?
                    .to_string(),
            )
        })
        .filter(|n| n != "README" && !n.starts_with('_'))
        .collect();
    names.sort();
    assert!(!names.is_empty(), "no API names in {api}");
    fs::write(
        Path::new(&out).join("api_names.rs"),
        format!("pub static API_NAMES: &[&str] = &{names:?};\n"),
    )
    .unwrap();

    // Each export jumps to the real version.dll, which is looked up on first use.
    let mut asm = String::new();
    for (i, name) in EXPORTS.iter().enumerate() {
        asm += &format!(".globl fwd_{name}\nfwd_{name}:\n mov eax, {i}\n jmp forward_common\n");
        println!("cargo:rustc-cdylib-link-arg=/EXPORT:{name}=fwd_{name}");
    }
    fs::write(Path::new(&out).join("forwards.s"), asm).unwrap();
    fs::write(
        Path::new(&out).join("exports.rs"),
        format!(
            "pub static EXPORTS: [&str; {}] = {EXPORTS:?};\n",
            EXPORTS.len()
        ),
    )
    .unwrap();
    println!("cargo:rustc-cdylib-link-arg=/ENTRY:DllMain");
}
