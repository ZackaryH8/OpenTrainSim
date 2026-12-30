//! Stack traces for errors: the Lua frames an error unwound, innermost first.
//!
//! The trace is kept beside the error, never in it, so `pcall` and the error value a script sees
//! are unchanged. The host reads it with `Lua::take_traceback`.

use super::*;

/// Frames shown from the innermost end and from the outermost end; the middle is skipped.
const HEAD: usize = 12;
const TAIL: usize = 10;

/// The frames of an uncaught error, innermost first, and the lowest stack index they came from.
pub(super) struct Trace {
    frames: Vec<(Rc<Proto>, usize)>,
    below: usize,
}

fn entries(frames: &[Frame]) -> impl Iterator<Item = (Rc<Proto>, usize)> + '_ {
    frames.iter().rev().map(|f| (f.cl.proto.clone(), f.pc))
}

impl Lua {
    /// Keeps the frames from `depth` up. An outer call that an inner one unwound through adds the
    /// frames below what the inner one kept, so a native in between (`table.sort`, say) shows both.
    pub(super) fn record_trace(&mut self, depth: usize) {
        let stack = &self.ex.frames;
        match &mut self.trace {
            None => {
                let top = stack.get(depth..).unwrap_or(&[]);
                self.trace = Some(Trace {
                    frames: entries(top).collect(),
                    below: depth,
                });
            }
            Some(t) => {
                let end = t.below.min(stack.len());
                if depth < end {
                    t.frames.extend(entries(&stack[depth..end]));
                    t.below = depth;
                }
            }
        }
    }

    /// Drops the trace of an error that was caught.
    pub(crate) fn clear_traceback(&mut self) {
        self.trace = None;
    }

    /// The trace of the last uncaught error, one line per frame, innermost first. Clears it.
    pub fn take_traceback(&mut self) -> Vec<String> {
        let Some(Trace { frames, .. }) = self.trace.take() else {
            return vec![];
        };
        let skipped = frames.len().saturating_sub(HEAD + TAIL);
        let mut out = Vec::new();
        for (i, (p, pc)) in frames.iter().enumerate() {
            if skipped > 0 && i == HEAD {
                out.push(format!("  ... {skipped} frames skipped"));
            }
            if skipped > 0 && (HEAD..HEAD + skipped).contains(&i) {
                continue;
            }
            out.push(frame_line(p, *pc));
        }
        out
    }
}

fn frame_line(p: &Proto, pc: usize) -> String {
    let src = chunk_name_id(&p.source);
    let line = match p.lines.get(pc.saturating_sub(1)) {
        Some(l) => l.to_string(),
        None => "?".to_string(),
    };
    let what = if p.line_defined == 0 {
        "main chunk".to_string()
    } else {
        format!("function <{src}:{}>", p.line_defined)
    };
    format!("  {src}:{line}: in {what}")
}
