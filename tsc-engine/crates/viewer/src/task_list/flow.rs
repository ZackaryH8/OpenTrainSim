//! Breaks text of several colours into lines.

pub type Colour = [f32; 4];

/// A stretch of a line, with where it starts, pixels from its left end.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub left: f32,
    pub colour: Colour,
    pub text: String,
}

/// The `parts` one after another in lines no wider than `room`. Lines break at spaces, and a
/// single wider word has a line to itself.
pub fn flow(
    parts: &[(&str, Colour)],
    room: f32,
    mut width: impl FnMut(&str) -> f32,
) -> Vec<Vec<Piece>> {
    // Parts may meet inside a word, as before a comma.
    let mut words: Vec<Vec<(String, Colour)>> = Vec::new();
    let mut apart = true;
    for &(text, colour) in parts {
        for (index, word) in text.split(char::is_whitespace).enumerate() {
            apart |= index > 0;
            if word.is_empty() {
                continue;
            }
            let piece = (word.to_owned(), colour);
            match words.last_mut() {
                Some(last) if !apart => last.push(piece),
                _ => words.push(vec![piece]),
            }
            apart = false;
        }
    }
    let space = width("a a") - width("aa");
    let mut lines: Vec<Vec<Piece>> = vec![Vec::new()];
    let mut end = 0.0;
    for word in words {
        let wide: f32 = word.iter().map(|(text, _)| width(text)).sum();
        let mut left = end;
        if end > 0.0 {
            left += space;
            if left + wide > room {
                lines.push(Vec::new());
                left = 0.0;
            }
        }
        if let Some(line) = lines.last_mut() {
            for (text, colour) in word {
                let next = left + width(&text);
                line.push(Piece { left, colour, text });
                left = next;
            }
        }
        end = left;
    }
    lines
}
