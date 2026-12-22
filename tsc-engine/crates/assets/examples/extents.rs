//! Prints the bounding box of models named as in blueprints (`RSC\Pack\Folder\[00]name`).
//! `extents GAME/Assets NAME...`
fn main() {
    let mut args = std::env::args().skip(1);
    let library = assets::Library::new(args.next().expect("the Assets folder"));
    for name in args {
        let Some((path, _)) = library.find_model(&name) else {
            println!("not found  {name}");
            continue;
        };
        let key = library.model_key(&name);
        let bytes = assets::read_file(&path).unwrap();
        match assets::read_model_with_key(&bytes, key.as_deref()) {
            Ok(model) => println!("{:?} to {:?}  {name}", model.min, model.max),
            Err(error) => println!("{error}  {name}"),
        }
    }
}
