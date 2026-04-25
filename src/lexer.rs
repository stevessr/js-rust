#[derive(Debug, PartialEq, Clone)]
pub enum Token {
    Let, Const, Var, If, Else, While, Do, For, Break, Continue, Function, Return, New, This, Super, Switch, Case, Default, Try, Catch, Finally, Throw, With, Typeof, Void, Class, Async, Await, Yield, Delete, Extends, Static, Import, Export,
    Identifier(String),
    PrivateIdentifier(String),
    Number(f64),
    BigInt(String),
    String(String),
 RegExp(String, String),
    TemplateHead(String), TemplateMiddle(String), TemplateTail(String), TemplateNoSubstitution(String),
    Plus, Minus, Star, Exp, Slash, Percent, PercentAssign, PlusPlus, MinusMinus, Assign, PlusAssign, MinusAssign, StarAssign, ExpAssign, SlashAssign, Eq, StrictEq, NotEq, StrictNotEq, Not, Lt, Gt, Lte, Gte, LShift, RShift, URShift, LShiftAssign, RShiftAssign, URShiftAssign, BitAnd, BitOr, BitXor, BitNot, BitAndAssign, BitOrAssign, BitXorAssign, And, Or, Question, Coalesce, Instanceof, In, LParen, RParen, LBrace, RBrace, LBracket, RBracket, Dot, Colon, Comma, Semicolon, Arrow, Ellipsis, Backtick, 
    Eof,
}

#[derive(Debug, Clone)]
pub struct Lexer<'a> {
    input: std::str::Chars<'a>,
    current_char: Option<char>,
    last_token: Option<Token>,
    pub template_depth: usize,
    template_expr_brace_depth: usize,
    pub line_terminator_before_current_token: bool,
}

impl<'a> Lexer<'a> {
    pub fn new(input: &'a str) -> Self {
        let mut lexer = Lexer {
            input: input.chars(),
            current_char: None,
            last_token: None,
            template_depth: 0,
            template_expr_brace_depth: 0,
            line_terminator_before_current_token: false,
        };
        lexer.advance(); lexer
    }

    fn advance(&mut self) { self.current_char = self.input.next(); }
    fn peek(&self) -> Option<char> { self.input.clone().next() }
    fn peek2(&self) -> Option<char> { let mut it = self.input.clone(); it.next(); it.next() }

    fn is_line_terminator(c: char) -> bool {
        matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
    }

    fn skip_whitespace(&mut self) -> bool {
        let mut saw_line_terminator = false;
        while let Some(c) = self.current_char {
            if c.is_whitespace() {
                if Self::is_line_terminator(c) {
                    saw_line_terminator = true;
                }
                self.advance();
            } else if c == '\\' && self.peek() == Some('u') {
                // Peek ahead to see if it's a whitespace Unicode escape
                let mut temp_input = self.input.clone();
                let mut hex = String::new();
                for _ in 0..4 {
                    if let Some(h) = temp_input.next() { hex.push(h); }
                }
                if let Ok(code) = u32::from_str_radix(&hex, 16) {
                    if let Some(ch) = std::char::from_u32(code) {
                        if ch.is_whitespace() {
                            self.advance(); // \
                            self.advance(); // u
                            for _ in 0..4 { self.advance(); }
                            if Self::is_line_terminator(ch) { saw_line_terminator = true; }
                            continue;
                        }
                    }
                }
                break; // Not a whitespace escape, stop skipping
            }
            else if c == '/' {
                match self.peek() {
                    Some('/') => {
                        self.advance();
                        self.advance();
                        while let Some(nc) = self.current_char {
                            if Self::is_line_terminator(nc) {
                                saw_line_terminator = true;
                                break;
                            }
                            self.advance();
                        }
                    }
                    Some('*') => {
                        self.advance();
                        self.advance();
                        while let Some(nc) = self.current_char {
                            if Self::is_line_terminator(nc) {
                                saw_line_terminator = true;
                            }
                            if nc == '*' && self.peek() == Some('/') {
                                self.advance();
                                self.advance();
                                break;
                            }
                            self.advance();
                        }
                    }
                    _ => break,
                }
            } else { break; }
        }
        saw_line_terminator
    }

    pub fn next_token(&mut self) -> Token {
        if self.template_depth > 0 && self.template_expr_brace_depth == 0 && matches!(self.last_token, Some(Token::RBrace)) {
            let tok = self.next_template_middle();
            self.last_token = Some(tok.clone());
            return tok;
        }
        let tok = self.internal_next_token();
        self.last_token = Some(tok.clone()); tok
    }

    fn is_id_start(c: char) -> bool {
        c.is_alphabetic() || c == '_' || c == '$'
    }

    fn is_id_continue(c: char) -> bool {
        c.is_alphanumeric() || c == '_' || c == '$'
    }

    fn internal_next_token(&mut self) -> Token {
        self.line_terminator_before_current_token = self.skip_whitespace();
        let c = match self.current_char { Some(c) => c, None => return Token::Eof };
        
        if Self::is_id_start(c) || c == '\\' {
            let mut id = String::new();
            let mut had_escape = false;
            
            while let Some(nc) = self.current_char {
                if Self::is_id_continue(nc) {
                    id.push(nc);
                    self.advance();
                } else if nc == '\\' && self.peek() == Some('u') {
                    // Peek ahead to see if it's a valid ID char
                    let mut temp_input = self.input.clone();
                    let mut hex = String::new();
                    let is_brace = temp_input.clone().next() == Some('{');
                    if is_brace {
                        temp_input.next(); // {
                        while let Some(h) = temp_input.next() {
                            if h == '}' { break; }
                            hex.push(h);
                        }
                    } else {
                        for _ in 0..4 {
                            if let Some(h) = temp_input.next() { hex.push(h); }
                        }
                    }
                    
                    if let Ok(code) = u32::from_str_radix(&hex, 16) {
                        if let Some(ch) = std::char::from_u32(code) {
                            if (id.is_empty() && Self::is_id_start(ch)) || (!id.is_empty() && Self::is_id_continue(ch)) {
                                id.push(ch);
                                had_escape = true;
                                self.advance(); // \
                                self.advance(); // u
                                if is_brace {
                                    self.advance(); // {
                                    while self.current_char != Some('}') && self.current_char.is_some() {
                                        self.advance();
                                    }
                                    self.advance(); // }
                                } else {
                                    for _ in 0..4 { self.advance(); }
                                }
                                continue;
                            }
                        }
                    }
                    break;
                } else { break; }
            }

            if id.is_empty() && !had_escape {
                if self.current_char == Some('\\') {
                    // Lone backslash, not an identifier
                    self.advance();
                    return self.internal_next_token();
                }
            }

            if id.is_empty() && !had_escape {
                return self.internal_next_token();
            }

            if had_escape {
                return Token::Identifier(id);
            }
            return match id.as_str() {
                "let"=>Token::Let, "const"=>Token::Const, "var"=>Token::Var, "if"=>Token::If, "else"=>Token::Else, "while"=>Token::While, "do"=>Token::Do, "for"=>Token::For, "break"=>Token::Break, "continue"=>Token::Continue, "function"=>Token::Function, "return"=>Token::Return, "new"=>Token::New, "this"=>Token::This, "super"=>Token::Super, "switch"=>Token::Switch, "case"=>Token::Case, "default"=>Token::Default, "try"=>Token::Try, "catch"=>Token::Catch, "finally"=>Token::Finally, "throw"=>Token::Throw, "with"=>Token::With, "typeof"=>Token::Typeof, "void"=>Token::Void, "class"=>Token::Class, "async"=>Token::Async, "await"=>Token::Await, "yield"=>Token::Yield, "delete"=>Token::Delete, "extends"=>Token::Extends, "static"=>Token::Static, "instanceof"=>Token::Instanceof, "in"=>Token::In, "import"=>Token::Import, "export"=>Token::Export, _=>Token::Identifier(id)
            };
        }

        if c.is_ascii_digit() || (c == '.' && self.peek().is_some_and(|ch| ch.is_ascii_digit())) {
            if c == '0' {
                if let Some(radix_mark) = self.peek() {
                    let radix = match radix_mark {
                        'x' | 'X' => Some(16u32),
                        'b' | 'B' => Some(2u32),
                        'o' | 'O' => Some(8u32),
                        _ => None,
                    };
                    if let Some(radix) = radix {
                        self.advance(); // 0
                        self.advance(); // radix marker
                        let mut digits = String::new();
                        while let Some(nc) = self.current_char {
                            let is_valid = match radix {
                                16 => nc.is_ascii_hexdigit(),
                                8 => matches!(nc, '0'..='7'),
                                2 => matches!(nc, '0' | '1'),
                                _ => false,
                            };
                            if is_valid {
                                digits.push(nc);
                                self.advance();
                            } else {
                                break;
                            }
                        }
                        if self.current_char == Some('n') {
                            self.advance();
                            let prefix = match radix {
                                16 => "0x",
                                8 => "0o",
                                2 => "0b",
                                _ => "",
                            };
                            return Token::BigInt(format!("{}{}", prefix, digits));
                        }
                        if digits.is_empty() {
                            return Token::Number(0.0);
                        }
                        let parsed = u128::from_str_radix(&digits, radix).unwrap_or(0);
                        return Token::Number(parsed as f64);
                    }
                }
            }
            let mut num = String::new();
            let mut has_dot = false;
            while let Some(nc) = self.current_char {
                if nc.is_ascii_digit() {
                    num.push(nc);
                    self.advance();
                } else if nc == '.' && !has_dot {
                    // Check if this is the start of an ellipsis ...
                    if self.peek() == Some('.') && self.peek2() == Some('.') {
                        break;
                    }
                    has_dot = true;
                    num.push(nc);
                    self.advance();
                } else if nc == 'e' || nc == 'E' {
                    num.push(nc); self.advance();
                    if let Some(sign) = self.current_char {
                        if sign == '+' || sign == '-' { num.push(sign); self.advance(); }
                    }
                    while let Some(exp_digit) = self.current_char {
                        if exp_digit.is_ascii_digit() { num.push(exp_digit); self.advance(); }
                        else { break; }
                    }
                }
                else if nc == 'n' && c != '.' && !num.contains('.') {
                    self.advance();
                    return Token::BigInt(num);
                }
                else { break; }
            }
            return Token::Number(num.parse().unwrap_or(0.0));
        }

        if c == '"' || c == '\'' {
            let q = c; self.advance(); let mut s = String::new();
            while let Some(nc) = self.current_char {
                if nc == q { self.advance(); break; }
                if nc == '\\' {
                    self.advance();
                    if let Some(esc) = self.current_char {
                        match esc {
                            'n' => s.push('\n'),
                            'r' => s.push('\r'),
                            't' => s.push('\t'),
                            'u' => {
                                self.advance(); // u
                                if self.current_char == Some('{') {
                                    self.advance(); // {
                                    let mut hex = String::new();
                                    while let Some(h) = self.current_char {
                                        if h == '}' { self.advance(); break; }
                                        hex.push(h); self.advance();
                                    }
                                    if let Ok(code) = u32::from_str_radix(&hex, 16) {
                                        if let Some(ch) = std::char::from_u32(code) { s.push(ch); }
                                    }
                                } else {
                                    let mut hex = String::new();
                                    for _ in 0..4 {
                                        if let Some(h) = self.current_char { hex.push(h); self.advance(); }
                                    }
                                    if let Ok(code) = u32::from_str_radix(&hex, 16) {
                                        if let Some(ch) = std::char::from_u32(code) { s.push(ch); }
                                    }
                                }
                                continue;
                            }
                            _ => s.push(esc),
                        }
                    }
                }
                else { s.push(nc); }
                self.advance();
            }
            return Token::String(s);
        }

        if c == '`' { return self.lex_template(); }

        if c == '/' {
            let can_be_regex = match self.last_token {
                None | Some(Token::Semicolon) | Some(Token::LBrace) | Some(Token::LParen) | Some(Token::Comma) | Some(Token::Assign) | Some(Token::Return) | Some(Token::Colon) | Some(Token::Arrow) | Some(Token::Question) | Some(Token::In) | Some(Token::Instanceof) => true,
                _ => false,
            };
            if can_be_regex { return self.lex_regex(); }
        }

        self.advance();
        match c {
            '+'=>if self.current_char==Some('+'){self.advance();Token::PlusPlus}else if self.current_char==Some('='){self.advance();Token::PlusAssign}else{Token::Plus},
            '-'=>if self.current_char==Some('-'){self.advance();Token::MinusMinus}else if self.current_char==Some('='){self.advance();Token::MinusAssign}else{Token::Minus},
            '*'=>if self.current_char==Some('*'){self.advance(); if self.current_char==Some('='){self.advance();Token::ExpAssign}else{Token::Exp}} else if self.current_char==Some('='){self.advance();Token::StarAssign}else{Token::Star},
            '/'=>if self.current_char==Some('='){self.advance();Token::SlashAssign}else{Token::Slash},
            '%'=>if self.current_char==Some('='){self.advance();Token::PercentAssign}else{Token::Percent},
            '='=>if self.current_char==Some('='){self.advance();if self.current_char==Some('='){self.advance();Token::StrictEq}else{Token::Eq}}else if self.current_char==Some('>'){self.advance();Token::Arrow}else{Token::Assign},
            '!'=>if self.current_char==Some('='){self.advance();if self.current_char==Some('='){self.advance();Token::StrictNotEq}else{Token::NotEq}}else{Token::Not},
            '<'=>if self.current_char==Some('<'){self.advance();if self.current_char==Some('='){self.advance();Token::LShiftAssign}else{Token::LShift}}else if self.current_char==Some('='){self.advance();Token::Lte}else{Token::Lt},
            '>'=>if self.current_char==Some('>') {self.advance(); if self.current_char==Some('>') {self.advance(); if self.current_char==Some('='){self.advance();Token::URShiftAssign}else{Token::URShift}} else if self.current_char==Some('='){self.advance();Token::RShiftAssign}else{Token::RShift}} else if self.current_char==Some('='){self.advance();Token::Gte}else{Token::Gt},
            '&'=>if self.current_char==Some('&'){self.advance();Token::And}else if self.current_char==Some('='){self.advance();Token::BitAndAssign}else{Token::BitAnd},
            '|'=>if self.current_char==Some('|'){self.advance();Token::Or}else if self.current_char==Some('='){self.advance();Token::BitOrAssign}else{Token::BitOr},
            '^'=>if self.current_char==Some('='){self.advance();Token::BitXorAssign}else{Token::BitXor},
            '~'=>Token::BitNot, '?'=>if self.current_char==Some('?'){self.advance();Token::Coalesce}else{Token::Question},
            '#'=>{
                let mut id = String::new();
                while let Some(nc) = self.current_char {
                    if nc.is_alphanumeric() || nc == '_' || nc == '$' {
                        id.push(nc);
                        self.advance();
                    } else { break; }
                }
                Token::PrivateIdentifier(id)
            },
            '('=>Token::LParen, ')'=>Token::RParen,
            '{'=>{
                if self.template_depth > 0 {
                    self.template_expr_brace_depth += 1;
                }
                Token::LBrace
            },
            '}'=>{
                if self.template_depth > 0 && self.template_expr_brace_depth > 0 {
                    self.template_expr_brace_depth -= 1;
                }
                Token::RBrace
            },
            '['=>Token::LBracket, ']'=>Token::RBracket,
            '.'=>if self.current_char==Some('.') && self.peek()==Some('.'){self.advance();self.advance();Token::Ellipsis}else{Token::Dot},
            ':'=>Token::Colon, ','=>Token::Comma, ';'=>Token::Semicolon,
            _ => Token::Eof,
        }
    }

    fn lex_template(&mut self) -> Token {
        self.advance(); // consume `
        let mut s = String::new();
        while let Some(nc) = self.current_char {
            if nc == '\\' {
                s.push('\\');
                self.advance();
                if let Some(esc) = self.current_char {
                    s.push(esc);
                    self.advance();
                }
                continue;
            }
            if nc == '`' { self.advance(); return Token::TemplateNoSubstitution(s); }
            if nc == '$' && self.peek() == Some('{') {
                self.advance();
                self.advance();
                self.template_depth += 1;
                self.template_expr_brace_depth = 1;
                return Token::TemplateHead(s);
            }
            s.push(nc); self.advance();
        }
        Token::Eof
    }

    pub fn next_template_middle(&mut self) -> Token {
        if self.current_char == Some('}') { self.advance(); }
        let mut s = String::new();
        while let Some(nc) = self.current_char {
            if nc == '\\' {
                s.push('\\');
                self.advance();
                if let Some(esc) = self.current_char {
                    s.push(esc);
                    self.advance();
                }
                continue;
            }
            if nc == '`' { self.advance(); self.template_depth -= 1; return Token::TemplateTail(s); }
            if nc == '$' && self.peek() == Some('{') {
                self.advance();
                self.advance();
                self.template_expr_brace_depth = 1;
                return Token::TemplateMiddle(s);
            }
            s.push(nc); self.advance();
        }
        Token::Eof
    }

    fn lex_regex(&mut self) -> Token {
        self.advance(); let mut p = String::new(); let mut esc = false;
        while let Some(nc) = self.current_char {
            if esc { p.push(nc); esc = false; } else if nc == '\\' { p.push(nc); esc = true; } else if nc == '/' { self.advance(); break; } else { p.push(nc); }
            self.advance();
        }
        let mut f = String::new(); while let Some(nc) = self.current_char { if nc.is_alphabetic() { f.push(nc); self.advance(); } else { break; } }
        Token::RegExp(p, f)
    }
}
