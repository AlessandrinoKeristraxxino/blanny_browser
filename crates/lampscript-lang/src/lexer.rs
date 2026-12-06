//! Lexer for LampScript (`.las`).

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    // Keywords
    Load,
    Fn,
    Let,
    Mod,
    If,
    Else,
    Loop,
    Break,
    Continue,
    Return,
    Pub,
    Async,
    Struct,
    Enum,
    Impl,
    Trait,
    Object,
    True,
    False,
    Null,

    // Literals & Identifiers
    Ident(String),
    Int(i64),
    Float(f64),
    Str(String),

    // Punctuation & Operators
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Comma,
    Semi,
    Colon,
    ColonColon,
    Dot,
    Arrow,
    Eq,
    EqEq,
    Bang,
    BangEq,
    Lt,
    Lte,
    Gt,
    Gte,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Amp,
    Eof,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub kind: TokenKind,
    pub line: usize,
}

pub fn tokenize(input: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0;
    let mut line = 1usize;

    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch == '\n' {
            line += 1;
            i += 1;
            continue;
        }
        if ch.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // Line comment //
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // Block comment /* ... */
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                if bytes[i] == b'\n' {
                    line += 1;
                }
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }

        // String literal
        if ch == '"' || ch == '\'' {
            let quote = ch;
            i += 1;
            let mut s = String::new();
            while i < bytes.len() {
                let rest = &input[i..];
                let Some(c) = rest.chars().next() else {
                    break;
                };
                i += c.len_utf8();
                if c == quote {
                    break;
                }
                if c == '\\' && i < bytes.len() {
                    let esc = input[i..].chars().next().unwrap();
                    i += esc.len_utf8();
                    match esc {
                        'n' => s.push('\n'),
                        't' => s.push('\t'),
                        'r' => s.push('\r'),
                        '\\' => s.push('\\'),
                        '"' => s.push('"'),
                        '\'' => s.push('\''),
                        other => s.push(other),
                    }
                } else {
                    if c == '\n' {
                        line += 1;
                    }
                    s.push(c);
                }
            }
            tokens.push(Token {
                kind: TokenKind::Str(s),
                line,
            });
            continue;
        }

        // Number literal
        if ch.is_ascii_digit() {
            let start = i;
            let mut is_float = false;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                i += 1;
            }
            if i + 1 < bytes.len() && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
                is_float = true;
                i += 1;
                while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                    i += 1;
                }
            }
            let raw = input[start..i].replace('_', "");
            let kind = if is_float {
                TokenKind::Float(
                    raw.parse::<f64>()
                        .map_err(|_| format!("line {line}: invalid float '{raw}'"))?,
                )
            } else {
                TokenKind::Int(
                    raw.parse::<i64>()
                        .map_err(|_| format!("line {line}: invalid int '{raw}'"))?,
                )
            };
            tokens.push(Token { kind, line });
            continue;
        }

        // Identifier / Keyword
        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &input[start..i];
            let kind = match ident {
                "load" => TokenKind::Load,
                "fn" => TokenKind::Fn,
                "let" => TokenKind::Let,
                "mod" => TokenKind::Mod,
                "if" => TokenKind::If,
                "else" => TokenKind::Else,
                "loop" => TokenKind::Loop,
                "break" => TokenKind::Break,
                "continue" => TokenKind::Continue,
                "return" => TokenKind::Return,
                "pub" => TokenKind::Pub,
                "async" => TokenKind::Async,
                "struct" => TokenKind::Struct,
                "enum" => TokenKind::Enum,
                "impl" => TokenKind::Impl,
                "trait" => TokenKind::Trait,
                "object" => TokenKind::Object,
                "true" => TokenKind::True,
                "false" => TokenKind::False,
                "null" => TokenKind::Null,
                _ => TokenKind::Ident(ident.to_string()),
            };
            tokens.push(Token { kind, line });
            continue;
        }

        // Two-char operators
        let two = input.get(i..i + 2);
        let two_kind = match two {
            Some("::") => Some(TokenKind::ColonColon),
            Some("->") => Some(TokenKind::Arrow),
            Some("==") => Some(TokenKind::EqEq),
            Some("!=") => Some(TokenKind::BangEq),
            Some("<=") => Some(TokenKind::Lte),
            Some(">=") => Some(TokenKind::Gte),
            _ => None,
        };
        if let Some(kind) = two_kind {
            tokens.push(Token { kind, line });
            i += 2;
            continue;
        }

        // Single-char operators
        let single_kind = match ch {
            '(' => TokenKind::LParen,
            ')' => TokenKind::RParen,
            '{' => TokenKind::LBrace,
            '}' => TokenKind::RBrace,
            '[' => TokenKind::LBracket,
            ']' => TokenKind::RBracket,
            ',' => TokenKind::Comma,
            ';' => TokenKind::Semi,
            ':' => TokenKind::Colon,
            '.' => TokenKind::Dot,
            '=' => TokenKind::Eq,
            '!' => TokenKind::Bang,
            '<' => TokenKind::Lt,
            '>' => TokenKind::Gt,
            '+' => TokenKind::Plus,
            '-' => TokenKind::Minus,
            '*' => TokenKind::Star,
            '/' => TokenKind::Slash,
            '%' => TokenKind::Percent,
            '&' => TokenKind::Amp,
            other => return Err(format!("line {line}: unexpected character '{other}'")),
        };
        tokens.push(Token {
            kind: single_kind,
            line,
        });
        i += 1;
    }

    tokens.push(Token {
        kind: TokenKind::Eof,
        line,
    });
    Ok(tokens)
}
