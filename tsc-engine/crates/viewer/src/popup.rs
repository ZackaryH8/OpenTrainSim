//! The scenario's messages and what the player is to do next, over the drive in the
//! interface's style.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

use render::{Overlay, Renderer};

use crate::ui::{Pictures, clock};

type Colour = [f32; 4];

const PANEL: Colour = [0.055, 0.063, 0.072, 0.94];
const TEXT: Colour = [0.93, 0.94, 0.95, 1.0];
const DIM: Colour = [0.57, 0.60, 0.64, 1.0];
const ACCENT: Colour = [0.961, 0.675, 0.118, 1.0];
const BAD: Colour = [0.937, 0.325, 0.314, 1.0];

/// Messages waiting at once; the oldest that does not stop the game goes first.
const MOST: usize = 4;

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
    /// The scenario's table, then the route's.
    tables: Vec<HashMap<String, String>>,
}

impl Words {
    pub fn open(route: &Path, scenario: &Path) -> Self {
        let tables = [scenario, route]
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
    /// that is in neither.
    fn look_up(&self, text: &str) -> String {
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
}

/// The messages waiting to be read.
#[derive(Default)]
pub struct Popups {
    queue: VecDeque<Popup>,
    /// Where the close button was last drawn.
    close: Option<[f32; 4]>,
    pictures: Pictures,
}

impl Popups {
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
        // A newer message that does not stop the game takes the place of an older one.
        if !popup.pause {
            self.queue
                .retain(|waiting| waiting.pause || waiting.alert != popup.alert);
        }
        if self.queue.len() >= MOST {
            self.queue.pop_front();
        }
        self.queue.push_back(popup);
    }

    pub fn clear(&mut self) {
        self.queue.clear();
        self.close = None;
    }

    /// Whether the game is to wait.
    pub fn pausing(&self) -> bool {
        self.queue.front().is_some_and(|popup| popup.pause)
    }

    pub fn advance(&mut self, seconds: f64) {
        if let Some(popup) = self.queue.front_mut()
            && !popup.pause
            && let Some(left) = &mut popup.left
        {
            *left -= seconds;
            if *left <= 0.0 {
                self.queue.pop_front();
            }
        }
    }

    /// Closes the message shown. `None` if there is none, else its event.
    pub fn close(&mut self) -> Option<Option<String>> {
        self.close = None;
        self.queue.pop_front().map(|popup| popup.event)
    }

    /// Whether `at`, pixels from the top left, is on the close button.
    pub fn on_close(&self, [x, y]: [f32; 2]) -> bool {
        self.close
            .is_some_and(|[left, top, w, h]| x >= left && x < left + w && y >= top && y < top + h)
    }

    /// The card in the top left corner, `beside` pixels from the edge.
    pub fn draw_next(overlay: &mut Overlay, scale: f32, beside: f32, next: &Next) {
        let s = scale;
        let detail = [
            next.distance.clone(),
            next.due.map(|due| format!("due {}", clock(due))),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("  ·  ");
        let widest = overlay
            .bold_width(19.0 * s, &next.place)
            .max(overlay.text_width(13.0 * s, &detail))
            .max(overlay.text_width(13.0 * s, next.doing.as_deref().unwrap_or_default()));
        let wide = (widest + 34.0 * s).max(220.0 * s);
        let rows = [!detail.is_empty(), next.doing.is_some()]
            .into_iter()
            .filter(|&row| row)
            .count();
        let tall = (58.0 + 19.0 * rows as f32) * s;
        let [x, y] = [beside + 12.0 * s, 12.0 * s];
        overlay.round_rect(x, y, wide, tall, 4.0 * s, PANEL);
        overlay.rect(x, y + 4.0 * s, 3.0 * s, tall - 8.0 * s, ACCENT);
        let left = x + 17.0 * s;
        overlay.bold(
            left,
            y + 10.0 * s,
            12.0 * s,
            ACCENT,
            &next.action.to_uppercase(),
        );
        overlay.bold(left, y + 27.0 * s, 19.0 * s, TEXT, &next.place);
        let mut line = y + 53.0 * s;
        if !detail.is_empty() {
            overlay.text(left, line, 13.0 * s, DIM, &detail);
            line += 19.0 * s;
        }
        if let Some(doing) = &next.doing {
            overlay.text(left, line, 13.0 * s, TEXT, doing);
        }
    }

    /// The message shown: alerts in the top right corner, the others in the middle.
    pub fn draw(
        &mut self,
        overlay: &mut Overlay,
        renderer: &Renderer,
        size: (u32, u32),
        scale: f32,
    ) {
        self.close = None;
        let Some(popup) = self.queue.front() else {
            return;
        };
        let (width, height) = (size.0 as f32, size.1 as f32);
        let s = scale;
        let picture = popup
            .picture
            .as_deref()
            .and_then(|path| self.pictures.get(path, overlay, renderer));
        let pad = 20.0 * s;
        let wide = if popup.alert { 340.0 } else { 540.0 } * s;
        let wide = wide.min(width - 24.0 * s);
        let beside = picture.map_or(0.0, |_| 128.0 * s + pad);
        let room = wide - 2.0 * pad - beside;
        let text_size = 15.0 * s;
        let mut lines = Vec::new();
        for paragraph in &popup.paragraphs {
            lines.extend(wrap(paragraph, room, |line| {
                overlay.text_width(text_size, line)
            }));
            lines.push(String::new());
        }
        lines.pop();
        let line_tall = 21.0 * s;
        let body: f32 = lines
            .iter()
            .map(|line| if line.is_empty() { 0.5 } else { 1.0 } * line_tall)
            .sum();
        let body = body.max(picture.map_or(0.0, |_| 128.0 * s));
        let head = if popup.title.is_empty() {
            0.0
        } else {
            34.0 * s
        };
        let tall = pad + head + body + 50.0 * s + pad * 0.5;
        let (x, y) = if popup.alert {
            (width - wide - 12.0 * s, 44.0 * s)
        } else {
            (
                ((width - wide) / 2.0).floor(),
                ((height - tall) * 0.3).max(8.0).floor(),
            )
        };
        overlay.round_rect(x, y, wide, tall, 6.0 * s, PANEL);
        let edge = if popup.alert { BAD } else { ACCENT };
        overlay.rect(x + 6.0 * s, y, wide - 12.0 * s, 3.0 * s, edge);
        let mut top = y + pad;
        if !popup.title.is_empty() {
            overlay.bold(x + pad, top, 20.0 * s, TEXT, &popup.title);
            top += head;
        }
        if let Some((image, [w, h])) = picture {
            let fit = (128.0 * s / w as f32).min(128.0 * s / h as f32);
            overlay.sprite(
                image,
                [0.0, 0.0, w as f32, h as f32],
                [x + pad, top, w as f32 * fit, h as f32 * fit],
                [1.0; 4],
            );
        }
        let mut line_top = top;
        for line in &lines {
            if line.is_empty() {
                line_top += line_tall * 0.5;
                continue;
            }
            overlay.text(x + pad + beside, line_top, text_size, TEXT, line);
            line_top += line_tall;
        }

        let label = "Continue  (Enter)";
        let button_wide = overlay.bold_width(14.0 * s, label) + 28.0 * s;
        let button = [
            x + wide - pad - button_wide,
            y + tall - pad * 0.5 - 34.0 * s,
            button_wide,
            32.0 * s,
        ];
        let [left, button_top, w, h] = button;
        overlay.round_rect(left, button_top, w, h, 4.0 * s, ACCENT);
        overlay.bold(
            left + 14.0 * s,
            button_top + 8.0 * s,
            14.0 * s,
            PANEL,
            label,
        );
        self.close = Some(button);
        let note = if popup.pause {
            "Paused".to_owned()
        } else {
            popup.left.map_or_else(String::new, |left| {
                format!("Closes in {:.0} s", left.ceil())
            })
        };
        overlay.text(x + pad, button_top + 9.0 * s, 13.0 * s, DIM, &note);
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
mod tests {
    use super::*;

    #[test]
    fn reads_the_words_of_a_message_file() {
        let html = "<HTML><BODY><TABLE><TR><TD><img src=\"../a.png\" alt=\"\" /></TD><TD>\r\n\
                    <P>This is the <b>REVERSER </b>.</P>\r\n\t<P>Fish &amp; chips</P></TD></TR>";
        assert_eq!(paragraphs(html), ["This is the REVERSER.", "Fish & chips"]);
        assert_eq!(picture_source(html), Some("../a.png"));
        assert_eq!(paragraphs("one\ntwo"), ["one", "two"]);
    }

    #[test]
    fn finds_the_files_of_a_message() {
        let folder = std::env::temp_dir().join(format!("popup-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("En")).unwrap();
        std::fs::write(folder.join("Reverser.PNG"), "").unwrap();
        std::fs::write(
            folder.join("En/Intro.html"),
            "<P><img src=\"../reverser.png\"></P><P>Hello</P>",
        )
        .unwrap();
        let words = Words {
            folder: folder.clone(),
            tables: vec![HashMap::from([(
                "0cd9c548-6ab5-428a-935f-3bb3fad9a5b7".into(),
                "Title".into(),
            )])],
        };
        let popup = words.popup("0CD9C548-6AB5-428A-935F-3BB3FAD9A5B7", "intro.html");
        let plain = words.popup("Plain", "Some words");
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(popup.title, "Title");
        assert_eq!(popup.paragraphs, ["Hello"]);
        assert_eq!(popup.picture, Some(folder.join("Reverser.PNG")));
        assert_eq!(plain.title, "Plain");
        assert_eq!(plain.paragraphs, ["Some words"]);
    }

    #[test]
    fn wraps_at_words() {
        let width = |line: &str| line.len() as f32;
        assert_eq!(wrap("aa bb cc", 5.0, width), ["aa bb", "cc"]);
        assert_eq!(wrap("abcdefg h", 3.0, width), ["abcdefg", "h"]);
    }

    #[test]
    fn only_one_waits_of_those_that_do_not_stop_the_game() {
        let popup = |text: &str, pause| Popup {
            paragraphs: vec![text.to_owned()],
            left: Some(10.0),
            pause,
            ..Popup::default()
        };
        let mut popups = Popups::default();
        popups.push(popup("intro", true));
        popups.push(popup("slow", false));
        popups.push(popup("slow down", false));
        assert!(popups.pausing());
        popups.advance(60.0);
        assert!(popups.pausing(), "a message that stops the game stays");
        assert_eq!(popups.close(), Some(None));
        assert_eq!(popups.queue.len(), 1);
        popups.advance(11.0);
        assert!(popups.queue.is_empty());
    }
}
