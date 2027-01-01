//! The models of vehicles. The nodes of each are kept from the start, because scripts move them
//! wherever the vehicle is; what is on the GPU only while it is near enough to be seen.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

use render::{GpuModel, Nodes, Renderer, Uploader};

use crate::lettering::{Lettered, Text};
use crate::loader::{self, Result};
use crate::work::Workers;

/// Updates after which a model that nothing asks for is taken off the GPU: some ten seconds.
const PATIENCE: u64 = 600;
/// Models handed over in one frame at most, so that frames stay short.
const ARRIVALS: usize = 2;
const THREADS: usize = 2;

enum State {
    Away,
    Asked,
    Here(Rc<Lettered>),
    /// It cannot be read.
    Broken,
}

/// One model file of vehicles.
pub struct Stored {
    path: PathBuf,
    nodes: Option<Arc<Nodes>>,
    state: RefCell<State>,
    /// The update in which it was last wanted.
    wanted: Cell<u64>,
    /// It is not as its file has it, so it cannot be read again.
    keep: bool,
}

impl Stored {
    /// Its nodes, if it was opened with them.
    pub fn nodes(&self) -> Option<&Arc<Nodes>> {
        self.nodes.as_ref()
    }

    /// The model, while it is on the GPU.
    pub fn model(&self) -> Option<Arc<GpuModel>> {
        Some(self.lettered()?.model().clone())
    }

    /// Whether there is nothing to wait for: it is on the GPU, or cannot be read.
    pub fn is_settled(&self) -> bool {
        matches!(&*self.state.borrow(), State::Here(_) | State::Broken)
    }

    fn lettered(&self) -> Option<Rc<Lettered>> {
        match &*self.state.borrow() {
            State::Here(lettered) => Some(lettered.clone()),
            State::Away | State::Asked | State::Broken => None,
        }
    }
}

/// Reads a model that text can be written on.
pub fn read(uploader: &Uploader, path: &Path) -> Result<Lettered> {
    let source = loader::read_model(path)?;
    let model = loader::upload(uploader, path, &source);
    Ok(Lettered::new(model, source))
}

/// Writes `texts` on a model read from `path`.
pub fn write(uploader: &Uploader, path: &Path, lettered: &Lettered, texts: &[Text]) -> GpuModel {
    lettered.write(uploader, texts, |name| {
        loader::texture_beside(uploader, path, name)
    })
}

type Read = std::result::Result<Lettered, String>;

/// By the path of a model, the textures of the characters that will be written on it.
type Letters = Arc<Mutex<HashMap<PathBuf, HashMap<String, String>>>>;

/// Reads a model with the characters that will be written on it.
fn read_with(uploader: &Uploader, path: &Path, letters: &Letters) -> Result<Lettered> {
    let lettered = read(uploader, path)?;
    let digits = {
        let letters = letters.lock().unwrap_or_else(PoisonError::into_inner);
        letters.get(path).cloned()
    };
    learn(uploader, path, &lettered, &digits);
    Ok(lettered)
}

/// Loads the characters of `sets` for a model read from `path`.
pub fn learn<'a>(
    uploader: &Uploader,
    path: &Path,
    lettered: &Lettered,
    sets: impl IntoIterator<Item = &'a HashMap<String, String>>,
) {
    lettered.learn(sets, |name| {
        loader::try_texture_beside(uploader, path, name)
    });
}

/// All the vehicle models of a route.
pub struct Garage {
    uploader: Uploader,
    known: HashMap<PathBuf, Option<Rc<Stored>>>,
    /// The number of each is what the workers know it by.
    stored: Vec<Rc<Stored>>,
    paths: Arc<Mutex<Vec<PathBuf>>>,
    letters: Letters,
    workers: Workers<usize, Read>,
    now: u64,
}

impl Garage {
    pub fn new(uploader: &Uploader) -> Self {
        let paths = Arc::<Mutex<Vec<PathBuf>>>::default();
        let letters = Letters::default();
        let workers = {
            let (paths, uploader) = (paths.clone(), uploader.clone());
            let letters = letters.clone();
            Workers::with_threads(THREADS, move |number: usize| {
                let path = paths.lock().unwrap_or_else(PoisonError::into_inner)[number].clone();
                read_with(&uploader, &path, &letters).map_err(|error| error.to_string())
            })
        };
        Self {
            uploader: uploader.clone(),
            known: HashMap::new(),
            stored: Vec::new(),
            paths,
            letters,
            workers,
            // Nothing is wanted before it is asked for.
            now: 1,
        }
    }

    fn store(
        &mut self,
        path: &Path,
        nodes: Option<Arc<Nodes>>,
        state: State,
        keep: bool,
    ) -> Rc<Stored> {
        let stored = Rc::new(Stored {
            path: path.to_owned(),
            nodes,
            state: RefCell::new(state),
            wanted: Cell::new(0),
            keep,
        });
        self.stored.push(stored.clone());
        let mut paths = self.paths.lock().unwrap_or_else(PoisonError::into_inner);
        paths.push(path.to_owned());
        stored
    }

    /// Says that the model of this file is going to be written on with `digits`, before it is opened.
    pub fn expect(&self, path: &Path, digits: &HashMap<String, String>) {
        if digits.is_empty() {
            return;
        }
        let mut letters = self.letters.lock().unwrap_or_else(PoisonError::into_inner);
        let known = letters.entry(path.to_owned()).or_default();
        known.extend(
            digits
                .iter()
                .map(|(name, drawn)| (name.clone(), drawn.clone())),
        );
    }

    /// The model of this file with its nodes; `None` if it cannot be read. It goes on the GPU at
    /// once if `now`, and else when it is wanted.
    pub fn open(&mut self, path: &Path, now: bool, renderer: &mut Renderer) -> Option<Rc<Stored>> {
        if let Some(known) = self.known.get(path) {
            return known.clone();
        }
        let opened = if now {
            read_with(&self.uploader, path, &self.letters).map(|lettered| {
                renderer.prepare(lettered.model());
                let nodes = lettered.model().nodes().clone();
                (nodes, State::Here(Rc::new(lettered)))
            })
        } else {
            let model = loader::read_model(path);
            model.map(|model| (Arc::new(Nodes::new(&model)), State::Away))
        };
        let opened = opened.inspect_err(|error| eprintln!("{error}")).ok();
        let stored = opened.map(|(nodes, state)| self.store(path, Some(nodes), state, false));
        self.known.insert(path.to_owned(), stored.clone());
        stored
    }

    /// The model of this file, which is not read before it is wanted. It has no nodes to ask for.
    pub fn promise(&mut self, path: &Path) -> Rc<Stored> {
        self.store(path, None, State::Away, false)
    }

    /// Takes in a model that was changed after it was read. It stays on the GPU.
    pub fn keep(&mut self, path: &Path, lettered: Lettered) -> Rc<Stored> {
        let nodes = lettered.model().nodes().clone();
        self.store(path, Some(nodes), State::Here(Rc::new(lettered)), true)
    }

    /// Says that the model is needed on the GPU now.
    pub fn want(&self, stored: &Stored) {
        stored.wanted.set(self.now);
    }

    /// The model with `texts` on it, if it is on the GPU.
    pub fn write(&self, stored: &Stored, texts: &[Text]) -> Option<Arc<GpuModel>> {
        let lettered = stored.lettered()?;
        let model = write(&self.uploader, &stored.path, &lettered, texts);
        Some(Arc::new(model))
    }

    /// Begins to load what was wanted since the last time, takes in what has come and drops what
    /// nothing has wanted for a while, or at all if `tight`. With `wait`, everything wanted is there
    /// afterwards.
    pub fn update(&mut self, renderer: &mut Renderer, wait: bool, tight: bool) {
        let patience = if tight { 0 } else { PATIENCE };
        let mut asked = Vec::new();
        for (number, stored) in self.stored.iter().enumerate() {
            let unwanted = self.now - stored.wanted.get();
            let mut state = stored.state.borrow_mut();
            match &*state {
                State::Away if unwanted == 0 => *state = State::Asked,
                // What a worker has begun with comes back all the same.
                State::Asked if unwanted > 0 => *state = State::Away,
                State::Here(_) if unwanted > patience && !stored.keep => *state = State::Away,
                _ => {}
            }
            if matches!(*state, State::Asked) {
                asked.push(number);
            }
        }
        self.workers.want(asked.into_iter());
        let mut arrived = 0;
        while wait || arrived < ARRIVALS {
            let done = if wait {
                self.workers.wait()
            } else {
                self.workers.take()
            };
            let Some((number, read)) = done else { break };
            arrived += 1;
            let stored = &self.stored[number];
            *stored.state.borrow_mut() = match read {
                Ok(lettered) => {
                    renderer.prepare(lettered.model());
                    State::Here(Rc::new(lettered))
                }
                Err(error) => {
                    eprintln!("{error}");
                    State::Broken
                }
            };
        }
        self.now += 1;
    }

    /// Lets go of the models that lack something the GPU had no room for, to be read again.
    pub fn forget_broken(&self) {
        for stored in self.stored.iter().filter(|stored| !stored.keep) {
            let mut state = stored.state.borrow_mut();
            if matches!(&*state, State::Here(lettered) if !lettered.model().is_whole()) {
                *state = State::Away;
            }
        }
    }

    /// How many of its models are on the GPU, and how many there are.
    pub fn count(&self) -> (usize, usize) {
        let here = |stored: &&Rc<Stored>| matches!(*stored.state.borrow(), State::Here(_));
        (self.stored.iter().filter(here).count(), self.stored.len())
    }
}
