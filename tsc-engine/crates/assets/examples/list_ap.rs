//! Prints the names in `.ap` files that contain a word. Run: `list_ap WORD FILE.ap...`

fn main() {
    let mut args = std::env::args().skip(1);
    let word = args.next().unwrap_or_default().to_lowercase();
    for path in args {
        match assets::Archive::open(std::path::Path::new(&path)) {
            Err(error) => println!("{path}: {error}"),
            Ok(archive) => {
                for name in archive.names().filter(|n| n.to_lowercase().contains(&word)) {
                    println!("{path}: {name}");
                }
            }
        }
    }
}
