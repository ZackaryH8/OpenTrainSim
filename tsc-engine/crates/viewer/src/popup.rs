//! The scenario's messages and what the player is to do next, over the drive in the
//! interface's style.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

use saves::Archive;

use crate::ui::Pictures;

mod draw;

/// Messages waiting at once; the oldest that does not stop the game goes first.
const MOST: usize = 8;
/// Seconds a script's timed message stays beyond the time it asks for: the original takes 0.75 s
/// to bring a box in and as long to take it away, and notices each step a frame late.
const COMING_AND_GOING: f64 = 1.6;

/// How long a message a script shows for `seconds` stays; `None`, for no time, is until closed
/// (spec: `lua-api/ShowAlertMessageExt.md`).
pub fn stays(seconds: f32) -> Option<f64> {
    (seconds > 0.0).then(|| f64::from(seconds) + COMING_AND_GOING)
}

/// One message as read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Popup {
    pub title: String,
    pub paragraphs: Vec<String>,
    pub picture: Option<PathBuf>,
    /// Seconds it stays; `None` until closed.
    pub left: Option<f64>,
    /// The game waits for it to be closed.
    pub pause: bool,
    pub alert: bool,
    /// For the script's `OnEvent` when closed.
    pub event: Option<String>,
}

/// Where a scenario's messages find their words.
#[derive(Debug, Default)]
pub struct Words {
    folder: PathBuf,
    /// The scenario's table, then the route's and the game's.
    tables: Vec<HashMap<String, String>>,
}

impl Words {
    pub fn open(game: &Path, route: &Path, scenario: &Path) -> Self {
        let tables = [scenario, route, &game.join("Languages")]
            .into_iter()
            .filter_map(|folder| {
                let file = assets::find_file(folder, "en.lan")?;
                Some(world::read_strings(&assets::read_file(&file).ok()?))
            })
            .collect();
        Self {
            folder: scenario.to_owned(),
            tables,
        }
    }

    /// The title and paragraphs `title` and `text` stand for, and the picture. Each is the
    /// words themselves, a key in the tables, or (`text`) an HTML file of the scenario.
    pub fn popup(&self, title: &str, text: &str) -> Popup {
        let title = self.look_up(title);
        if !text.to_ascii_lowercase().ends_with(".html") {
            return Popup {
                title,
                paragraphs: paragraphs(&self.look_up(text)),
                ..Popup::default()
            };
        }
        let file = assets::find_file(&self.folder, &format!("En/{text}"));
        let Some(html) = file.and_then(|file| assets::read_file(&file).ok()) else {
            eprintln!("message {text} is not in the scenario");
            return Popup {
                title,
                ..Popup::default()
            };
        };
        let html = String::from_utf8_lossy(&html);
        let picture = picture_source(&html).and_then(|source| {
            // Relative to the language's folder.
            let source = source.trim_start_matches("../");
            assets::find_file(&self.folder, source)
                .or_else(|| assets::find_file(&self.folder, &format!("En/{source}")))
        });
        Popup {
            title,
            paragraphs: paragraphs(&html),
            picture,
            ..Popup::default()
        }
    }

    /// The paragraphs `text` stands for.
    pub fn paragraphs(&self, text: &str) -> Vec<String> {
        paragraphs(&self.look_up(text))
    }

    /// A UUID is a key into the tables; anything else stands for itself. Empty for a key
    /// that is in none of them.
    pub fn look_up(&self, text: &str) -> String {
        let is_key = text.len() == 36
            && text.bytes().enumerate().all(|(at, byte)| {
                if [8, 13, 18, 23].contains(&at) {
                    byte == b'-'
                } else {
                    byte.is_ascii_hexdigit()
                }
            });
        if !is_key {
            return text.to_owned();
        }
        let key = text.to_ascii_lowercase();
        self.tables
            .iter()
            .find_map(|table| table.get(&key))
            .cloned()
            .unwrap_or_default()
    }
}

/// The `src` of the first picture.
fn picture_source(html: &str) -> Option<&str> {
    let lower = html.to_ascii_lowercase();
    let tag = lower.find("<img")?;
    let from = tag + lower[tag..].find("src=\"")? + 5;
    let to = from + lower[from..].find('"')?;
    html.get(from..to)
}

/// The words of a piece of HTML or plain text, split where it starts new lines.
fn paragraphs(html: &str) -> Vec<String> {
    let mut found = vec![String::new()];
    let mut rest = html;
    while let Some(c) = rest.chars().next() {
        if c == '<'
            && let Some(end) = rest.find('>')
        {
            let tag = rest[1..end]
                .trim_start_matches('/')
                .split([' ', '/', '\t', '\r', '\n'])
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            if ["p", "br", "tr", "li", "div"].contains(&tag.as_str()) {
                found.push(String::new());
            }
            rest = &rest[end + 1..];
            continue;
        }
        if let Some(last) = found.last_mut() {
            // Line breaks in the file are only spaces, but plain text means them.
            if c == '\n' && !html.contains('<') {
                found.push(String::new());
            } else {
                last.push(c);
            }
        }
        rest = &rest[c.len_utf8()..];
    }
    found
        .iter()
        .map(|p| {
            p.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .replace("&nbsp;", " ")
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&quot;", "\"")
                .replace("&amp;", "&")
                .replace(" .", ".")
                .replace(" ,", ",")
        })
        .filter(|p| !p.is_empty())
        .collect()
}

/// What the player is to do next, for the card.
#[derive(Debug, Clone)]
pub struct Next {
    pub action: &'static str,
    pub place: String,
    pub doing: Option<String>,
    /// As written for the route's units.
    pub distance: Option<String>,
    /// Seconds since midnight, if it is timed.
    pub due: Option<u32>,
    /// When the train will be there.
    pub eta: Option<u32>,
    /// The score of a career, and what changed it last.
    pub score: Option<String>,
}

/// The messages waiting to be read: alerts, which are all shown at once, and the others, of which
/// the first is shown.
#[derive(Default)]
pub struct Popups {
    queue: VecDeque<Popup>,
    /// Where the close buttons were last drawn, and the place in the queue of each.
    buttons: Vec<([f32; 4], usize)>,
    pictures: Pictures,
}

impl Popups {
    /// Saves the messages not yet read, or puts them back. The game itself forgets them, and a
    /// scenario that waits for one to be closed then never goes on.
    pub fn keep(&mut self, archive: &mut Archive) {
        let mut queue: Vec<_> = self.queue.drain(..).collect();
        archive.list("messages", &mut queue, Popup::default, |archive, popup| {
            archive.value("title", &mut popup.title);
            archive.values("paragraphs", &mut popup.paragraphs);
            let picture = popup.picture.as_ref();
            let mut picture = picture.map(|path| path.to_string_lossy().into_owned());
            archive.value("picture", &mut picture);
            popup.picture = picture.map(PathBuf::from);
            archive.value("left", &mut popup.left);
            archive.value("pause", &mut popup.pause);
            archive.value("alert", &mut popup.alert);
            archive.value("event", &mut popup.event);
        });
        self.queue = queue.into();
    }

    pub fn push(&mut self, popup: Popup) {
        if popup.title.is_empty() && popup.paragraphs.is_empty() && popup.picture.is_none() {
            return;
        }
        // Scripts repeat warnings while the reason for them lasts.
        if let Some(same) = self
            .queue
            .iter_mut()
            .find(|waiting| waiting.paragraphs == popup.paragraphs && waiting.title == popup.title)
        {
            same.left = popup.left;
            return;
        }
        // Alerts stack. Of the others, a newer one that does not stop the game takes the place
        // of an older one.
        if !popup.pause && !popup.alert {
            self.queue.retain(|waiting| waiting.pause || waiting.alert);
        }
        if self.queue.len() >= MOST
            && let Some(oldest) = self.queue.iter().position(|waiting| !waiting.pause)
        {
            self.queue.remove(oldest);
        }
        self.queue.push_back(popup);
    }

    pub fn clear(&mut self) {
        self.queue.clear();
        self.buttons.clear();
    }

    /// The place in the queue of the message shown that is not an alert.
    fn message(&self) -> Option<usize> {
        self.queue.iter().position(|popup| !popup.alert)
    }

    /// Whether the game is to wait.
    pub fn pausing(&self) -> bool {
        self.message().is_some_and(|at| self.queue[at].pause)
    }

    /// Counts down the messages shown; none does while the game waits.
    pub fn advance(&mut self, seconds: f64) {
        if self.pausing() {
            return;
        }
        let message = self.message();
        for (at, popup) in self.queue.iter_mut().enumerate() {
            if (popup.alert || Some(at) == message)
                && let Some(left) = &mut popup.left
            {
                *left -= seconds;
            }
        }
        self.queue
            .retain(|popup| popup.left.is_none_or(|left| left > 0.0));
    }

    /// The place in the queue of the message the key closes: the one that is not an alert, or
    /// else the oldest alert.
    fn keyed(&self) -> usize {
        self.message().unwrap_or(0)
    }

    fn close_at(&mut self, at: usize) -> Option<Option<String>> {
        self.buttons.clear();
        self.queue.remove(at).map(|popup| popup.event)
    }

    /// Closes the message the key is for. `None` if there is none, else its event.
    pub fn close(&mut self) -> Option<Option<String>> {
        self.close_at(self.keyed())
    }

    /// Closes the message whose button `at`, pixels from the top left, is on. `None` if it is on
    /// none, else its event.
    pub fn click(&mut self, [x, y]: [f32; 2]) -> Option<Option<String>> {
        let hit = self
            .buttons
            .iter()
            .find(|([left, top, w, h], _)| x >= *left && x < left + w && y >= *top && y < top + h);
        self.close_at(hit?.1)
    }
}

/// `text` in lines no wider than `room`; a single wider word has a line to itself.
pub fn wrap(text: &str, room: f32, mut width: impl FnMut(&str) -> f32) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let Some(line) = lines.last_mut() else {
            break;
        };
        if line.is_empty() {
            line.push_str(word);
        } else if width(&format!("{line} {word}")) <= room {
            line.push(' ');
            line.push_str(word);
        } else {
            lines.push(word.to_owned());
        }
    }
    lines
}

#[cfg(test)]
mod tests;
