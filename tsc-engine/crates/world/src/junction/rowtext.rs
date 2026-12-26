//! Reads the piece tables in the `*.rows` files (written by `tools/junction-rows/gen.py`).
//!
//! One line each: `c A B wall ; offset of A ; offset of B` for a crossing of line A and line B, `d formula`
//! for a formula that others ask for by its number, and
//! `p LINE RAIL START MOVES ; from ; to ; lat ; ramp ; enabled ; when` for a piece. A formula is written
//! after its operands: numbers, `h r1 g e2 o2 g2 w`, `B9` (block number), `Xa3` and `Xb3` (metres along the
//! first and second line of crossing 3), `L1` (length of line 1), `F3` (crossing 3 was found), `D4` (the
//! fifth `d` line), `T1:32` after a distance (how squarely line 1 there leaves the plane of crossing 32: 0
//! along it, 1 straight away from it), then `+ - * / neg max min sqrt abs < <= > >= == != ! & | ?`. `wall` is `w` (a plane along
//! the bisector), `s` (square across it) or `n` (no plane), with `<` for one looked for from the far ends;
//! `RAIL` is `+`, `-` or `.`; `START` is `n` or
//! the crossing number, then `q` for its square plane where its own is the bisector, then `!` for the
//! other side. `MOVES` is `-`, or for a blade the states of the pattern in which it stands open, after `o`
//! if its tip is where the piece starts and `x` if it is where the piece ends.

use super::pieces::{Crossing, Moves, Op, Piece, Start, Sym, Table};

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
            } else if let Some(turn) = word.strip_prefix('T') {
                let (line, crossing) = turn.split_once(':')?;
                Op::Turn(number(line)?, number(crossing)?)
            } else if let Some(n) = word.strip_prefix('D') {
                Op::Shared(n.parse().ok()?)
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

/// What a blade does, or nothing for a rail that does not move.
fn moves(text: &str) -> Option<Option<Moves>> {
    if text == "-" {
        return Some(None);
    }
    let (states, tip_last) = match text.strip_prefix('o') {
        Some(states) => (states, false),
        None => (text.strip_prefix('x')?, true),
    };
    states
        .chars()
        .try_fold(0u8, |bits, c| {
            let state = c.to_digit(10).filter(|&s| s < 8)?;
            Some(bits | 1 << state)
        })
        .map(|open| Some(Moves { open, tip_last }))
}

/// The table in `text`, or `None` if a line is not one of the three kinds.
pub(super) fn parse(text: &str) -> Option<Table> {
    let mut table = Table {
        crossings: Vec::new(),
        shared: Vec::new(),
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
                back: head.get(3)?.ends_with('<'),
                wall: match head.get(3)?.trim_end_matches('<') {
                    "w" => Some(true),
                    "s" => Some(false),
                    _ => None,
                },
            }),
            "d" => table
                .shared
                .push(formula(line.trim_start().strip_prefix('d')?)?),
            "p" if parts.len() == 7 => {
                let start = match *head.get(3)? {
                    "n" => None,
                    other => {
                        let (name, flipped) = match other.strip_suffix('!') {
                            Some(name) => (name, true),
                            None => (other, false),
                        };
                        let (number, square) = match name.strip_suffix('q') {
                            Some(number) => (number, true),
                            None => (name, false),
                        };
                        Some(Start {
                            crossing: number.parse().ok()?,
                            square,
                            flipped,
                        })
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
                    moves: moves(head.get(4)?)?,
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
        assert_eq!((slip.crossings.len(), slip.pieces.len()), (52, 144));
        let single = parse(include_str!("singleslip.rows")).expect("single slip");
        assert_eq!((single.crossings.len(), single.pieces.len()), (33, 95));
        // The blades: four, and for the slips six and three, each through one laid in two variants
        // of two lengths.
        let blades = |table: &Table| table.pieces.iter().filter(|p| p.moves.is_some()).count();
        assert_eq!([&three, &slip, &single].map(blades), [4, 12, 6]);
    }

    #[test]
    fn a_bad_line_is_refused() {
        assert!(parse("p 0 + n ; h ; 1 ; h").is_none());
        assert!(parse("c 0 1 w ; h ; nonsense").is_none());
        assert!(parse("p 0 + n o9 ; 0.0 ; 1.0 ; h ; 0.0 ; 0.0 ; 1.0").is_none());
    }
}
