//! Recursive-descent parser for LampScript (`.las`).

use crate::lexer::{tokenize, Token, TokenKind};
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    Load(Vec<String>),
    Fn {
        name: String,
        params: Vec<String>,
        body: Vec<Stmt>,
    },
    Let {
        name: String,
        mutable: bool,
        value: Expr,
    },
    Assign {
        target: Expr,
        value: Expr,
    },
    If {
        cond: Expr,
        then_block: Vec<Stmt>,
        else_block: Option<Vec<Stmt>>,
    },
    Loop(Vec<Stmt>),
    Break,
    Continue,
    Return(Option<Expr>),
    Expr(Expr),
    Empty,
}

#[derive(Debug, Clone, PartialEq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    Neq,
    Lt,
    Lte,
    Gt,
    Gte,
}

#[derive(Debug, Clone, PartialEq)]
pub enum UnOp {
    Neg,
    Not,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Null,
    Ident(String),
    Path(Vec<String>),
    Member(Box<Expr>, String),
    Binary {
        op: BinOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Unary {
        op: UnOp,
        expr: Box<Expr>,
    },
    Call {
        callee: Box<Expr>,
        args: Vec<Expr>,
    },
    Closure {
        params: Vec<String>,
        body: Vec<Stmt>,
    },
}

#[derive(Debug, Clone)]
pub struct ParseError(pub String);

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "LampScript parse error: {}", self.0)
    }
}

impl std::error::Error for ParseError {}

pub fn parse_las(source: &str) -> Result<Vec<Stmt>, ParseError> {
    let tokens = tokenize(source).map_err(ParseError)?;
    let mut p = Parser { tokens, pos: 0 };
    let mut stmts = Vec::new();
    while !p.at_eof() {
        stmts.push(p.parse_stmt()?);
    }
    Ok(stmts)
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> &Token {
        self.tokens
            .get(self.pos)
            .unwrap_or_else(|| self.tokens.last().unwrap())
    }

    fn peek_next_kind(&self) -> Option<&TokenKind> {
        self.tokens.get(self.pos + 1).map(|t| &t.kind)
    }

    fn at_eof(&self) -> bool {
        matches!(self.peek().kind, TokenKind::Eof)
    }

    fn advance(&mut self) -> Token {
        let tok = self.peek().clone();
        if !self.at_eof() {
            self.pos += 1;
        }
        tok
    }

    fn eat(&mut self, kind: &TokenKind) -> bool {
        if &self.peek().kind == kind {
            self.advance();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, expected: &TokenKind, msg: &str) -> Result<Token, ParseError> {
        if &self.peek().kind == expected {
            Ok(self.advance())
        } else {
            Err(ParseError(format!(
                "line {}: expected {msg}, found {:?}",
                self.peek().line,
                self.peek().kind
            )))
        }
    }

    fn expect_ident(&mut self, msg: &str) -> Result<String, ParseError> {
        match self.advance().kind {
            TokenKind::Ident(s) => Ok(s),
            other => Err(ParseError(format!(
                "line {}: expected {msg}, found {other:?}",
                self.peek().line
            ))),
        }
    }

    fn parse_stmt(&mut self) -> Result<Stmt, ParseError> {
        // Skip optional `pub` / `async` qualifiers.
        while matches!(self.peek().kind, TokenKind::Pub | TokenKind::Async) {
            self.advance();
        }

        match &self.peek().kind {
            TokenKind::Semi => {
                self.advance();
                Ok(Stmt::Empty)
            }
            TokenKind::Load => self.parse_load(),
            TokenKind::Fn => self.parse_fn(),
            TokenKind::Let => self.parse_let(),
            TokenKind::If => self.parse_if(),
            TokenKind::Loop => self.parse_loop(),
            TokenKind::Break => {
                self.advance();
                self.eat(&TokenKind::Semi);
                Ok(Stmt::Break)
            }
            TokenKind::Continue => {
                self.advance();
                self.eat(&TokenKind::Semi);
                Ok(Stmt::Continue)
            }
            TokenKind::Return => {
                self.advance();
                let val = if matches!(self.peek().kind, TokenKind::Semi | TokenKind::RBrace) {
                    None
                } else {
                    Some(self.parse_expr()?)
                };
                self.eat(&TokenKind::Semi);
                Ok(Stmt::Return(val))
            }
            // Skip structural declarations gracefully for forward compatibility.
            TokenKind::Struct | TokenKind::Enum | TokenKind::Trait | TokenKind::Impl | TokenKind::Object => {
                self.skip_item_declaration();
                Ok(Stmt::Empty)
            }
            _ => {
                let expr = self.parse_expr()?;
                if self.eat(&TokenKind::Eq) {
                    let value = self.parse_expr()?;
                    self.eat(&TokenKind::Semi);
                    Ok(Stmt::Assign {
                        target: expr,
                        value,
                    })
                } else {
                    self.eat(&TokenKind::Semi);
                    Ok(Stmt::Expr(expr))
                }
            }
        }
    }

    fn skip_item_declaration(&mut self) {
        while !self.at_eof() && !matches!(self.peek().kind, TokenKind::LBrace | TokenKind::Semi) {
            self.advance();
        }
        if self.eat(&TokenKind::LBrace) {
            let mut depth = 1usize;
            while !self.at_eof() && depth > 0 {
                match self.advance().kind {
                    TokenKind::LBrace => depth += 1,
                    TokenKind::RBrace => depth -= 1,
                    _ => {}
                }
            }
        } else {
            self.eat(&TokenKind::Semi);
        }
    }

    fn parse_load(&mut self) -> Result<Stmt, ParseError> {
        self.advance(); // load
        if self.eat(&TokenKind::Mod) {
            // allow `load mod core::lason::Config;`
        }
        let mut path = vec![self.expect_ident("module name")?];
        while self.eat(&TokenKind::ColonColon) {
            path.push(self.expect_ident("path segment")?);
        }
        self.eat(&TokenKind::Semi);
        Ok(Stmt::Load(path))
    }

    fn parse_fn(&mut self) -> Result<Stmt, ParseError> {
        self.advance(); // fn
        let name = self.expect_ident("function name")?;
        let params = self.parse_param_list()?;
        if self.eat(&TokenKind::Arrow) {
            self.skip_type_annotation();
        }
        let body = self.parse_block()?;
        Ok(Stmt::Fn { name, params, body })
    }

    fn parse_param_list(&mut self) -> Result<Vec<String>, ParseError> {
        self.expect(&TokenKind::LParen, "'('")?;
        let mut params = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RParen | TokenKind::Eof) {
            self.eat(&TokenKind::Amp);
            let pname = self.expect_ident("parameter name")?;
            params.push(pname);
            if self.eat(&TokenKind::Colon) {
                self.skip_type_annotation();
            }
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RParen, "')'")?;
        Ok(params)
    }

    fn skip_type_annotation(&mut self) {
        let mut angle_depth = 0usize;
        let mut paren_depth = 0usize;
        while !self.at_eof() {
            match &self.peek().kind {
                TokenKind::Eq | TokenKind::LBrace | TokenKind::Semi if angle_depth == 0 && paren_depth == 0 => {
                    break;
                }
                TokenKind::Comma | TokenKind::RParen if angle_depth == 0 && paren_depth == 0 => {
                    break;
                }
                TokenKind::Lt => {
                    angle_depth += 1;
                    self.advance();
                }
                TokenKind::Gt => {
                    angle_depth = angle_depth.saturating_sub(1);
                    self.advance();
                }
                TokenKind::LParen => {
                    paren_depth += 1;
                    self.advance();
                }
                TokenKind::RParen => {
                    paren_depth = paren_depth.saturating_sub(1);
                    self.advance();
                }
                _ => {
                    self.advance();
                }
            }
        }
    }

    fn parse_let(&mut self) -> Result<Stmt, ParseError> {
        self.advance(); // let
        let mut mutable = self.eat(&TokenKind::Mod);
        let name = self.expect_ident("variable name")?;
        if self.eat(&TokenKind::Colon) {
            if self.eat(&TokenKind::Mod) {
                mutable = true;
            }
            self.skip_type_annotation();
        }
        let value = if self.eat(&TokenKind::Eq) {
            self.parse_expr()?
        } else {
            Expr::Null
        };
        self.eat(&TokenKind::Semi);
        Ok(Stmt::Let {
            name,
            mutable,
            value,
        })
    }

    fn parse_if(&mut self) -> Result<Stmt, ParseError> {
        self.advance(); // if
        let cond = self.parse_expr()?;
        let then_block = self.parse_block()?;
        let else_block = if self.eat(&TokenKind::Else) {
            if matches!(self.peek().kind, TokenKind::If) {
                Some(vec![self.parse_if()?])
            } else {
                Some(self.parse_block()?)
            }
        } else {
            None
        };
        Ok(Stmt::If {
            cond,
            then_block,
            else_block,
        })
    }

    fn parse_loop(&mut self) -> Result<Stmt, ParseError> {
        self.advance(); // loop
        let body = self.parse_block()?;
        Ok(Stmt::Loop(body))
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>, ParseError> {
        self.expect(&TokenKind::LBrace, "'{'")?;
        let mut stmts = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            stmts.push(self.parse_stmt()?);
        }
        self.expect(&TokenKind::RBrace, "'}'")?;
        Ok(stmts)
    }

    fn parse_expr(&mut self) -> Result<Expr, ParseError> {
        self.parse_equality()
    }

    fn parse_equality(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_comparison()?;
        while matches!(self.peek().kind, TokenKind::EqEq | TokenKind::BangEq) {
            let op = match self.advance().kind {
                TokenKind::EqEq => BinOp::Eq,
                _ => BinOp::Neq,
            };
            let right = self.parse_comparison()?;
            expr = Expr::Binary {
                op,
                left: Box::new(expr),
                right: Box::new(right),
            };
        }
        Ok(expr)
    }

    fn parse_comparison(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_term()?;
        while matches!(
            self.peek().kind,
            TokenKind::Lt | TokenKind::Lte | TokenKind::Gt | TokenKind::Gte
        ) {
            let op = match self.advance().kind {
                TokenKind::Lt => BinOp::Lt,
                TokenKind::Lte => BinOp::Lte,
                TokenKind::Gt => BinOp::Gt,
                _ => BinOp::Gte,
            };
            let right = self.parse_term()?;
            expr = Expr::Binary {
                op,
                left: Box::new(expr),
                right: Box::new(right),
            };
        }
        Ok(expr)
    }

    fn parse_term(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_factor()?;
        while matches!(self.peek().kind, TokenKind::Plus | TokenKind::Minus) {
            let op = match self.advance().kind {
                TokenKind::Plus => BinOp::Add,
                _ => BinOp::Sub,
            };
            let right = self.parse_factor()?;
            expr = Expr::Binary {
                op,
                left: Box::new(expr),
                right: Box::new(right),
            };
        }
        Ok(expr)
    }

    fn parse_factor(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_unary()?;
        while matches!(
            self.peek().kind,
            TokenKind::Star | TokenKind::Slash | TokenKind::Percent
        ) {
            let op = match self.advance().kind {
                TokenKind::Star => BinOp::Mul,
                TokenKind::Slash => BinOp::Div,
                _ => BinOp::Mod,
            };
            let right = self.parse_unary()?;
            expr = Expr::Binary {
                op,
                left: Box::new(expr),
                right: Box::new(right),
            };
        }
        Ok(expr)
    }

    fn parse_unary(&mut self) -> Result<Expr, ParseError> {
        if self.eat(&TokenKind::Bang) {
            let expr = self.parse_unary()?;
            return Ok(Expr::Unary {
                op: UnOp::Not,
                expr: Box::new(expr),
            });
        }
        if self.eat(&TokenKind::Minus) {
            let expr = self.parse_unary()?;
            return Ok(Expr::Unary {
                op: UnOp::Neg,
                expr: Box::new(expr),
            });
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_primary()?;
        loop {
            if self.eat(&TokenKind::Dot) {
                let member = self.expect_ident("member name")?;
                expr = Expr::Member(Box::new(expr), member);
            } else if self.eat(&TokenKind::LParen) {
                let mut args = Vec::new();
                while !matches!(self.peek().kind, TokenKind::RParen | TokenKind::Eof) {
                    args.push(self.parse_expr()?);
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                self.expect(&TokenKind::RParen, "')'")?;
                expr = Expr::Call {
                    callee: Box::new(expr),
                    args,
                };
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, ParseError> {
        if matches!(self.peek().kind, TokenKind::LParen) && self.looks_like_closure() {
            let params = self.parse_param_list()?;
            let body = self.parse_block()?;
            return Ok(Expr::Closure { params, body });
        }

        let tok = self.advance();
        match tok.kind {
            TokenKind::Int(v) => Ok(Expr::Int(v)),
            TokenKind::Float(v) => Ok(Expr::Float(v)),
            TokenKind::True => Ok(Expr::Bool(true)),
            TokenKind::False => Ok(Expr::Bool(false)),
            TokenKind::Null => Ok(Expr::Null),
            TokenKind::Str(s) => Ok(Expr::Str(s)),
            TokenKind::Ident(first) => {
                if matches!(self.peek().kind, TokenKind::ColonColon) {
                    let mut segments = vec![first];
                    while self.eat(&TokenKind::ColonColon) {
                        segments.push(self.expect_ident("path segment")?);
                    }
                    Ok(Expr::Path(segments))
                } else {
                    Ok(Expr::Ident(first))
                }
            }
            TokenKind::LParen => {
                let inner = self.parse_expr()?;
                self.expect(&TokenKind::RParen, "')'")?;
                Ok(inner)
            }
            other => Err(ParseError(format!(
                "line {}: unexpected token {other:?} in expression (next {:?})",
                tok.line,
                self.peek_next_kind()
            ))),
        }
    }

    /// Distinguishes `(a, b) { ... }` / `() { ... }` closures from grouped `(expr)`.
    fn looks_like_closure(&self) -> bool {
        let mut idx = self.pos;
        let mut depth = 0usize;
        while let Some(tok) = self.tokens.get(idx) {
            match tok.kind {
                TokenKind::LParen => depth += 1,
                TokenKind::RParen => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return matches!(
                            self.tokens.get(idx + 1).map(|t| &t.kind),
                            Some(TokenKind::LBrace)
                        );
                    }
                }
                TokenKind::Eof => return false,
                _ => {}
            }
            idx += 1;
        }
        false
    }
}
