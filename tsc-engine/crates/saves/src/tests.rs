use super::*;

#[derive(Debug, Clone, Default, PartialEq)]
struct Lamp {
    name: String,
    lit: Option<bool>,
    colour: [f32; 3],
}

impl Lamp {
    fn keep(&mut self, archive: &mut Archive) {
        archive.value("name", &mut self.name);
        archive.value("lit", &mut self.lit);
        archive.value("colour", &mut self.colour);
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
struct House {
    lamps: Vec<Lamp>,
    keys: HashMap<String, i32>,
    doors: Vec<f64>,
}

impl House {
    fn keep(&mut self, archive: &mut Archive) {
        archive.list("lamps", &mut self.lamps, Lamp::default, |archive, lamp| {
            lamp.keep(archive);
        });
        archive.table("keys", &mut self.keys);
        archive.values("doors", &mut self.doors);
    }
}

fn house() -> House {
    let lamp = |name: &str, lit| Lamp {
        name: name.to_owned(),
        lit,
        colour: [0.1, f32::MAX, -1e-20],
    };
    House {
        lamps: vec![lamp("a=b\\n\n\tc", None), lamp("", Some(true))],
        keys: [("front".to_owned(), 2), ("back".to_owned(), -1)].into(),
        doors: vec![0.1, f64::INFINITY],
    }
}

fn text() -> String {
    let mut archive = Archive::writer();
    house().keep(&mut archive);
    archive.into_text()
}

#[test]
fn what_is_written_reads_back_the_same() {
    let mut read = House::default();
    read.keep(&mut Archive::read(&text()).unwrap());
    assert_eq!(read, house());
    // A list in the file takes the place of the one there was.
    read.lamps.push(Lamp::default());
    read.keep(&mut Archive::read(&text()).unwrap());
    assert_eq!(read, house());
}

#[test]
fn the_same_things_give_the_same_file() {
    assert_eq!(text(), text());
    assert!(text().contains("of=back\n"));
}

#[test]
fn what_a_file_lacks_stays_as_it_was() {
    let mut own = house();
    own.keep(&mut Archive::read("OpenTrainSim save 1\n").unwrap());
    assert_eq!(own, house());
    let half = "OpenTrainSim save 1\nlamps\n\titem\n\t\tlit=perhaps\n\t\tname=x\n";
    own.keep(&mut Archive::read(half).unwrap());
    assert_eq!(own.lamps.len(), 1);
    assert_eq!((own.lamps[0].name.as_str(), own.lamps[0].lit), ("x", None));
    assert_eq!(own.doors, house().doors);
}

#[test]
fn a_bad_file_is_an_error() {
    let read = |text: &str| Archive::read(text).err();
    assert_eq!(read(""), Some(Error::Heading));
    assert_eq!(read("OpenTrainSim save 2\n"), Some(Error::Heading));
    assert_eq!(
        read("OpenTrainSim save 1\n\tx=1\n"),
        Some(Error::Line(2)),
        "inside nothing"
    );
    assert_eq!(read("OpenTrainSim save 1\nx=\\q\n"), Some(Error::Line(2)));
    let deep: String = (0..100).map(|n| "\t".repeat(n) + "s\n").collect();
    let deep = format!("OpenTrainSim save 1\n{deep}");
    assert!(matches!(read(&deep), Some(Error::Line(_))));
    // A part of a file never panics.
    let whole = text();
    for (at, _) in whole.char_indices() {
        let _ = Archive::read(&whole[..at]).map(|mut part| House::default().keep(&mut part));
    }
}

#[test]
fn a_flag_inside_a_flag_keeps_both() {
    for value in [None, Some(None), Some(Some(3))] {
        assert_eq!(
            Option::<Option<i32>>::from_text(&value.to_text()),
            Some(value)
        );
    }
    assert_eq!(Option::<i32>::from_text("3"), None);
    assert_eq!(<[f32; 2]>::from_text("1 2 3"), None);
}
