//! Quick Drive's consist editor: every installed vehicle to choose from, and the trains the
//! player makes of them. Those are kept in `~/.config/opentrainsim/consists` in the game's own
//! format; the game's folder is not touched.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use assets::Library;
use ruffle_core::external::Value;
use world::{BlueprintId, ConsistBlueprint, CouplingBlueprint, VehicleCard, matching_connection};

use super::fleet::Choice;
use super::values::{index, integer, list, number, object, text};
use super::{Game, options};

const FOLDER: &str = "consists";

/// The movie's vehicle types.
const WAGON: i64 = 0;
const DIESEL: i64 = 1;
const ELECTRIC: i64 = 2;
const STEAM: i64 = 3;

struct Vehicle {
    id: BlueprintId,
    card: VehicleCard,
    kind: i64,
}

impl Vehicle {
    fn read(library: &Library, id: BlueprintId) -> Option<Self> {
        let bytes = library.read_blueprint(&id.provider, &id.product, &id.path)?;
        let card = VehicleCard::read(&bytes.ok()?).ok()?;
        let kind = match card.engine_type.as_deref() {
            None => WAGON,
            Some("Electric") => ELECTRIC,
            Some("Steam") => STEAM,
            Some(_) => DIESEL,
        };
        Some(Self { id, card, kind })
    }

    fn value(&self) -> Value {
        let id = &self.id;
        object([
            ("Type", number(self.kind as usize)),
            // Steam engines have no physics yet.
            ("Drivable", matches!(self.kind, DIESEL | ELECTRIC).into()),
            ("DisplayName", self.card.name.clone().into()),
            (
                "BlueprintID",
                object([
                    ("Provider", id.provider.clone().into()),
                    ("Product", id.product.clone().into()),
                    ("ID", id.path.clone().into()),
                ]),
            ),
            ("GroupName", self.card.group.clone().into()),
            ("Mass", Value::Number(self.card.mass.into())),
            ("Length", Value::Number(self.card.length.into())),
        ])
    }
}

/// The installed vehicles by name. Reading them takes a while, so it is done once the editor
/// first opens, in the background.
#[derive(Default)]
pub struct Vehicles(Option<Arc<Mutex<Search>>>);

#[derive(Default)]
struct Search {
    /// Of the files, 0 to 1.
    progress: f64,
    found: Vec<Vehicle>,
}

impl Vehicles {
    fn start(&mut self, assets: PathBuf) {
        if self.0.is_some() {
            return;
        }
        let search = Arc::new(Mutex::new(Search::default()));
        self.0 = Some(search.clone());
        std::thread::spawn(move || {
            let library = Library::new(assets);
            let ids = vehicle_files(&library);
            let mut found = Vec::new();
            for (done, id) in ids.iter().enumerate() {
                found.extend(Vehicle::read(&library, id.clone()));
                search.lock().unwrap().progress = done as f64 / ids.len() as f64;
            }
            found.sort_by_key(|vehicle| vehicle.card.name.to_lowercase());
            *search.lock().unwrap() = Search {
                progress: 1.0,
                found,
            };
        });
    }

    fn progress(&self) -> f64 {
        let search = self.0.as_ref();
        search.map_or(0.0, |search| search.lock().unwrap().progress)
    }

    /// What `look` makes of the vehicles of one type.
    fn of_kind<T>(&self, kind: i64, look: impl FnOnce(Vec<&Vehicle>) -> T) -> Option<T> {
        let search = self.0.as_ref()?.lock().unwrap();
        let found = search.found.iter();
        Some(look(found.filter(|vehicle| vehicle.kind == kind).collect()))
    }
}

/// The files in every product's `RailVehicles`; only some of them are vehicles.
fn vehicle_files(library: &Library) -> Vec<BlueprintId> {
    let name = |path: &Path| Some(path.file_name()?.to_string_lossy().into_owned());
    let mut ids = Vec::new();
    for provider in library.list("") {
        let Some(provider) = name(&provider).filter(|_| provider.is_dir()) else {
            continue;
        };
        for product in library.list(&provider) {
            let Some(product) = name(&product).filter(|_| product.is_dir()) else {
                continue;
            };
            let mut folders = vec!["RailVehicles".to_owned()];
            while let Some(folder) = folders.pop() {
                for path in library.list(&format!("{provider}/{product}/{folder}")) {
                    let Some(file) = name(&path) else { continue };
                    if path.is_dir() {
                        folders.push(format!("{folder}/{file}"));
                    } else if let Some((stem, ending)) = file.rsplit_once('.')
                        && ending.eq_ignore_ascii_case("bin")
                    {
                        ids.push(BlueprintId {
                            provider: provider.clone(),
                            product: product.clone(),
                            path: format!("{folder}/{stem}.xml").replace('/', "\\"),
                        });
                    }
                }
            }
        }
    }
    ids
}

/// The trains the player has made, by name.
pub fn own() -> Vec<Choice> {
    let Some(folder) = options::file(FOLDER) else {
        return Vec::new();
    };
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut found: Vec<_> = files.filter_map(|file| choice(file.path())).collect();
    found.sort_by_key(|choice| choice.name.to_lowercase());
    found
}

fn choice(file: PathBuf) -> Option<Choice> {
    let consist = ConsistBlueprint::read(&std::fs::read(&file).ok()?).ok()?;
    Some(Choice {
        name: consist.name,
        group: consist.loco_name,
        engine_type: consist.engine_type,
        filters: 0,
        file,
    })
}

/// A field of an object the movie passed.
fn field<'a>(value: &'a Value, name: &str) -> Option<&'a Value> {
    match value {
        Value::Object(fields) => fields.get(name),
        _ => None,
    }
}

/// A train as the editor hands it over.
struct Made {
    name: String,
    group: String,
    engine_type: &'static str,
    driving_engine: usize,
    entries: Vec<(BlueprintId, bool)>,
}

impl Made {
    fn read(value: &Value) -> Option<Self> {
        let Some(Value::List(entries)) = field(value, "Entries") else {
            return None;
        };
        let name = text(field(value, "ConsistName")).trim().to_owned();
        let driving = integer(field(value, "DrivingEngineIndex"), 0).max(0) as usize;
        let driven = field(entries.get(driving)?, "Vehicle")?;
        let vehicles = entries.iter().map(|entry| {
            let id = field(field(entry, "Vehicle")?, "BlueprintID")?;
            let part = |name| text(field(id, name)).to_owned();
            let id = BlueprintId {
                provider: part("Provider"),
                product: part("Product"),
                path: part("ID"),
            };
            let flipped = matches!(field(entry, "IsFlipped"), Some(Value::Bool(true)));
            Some((id, flipped))
        });
        Some(Self {
            group: text(field(driven, "GroupName")).to_owned(),
            engine_type: match integer(field(driven, "Type"), 0) {
                ELECTRIC => "Electric",
                STEAM => "Steam",
                _ => "Diesel",
            },
            driving_engine: driving,
            entries: vehicles.collect::<Option<_>>()?,
            name,
        })
        .filter(|made| !made.name.is_empty())
    }

    /// The train as a consist blueprint.
    fn write(&self) -> Option<Vec<u8>> {
        let line = |name: &str, value: &str| {
            let value = value
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
                .replace('"', "&quot;")
                .replace('\'', "&apos;");
            format!("<{name} d:type=\"cDeltaString\">{value}</{name}>\n")
        };
        let shown = |name: &str, value: &str| {
            let english = line("English", value);
            format!(
                "<{name}>\n<Localisation-cUserLocalisedString>\n{english}\
                 </Localisation-cUserLocalisedString>\n</{name}>\n"
            )
        };
        let entries: String = (self.entries.iter())
            .map(|(id, flipped)| {
                format!(
                    "<cConsistEntry>\n<BlueprintName>\n<iBlueprintLibrary-cAbsoluteBlueprintID>\n\
                     <BlueprintSetID>\n<iBlueprintLibrary-cBlueprintSetID>\n{}{}\
                     </iBlueprintLibrary-cBlueprintSetID>\n</BlueprintSetID>\n{}\
                     </iBlueprintLibrary-cAbsoluteBlueprintID>\n</BlueprintName>\n{}\
                     </cConsistEntry>\n",
                    line("Provider", &id.provider),
                    line("Product", &id.product),
                    line("BlueprintID", &id.path),
                    line("Flipped", if *flipped { "eTrue" } else { "eFalse" }),
                )
            })
            .collect();
        let xml = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <cBlueprintLoader xmlns:d=\"http://www.kuju.com/TnT/2003/Delta\" d:version=\"1.0\">\n\
             <Blueprint>\n<cConsistBlueprint>\n{}{}{}\
             <DrivingEngineIndex d:type=\"sInt32\">{}</DrivingEngineIndex>\n\
             <ConsistEntry>\n{entries}</ConsistEntry>\n</cConsistBlueprint>\n</Blueprint>\n\
             </cBlueprintLoader>\n",
            shown("LocoName", &self.group),
            shown("DisplayName", &self.name),
            line("EngineType", self.engine_type),
            self.driving_engine,
        );
        let document = match serz::read_xml(&xml) {
            Ok(document) => document?,
            Err(error) => {
                eprintln!("consist: {error}");
                return None;
            }
        };
        serz::write(&document).ok()
    }
}

/// A name a file can have.
fn file_name(name: &str) -> String {
    let safe = |c: char| if c.is_alphanumeric() { c } else { '_' };
    let stem: String = name.chars().map(safe).take(80).collect();
    format!("{stem}.bin")
}

impl Game {
    /// Answers a Quick Drive call about the player's own trains; `None` for any other.
    pub(super) fn consist_editor(&mut self, name: &str, args: &[Value]) -> Option<Value> {
        let first = args.first();
        Some(match name {
            "BeginUpdateDatabase" => {
                self.vehicles.start(self.library.root().to_owned());
                true.into()
            }
            "GetUpdateDatabaseProgress" => Value::Number(self.vehicles.progress()),
            "CancelUpdateDatabase" => Value::Undefined,
            "GetRailVehicleNames" => {
                let names = |found: Vec<&Vehicle>| {
                    list(found.iter().map(|v| Value::from(v.card.name.clone())))
                };
                let found = self.vehicles.of_kind(integer(first, 0), names);
                found.unwrap_or_else(|| list([]))
            }
            "GetRailVehicleCount" => {
                let count = self
                    .vehicles
                    .of_kind(integer(first, 0), |found| found.len());
                number(count.unwrap_or(0))
            }
            "GetRailVehicle" => {
                let at = integer(args.get(1), 0).max(0) as usize;
                let value = |found: Vec<&Vehicle>| Some(found.get(at)?.value());
                let found = self.vehicles.of_kind(integer(first, 0), value);
                found.flatten().unwrap_or(Value::Null)
            }
            // Provider, product, path and whether it is turned round, of two vehicles.
            "CanRailVehiclesCouple" => {
                let end = |from: usize, back: bool| {
                    let id = BlueprintId {
                        provider: text(args.get(from)).to_owned(),
                        product: text(args.get(from + 1)).to_owned(),
                        path: text(args.get(from + 2)).to_owned(),
                    };
                    let flipped = matches!(args.get(from + 3), Some(Value::Bool(true)));
                    self.connections(id, back != flipped)
                };
                match (end(0, true), end(4, false)) {
                    (Some(one), Some(other)) => matching_connection(&one, &other).is_some(),
                    // What cannot be read is no reason to refuse.
                    _ => true,
                }
                .into()
            }
            "CreateEditorConsist" => {
                let file = &self.trains.get(index(first)?)?.file;
                self.editor_consist(file).unwrap_or(Value::Null)
            }
            "IsConsistNameUnique" => {
                let mut own = self.own_trains();
                (!own.any(|i| self.trains[i].name.eq_ignore_ascii_case(text(first)))).into()
            }
            // Answers what went wrong, if anything did.
            "SaveConsist" => match first.and_then(Made::read).map(|made| self.keep(&made)) {
                Some(Ok(())) => list([]),
                Some(Err(error)) => {
                    eprintln!("consist: {error}");
                    list([error.into()])
                }
                None => list(["The consist has no name or no engine".into()]),
            },
            "GetCustomConsists" => {
                let own = self.own_trains();
                list(own.map(|i| Value::from(i.to_string())))
            }
            "DeleteConsist" => {
                let Some(i) = index(first).filter(|&i| self.own_trains().any(|own| own == i))
                else {
                    return Some(false.into());
                };
                // Its number stays taken, because the movie goes on using the others'.
                std::fs::remove_file(&self.trains[i].file).is_ok().into()
            }
            _ => return None,
        })
    }

    /// The numbers of the player's own trains that have not been deleted.
    fn own_trains(&self) -> impl Iterator<Item = usize> + '_ {
        (self.shipped..self.trains.len()).filter(|&i| self.trains[i].file.is_file())
    }

    /// Writes a train, over the one with the same name if there is one.
    fn keep(&mut self, made: &Made) -> Result<(), String> {
        let bytes = made.write().ok_or("The consist cannot be written")?;
        let folder = options::file(FOLDER).ok_or("There is no home folder")?;
        let file = folder.join(file_name(&made.name));
        std::fs::create_dir_all(&folder)
            .and_then(|()| std::fs::write(&file, bytes))
            .map_err(|error| format!("{}: {error}", file.display()))?;
        let train = choice(file.clone()).ok_or("The consist cannot be read back")?;
        let at = self.trains.iter().position(|train| train.file == file);
        let at = at.unwrap_or(self.trains.len());
        if at == self.trains.len() {
            self.trains.push(train);
        } else {
            self.trains[at] = train;
        }
        self.images.remove(&at);
        self.selection.train = at;
        Ok(())
    }

    /// The ways one end of a vehicle can be joined; `None` if that cannot be read.
    fn connections(&self, id: BlueprintId, back: bool) -> Option<Vec<String>> {
        let vehicle = Vehicle::read(&self.library, id)?;
        let id = vehicle.card.couplings[usize::from(back)].as_ref()?;
        let bytes = self
            .library
            .read_blueprint(&id.provider, &id.product, &id.path)?;
        let coupling = CouplingBlueprint::read(&bytes.ok()?).ok()?;
        let kinds = coupling.connections.into_iter();
        Some(kinds.map(|connection| connection.kind).collect())
    }

    /// A train taken apart for the editor, with pieces of trains spelled out.
    fn editor_consist(&self, file: &Path) -> Option<Value> {
        let consist = ConsistBlueprint::read(&assets::read_file(file).ok()?).ok()?;
        let mut entries = Vec::new();
        self.spell_out(&consist, false, 0, &mut entries);
        Some(object([
            ("ConsistName", consist.name.into()),
            ("CountryCode", "NotSet".into()),
            ("DrivingEngineIndex", number(consist.driving_engine)),
            ("Entries", list(entries)),
        ]))
    }

    fn spell_out(&self, of: &ConsistBlueprint, turned: bool, deep: usize, into: &mut Vec<Value>) {
        let mut entries: Vec<_> = of.entries.iter().collect();
        if turned {
            entries.reverse();
        }
        for entry in entries {
            let id = &entry.blueprint;
            let flipped = entry.flipped != turned;
            if let Some(vehicle) = Vehicle::read(&self.library, id.clone()) {
                into.push(object([
                    ("Vehicle", vehicle.value()),
                    ("IsFlipped", flipped.into()),
                ]));
            } else if deep < 8
                && let Some(Ok(bytes)) =
                    (self.library).read_blueprint(&id.provider, &id.product, &id.path)
                && let Ok(piece) = ConsistBlueprint::read(&bytes)
            {
                self.spell_out(&piece, flipped, deep + 1, into);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vehicle(path: &str, kind: usize, flipped: bool) -> Value {
        object([
            (
                "Vehicle",
                object([
                    ("Type", number(kind)),
                    ("GroupName", "Class 1 & 2".into()),
                    (
                        "BlueprintID",
                        object([
                            ("Provider", "Maker".into()),
                            ("Product", "Pack".into()),
                            ("ID", path.to_owned().into()),
                        ]),
                    ),
                ]),
            ),
            ("IsFlipped", flipped.into()),
        ])
    }

    #[test]
    fn a_made_train_reads_back() {
        let made = object([
            ("ConsistName", "My <own> train".into()),
            ("DrivingEngineIndex", number(1)),
            (
                "Entries",
                list([
                    vehicle(r"RailVehicles\wagon.xml", 0, true),
                    vehicle(r"RailVehicles\engine.xml", 2, false),
                ]),
            ),
        ]);
        let bytes = Made::read(&made).unwrap().write().unwrap();
        let train = ConsistBlueprint::read(&bytes).unwrap();
        assert_eq!(train.name, "My <own> train");
        assert_eq!(train.loco_name, "Class 1 & 2");
        assert_eq!(train.engine_type, "Electric");
        assert_eq!(train.driving_engine, 1);
        let flipped: Vec<_> = train.entries.iter().map(|entry| entry.flipped).collect();
        assert_eq!(flipped, [true, false]);
        assert_eq!(train.entries[0].blueprint.path, r"RailVehicles\wagon.xml");
    }

    #[test]
    fn a_train_needs_a_name() {
        let entries = list([vehicle("engine.xml", 1, false)]);
        let made = object([("ConsistName", " ".into()), ("Entries", entries)]);
        assert!(Made::read(&made).is_none());
    }

    #[test]
    fn file_names_stay_in_the_folder() {
        assert_eq!(file_name("../a b"), "___a_b.bin");
    }
}
