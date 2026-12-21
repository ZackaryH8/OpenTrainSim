//! Lua 5.0 pattern matching.

const MAXCAPTURES: usize = 32;
const CAP_UNFINISHED: isize = -1;
const CAP_POSITION: isize = -2;

pub struct Matcher<'a> {
    pub src: &'a [u8],
    pub pat: &'a [u8],
    pub level: usize,
    pub capture: [(usize, isize); MAXCAPTURES],
    depth: usize,
}

type M = Result<Option<usize>, String>;

fn class_matches(c: u8, cl: u8) -> bool {
    let res = match cl.to_ascii_lowercase() {
        b'a' => c.is_ascii_alphabetic(),
        b'c' => c.is_ascii_control(),
        b'd' => c.is_ascii_digit(),
        b'l' => c.is_ascii_lowercase(),
        b'p' => c.is_ascii_punctuation(),
        b's' => matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c),
        b'u' => c.is_ascii_uppercase(),
        b'w' => c.is_ascii_alphanumeric(),
        b'x' => c.is_ascii_hexdigit(),
        _ => return cl == c,
    };
    if cl.is_ascii_uppercase() { !res } else { res }
}

impl<'a> Matcher<'a> {
    pub fn new(src: &'a [u8], pat: &'a [u8]) -> Matcher<'a> {
        Matcher {
            src,
            pat,
            level: 0,
            capture: [(0, 0); MAXCAPTURES],
            depth: 0,
        }
    }

    pub fn reset(&mut self) {
        self.level = 0;
        self.depth = 0;
    }

    fn class_end(&self, mut p: usize) -> Result<usize, String> {
        let c = self.pat[p];
        p += 1;
        if c == b'%' {
            if p >= self.pat.len() {
                return Err("malformed pattern (ends with '%')".into());
            }
            return Ok(p + 1);
        }
        if c == b'[' {
            if self.pat.get(p) == Some(&b'^') {
                p += 1;
            }
            loop {
                if p >= self.pat.len() {
                    return Err("malformed pattern (missing ']')".into());
                }
                let cc = self.pat[p];
                p += 1;
                if cc == b'%' && p < self.pat.len() {
                    p += 1;
                }
                if self.pat.get(p) == Some(&b']') {
                    break;
                }
                if p >= self.pat.len() {
                    return Err("malformed pattern (missing ']')".into());
                }
            }
            return Ok(p + 1);
        }
        Ok(p)
    }

    fn bracket(&self, c: u8, mut p: usize, ec: usize) -> bool {
        let mut sig = true;
        if self.pat[p + 1] == b'^' {
            sig = false;
            p += 1;
        }
        loop {
            p += 1;
            if p >= ec {
                break;
            }
            if self.pat[p] == b'%' {
                p += 1;
                if class_matches(c, self.pat[p]) {
                    return sig;
                }
            } else if self.pat.get(p + 1) == Some(&b'-') && p + 2 < ec {
                p += 2;
                if self.pat[p - 2] <= c && c <= self.pat[p] {
                    return sig;
                }
            } else if self.pat[p] == c {
                return sig;
            }
        }
        !sig
    }

    fn single(&self, s: usize, p: usize, ep: usize) -> bool {
        if s >= self.src.len() {
            return false;
        }
        let c = self.src[s];
        match self.pat[p] {
            b'.' => true,
            b'%' => class_matches(c, self.pat[p + 1]),
            b'[' => self.bracket(c, p, ep - 1),
            ch => ch == c,
        }
    }

    fn balance(&self, s: usize, p: usize) -> M {
        if p + 1 >= self.pat.len() {
            return Err("unbalanced pattern".into());
        }
        if s >= self.src.len() || self.src[s] != self.pat[p] {
            return Ok(None);
        }
        let (b, e) = (self.pat[p], self.pat[p + 1]);
        let mut cont = 1;
        let mut i = s + 1;
        while i < self.src.len() {
            if self.src[i] == e {
                cont -= 1;
                if cont == 0 {
                    return Ok(Some(i + 1));
                }
            } else if self.src[i] == b {
                cont += 1;
            }
            i += 1;
        }
        Ok(None)
    }

    fn max_expand(&mut self, s: usize, p: usize, ep: usize) -> M {
        let mut i = 0usize;
        while self.single(s + i, p, ep) {
            i += 1;
        }
        loop {
            if let Some(r) = self.do_match(s + i, ep + 1)? {
                return Ok(Some(r));
            }
            if i == 0 {
                return Ok(None);
            }
            i -= 1;
        }
    }

    fn min_expand(&mut self, mut s: usize, p: usize, ep: usize) -> M {
        loop {
            if let Some(r) = self.do_match(s, ep + 1)? {
                return Ok(Some(r));
            }
            if self.single(s, p, ep) {
                s += 1;
            } else {
                return Ok(None);
            }
        }
    }

    fn start_capture(&mut self, s: usize, p: usize, what: isize) -> M {
        if self.level >= MAXCAPTURES {
            return Err("too many captures".into());
        }
        self.capture[self.level] = (s, what);
        self.level += 1;
        let r = self.do_match(s, p)?;
        if r.is_none() {
            self.level -= 1;
        }
        Ok(r)
    }

    fn end_capture(&mut self, s: usize, p: usize) -> M {
        let Some(l) = (0..self.level)
            .rev()
            .find(|&i| self.capture[i].1 == CAP_UNFINISHED)
        else {
            return Err("invalid pattern capture".into());
        };
        self.capture[l].1 = (s - self.capture[l].0) as isize;
        let r = self.do_match(s, p)?;
        if r.is_none() {
            self.capture[l].1 = CAP_UNFINISHED;
        }
        Ok(r)
    }

    fn match_capture(&self, s: usize, l: u8) -> M {
        let i = usize::from(l.wrapping_sub(b'1'));
        if i >= self.level || self.capture[i].1 == CAP_UNFINISHED {
            return Err("invalid capture index".into());
        }
        let (st, len) = self.capture[i];
        let len = len.max(0) as usize;
        if self.src.len() - s >= len && self.src[st..st + len] == self.src[s..s + len] {
            Ok(Some(s + len))
        } else {
            Ok(None)
        }
    }

    pub fn do_match(&mut self, mut s: usize, mut p: usize) -> M {
        self.depth += 1;
        if self.depth > 200 {
            self.depth -= 1;
            return Err("pattern too complex".into());
        }
        let r = self.do_match_inner(&mut s, &mut p);
        self.depth -= 1;
        r
    }

    fn do_match_inner(&mut self, s: &mut usize, p: &mut usize) -> M {
        loop {
            if *p == self.pat.len() {
                return Ok(Some(*s));
            }
            match self.pat[*p] {
                b'(' => {
                    return if self.pat.get(*p + 1) == Some(&b')') {
                        self.start_capture(*s, *p + 2, CAP_POSITION)
                    } else {
                        self.start_capture(*s, *p + 1, CAP_UNFINISHED)
                    };
                }
                b')' => return self.end_capture(*s, *p + 1),
                b'$' if *p + 1 == self.pat.len() => {
                    return Ok(if *s == self.src.len() { Some(*s) } else { None });
                }
                b'%' if self.pat.get(*p + 1) == Some(&b'b') => match self.balance(*s, *p + 2)? {
                    Some(ns) => {
                        *s = ns;
                        *p += 4;
                        continue;
                    }
                    None => return Ok(None),
                },
                b'%' if self.pat.get(*p + 1) == Some(&b'f') => {
                    *p += 2;
                    if self.pat.get(*p) != Some(&b'[') {
                        return Err("missing '[' after '%f' in pattern".into());
                    }
                    let ep = self.class_end(*p)?;
                    let prev = if *s == 0 { 0 } else { self.src[*s - 1] };
                    let cur = self.src.get(*s).copied().unwrap_or(0);
                    if !self.bracket(prev, *p, ep - 1) && self.bracket(cur, *p, ep - 1) {
                        *p = ep;
                        continue;
                    }
                    return Ok(None);
                }
                b'%' if self.pat.get(*p + 1).is_some_and(u8::is_ascii_digit) => {
                    match self.match_capture(*s, self.pat[*p + 1])? {
                        Some(ns) => {
                            *s = ns;
                            *p += 2;
                            continue;
                        }
                        None => return Ok(None),
                    }
                }
                _ => {}
            }
            let ep = self.class_end(*p)?;
            let m = self.single(*s, *p, ep);
            match self.pat.get(ep) {
                Some(b'?') => {
                    if m && let Some(r) = self.do_match(*s + 1, ep + 1)? {
                        return Ok(Some(r));
                    }
                    *p = ep + 1;
                }
                Some(b'*') => return self.max_expand(*s, *p, ep),
                Some(b'+') => {
                    return if m {
                        self.max_expand(*s + 1, *p, ep)
                    } else {
                        Ok(None)
                    };
                }
                Some(b'-') => return self.min_expand(*s, *p, ep),
                _ => {
                    if !m {
                        return Ok(None);
                    }
                    *s += 1;
                    *p = ep;
                }
            }
        }
    }

    /// Capture `i` as bytes; position captures come back as `Err(position)`.
    pub fn capture_value(
        &self,
        i: usize,
        s: usize,
        e: usize,
    ) -> Result<Result<&'a [u8], usize>, String> {
        if i >= self.level {
            if i == 0 {
                return Ok(Ok(&self.src[s..e]));
            }
            return Err("invalid capture index".into());
        }
        let (st, l) = self.capture[i];
        if l == CAP_UNFINISHED {
            return Err("unfinished capture".into());
        }
        if l == CAP_POSITION {
            return Ok(Err(st + 1));
        }
        Ok(Ok(&self.src[st..st + l as usize]))
    }

    pub fn ncaptures(&self, whole_if_none: bool) -> usize {
        if self.level == 0 && whole_if_none {
            1
        } else {
            self.level
        }
    }
}
