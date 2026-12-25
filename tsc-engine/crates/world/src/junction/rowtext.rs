//! Reads the piece tables in the `*.rows` files (written by `tools/junction-rows/gen.py`).
//!
//! One line each: `c A B wall ; offset of A ; offset of B` for a crossing of line A and line B, and
//! `p LINE RAIL START ; from ; to ; lat ; ramp ; enabled ; when` for a piece. A formula is written after
//! its operands: numbers, `h r1 g e2 o2 g2 w`, `B9` (block number), `Xa3` and `Xb3` (metres along the first
//! and second line of crossing 3), `L1` (length of line 1), `F3` (crossing 3 was found), then
//! `+ - * / neg max min sqrt abs < <= > >= == != ! & | ?`. `wall` is `w` (a plane along the bisector),
//! `s` (square across it) or `n` (no plane); `RAIL` is `+`, `-` or `.`; `START` is `n` or the crossing
//! number, with `!` for the other side.

use super::pieces::{Crossing, Op, Piece, Sym, Table};

fn token(word: &str) -> Option<Op> {
    let number = |rest: &str| rest.parse::<u8>().ok();
    Some(match word {
        "h" => Op::S(Sym::H),
        "r1" => Op::S(Sym::R1),
        "g" => Op::S(Sym::G),
        "e2" => Op::S(Sym::E2),
        "o2" => Op::S(Sym::O2),
        "g2" => Op::S(Sym::G2),
        "w" => Op::S(Sym::W),
        "+" => Op::Add,
        "-" => Op::Sub,
        "*" => Op::Mul,
        "/" => Op::Div,
        "neg" => Op::Neg,
        "max" => Op::Max,
        "min" => Op::Min,
        "sqrt" => Op::Sqrt,
        "abs" => Op::Abs,
        "<" => Op::Lt,
        "<=" => Op::Le,
        ">" => Op::Gt,
        ">=" => Op::Ge,
        "==" => Op::Eq,
        "!=" => Op::Ne,
        "!" => Op::Not,
        "&" => Op::And,
        "|" => Op::Or,
        "?" => Op::Sel,
        _ => {
            if let Some(n) = word.strip_prefix("Xa") {
                Op::S(Sym::Xa(number(n)?))
            } else if let Some(n) = word.strip_prefix("Xb") {
                Op::S(Sym::Xb(number(n)?))
            } else if let Some(n) = word.strip_prefix('B') {
                Op::S(Sym::Blk(number(n)?))
            } else if let Some(n) = word.strip_prefix('L') {
                Op::S(Sym::Len(number(n)?))
            } else if let Some(n) = word.strip_prefix('F') {
                Op::Found(number(n)?)
            } else {
                Op::K(word.parse().ok()?)
            }
        }
    })
}

fn formula(text: &str) -> Option<Vec<Op>> {
    text.split_whitespace().map(token).collect()
}

/// The table in `text`, or `None` if a line is not one of the two kinds.
pub(super) fn parse(text: &str) -> Option<Table> {
    let mut table = Table {
        crossings: Vec::new(),
        pieces: Vec::new(),
    };
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let parts: Vec<&str> = line.split(';').collect();
        let head: Vec<&str> = parts.first()?.split_whitespace().collect();
        match head.first().copied()? {
            "c" if parts.len() == 3 => table.crossings.push(Crossing {
                a: head.get(1)?.parse().ok()?,
                offset_a: formula(parts[1])?,
                b: head.get(2)?.parse().ok()?,
                offset_b: formula(parts[2])?,
                wall: match *head.get(3)? {
                    "w" => Some(true),
                    "s" => Some(false),
                    _ => None,
                },
            }),
            "p" if parts.len() == 7 => {
                let start = match *head.get(3)? {
                    "n" => None,
                    other => {
                        let flipped = other.ends_with('!');
                        Some((other.trim_end_matches('!').parse().ok()?, flipped))
                    }
                };
                table.pieces.push(Piece {
                    line: head.get(1)?.parse().ok()?,
                    rail: match *head.get(2)? {
                        "+" => Some(1),
                        "-" => Some(-1),
                        _ => None,
                    },
                    start,
                    from: formula(parts[1])?,
                    to: formula(parts[2])?,
                    lat: formula(parts[3])?,
                    ramp: formula(parts[4])?,
                    enabled: formula(parts[5])?,
                    when: formula(parts[6])?,
                });
            }
            _ => return None,
        }
    }
    Some(table)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_tables_read() {
        let three = parse(include_str!("threeway.rows")).expect("three-way");
        assert_eq!((three.crossings.len(), three.pieces.len()), (13, 42));
        let slip = parse(include_str!("doubleslip.rows")).expect("double slip");
        assert_eq!((slip.crossings.len(), slip.pieces.len()), (45, 70));
    }

    #[test]
    fn a_bad_line_is_refused() {
        assert!(parse("p 0 + n ; h ; 1 ; h").is_none());
        assert!(parse("c 0 1 w ; h ; nonsense").is_none());
    }
}
