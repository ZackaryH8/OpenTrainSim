//! Profiles made of several ribbons end to end, for junctions whose lines are longer than one ribbon
//! (the slips), and the way back from the rails laid on such a profile to the ribbons themselves.

use super::profile::{Profile, STEP};
use super::rails::{BladeSpan, LineRails, RailLeg};
use super::{TrackLine, length, sample};

/// A stretch of one ribbon, walked as a profile does.
pub(super) struct Part<'a> {
    pub(super) line: &'a TrackLine<'a>,
    /// Whether the walk goes from the ribbon's start to its finish.
    pub(super) forward: bool,
    /// Metres from where the walk of the ribbon begins.
    pub(super) from: f32,
    pub(super) to: f32,
}

/// Where a part lies on the profile and on its ribbon.
pub(super) struct Span {
    pub(super) forward: bool,
    pub(super) whole: f32,
    /// Walked distance on the ribbon at the span's start.
    pub(super) from: f32,
    /// Distance along the profile at the span's start and end.
    pub(super) start: f32,
    pub(super) end: f32,
}

impl Span {
    /// The ribbon's own distance at a distance along the profile.
    fn own(&self, d: f32) -> f32 {
        let walked = self.from + d - self.start;
        if self.forward {
            walked
        } else {
            self.whole - walked
        }
    }
}

/// The parts walked one after the other, with a span for each (none for a part too short to walk).
pub(super) fn joined(parts: &[Part]) -> Option<(Profile, Vec<Option<Span>>)> {
    let (mut along, mut point, mut right) = (Vec::new(), Vec::new(), Vec::new());
    let mut spans = Vec::new();
    let mut at = 0.0f32;
    for part in parts {
        let whole = length(part.line);
        let walked = part.to.min(whole) - part.from.max(0.0);
        if walked.is_nan() || walked <= 1e-3 {
            spans.push(None);
            continue;
        }
        let steps = (walked / STEP).ceil().max(1.0) as u32;
        let first = u32::from(!along.is_empty());
        for step in first..=steps {
            let d = part.from.max(0.0) + walked * step as f32 / steps as f32;
            let on = if part.forward { d } else { whole - d };
            let s = sample(part.line, on.clamp(0.0, whole))?;
            let sign = if part.forward { 1.0 } else { -1.0 };
            along.push(at + walked * step as f32 / steps as f32);
            point.push(s.point);
            right.push([s.ahead[1] * sign, -s.ahead[0] * sign]);
        }
        spans.push(Some(Span {
            forward: part.forward,
            whole,
            from: part.from.max(0.0),
            start: at,
            end: at + walked,
        }));
        at += walked;
    }
    if along.len() < 2 {
        return None;
    }
    let profile = Profile {
        along,
        point,
        right,
        whole: at,
        from_start: true,
    };
    Some((profile, spans))
}

/// What `rails`, laid on a profile, is for each part's ribbon in the ribbon's own frame.
pub(super) fn split(rails: &LineRails, spans: &[Option<Span>]) -> Vec<LineRails> {
    spans
        .iter()
        .map(|span| span.as_ref().map(|s| cut_out(rails, s)).unwrap_or_default())
        .collect()
}

fn cut_out(rails: &LineRails, span: &Span) -> LineRails {
    let mut out = LineRails::default();
    for (side, cuts) in rails.cuts.iter().enumerate() {
        // A ribbon walked backwards has its left and right the other way round.
        let slot = if span.forward { side } else { 1 - side };
        for &[a, b] in cuts {
            let (a, b) = (a.max(span.start), b.min(span.end));
            if b <= a {
                continue;
            }
            let (p, q) = (span.own(a), span.own(b));
            out.cuts[slot].push([p.min(q), p.max(q)]);
        }
    }
    for leg in &rails.legs {
        let (a, b) = (leg.from.max(span.start), leg.to.min(span.end));
        if b <= a {
            continue;
        }
        let width = leg.to - leg.from;
        let across = |d: f32| {
            if width > 0.0 {
                leg.across[0] + (leg.across[1] - leg.across[0]) * (d - leg.from) / width
            } else {
                leg.across[0]
            }
        };
        let sign = if span.forward { 1.0 } else { -1.0 };
        let (p, q) = (
            (span.own(a), across(a) * sign),
            (span.own(b), across(b) * sign),
        );
        let (low, high) = if p.0 <= q.0 { (p, q) } else { (q, p) };
        out.legs.push(RailLeg {
            from: low.0,
            to: high.0,
            across: [low.1, high.1],
        });
    }
    for blade in &rails.blades {
        // A blade belongs to the ribbon its middle is on, and may not reach past it.
        if !(span.start..span.end).contains(&((blade.tip + blade.heel) / 2.0)) {
            continue;
        }
        let own = |d: f32| span.own(d.clamp(span.start, span.end));
        let sign = if span.forward { 1.0 } else { -1.0 };
        out.blades.push(BladeSpan {
            side: if span.forward {
                blade.side
            } else {
                1 - blade.side
            },
            tip: own(blade.tip),
            heel: own(blade.heel),
            lean: blade.lean * sign,
            open: blade.open,
        });
    }
    out
}
