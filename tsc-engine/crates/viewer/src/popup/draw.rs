//! Draws the messages and the card of what is to be done next.

use render::{Overlay, Renderer};

use super::{Next, Popup, Popups, wrap};
use crate::ui::{Pictures, clock};

type Colour = [f32; 4];

const PANEL: Colour = [0.055, 0.063, 0.072, 0.94];
const TEXT: Colour = [0.93, 0.94, 0.95, 1.0];
const DIM: Colour = [0.57, 0.60, 0.64, 1.0];
const ACCENT: Colour = [0.961, 0.675, 0.118, 1.0];
const BAD: Colour = [0.937, 0.325, 0.314, 1.0];

impl Popups {
    /// The card in the top left corner, `beside` pixels from the edge.
    pub fn draw_next(overlay: &mut Overlay, scale: f32, beside: f32, next: &Next) {
        let s = scale;
        let detail = [
            next.distance.clone(),
            next.due.map(|due| format!("due {}", clock(due))),
            next.eta.map(|eta| format!("expected {}", clock(eta))),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("  ·  ");
        let widest = overlay
            .bold_width(19.0 * s, &next.place)
            .max(overlay.text_width(13.0 * s, &detail))
            .max(overlay.text_width(13.0 * s, next.doing.as_deref().unwrap_or_default()));
        let score = next.score.as_deref();
        let widest = widest.max(overlay.text_width(13.0 * s, score.unwrap_or_default()));
        let wide = (widest + 34.0 * s).max(220.0 * s);
        let rows = [!detail.is_empty(), next.doing.is_some(), score.is_some()]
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
            line += 19.0 * s;
        }
        if let Some(score) = score {
            overlay.text(left, line, 13.0 * s, DIM, score);
        }
    }

    /// The messages shown: alerts one under another in the top right corner, oldest first, and
    /// the first of the others in the middle.
    pub fn draw(
        &mut self,
        overlay: &mut Overlay,
        renderer: &Renderer,
        size: (u32, u32),
        scale: f32,
    ) {
        self.buttons.clear();
        let keyed = self.keyed();
        let message = self.message();
        let mut below = 44.0 * scale;
        // The alerts first, so that the message lies over them.
        let alerts = self
            .queue
            .iter()
            .enumerate()
            .filter(|(_, popup)| popup.alert);
        for (at, popup) in alerts {
            if below >= size.1 as f32 {
                break;
            }
            let of = (popup, below, at == keyed);
            let (button, bottom) = draw_box(&mut self.pictures, overlay, renderer, size, scale, of);
            self.buttons.push((button, at));
            below = bottom + 5.0 * scale;
        }
        if let Some(at) = message {
            let of = (&self.queue[at], 0.0, true);
            let (button, _) = draw_box(&mut self.pictures, overlay, renderer, size, scale, of);
            // Found first where the two overlap.
            self.buttons.insert(0, (button, at));
        }
    }
}

/// One message, an alert with its top `below` pixels down; `keyed` if the key closes it. Returns
/// where its button is and its bottom edge.
fn draw_box(
    pictures: &mut Pictures,
    overlay: &mut Overlay,
    renderer: &Renderer,
    size: (u32, u32),
    s: f32,
    (popup, below, keyed): (&Popup, f32, bool),
) -> ([f32; 4], f32) {
    let (width, height) = (size.0 as f32, size.1 as f32);
    let picture = popup
        .picture
        .as_deref()
        .and_then(|path| pictures.get(path, overlay, renderer));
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
        (width - wide - 12.0 * s, below)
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

    let label = if keyed {
        "Continue  (Enter)"
    } else {
        "Continue"
    };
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
    let note = if popup.pause {
        "Paused".to_owned()
    } else {
        popup.left.map_or_else(String::new, |left| {
            format!("Closes in {:.0} s", left.ceil())
        })
    };
    overlay.text(x + pad, button_top + 9.0 * s, 13.0 * s, DIM, &note);
    (button, y + tall)
}
