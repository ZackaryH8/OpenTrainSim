//! Lua 5.0 source → syntax tree.

use crate::lexer::{Lexer, Tok};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Concat,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

#[derive(Debug)]
pub enum Expr {
    Nil,
    True,
    False,
    Num(f64),
    Str(Vec<u8>),
    Name(String),
    Index(Box<Expr>, Box<Expr>),
    Call {
        f: Box<Expr>,
        args: Vec<Expr>,
        line: i32,
    },
    Method {
        obj: Box<Expr>,
        name: Vec<u8>,
        args: Vec<Expr>,
        line: i32,
    },
    Func(Box<FuncDef>),
    Bin(BinOp, Box<Expr>, Box<Expr>, i32),
    Neg(Box<Expr>, i32),
    Not(Box<Expr>),
    Table(Vec<Field>),
    Paren(Box<Expr>),
}

#[derive(Debug)]
pub enum Field {
    Pos(Expr),
    Named(Expr, Expr),
}

#[derive(Debug)]
pub struct FuncDef {
    pub params: Vec<String>,
    pub vararg: bool,
    pub body: Vec<Stmt>,
    pub line: i32,
    pub end_line: i32,
}

#[derive(Debug)]
pub struct Stmt {
    pub kind: StmtKind,
    pub line: i32,
}

#[derive(Debug)]
pub enum StmtKind {
    Local(Vec<String>, Vec<Expr>),
    LocalFunction(String, Box<FuncDef>),
    Assign(Vec<Expr>, Vec<Expr>),
    Call(Expr),
    Do(Vec<Stmt>),
    While(Expr, Vec<Stmt>),
    Repeat(Vec<Stmt>, Expr),
    If(Vec<(Expr, Vec<Stmt>)>, Option<Vec<Stmt>>),
    NumFor {
        var: String,
        start: Expr,
        limit: Expr,
        step: Option<Expr>,
        body: Vec<Stmt>,
    },
    GenFor {
        names: Vec<String>,
        exprs: Vec<Expr>,
        body: Vec<Stmt>,
    },
    Return(Vec<Expr>),
    Break,
}

pub struct Parser<'a> {
    lx: Lexer<'a>,
    tok: Tok,
    ahead: Option<(Tok, i32)>,
    line: i32,
    chunk: String,
}

type PResult<T> = Result<T, String>;

pub fn parse(src: &str, chunk: &str) -> PResult<FuncDef> {
    let mut p = Parser {
        lx: Lexer::new(src),
        tok: Tok::Eof,
        ahead: None,
        line: 1,
        chunk: chunk.to_string(),
    };
    p.advance()?;
    let body = p.block()?;
    if p.tok != Tok::Eof {
        return Err(p.err_near("'<eof>' expected"));
    }
    Ok(FuncDef {
        params: vec![],
        vararg: false,
        body,
        line: 0,
        end_line: p.line,
    })
}

fn binop_of(t: &Tok) -> Option<(BinOp, u8, u8)> {
    Some(match t {
        Tok::Plus => (BinOp::Add, 6, 6),
        Tok::Minus => (BinOp::Sub, 6, 6),
        Tok::Star => (BinOp::Mul, 7, 7),
        Tok::Slash => (BinOp::Div, 7, 7),
        Tok::Caret => (BinOp::Pow, 10, 9),
        Tok::Concat => (BinOp::Concat, 5, 4),
        Tok::Eq => (BinOp::Eq, 3, 3),
        Tok::Ne => (BinOp::Ne, 3, 3),
        Tok::Lt => (BinOp::Lt, 3, 3),
        Tok::Le => (BinOp::Le, 3, 3),
        Tok::Gt => (BinOp::Gt, 3, 3),
        Tok::Ge => (BinOp::Ge, 3, 3),
        Tok::And => (BinOp::And, 2, 2),
        Tok::Or => (BinOp::Or, 1, 1),
        _ => return None,
    })
}

const UNARY_PRIORITY: u8 = 8;

impl Parser<'_> {
    fn err_near(&self, msg: &str) -> String {
        format!(
            "{}:{}: {} near '{}'",
            crate::state::chunk_name_id(&self.chunk),
            self.line,
            msg,
            self.tok.describe()
        )
    }

    fn advance(&mut self) -> PResult<()> {
        if let Some((t, l)) = self.ahead.take() {
            self.tok = t;
            self.line = l;
        } else {
            self.tok = self
                .lx
                .next()
                .map_err(|e| format!("{}:{}", crate::state::chunk_name_id(&self.chunk), e))?;
            self.line = self.lx.line;
        }
        Ok(())
    }

    fn lookahead(&mut self) -> PResult<&Tok> {
        if self.ahead.is_none() {
            let t = self
                .lx
                .next()
                .map_err(|e| format!("{}:{}", crate::state::chunk_name_id(&self.chunk), e))?;
            self.ahead = Some((t, self.lx.line));
        }
        Ok(&self.ahead.as_ref().unwrap().0)
    }

    fn check(&self, t: Tok, what: &str) -> PResult<()> {
        if self.tok == t {
            Ok(())
        } else {
            Err(self.err_near(&format!("'{what}' expected")))
        }
    }

    fn eat(&mut self, t: Tok, what: &str) -> PResult<()> {
        self.check(t, what)?;
        self.advance()
    }

    fn accept(&mut self, t: Tok) -> PResult<bool> {
        if self.tok == t {
            self.advance()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn name(&mut self) -> PResult<String> {
        if let Tok::Name(n) = &self.tok {
            let n = n.clone();
            self.advance()?;
            Ok(n)
        } else {
            Err(self.err_near("<name> expected"))
        }
    }

    fn block_follow(&self) -> bool {
        matches!(
            self.tok,
            Tok::Else | Tok::Elseif | Tok::End | Tok::Until | Tok::Eof
        )
    }

    fn block(&mut self) -> PResult<Vec<Stmt>> {
        let mut out = Vec::new();
        while !self.block_follow() {
            let last = matches!(self.tok, Tok::Return | Tok::Break);
            let s = self.statement()?;
            out.push(s);
            self.accept(Tok::Semi)?;
            if last {
                break;
            }
        }
        Ok(out)
    }

    fn statement(&mut self) -> PResult<Stmt> {
        let line = self.line;
        let kind = match self.tok.clone() {
            Tok::If => {
                self.advance()?;
                let mut arms = Vec::new();
                let c = self.expr()?;
                self.eat(Tok::Then, "then")?;
                arms.push((c, self.block()?));
                let mut els = None;
                loop {
                    match self.tok {
                        Tok::Elseif => {
                            self.advance()?;
                            let c = self.expr()?;
                            self.eat(Tok::Then, "then")?;
                            arms.push((c, self.block()?));
                        }
                        Tok::Else => {
                            self.advance()?;
                            els = Some(self.block()?);
                            self.eat(Tok::End, "end")?;
                            break;
                        }
                        _ => {
                            self.eat(Tok::End, "end")?;
                            break;
                        }
                    }
                }
                StmtKind::If(arms, els)
            }
            Tok::While => {
                self.advance()?;
                let c = self.expr()?;
                self.eat(Tok::Do, "do")?;
                let b = self.block()?;
                self.eat(Tok::End, "end")?;
                StmtKind::While(c, b)
            }
            Tok::Do => {
                self.advance()?;
                let b = self.block()?;
                self.eat(Tok::End, "end")?;
                StmtKind::Do(b)
            }
            Tok::For => {
                self.advance()?;
                let n1 = self.name()?;
                match self.tok {
                    Tok::Assign => {
                        self.advance()?;
                        let start = self.expr()?;
                        self.eat(Tok::Comma, ",")?;
                        let limit = self.expr()?;
                        let step = if self.accept(Tok::Comma)? {
                            Some(self.expr()?)
                        } else {
                            None
                        };
                        self.eat(Tok::Do, "do")?;
                        let body = self.block()?;
                        self.eat(Tok::End, "end")?;
                        StmtKind::NumFor {
                            var: n1,
                            start,
                            limit,
                            step,
                            body,
                        }
                    }
                    Tok::Comma | Tok::In => {
                        let mut names = vec![n1];
                        while self.accept(Tok::Comma)? {
                            names.push(self.name()?);
                        }
                        self.eat(Tok::In, "in")?;
                        let exprs = self.exprlist()?;
                        self.eat(Tok::Do, "do")?;
                        let body = self.block()?;
                        self.eat(Tok::End, "end")?;
                        StmtKind::GenFor { names, exprs, body }
                    }
                    _ => return Err(self.err_near("'=' or 'in' expected")),
                }
            }
            Tok::Repeat => {
                self.advance()?;
                let b = self.block()?;
                self.eat(Tok::Until, "until")?;
                let c = self.expr()?;
                StmtKind::Repeat(b, c)
            }
            Tok::Function => {
                self.advance()?;
                let mut target = Expr::Name(self.name()?);
                let mut method = false;
                while matches!(self.tok, Tok::Dot | Tok::Colon) {
                    let colon = self.tok == Tok::Colon;
                    self.advance()?;
                    let n = self.name()?;
                    target = Expr::Index(Box::new(target), Box::new(Expr::Str(n.into_bytes())));
                    if colon {
                        method = true;
                        break;
                    }
                }
                let f = self.funcbody(method, line)?;
                StmtKind::Assign(vec![target], vec![Expr::Func(Box::new(f))])
            }
            Tok::Local => {
                self.advance()?;
                if self.accept(Tok::Function)? {
                    let n = self.name()?;
                    let f = self.funcbody(false, line)?;
                    StmtKind::LocalFunction(n, Box::new(f))
                } else {
                    let mut names = vec![self.name()?];
                    while self.accept(Tok::Comma)? {
                        names.push(self.name()?);
                    }
                    let exprs = if self.accept(Tok::Assign)? {
                        self.exprlist()?
                    } else {
                        vec![]
                    };
                    StmtKind::Local(names, exprs)
                }
            }
            Tok::Return => {
                self.advance()?;
                let exprs = if self.block_follow() || self.tok == Tok::Semi {
                    vec![]
                } else {
                    self.exprlist()?
                };
                StmtKind::Return(exprs)
            }
            Tok::Break => {
                self.advance()?;
                StmtKind::Break
            }
            _ => {
                let e = self.suffixed()?;
                if matches!(self.tok, Tok::Assign | Tok::Comma) {
                    let mut targets = vec![e];
                    while self.accept(Tok::Comma)? {
                        targets.push(self.suffixed()?);
                    }
                    self.eat(Tok::Assign, "=")?;
                    let exprs = self.exprlist()?;
                    for t in &targets {
                        if !matches!(t, Expr::Name(_) | Expr::Index(..)) {
                            return Err(self.err_near("syntax error"));
                        }
                    }
                    StmtKind::Assign(targets, exprs)
                } else if matches!(e, Expr::Call { .. } | Expr::Method { .. }) {
                    StmtKind::Call(e)
                } else {
                    return Err(self.err_near("syntax error"));
                }
            }
        };
        Ok(Stmt { kind, line })
    }

    fn funcbody(&mut self, method: bool, line: i32) -> PResult<FuncDef> {
        self.eat(Tok::LParen, "(")?;
        let mut params = Vec::new();
        if method {
            params.push("self".to_string());
        }
        let mut vararg = false;
        if self.tok != Tok::RParen {
            loop {
                match &self.tok {
                    Tok::Dots => {
                        self.advance()?;
                        vararg = true;
                        break;
                    }
                    Tok::Name(_) => params.push(self.name()?),
                    _ => return Err(self.err_near("<name> or '...' expected")),
                }
                if !self.accept(Tok::Comma)? {
                    break;
                }
            }
        }
        self.eat(Tok::RParen, ")")?;
        let body = self.block()?;
        let end_line = self.line;
        self.eat(Tok::End, "end")?;
        Ok(FuncDef {
            params,
            vararg,
            body,
            line,
            end_line,
        })
    }

    fn exprlist(&mut self) -> PResult<Vec<Expr>> {
        let mut v = vec![self.expr()?];
        while self.accept(Tok::Comma)? {
            v.push(self.expr()?);
        }
        Ok(v)
    }

    pub fn expr(&mut self) -> PResult<Expr> {
        self.subexpr(0)
    }

    fn subexpr(&mut self, limit: u8) -> PResult<Expr> {
        let mut left = match self.tok {
            Tok::Not => {
                self.advance()?;
                Expr::Not(Box::new(self.subexpr(UNARY_PRIORITY)?))
            }
            Tok::Minus => {
                let line = self.line;
                self.advance()?;
                match self.subexpr(UNARY_PRIORITY)? {
                    Expr::Num(n) => Expr::Num(-n),
                    e => Expr::Neg(Box::new(e), line),
                }
            }
            _ => self.simple()?,
        };
        while let Some((op, lp, rp)) = binop_of(&self.tok) {
            if lp <= limit {
                break;
            }
            let line = self.line;
            self.advance()?;
            let right = self.subexpr(rp)?;
            left = Expr::Bin(op, Box::new(left), Box::new(right), line);
        }
        Ok(left)
    }

    fn simple(&mut self) -> PResult<Expr> {
        let e = match self.tok.clone() {
            Tok::Num(n) => Expr::Num(n),
            Tok::Str(s) => Expr::Str(s),
            Tok::Nil => Expr::Nil,
            Tok::True => Expr::True,
            Tok::False => Expr::False,
            Tok::LBrace => return self.table(),
            Tok::Function => {
                let line = self.line;
                self.advance()?;
                return Ok(Expr::Func(Box::new(self.funcbody(false, line)?)));
            }
            _ => return self.suffixed(),
        };
        self.advance()?;
        Ok(e)
    }

    fn table(&mut self) -> PResult<Expr> {
        self.eat(Tok::LBrace, "{")?;
        let mut fields = Vec::new();
        while self.tok != Tok::RBrace {
            match self.tok.clone() {
                Tok::Name(n) if *self.lookahead()? == Tok::Assign => {
                    self.advance()?;
                    self.advance()?;
                    fields.push(Field::Named(Expr::Str(n.into_bytes()), self.expr()?));
                }
                Tok::LBracket => {
                    self.advance()?;
                    let k = self.expr()?;
                    self.eat(Tok::RBracket, "]")?;
                    self.eat(Tok::Assign, "=")?;
                    fields.push(Field::Named(k, self.expr()?));
                }
                _ => fields.push(Field::Pos(self.expr()?)),
            }
            if !(self.accept(Tok::Comma)? || self.accept(Tok::Semi)?) {
                break;
            }
        }
        self.eat(Tok::RBrace, "}")?;
        Ok(Expr::Table(fields))
    }

    fn args(&mut self) -> PResult<Vec<Expr>> {
        match self.tok.clone() {
            Tok::Str(s) => {
                self.advance()?;
                Ok(vec![Expr::Str(s)])
            }
            Tok::LBrace => Ok(vec![self.table()?]),
            Tok::LParen => {
                self.advance()?;
                let a = if self.tok == Tok::RParen {
                    vec![]
                } else {
                    self.exprlist()?
                };
                self.eat(Tok::RParen, ")")?;
                Ok(a)
            }
            _ => Err(self.err_near("function arguments expected")),
        }
    }

    fn suffixed(&mut self) -> PResult<Expr> {
        let mut e = match self.tok.clone() {
            Tok::Name(n) => {
                self.advance()?;
                Expr::Name(n)
            }
            Tok::LParen => {
                self.advance()?;
                let inner = self.expr()?;
                self.eat(Tok::RParen, ")")?;
                Expr::Paren(Box::new(inner))
            }
            _ => return Err(self.err_near("unexpected symbol")),
        };
        loop {
            let line = self.line;
            match self.tok.clone() {
                Tok::Dot => {
                    self.advance()?;
                    let n = self.name()?;
                    e = Expr::Index(Box::new(e), Box::new(Expr::Str(n.into_bytes())));
                }
                Tok::LBracket => {
                    self.advance()?;
                    let k = self.expr()?;
                    self.eat(Tok::RBracket, "]")?;
                    e = Expr::Index(Box::new(e), Box::new(k));
                }
                Tok::Colon => {
                    self.advance()?;
                    let n = self.name()?;
                    let args = self.args()?;
                    e = Expr::Method {
                        obj: Box::new(e),
                        name: n.into_bytes(),
                        args,
                        line,
                    };
                }
                Tok::LParen | Tok::Str(_) | Tok::LBrace => {
                    let args = self.args()?;
                    e = Expr::Call {
                        f: Box::new(e),
                        args,
                        line,
                    };
                }
                _ => return Ok(e),
            }
        }
    }
}
