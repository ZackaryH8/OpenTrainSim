//! Tokens of Lua 5.0 source.

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Name(String),
    Str(Vec<u8>),
    Num(f64),
    // keywords
    And,
    Break,
    Do,
    Else,
    Elseif,
    End,
    False,
    For,
    Function,
    If,
    In,
    Local,
    Nil,
    Not,
    Or,
    Repeat,
    Return,
    Then,
    True,
    Until,
    While,
    // symbols
    Eq,
    Ne,
    Le,
    Ge,
    Lt,
    Gt,
    Assign,
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    Concat,
    Dots,
    Dot,
    Comma,
    Semi,
    Colon,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Eof,
}

impl Tok {
    pub fn describe(&self) -> String {
        match self {
            Tok::Name(n) => n.clone(),
            Tok::Str(s) => String::from_utf8_lossy(s).into_owned(),
            Tok::Num(n) => n.to_string(),
            Tok::Eof => "<eof>".into(),
            other => format!("{other:?}").to_lowercase(),
        }
    }
}

pub struct Lexer<'a> {
    s: &'a [u8],
    p: usize,
    pub line: i32,
}

fn keyword(s: &str) -> Option<Tok> {
    Some(match s {
        "and" => Tok::And,
        "break" => Tok::Break,
        "do" => Tok::Do,
        "else" => Tok::Else,
        "elseif" => Tok::Elseif,
        "end" => Tok::End,
        "false" => Tok::False,
        "for" => Tok::For,
        "function" => Tok::Function,
        "if" => Tok::If,
        "in" => Tok::In,
        "local" => Tok::Local,
        "nil" => Tok::Nil,
        "not" => Tok::Not,
        "or" => Tok::Or,
        "repeat" => Tok::Repeat,
        "return" => Tok::Return,
        "then" => Tok::Then,
        "true" => Tok::True,
        "until" => Tok::Until,
        "while" => Tok::While,
        _ => return None,
    })
}

impl<'a> Lexer<'a> {
    pub fn new(s: &'a str) -> Lexer<'a> {
        Lexer {
            s: s.as_bytes(),
            p: 0,
            line: 1,
        }
    }

    fn peek(&self, o: usize) -> u8 {
        self.s.get(self.p + o).copied().unwrap_or(0)
    }

    /// At `[` or `]` followed by `=`s and another bracket: the level, or None.
    fn long_level(&self, open: u8) -> Option<usize> {
        if self.peek(0) != open {
            return None;
        }
        let mut n = 0;
        while self.peek(1 + n) == b'=' {
            n += 1;
        }
        if self.peek(1 + n) == open {
            Some(n)
        } else {
            None
        }
    }

    fn long_string(&mut self, level: usize) -> Result<Vec<u8>, String> {
        self.p += level + 2;
        if self.peek(0) == b'\r' {
            self.p += 1;
        }
        if self.peek(0) == b'\n' {
            self.p += 1;
            self.line += 1;
        }
        let mut out = Vec::new();
        let mut depth = 0;
        loop {
            if self.p >= self.s.len() {
                return Err(format!("{}: unfinished long string", self.line));
            }
            if let Some(l) = self.long_level(b'[') {
                // 5.0 lets long strings nest when written without `=`
                if l == 0 && level == 0 {
                    depth += 1;
                    out.extend_from_slice(b"[[");
                    self.p += 2;
                    continue;
                }
            }
            if let Some(l) = self.long_level(b']')
                && l == level
            {
                if depth > 0 {
                    depth -= 1;
                    out.extend_from_slice(&self.s[self.p..self.p + level + 2]);
                    self.p += level + 2;
                    continue;
                }
                self.p += level + 2;
                return Ok(out);
            }
            let c = self.s[self.p];
            if c == b'\n' {
                self.line += 1;
            }
            out.push(c);
            self.p += 1;
        }
    }

    pub fn next(&mut self) -> Result<Tok, String> {
        loop {
            let c = self.peek(0);
            match c {
                0 if self.p >= self.s.len() => return Ok(Tok::Eof),
                b'\n' => {
                    self.line += 1;
                    self.p += 1;
                }
                b' ' | b'\t' | b'\r' | 0x0b | 0x0c => self.p += 1,
                b'-' if self.peek(1) == b'-' => {
                    self.p += 2;
                    if let Some(l) = self.long_level(b'[') {
                        self.long_string(l)?;
                    } else {
                        while self.p < self.s.len() && self.s[self.p] != b'\n' {
                            self.p += 1;
                        }
                    }
                }
                b'[' => {
                    if let Some(l) = self.long_level(b'[') {
                        return Ok(Tok::Str(self.long_string(l)?));
                    }
                    self.p += 1;
                    return Ok(Tok::LBracket);
                }
                b'=' | b'<' | b'>' | b'~' => {
                    self.p += 1;
                    let eq = self.peek(0) == b'=';
                    if eq {
                        self.p += 1;
                    }
                    return match (c, eq) {
                        (b'=', true) => Ok(Tok::Eq),
                        (b'=', false) => Ok(Tok::Assign),
                        (b'<', true) => Ok(Tok::Le),
                        (b'<', false) => Ok(Tok::Lt),
                        (b'>', true) => Ok(Tok::Ge),
                        (b'>', false) => Ok(Tok::Gt),
                        (_, true) => Ok(Tok::Ne),
                        _ => Err(format!("{}: unexpected symbol near '~'", self.line)),
                    };
                }
                b'"' | b'\'' => return self.string(c),
                b'.' => {
                    if self.peek(1) == b'.' {
                        if self.peek(2) == b'.' {
                            self.p += 3;
                            return Ok(Tok::Dots);
                        }
                        self.p += 2;
                        return Ok(Tok::Concat);
                    }
                    if self.peek(1).is_ascii_digit() {
                        return self.number();
                    }
                    self.p += 1;
                    return Ok(Tok::Dot);
                }
                b'0'..=b'9' => return self.number(),
                c if c.is_ascii_alphabetic() || c == b'_' => {
                    let st = self.p;
                    while self.peek(0).is_ascii_alphanumeric() || self.peek(0) == b'_' {
                        self.p += 1;
                    }
                    let w = std::str::from_utf8(&self.s[st..self.p]).unwrap_or("");
                    return Ok(keyword(w).unwrap_or_else(|| Tok::Name(w.to_string())));
                }
                _ => {
                    self.p += 1;
                    return Ok(match c {
                        b'+' => Tok::Plus,
                        b'-' => Tok::Minus,
                        b'*' => Tok::Star,
                        b'/' => Tok::Slash,
                        b'^' => Tok::Caret,
                        b',' => Tok::Comma,
                        b';' => Tok::Semi,
                        b':' => Tok::Colon,
                        b'(' => Tok::LParen,
                        b')' => Tok::RParen,
                        b'{' => Tok::LBrace,
                        b'}' => Tok::RBrace,
                        b']' => Tok::RBracket,
                        _ => {
                            return Err(format!(
                                "{}: unexpected symbol near '{}'",
                                self.line, c as char
                            ));
                        }
                    });
                }
            }
        }
    }

    fn number(&mut self) -> Result<Tok, String> {
        let st = self.p;
        if self.peek(0) == b'0' && matches!(self.peek(1), b'x' | b'X') {
            self.p += 2;
            while self.peek(0).is_ascii_hexdigit() {
                self.p += 1;
            }
            let t = std::str::from_utf8(&self.s[st + 2..self.p]).unwrap_or("");
            return u64::from_str_radix(t, 16)
                .map(|v| Tok::Num(v as f64))
                .map_err(|_| format!("{}: malformed number", self.line));
        }
        while self.peek(0).is_ascii_digit() || self.peek(0) == b'.' {
            self.p += 1;
        }
        if matches!(self.peek(0), b'e' | b'E') {
            self.p += 1;
            if matches!(self.peek(0), b'+' | b'-') {
                self.p += 1;
            }
            while self.peek(0).is_ascii_digit() {
                self.p += 1;
            }
        }
        let t = std::str::from_utf8(&self.s[st..self.p]).unwrap_or("");
        t.parse::<f64>()
            .map(Tok::Num)
            .map_err(|_| format!("{}: malformed number near '{t}'", self.line))
    }

    fn string(&mut self, q: u8) -> Result<Tok, String> {
        self.p += 1;
        let mut out = Vec::new();
        loop {
            let c = self.peek(0);
            if self.p >= self.s.len() || c == b'\n' {
                return Err(format!("{}: unfinished string", self.line));
            }
            self.p += 1;
            if c == q {
                return Ok(Tok::Str(out));
            }
            if c != b'\\' {
                out.push(c);
                continue;
            }
            let e = self.peek(0);
            self.p += 1;
            match e {
                b'a' => out.push(7),
                b'b' => out.push(8),
                b'f' => out.push(12),
                b'n' => out.push(b'\n'),
                b'r' => out.push(b'\r'),
                b't' => out.push(b'\t'),
                b'v' => out.push(11),
                b'\n' => {
                    self.line += 1;
                    out.push(b'\n');
                }
                b'0'..=b'9' => {
                    let mut v = u32::from(e - b'0');
                    for _ in 0..2 {
                        if self.peek(0).is_ascii_digit() {
                            v = v * 10 + u32::from(self.peek(0) - b'0');
                            self.p += 1;
                        }
                    }
                    if v > 255 {
                        return Err(format!("{}: escape sequence too large", self.line));
                    }
                    out.push(v as u8);
                }
                other => out.push(other),
            }
        }
    }
}
