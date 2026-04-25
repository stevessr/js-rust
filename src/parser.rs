use crate::lexer::{Lexer, Token};
use crate::ast::*;
use std::collections::HashSet;

#[derive(Debug, Clone)]
pub struct Parser<'a> {
    pub lexer: Lexer<'a>,
    pub current_token: Token,
    pub peek_token: Token,
    pub current_token_preceded_by_line_terminator: bool,
    pub peek_token_preceded_by_line_terminator: bool,
    pub strict_mode: bool,
    pub in_async: bool,
    pub in_generator: bool,
    pub in_function: bool,
}

impl<'a> Parser<'a> {
    pub fn new(mut lexer: Lexer<'a>) -> Self {
        let current_token = lexer.next_token();
        let current_token_preceded_by_line_terminator = lexer.line_terminator_before_current_token;
        let peek_token = lexer.next_token();
        let peek_token_preceded_by_line_terminator = lexer.line_terminator_before_current_token;
        Parser {
            lexer,
            current_token,
            peek_token,
            current_token_preceded_by_line_terminator,
            peek_token_preceded_by_line_terminator,
            strict_mode: false,
            in_async: false,
            in_generator: false,
            in_function: false,
        }
    }

    pub fn with_strict_mode(mut self, strict: bool) -> Self {
        self.strict_mode = strict;
        self
    }

    pub fn next_token(&mut self) {
        self.current_token = self.peek_token.clone();
        self.current_token_preceded_by_line_terminator = self.peek_token_preceded_by_line_terminator;
        self.peek_token = self.lexer.next_token();
        self.peek_token_preceded_by_line_terminator = self.lexer.line_terminator_before_current_token;
    }

    pub fn expect(&mut self, expected: Token) -> Result<(), String> {
        if self.current_token == expected { self.next_token(); Ok(()) }
        else {
            let msg = format!("SyntaxError: Expected {:?}, got {:?} (peek: {:?})", expected, self.current_token, self.peek_token);
            // eprintln!("{}", msg);
            Err(msg)
        }
    }

    fn is_lexical_declaration_start(&self) -> bool {
        match &self.current_token {
            Token::Const => true,
            Token::Let => {
                if matches!(&self.peek_token, Token::LBracket) {
                    return true;
                }
                if self.peek_token_preceded_by_line_terminator {
                    return false;
                }
                matches!(&self.peek_token, Token::Identifier(_) | Token::LBrace)
            }
            _ => false,
        }
    }

    fn is_import_defer_call_start(&self) -> bool {
        if self.peek_token != Token::Dot {
            return false;
        }
        let mut trial = self.clone();
        trial.next_token();
        if trial.current_token != Token::Dot {
            return false;
        }
        trial.next_token();
        matches!(&trial.current_token, Token::Identifier(name) if name == "defer")
            && trial.peek_token == Token::LParen
    }

    fn is_import_callee_expr(expr: &Expression) -> bool {
        match expr {
            Expression::Identifier(name) => name == "import",
            Expression::MemberExpression { object, property, computed } => {
                !*computed
                    && matches!(object.as_ref(), Expression::Identifier(name) if name == "import")
                    && matches!(property.as_ref(), Expression::StringLiteral(name) if name == "defer")
            }
            _ => false,
        }
    }

    fn is_import_call_expr(expr: &Expression) -> bool {
        match expr {
            Expression::CallExpression { callee, .. } => Self::is_import_callee_expr(callee.as_ref()),
            _ => false,
        }
    }

    fn is_valid_update_target(expr: &Expression) -> bool {
        matches!(expr, Expression::Identifier(_) | Expression::MemberExpression { .. })
            && !Self::is_import_call_expr(expr)
            && !Self::is_import_callee_expr(expr)
    }

    fn is_labelled_function(statement: &Statement) -> bool {
        match statement {
            Statement::FunctionDeclaration { .. } => true,
            Statement::LabeledStatement { body, .. } => Self::is_labelled_function(body.as_ref()),
            _ => false,
        }
    }

    fn ensure_valid_single_statement_context(
        &self,
        statement: &Statement,
        allow_sloppy_function: bool,
    ) -> Result<(), String> {
        match statement {
            Statement::ClassDeclaration { .. } => {
                Err("SyntaxError: Lexical declaration cannot appear in a single-statement context".to_string())
            }
            Statement::VariableDeclaration { token_kind, .. }
                if matches!(token_kind, Token::Let | Token::Const) =>
            {
                Err("SyntaxError: Lexical declaration cannot appear in a single-statement context".to_string())
            }
            Statement::FunctionDeclaration { is_async, .. } => {
                if allow_sloppy_function && !*is_async && !self.strict_mode {
                    Ok(())
                } else if allow_sloppy_function {
                    Err("SyntaxError: In strict mode code, functions can only be declared at top level or inside a block.".to_string())
                } else {
                    Err("SyntaxError: Function declaration not allowed in statement position".to_string())
                }
            }
            Statement::LabeledStatement { body, .. } => {
                if allow_sloppy_function && Self::is_labelled_function(statement) {
                    Err("SyntaxError: Function declaration not allowed in statement position".to_string())
                } else {
                    self.ensure_valid_single_statement_context(body.as_ref(), allow_sloppy_function)
                }
            }
            _ => Ok(()),
        }
    }

    fn parse_iteration_statement_body(&mut self) -> Result<Box<Statement>, String> {
        let body = Box::new(self.parse_statement()?);
        self.ensure_valid_single_statement_context(body.as_ref(), false)?;
        Ok(body)
    }

    pub fn parse_program(&mut self) -> Result<Vec<Statement>, String> {
        let mut statements = Vec::new();
        while self.current_token != Token::Eof { statements.push(self.parse_statement()?); }
        Ok(statements)
    }

    fn parse_statement(&mut self) -> Result<Statement, String> {
        if matches!(&self.current_token, Token::Identifier(_)) && self.peek_token == Token::Colon {
            return self.parse_labeled_statement();
        }

        match self.current_token {
            Token::Semicolon => { self.next_token(); Ok(Statement::EmptyStatement) }
            Token::Var => self.parse_variable_declaration(true, true),
            Token::Let | Token::Const => {
                if self.is_lexical_declaration_start() {
                    self.parse_variable_declaration(true, true)
                } else {
                    self.parse_expression_statement()
                }
            }
            Token::Class => self.parse_class_declaration(),
            Token::If => self.parse_if_statement(),
            Token::While => self.parse_while_statement(),
            Token::Do => self.parse_do_while_statement(),
            Token::For => {
                if self.peek_token == Token::Await {
                    self.parse_for_await_of_statement()
                } else {
                    self.parse_for_statement()
                }
            }
            Token::Switch => self.parse_switch_statement(),
            Token::Break => self.parse_break_statement(),
            Token::Continue => self.parse_continue_statement(),
            Token::Throw => self.parse_throw_statement(),
            Token::With => {
                if self.strict_mode {
                    return Err("SyntaxError: 'with' statements are not allowed in strict mode".to_string());
                }
                self.next_token(); self.expect(Token::LParen)?;
                let object = self.parse_expression(0, true)?;
                self.expect(Token::RParen)?;
                let body = self.parse_statement()?;
                Ok(Statement::WithStatement { object, body: Box::new(body) })
            }
            Token::Import => {
                if self.peek_token == Token::LParen || self.is_import_defer_call_start() {
                    self.parse_expression_statement()
                } else {
                    self.parse_import_declaration()
                }
            }
            Token::Export => self.parse_export_declaration(),
            Token::Try => self.parse_try_statement(),
            Token::Return => self.parse_return_statement(),
            Token::Function => self.parse_function_declaration(),
            Token::Async => {
                if !self.peek_token_preceded_by_line_terminator && self.peek_token == Token::Function {
                    self.parse_function_declaration()
                } else {
                    self.parse_expression_statement()
                }
            }
            Token::LBrace => self.parse_block_statement(),
            _ => self.parse_expression_statement(),
        }
    }

    fn parse_labeled_statement(&mut self) -> Result<Statement, String> {
        let label = if let Token::Identifier(ref name) = self.current_token {
            name.clone()
        } else {
            return Err("SyntaxError: Label identifier expected".to_string());
        };
        self.next_token();
        self.expect(Token::Colon)?;
        let body = Box::new(self.parse_statement()?);
        Ok(Statement::LabeledStatement { label, body })
    }

    fn parse_break_statement(&mut self) -> Result<Statement, String> {
        self.next_token();
        let label = if self.current_token_preceded_by_line_terminator {
            None
        } else if let Token::Identifier(ref name) = self.current_token {
            let label = Some(name.clone());
            self.next_token();
            label
        } else {
            None
        };
        if self.current_token == Token::Semicolon {
            self.next_token();
        }
        Ok(Statement::BreakStatement { label })
    }

    fn parse_continue_statement(&mut self) -> Result<Statement, String> {
        self.next_token();
        let label = if self.current_token_preceded_by_line_terminator {
            None
        } else if let Token::Identifier(ref name) = self.current_token {
            let label = Some(name.clone());
            self.next_token();
            label
        } else {
            None
        };
        if self.current_token == Token::Semicolon {
            self.next_token();
        }
        Ok(Statement::ContinueStatement { label })
    }

    fn parse_class_declaration(&mut self) -> Result<Statement, String> {
        self.next_token();
        let id = if let Token::Identifier(ref name) = self.current_token { name.clone() } else { return Err("SyntaxError: Class name".to_string()); };
        self.next_token();
        let mut super_class = None;
        if self.current_token == Token::Extends { self.next_token(); super_class = Some(Box::new(self.parse_expression(14, true)?)); }
        let body = self.parse_class_body()?;
        Ok(Statement::ClassDeclaration { id, super_class, body })
    }
    fn parse_class_body(&mut self) -> Result<Vec<ClassElement>, String> {
        self.expect(Token::LBrace)?;
        let mut body = Vec::new();
        while self.current_token != Token::RBrace && self.current_token != Token::Eof {
            if self.current_token == Token::Semicolon {
                self.next_token();
                continue;
            }

            let mut is_static = false;
            if self.current_token == Token::Static {
                let mut trial = self.clone();
                trial.next_token();
                if trial.current_token != Token::LParen {
                    is_static = true;
                    self.next_token();
                }
            }
            
            let mut is_async = false;
            if self.current_token == Token::Async {
                let mut trial = self.clone();
                trial.next_token();
                if !matches!(trial.current_token, Token::Colon | Token::LParen | Token::Comma | Token::RBrace) {
                    self.next_token();
                    is_async = true;
                }
            }
            let is_generator = if self.current_token == Token::Star { self.next_token(); true } else { false };

            let kind = match &self.current_token {
                Token::Identifier(s) if s == "get" && !is_async && !is_generator => {
                    let mut trial = self.clone();
                    trial.next_token();
                    if trial.current_token != Token::LParen {
                        self.next_token(); ClassElementKind::Get
                    } else {
                        ClassElementKind::Method
                    }
                },
                Token::Identifier(s) if s == "set" && !is_async && !is_generator => {
                    let mut trial = self.clone();
                    trial.next_token();
                    if trial.current_token != Token::LParen {
                        self.next_token(); ClassElementKind::Set
                    } else {
                        ClassElementKind::Method
                    }
                },
                _ => ClassElementKind::Method,
            };
            
            let key = self.parse_object_property_key(true)?;
            
            let (actual_kind, value) = if self.current_token == Token::LParen {
                let actual_kind = if let Expression::StringLiteral(ref s) = key { if s == "constructor" { ClassElementKind::Constructor } else { kind } } else { kind };
                let (params, rest, body_stmts) = self.parse_function_params_and_body(is_async, is_generator)?;
                let value = Expression::FunctionExpression { name: None, parameters: params, rest_parameter: rest, body: body_stmts, is_async, is_generator };
                (actual_kind, value)
            } else {
                let value = if self.current_token == Token::Assign {
                    self.next_token();
                    self.parse_expression(2, true)?
                } else {
                    Expression::UndefinedLiteral
                };
                if self.current_token == Token::Semicolon {
                    self.next_token();
                }
                (ClassElementKind::Field, value)
            };
            
            body.push(ClassElement { key, value, kind: actual_kind, is_static });
        }
        self.expect(Token::RBrace)?; Ok(body)
    }

    fn parse_binding_pattern(&mut self, allow_in: bool) -> Result<BindingPattern, String> {
        match &self.current_token {
            Token::Identifier(id) => {
                let name = id.clone();
                self.next_token();
                Ok(BindingPattern::Identifier(name))
            }
            Token::Await => {
                self.next_token();
                Ok(BindingPattern::Identifier("await".to_string()))
            }
            Token::Yield => {
                self.next_token();
                Ok(BindingPattern::Identifier("yield".to_string()))
            }
            Token::LBrace => {
                self.next_token();
                let mut properties = Vec::new();
                let mut rest = None;
                while self.current_token != Token::RBrace && self.current_token != Token::Eof {
                    if self.current_token == Token::Ellipsis {
                        self.next_token();
                        rest = Some(Box::new(self.parse_binding_pattern(allow_in)?));
                        break;
                    }

                    let key = self.parse_object_property_key(allow_in)?;

                    let pattern = if self.current_token == Token::Colon {
                        self.next_token();
                        self.parse_binding_pattern(allow_in)?
                    } else if let Expression::StringLiteral(ref s) = key {
                        BindingPattern::Identifier(s.clone())
                    } else {
                        return Err("SyntaxError: Expected colon or identifier".to_string());
                    };

                    let mut default_value = None;
                    if self.current_token == Token::Assign {
                        self.next_token();
                        default_value = Some(self.parse_expression(1, allow_in)?);
                    }

                    properties.push(ObjectBindingElement { key, pattern, default_value });

                    if self.current_token == Token::Comma { self.next_token(); } else { break; }
                }
                self.expect(Token::RBrace)?;
                Ok(BindingPattern::ObjectPattern { properties, rest })
            }
            Token::LBracket => {
                self.next_token();
                let mut elements = Vec::new();
                let mut rest = None;
                while self.current_token != Token::RBracket && self.current_token != Token::Eof {
                    if self.current_token == Token::Comma {
                        elements.push(None);
                        self.next_token();
                        continue;
                    }
                    if self.current_token == Token::Ellipsis {
                        self.next_token();
                        rest = Some(Box::new(self.parse_binding_pattern(allow_in)?));
                        break;
                    }
                    let mut pattern = self.parse_binding_pattern(allow_in)?;
                    let mut default_value = None;
                    if self.current_token == Token::Assign {
                        self.next_token();
                        default_value = Some(self.parse_expression(1, allow_in)?);
                    }
                    elements.push(Some(ArrayBindingElement { pattern, default_value }));
                    if self.current_token == Token::Comma { self.next_token(); } else { break; }
                }
                self.expect(Token::RBracket)?;
                Ok(BindingPattern::ArrayPattern { elements, rest })
            }
            _ => Err(format!("SyntaxError: Unexpected token in binding pattern {:?}", self.current_token)),
        }
    }
    fn parse_variable_declaration(&mut self, consume_semi: bool, allow_in: bool) -> Result<Statement, String> {
        let token_kind = self.current_token.clone();
        let is_const = self.current_token == Token::Const; 
        self.next_token();
        let mut declarations = Vec::new();
        loop {
            let pattern = self.parse_binding_pattern(allow_in)?;
            let mut init = None;
            if self.current_token == Token::Assign { self.next_token(); init = Some(self.parse_expression(1, allow_in)?); }
            declarations.push((pattern, init));
            if self.current_token == Token::Comma { self.next_token(); if matches!(self.current_token, Token::Semicolon | Token::RParen | Token::RBrace | Token::RBracket) { break; } } else { break; }
        }
        if consume_semi && self.current_token == Token::Semicolon { self.next_token(); }
        Ok(Statement::VariableDeclaration { declarations, is_const, token_kind })
    }

    fn parse_if_statement(&mut self) -> Result<Statement, String> {
        self.next_token(); self.expect(Token::LParen)?;
        let cond = self.parse_expression(0, true)?; self.expect(Token::RParen)?;
        let cons = Box::new(self.parse_statement()?);
        self.ensure_valid_single_statement_context(cons.as_ref(), true)?;

        let mut alt = None;
        if self.current_token == Token::Else {
            self.next_token();
            let alt_stmt = Box::new(self.parse_statement()?);
            self.ensure_valid_single_statement_context(alt_stmt.as_ref(), true)?;
            alt = Some(alt_stmt);
        }
        Ok(Statement::IfStatement { condition: cond, consequence: cons, alternative: alt })
    }

    fn parse_while_statement(&mut self) -> Result<Statement, String> {
        self.next_token(); self.expect(Token::LParen)?;
        let cond = self.parse_expression(0, true)?; self.expect(Token::RParen)?;
        let body = self.parse_iteration_statement_body()?;
        Ok(Statement::WhileStatement { condition: cond, body })
    }

    fn parse_do_while_statement(&mut self) -> Result<Statement, String> {
        self.next_token(); let body = self.parse_iteration_statement_body()?;
        self.expect(Token::While)?; self.expect(Token::LParen)?;
        let cond = self.parse_expression(0, true)?; self.expect(Token::RParen)?;
        if self.current_token == Token::Semicolon { self.next_token(); }
        Ok(Statement::DoWhileStatement { body, condition: cond })
    }

    fn parse_for_await_of_statement(&mut self) -> Result<Statement, String> {
        self.next_token(); // for
        self.expect(Token::Await)?;
        self.expect(Token::LParen)?;
        let init = if matches!(self.current_token, Token::Var | Token::Let | Token::Const) { self.parse_variable_declaration(false, false)? }
        else { self.parse_expression_statement_no_semi(false)? };

        if matches!(&self.current_token, Token::Identifier(id) if id == "of") {
            self.next_token(); let right = self.parse_expression(0, true)?; self.expect(Token::RParen)?;
            let body = Box::new(self.parse_statement()?);
            return Ok(Statement::ForAwaitOfStatement { left: Box::new(init), right, body });
        }
        Err("SyntaxError: 'of' expected in 'for await' loop".into())
    }

    fn parse_for_statement(&mut self) -> Result<Statement, String> {
        self.next_token(); self.expect(Token::LParen)?;
        let mut init = None;
        if self.current_token != Token::Semicolon {
            if matches!(self.current_token, Token::Var | Token::Let | Token::Const) { init = Some(self.parse_variable_declaration(false, false)?); }
            else { init = Some(self.parse_expression_statement_no_semi(false)?); }
        }
        if self.current_token == Token::In {
            self.next_token(); let right = self.parse_expression(0, true)?; self.expect(Token::RParen)?;
            let body = Box::new(self.parse_statement()?);
            return Ok(Statement::ForInStatement { left: Box::new(init.unwrap()), right, body });
        }
        if matches!(&self.current_token, Token::Identifier(id) if id == "of") {
            self.next_token(); let right = self.parse_expression(0, true)?; self.expect(Token::RParen)?;
            let body = Box::new(self.parse_statement()?);
            return Ok(Statement::ForOfStatement { left: Box::new(init.unwrap()), right, body });
        }
        self.expect(Token::Semicolon)?;
        let test = if self.current_token != Token::Semicolon { Some(self.parse_expression(0, true)?) } else { None };
        self.expect(Token::Semicolon)?;
        let update = if self.current_token != Token::RParen { Some(self.parse_expression(0, true)?) } else { None };
        self.expect(Token::RParen)?;
        let body = Box::new(self.parse_statement()?);
        Ok(Statement::ForStatement { init: init.map(Box::new), test, update, body })
    }

    fn parse_expression_statement_no_semi(&mut self, allow_in: bool) -> Result<Statement, String> {
        let expr = self.parse_expression(0, allow_in)?; Ok(Statement::ExpressionStatement(expr))
    }

    fn parse_switch_statement(&mut self) -> Result<Statement, String> {
        self.next_token(); self.expect(Token::LParen)?;
        let disc = self.parse_expression(0, true)?; self.expect(Token::RParen)?;
        self.expect(Token::LBrace)?;
        let mut cases = Vec::new();
        while self.current_token != Token::RBrace && self.current_token != Token::Eof {
            let test = if self.current_token == Token::Case { self.next_token(); let e = self.parse_expression(0, true)?; self.expect(Token::Colon)?; Some(e) }
            else if self.current_token == Token::Default { self.next_token(); self.expect(Token::Colon)?; None }
            else { return Err("SyntaxError".to_string()); };
            let mut body = Vec::new();
            while !matches!(self.current_token, Token::Case | Token::Default | Token::RBrace | Token::Eof) { body.push(self.parse_statement()?); }
            cases.push((test, body));
        }
        self.expect(Token::RBrace)?; Ok(Statement::SwitchStatement { discriminant: disc, cases })
    }

    fn parse_try_statement(&mut self) -> Result<Statement, String> {
        self.next_token(); let block = if let Statement::Block(s) = self.parse_block_statement()? { s } else { unreachable!() };
        let mut handler = None;
        if self.current_token == Token::Catch {
            self.next_token(); let mut catch_name = "error".to_string();
            if self.current_token == Token::LParen {
                self.next_token(); if let Token::Identifier(ref id) = self.current_token { catch_name = id.clone(); self.next_token(); } self.expect(Token::RParen)?;
            }
            if let Statement::Block(s) = self.parse_block_statement()? { handler = Some((catch_name, s)); }
        }
        let mut finalizer = None;
        if self.current_token == Token::Finally { self.next_token(); if let Statement::Block(s) = self.parse_block_statement()? { finalizer = Some(s); } }
        Ok(Statement::TryStatement { block, handler, finalizer })
    }

    fn parse_throw_statement(&mut self) -> Result<Statement, String> {
        self.next_token();
        if self.current_token_preceded_by_line_terminator {
            return Err("SyntaxError: Illegal newline after throw".to_string());
        }
        let e = self.parse_expression(0, true)?;
        if self.current_token == Token::Semicolon { self.next_token(); }
        Ok(Statement::ThrowStatement(e))
    }

    fn parse_return_statement(&mut self) -> Result<Statement, String> {
        if !self.in_function {
            return Err("SyntaxError: return statement outside of function".to_string());
        }
        self.next_token();
        let val = if self.current_token_preceded_by_line_terminator
            || matches!(self.current_token, Token::Semicolon | Token::RParen | Token::RBrace | Token::Eof) {
            None
        }
        else {
            let e = self.parse_expression(0, true)?;
            if self.current_token == Token::Semicolon { self.next_token(); }
            Some(e)
        };
        Ok(Statement::ReturnStatement(val))
    }

    fn parse_block_statement(&mut self) -> Result<Statement, String> {
        self.expect(Token::LBrace)?;
        let mut stmts = Vec::new();
        while self.current_token != Token::RBrace && self.current_token != Token::Eof { stmts.push(self.parse_statement()?); }
        self.expect(Token::RBrace)?; Ok(Statement::Block(stmts))
    }

    fn parse_expression_statement(&mut self) -> Result<Statement, String> {
        let e = self.parse_expression(0, true)?; if self.current_token == Token::Semicolon { self.next_token(); } Ok(Statement::ExpressionStatement(e))
    }

    fn parse_expression(&mut self, prec: u8, allow_in: bool) -> Result<Expression, String> {
        let mut left = self.parse_prefix(allow_in)?;
        while !matches!(self.current_token, Token::Semicolon | Token::Eof | Token::RParen | Token::RBrace | Token::RBracket | Token::Colon) && prec < self.current_precedence() {
            if !allow_in && self.current_token == Token::In { break; }
            left = self.parse_infix(left, allow_in)?;
        }
        Ok(left)
    }

    fn is_reserved_word_in_strict_mode(id: &str) -> bool {
        matches!(id, "implements" | "interface" | "let" | "package" | "private" | "protected" | "public" | "static" | "yield")
    }

    fn parse_prefix(&mut self, allow_in: bool) -> Result<Expression, String> {
        match &self.current_token {
            Token::Identifier(id) => {
                if self.strict_mode && Self::is_reserved_word_in_strict_mode(id) {
                    return Err(format!("SyntaxError: '{}' is a reserved word in strict mode", id));
                }
                if id == "import" && (self.peek_token == Token::LParen || self.peek_token == Token::Dot) {
                    return Err("SyntaxError: import keyword must not contain escape sequences".to_string());
                }
                if self.peek_token == Token::Arrow { let name = id.clone(); self.next_token(); self.next_token(); return Ok(Expression::ArrowFunctionExpression { parameters: vec![BindingPattern::Identifier(name)], rest_parameter: None, body: Box::new(self.parse_arrow_body(false)?), is_async: false }); }
                let expr = match id.as_str() { "true" => Expression::BooleanLiteral(true), "false" => Expression::BooleanLiteral(false), "null" => Expression::NullLiteral, "undefined" => Expression::UndefinedLiteral, _ => Expression::Identifier(id.clone()) };
                self.next_token(); Ok(expr)
            }
            Token::PrivateIdentifier(id) => {
                let expr = Expression::PrivateIdentifier(id.clone());
                self.next_token();
                Ok(expr)
            }
            Token::Let => {
                if self.strict_mode {
                    return Err("SyntaxError: 'let' is a reserved word in strict mode".to_string());
                }
                self.next_token();
                Ok(Expression::Identifier("let".to_string()))
            }
            Token::Number(n) => { let e = Expression::NumberLiteral(*n); self.next_token(); Ok(e) }
            Token::BigInt(s) => { let e = Expression::BigIntLiteral(s.clone()); self.next_token(); Ok(e) }
            Token::String(s) => { let e = Expression::StringLiteral(s.clone()); self.next_token(); Ok(e) }

            Token::TemplateNoSubstitution(s) => { let val = s.clone(); self.next_token(); Ok(Expression::TemplateLiteral { quasis: vec![val], expressions: vec![] }) }
            Token::TemplateHead(s) => { let val = s.clone(); self.parse_template_literal(val, allow_in) }
            Token::RegExp(p, f) => { let e = Expression::RegExpLiteral { pattern: p.clone(), flags: f.clone() }; self.next_token(); Ok(e) }
            Token::This => { self.next_token(); Ok(Expression::ThisExpression) }
            Token::Super => { self.next_token(); Ok(Expression::Super) }
            Token::Import => {
                if self.peek_token == Token::LParen || self.is_import_defer_call_start() {
                    self.next_token();
                    Ok(Expression::Identifier("import".to_string()))
                } else {
                    Err("SyntaxError: import declarations are only valid at module top level".to_string())
                }
            }
            Token::New => self.parse_new_expression(allow_in),
            Token::Function => self.parse_function_expression(allow_in),
            Token::Async => self.parse_async_prefix_expression(allow_in),
            Token::Class => self.parse_class_expression(allow_in),
            Token::Yield => {
                if !self.in_generator {
                    self.next_token();
                    return Ok(Expression::Identifier("yield".to_string()));
                }
                if self.strict_mode
                    && matches!(
                        self.peek_token,
                        Token::RParen | Token::Comma | Token::Semicolon | Token::RBracket | Token::RBrace
                    )
                {
                    return Err("SyntaxError: yield is not valid as an IdentifierReference in strict mode".to_string());
                }
                self.next_token();
                let mut delegate = false;
                if self.current_token == Token::Star && !self.current_token_preceded_by_line_terminator {
                    delegate = true;
                    self.next_token();
                }
                let argument = if self.current_token_preceded_by_line_terminator
                    || matches!(self.current_token, Token::Semicolon | Token::RParen | Token::RBrace | Token::RBracket | Token::Colon | Token::Comma | Token::Eof) {
                    None
                } else {
                    Some(Box::new(self.parse_expression(1, allow_in)?))
                };
                Ok(Expression::YieldExpression { argument, delegate })
            }
            Token::Await => {
                if !self.in_async {
                    self.next_token();
                    return Ok(Expression::Identifier("await".to_string()));
                }
                self.next_token();
                let argument = self.parse_expression(12, allow_in)?;
                Ok(Expression::AwaitExpression(Box::new(argument)))
            }
            Token::LBrace => self.parse_object_literal(allow_in),
            Token::LBracket => self.parse_array_literal(allow_in),
            Token::LParen => {
                let mut trial_parser = self.clone();
                trial_parser.next_token(); // consume (

                let mut is_arrow = false;
                if trial_parser.current_token == Token::RParen {
                    if trial_parser.peek_token == Token::Arrow {
                        is_arrow = true;
                    }
                } else {
                    loop {
                        if trial_parser.current_token == Token::Ellipsis {
                            trial_parser.next_token();
                            if let Ok(_) = trial_parser.parse_binding_pattern(true) {
                                if trial_parser.current_token == Token::RParen && trial_parser.peek_token == Token::Arrow {
                                    is_arrow = true;
                                }
                            }
                            break;
                        }
                        if let Err(_) = trial_parser.parse_binding_pattern(true) {
                            break;
                        }
                        if trial_parser.current_token == Token::Assign {
                            trial_parser.next_token();
                            if let Err(_) = trial_parser.parse_expression(1, true) {
                                break;
                            }
                        }
                        if trial_parser.current_token == Token::RParen {
                            if trial_parser.peek_token == Token::Arrow {
                                is_arrow = true;
                            }
                            break;
                        }
                        if trial_parser.current_token == Token::Comma {
                            trial_parser.next_token();
                        } else {
                            break;
                        }
                    }
                }

                if is_arrow {
                    self.next_token(); // (
                    let mut parameters = Vec::new();
                    let mut rest_parameter = None;
                    if self.current_token != Token::RParen {
                        loop {
                            if self.current_token == Token::Ellipsis {
                                self.next_token();
                                rest_parameter = Some(self.parse_binding_pattern(true)?);
                                break;
                            }
                            let mut pattern = self.parse_binding_pattern(true)?;
                            if self.current_token == Token::Assign {
                                self.next_token();
                                let right = self.parse_expression(1, true)?;
                                pattern = BindingPattern::AssignmentPattern {
                                    left: Box::new(pattern),
                                    right: Box::new(right),
                                };
                            }
                            parameters.push(pattern);
                            if self.current_token == Token::Comma {
                                self.next_token();
                                if self.current_token == Token::RParen {
                                    break;
                                }
                            } else {
                                break;
                            }
                        }
                    }
                    self.expect(Token::RParen)?;
                    self.expect(Token::Arrow)?;
                    let body = self.parse_arrow_body(false)?;
                    Ok(Expression::ArrowFunctionExpression {
                        parameters,
                        rest_parameter,
                        body: Box::new(body),
                        is_async: false,
                    })
                } else {
                    self.next_token();
                    let e = self.parse_expression(0, true)?;
                    self.expect(Token::RParen)?;
                    Ok(Expression::ParenthesizedExpression(Box::new(e)))
                }
            }
            Token::Not | Token::Minus | Token::Plus | Token::BitNot => {
                let op = match self.current_token { Token::Not => UnaryOperator::Not, Token::Minus => UnaryOperator::Minus, Token::Plus => UnaryOperator::Plus, _ => UnaryOperator::BitwiseNot };
                self.next_token(); let arg = self.parse_expression(13, allow_in)?; Ok(Expression::UnaryExpression { operator: op, argument: Box::new(arg) })
            }
            Token::PlusPlus | Token::MinusMinus => {
                let op = match self.current_token { Token::PlusPlus => UpdateOperator::Increment, _ => UpdateOperator::Decrement };
                self.next_token();
                let arg = self.parse_expression(14, allow_in)?;
                if !Self::is_valid_update_target(&arg) {
                    return Err("SyntaxError: Invalid update target".to_string());
                }
                Ok(Expression::UpdateExpression { operator: op, argument: Box::new(arg), prefix: true })
            }
            Token::Typeof => { self.next_token(); let arg = self.parse_expression(13, allow_in)?; Ok(Expression::UnaryExpression { operator: UnaryOperator::Typeof, argument: Box::new(arg) }) }
            Token::Void => { self.next_token(); let arg = self.parse_expression(13, allow_in)?; Ok(Expression::UnaryExpression { operator: UnaryOperator::Void, argument: Box::new(arg) }) }
            Token::Delete => {
                self.next_token();
                let arg = self.parse_expression(13, allow_in)?;
                if self.strict_mode {
                    if matches!(arg, Expression::Identifier(_)) {
                        return Err("SyntaxError: delete on identifier is not allowed in strict mode".to_string());
                    }
                }
                Ok(Expression::UnaryExpression { operator: UnaryOperator::Delete, argument: Box::new(arg) })
            }
            _ => Err(format!("SyntaxError: Unexpected prefix {:?}, peek {:?}", self.current_token, self.peek_token)),
        }
    }

    fn parse_template_literal(&mut self, first: String, allow_in: bool) -> Result<Expression, String> {
        let mut quasis = vec![first];
        let mut exprs = Vec::new();
        self.next_token();
        loop {
            exprs.push(self.parse_expression(0, allow_in)?);
            if self.current_token != Token::RBrace {
                return Err("SyntaxError: Template expression must end with `}`".to_string());
            }
            self.next_token();
            match &self.current_token {
                Token::TemplateMiddle(s) => {
                    quasis.push(s.clone());
                    self.next_token();
                }
                Token::TemplateTail(s) => {
                    quasis.push(s.clone());
                    self.next_token();
                    break;
                }
                _ => {
                    return Err("SyntaxError: Template".into());
                }
            }
        }
        Ok(Expression::TemplateLiteral { quasis, expressions: exprs })
    }

    fn parse_async_prefix_expression(&mut self, allow_in: bool) -> Result<Expression, String> {
        if self.peek_token == Token::Function && !self.peek_token_preceded_by_line_terminator {
            return self.parse_function_expression(allow_in);
        }

        if self.peek_token_preceded_by_line_terminator {
            self.next_token();
            return Ok(Expression::Identifier("async".to_string()));
        }

        if matches!(self.peek_token, Token::Identifier(_)) {
            let mut trial = self.clone();
            trial.next_token();
            if trial.peek_token == Token::Arrow {
                self.next_token();
                let parameter = self.parse_binding_pattern(true)?;
                self.expect(Token::Arrow)?;
                let body = self.parse_arrow_body(true)?;
                return Ok(Expression::ArrowFunctionExpression {
                    parameters: vec![parameter],
                    rest_parameter: None,
                    body: Box::new(body),
                    is_async: true,
                });
            }
        }

        if self.peek_token == Token::LParen {
            let mut trial = self.clone();
            trial.next_token();
            trial.next_token();

            let mut is_arrow = false;
            if trial.current_token == Token::RParen {
                if trial.peek_token == Token::Arrow {
                    is_arrow = true;
                }
            } else {
                loop {
                    if trial.current_token == Token::Ellipsis {
                        trial.next_token();
                        if trial.parse_binding_pattern(true).is_ok() {
                            if trial.current_token == Token::RParen && trial.peek_token == Token::Arrow {
                                is_arrow = true;
                            }
                        }
                        break;
                    }
                    if trial.parse_binding_pattern(true).is_err() {
                        break;
                    }
                    if trial.current_token == Token::Assign {
                        trial.next_token();
                        if trial.parse_expression(1, true).is_err() {
                            break;
                        }
                    }
                    if trial.current_token == Token::RParen {
                        if trial.peek_token == Token::Arrow {
                            is_arrow = true;
                        }
                        break;
                    }
                    if trial.current_token == Token::Comma {
                        trial.next_token();
                    } else {
                        break;
                    }
                }
            }

            if is_arrow {
                self.next_token();
                self.expect(Token::LParen)?;
                let mut parameters = Vec::new();
                let mut rest_parameter = None;
                if self.current_token != Token::RParen {
                    loop {
                        if self.current_token == Token::Ellipsis {
                            self.next_token();
                            rest_parameter = Some(self.parse_binding_pattern(true)?);
                            break;
                        }
                        let mut pattern = self.parse_binding_pattern(true)?;
                        if self.current_token == Token::Assign {
                            self.next_token();
                            let right = self.parse_expression(1, true)?;
                            pattern = BindingPattern::AssignmentPattern {
                                left: Box::new(pattern),
                                right: Box::new(right),
                            };
                        }
                        parameters.push(pattern);
                        if self.current_token == Token::Comma {
                            self.next_token();
                            if self.current_token == Token::RParen {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                }
                self.expect(Token::RParen)?;
                self.expect(Token::Arrow)?;
                let body = self.parse_arrow_body(true)?;
                return Ok(Expression::ArrowFunctionExpression {
                    parameters,
                    rest_parameter,
                    body: Box::new(body),
                    is_async: true,
                });
            }
        }

        self.next_token();
        Ok(Expression::Identifier("async".to_string()))
    }

    fn parse_arrow_body(&mut self, is_async: bool) -> Result<ArrowFunctionBody, String> {
        let old_async = self.in_async;
        let old_func = self.in_function;
        self.in_async = is_async;
        self.in_function = true;
        
        let res = if self.current_token == Token::LBrace {
            if let Statement::Block(s) = self.parse_block_statement()? {
                Ok(ArrowFunctionBody::Block(s))
            } else {
                unreachable!()
            }
        } else {
            Ok(ArrowFunctionBody::Expression(self.parse_expression(1, true)?))
        };
        
        self.in_async = old_async;
        self.in_function = old_func;
        res
    }

    fn parse_infix(&mut self, left: Expression, allow_in: bool) -> Result<Expression, String> {
        let prec = self.current_precedence();
        match self.current_token.clone() {
            Token::Comma => { self.next_token(); let right = self.parse_expression(prec, allow_in)?; let mut exprs = match left { Expression::SequenceExpression { expressions } => expressions, _ => vec![left] }; exprs.push(right); Ok(Expression::SequenceExpression { expressions: exprs }) }
            Token::LParen => self.parse_call_expression(left, allow_in),
            Token::PlusPlus | Token::MinusMinus => {
                if !Self::is_valid_update_target(&left) {
                    return Err("SyntaxError: Invalid update target".to_string());
                }
                let op = match self.current_token { Token::PlusPlus => UpdateOperator::Increment, _ => UpdateOperator::Decrement };
                self.next_token();
                Ok(Expression::UpdateExpression { operator: op, argument: Box::new(left), prefix: false })
            }
            Token::TemplateNoSubstitution(s) => {
                let tpl = Expression::TemplateLiteral { quasis: vec![s.clone()], expressions: vec![] };
                self.next_token();
                Ok(Expression::CallExpression { callee: Box::new(left), arguments: vec![tpl] })
            }
            Token::TemplateHead(s) => {
                let tpl = self.parse_template_literal(s.clone(), allow_in)?;
                Ok(Expression::CallExpression { callee: Box::new(left), arguments: vec![tpl] })
            }
            Token::Dot => {
                self.next_token();
                let prop = match &self.current_token {
                    Token::Identifier(id) => Expression::StringLiteral(id.clone()),
                    Token::PrivateIdentifier(id) => Expression::PrivateIdentifier(id.clone()),
                    Token::Static | Token::Class | Token::Function | Token::Async | Token::Catch | Token::While | Token::Do | Token::If | Token::Else | Token::For | Token::Let | Token::Const | Token::Var | Token::Return | Token::Yield | Token::Await | Token::New | Token::This | Token::Throw | Token::Try | Token::Finally | Token::Break | Token::Continue | Token::Switch | Token::Case | Token::Default | Token::Extends | Token::Super | Token::With | Token::Typeof | Token::Void | Token::Delete | Token::Instanceof | Token::In | Token::Import | Token::Export => {
                        let name = format!("{:?}", self.current_token).to_lowercase();
                        Expression::StringLiteral(name)
                    }
                    _ => return Err("SyntaxError: dot".into())
                };
                self.next_token(); Ok(Expression::MemberExpression { object: Box::new(left), property: Box::new(prop), computed: false })
            }
            Token::LBracket => { self.next_token(); let prop = self.parse_expression(0, true)?; self.expect(Token::RBracket)?; Ok(Expression::MemberExpression { object: Box::new(left), property: Box::new(prop), computed: true }) }
            Token::Assign | Token::PlusAssign | Token::MinusAssign | Token::StarAssign | Token::ExpAssign | Token::SlashAssign | Token::PercentAssign | Token::BitAndAssign | Token::BitOrAssign | Token::BitXorAssign | Token::LShiftAssign | Token::RShiftAssign | Token::URShiftAssign => {
                let tok = self.current_token.clone(); self.next_token(); let right = self.parse_expression(prec - 1, allow_in)?;
                let is_identifier_or_member = matches!(left, Expression::Identifier(_) | Expression::MemberExpression { .. })
                    && !Self::is_import_call_expr(&left)
                    && !Self::is_import_callee_expr(&left);
                let is_destructuring = matches!(left, Expression::ObjectLiteral { .. } | Expression::ArrayLiteral { .. });
                
                if tok == Token::Assign && is_destructuring {
                    return Ok(Expression::AssignmentExpression { left: Box::new(left), right: Box::new(right) });
                }

                if !is_identifier_or_member {
                    return Err("SyntaxError: Invalid assignment target".to_string());
                }

                if self.strict_mode {
                    if let Expression::Identifier(ref name) = left {
                        if name == "eval" || name == "arguments" {
                            return Err(format!("SyntaxError: Cannot assign to '{}' in strict mode", name));
                        }
                    }
                }
                
                let op = match tok {
                    Token::PlusAssign => Some(BinaryOperator::Add),
                    Token::MinusAssign => Some(BinaryOperator::Subtract),
                    Token::StarAssign => Some(BinaryOperator::Multiply),
                    Token::ExpAssign => Some(BinaryOperator::Exponentiate),
                    Token::SlashAssign => Some(BinaryOperator::Divide),
                    Token::PercentAssign => Some(BinaryOperator::Modulo),
                    Token::BitAndAssign => Some(BinaryOperator::BitwiseAnd),
                    Token::BitOrAssign => Some(BinaryOperator::BitwiseOr),
                    Token::BitXorAssign => Some(BinaryOperator::BitwiseXor),
                    Token::LShiftAssign => Some(BinaryOperator::LeftShift),
                    Token::RShiftAssign => Some(BinaryOperator::RightShift),
                    Token::URShiftAssign => Some(BinaryOperator::UnsignedRightShift),
                    _ => None,
                };
                let final_r = if let Some(bin_op) = op {
                    Expression::BinaryExpression { operator: bin_op, left: Box::new(left.clone()), right: Box::new(right) }
                } else {
                    right
                };
                Ok(Expression::AssignmentExpression { left: Box::new(left), right: Box::new(final_r) })
            }
            Token::Question => { self.next_token(); let cons = self.parse_expression(0, true)?; self.expect(Token::Colon)?; let alt = self.parse_expression(0, true)?; Ok(Expression::ConditionalExpression { test: Box::new(left), consequent: Box::new(cons), alternate: Box::new(alt) }) }
            _ => {
                let op = match self.current_token {
                    Token::Plus => BinaryOperator::Add, Token::Minus => BinaryOperator::Subtract, Token::Star => BinaryOperator::Multiply, Token::Exp => BinaryOperator::Exponentiate, Token::Slash => BinaryOperator::Divide, Token::Percent => BinaryOperator::Modulo,
                    Token::Eq => BinaryOperator::Equals, Token::StrictEq => BinaryOperator::StrictEquals, Token::NotEq => BinaryOperator::NotEquals, Token::StrictNotEq => BinaryOperator::StrictNotEquals,
                    Token::Lt => BinaryOperator::LessThan, Token::Gt => BinaryOperator::GreaterThan, Token::Lte => BinaryOperator::LessThanOrEqual, Token::Gte => BinaryOperator::GreaterThanOrEqual,
                    Token::And => BinaryOperator::LogicalAnd, Token::Or => BinaryOperator::LogicalOr, Token::Coalesce => BinaryOperator::NullishCoalescing,
                    Token::BitAnd => BinaryOperator::BitwiseAnd, Token::BitOr => BinaryOperator::BitwiseOr, Token::BitXor => BinaryOperator::BitwiseXor,
                    Token::LShift => BinaryOperator::LeftShift, Token::RShift => BinaryOperator::RightShift, Token::URShift => BinaryOperator::UnsignedRightShift,
                    Token::Instanceof => BinaryOperator::Instanceof,
                    Token::In => {
                        if !allow_in { return Ok(left); }
                        BinaryOperator::In
                    },
                    _ => return Ok(left),
                };
                self.next_token();
                if matches!(op, BinaryOperator::Exponentiate)
                    && matches!(left, Expression::UnaryExpression { .. })
                {
                    return Err("SyntaxError: Unary expression cannot be used as exponentiation base".to_string());
                }
                let right = if matches!(op, BinaryOperator::Exponentiate) {
                    self.parse_expression(prec - 1, allow_in)?
                } else {
                    self.parse_expression(prec, allow_in)?
                };
                Ok(Expression::BinaryExpression { operator: op, left: Box::new(left), right: Box::new(right) })
            }
        }
    }

    fn parse_call_expression(&mut self, callee: Expression, _allow_in: bool) -> Result<Expression, String> {
        let callee_is_import = Self::is_import_callee_expr(&callee);
        let callee_is_import_defer = matches!(
            &callee,
            Expression::MemberExpression { object, property, computed }
                if !*computed
                    && matches!(object.as_ref(), Expression::Identifier(name) if name == "import")
                    && matches!(property.as_ref(), Expression::StringLiteral(name) if name == "defer")
        );
        self.next_token();
        let mut args = Vec::new();
        if self.current_token != Token::RParen {
            loop {
                if self.current_token == Token::Ellipsis {
                    if callee_is_import {
                        return Err("SyntaxError: ImportCall does not allow spread arguments".to_string());
                    }
                    self.next_token();
                    args.push(Expression::SpreadElement { argument: Box::new(self.parse_expression(1, true)?) });
                } else {
                    args.push(self.parse_expression(1, true)?);
                }
                if self.current_token == Token::Comma { self.next_token(); if self.current_token == Token::RParen { break; } } else { break; }
            }
        }
        self.expect(Token::RParen)?;
        if callee_is_import {
            if callee_is_import_defer {
                if args.len() != 1 {
                    return Err("SyntaxError: import.defer() expects exactly one argument".to_string());
                }
            } else if !(1..=2).contains(&args.len()) {
                return Err("SyntaxError: import() expects one or two arguments".to_string());
            }
        }
        Ok(Expression::CallExpression { callee: Box::new(callee), arguments: args })
    }

    fn parse_new_expression(&mut self, _allow_in: bool) -> Result<Expression, String> {
        self.next_token();
        let parenthesized_target = self.current_token == Token::LParen;
        if self.current_token == Token::Dot {
            self.next_token();
            match &self.current_token {
                Token::Identifier(name) if name == "target" => {
                    self.next_token();
                    return Ok(Expression::MemberExpression {
                        object: Box::new(Expression::Identifier("new".to_string())),
                        property: Box::new(Expression::StringLiteral("target".to_string())),
                        computed: false,
                    });
                }
                _ => return Err("SyntaxError: Expected new.target".to_string()),
            }
        }
        let callee = self.parse_expression(15, true)?;
        if !parenthesized_target && (Self::is_import_call_expr(&callee) || Self::is_import_callee_expr(&callee)) {
            return Err("SyntaxError: ImportCall cannot be used with `new`".to_string());
        }
        let mut args = Vec::new();
        if self.current_token == Token::LParen {
            self.next_token();
            if self.current_token != Token::RParen { loop { args.push(self.parse_expression(1, true)?); if self.current_token == Token::Comma { self.next_token(); if self.current_token == Token::RParen { break; } } else { break; } } }
            self.expect(Token::RParen)?;
        }
        Ok(Expression::NewExpression { callee: Box::new(callee), arguments: args })
    }

    fn parse_function_expression(&mut self, _allow_in: bool) -> Result<Expression, String> {
        let is_async = if self.current_token == Token::Async { self.next_token(); true } else { false };
        if self.current_token == Token::Function { self.next_token(); }
        let is_generator = if self.current_token == Token::Star { self.next_token(); true } else { false };
        let mut name = None;
        match &self.current_token {
            Token::Identifier(id) => { name = Some(id.clone()); self.next_token(); }
            Token::Await => { name = Some("await".to_string()); self.next_token(); }
            Token::Yield => { name = Some("yield".to_string()); self.next_token(); }
            _ => {}
        }
        let (params, rest, body) = self.parse_function_params_and_body(is_async, is_generator)?; 
        Ok(Expression::FunctionExpression { name, parameters: params, rest_parameter: rest, body, is_async, is_generator })
    }

    fn parse_function_declaration(&mut self) -> Result<Statement, String> {
        let is_async = if self.current_token == Token::Async { self.next_token(); true } else { false };
        if self.current_token == Token::Function { self.next_token(); }
        let is_generator = if self.current_token == Token::Star { self.next_token(); true } else { false };
        let name = match &self.current_token {
            Token::Identifier(id) => id.clone(),
            Token::Await => "await".to_string(),
            Token::Yield => "yield".to_string(),
            _ => return Err("SyntaxError: Function name".into()),
        };
        self.next_token();
        let (params, rest, body) = self.parse_function_params_and_body(is_async, is_generator)?;
        Ok(Statement::FunctionDeclaration { name, parameters: params, rest_parameter: rest, body, is_async, is_generator })
    }
    fn parse_function_params_and_body(&mut self, is_async: bool, is_generator: bool) -> Result<(Vec<BindingPattern>, Option<BindingPattern>, Vec<Statement>), String> {
        let old_async = self.in_async;
        let old_gen = self.in_generator;
        let old_func = self.in_function;
        self.in_async = is_async;
        self.in_generator = is_generator;
        self.in_function = true;
        
        self.expect(Token::LParen)?;
        let mut params = Vec::new();
        let mut rest = None;
        if self.current_token != Token::RParen {
            loop {
                if self.current_token == Token::Ellipsis {
                    self.next_token();
                    rest = Some(self.parse_binding_pattern(true)?);
                    break;
                }
                let mut pattern = self.parse_binding_pattern(true)?;
                if self.current_token == Token::Assign {
                    self.next_token();
                    let right = self.parse_expression(1, true)?;
                    pattern = BindingPattern::AssignmentPattern {
                        left: Box::new(pattern),
                        right: Box::new(right),
                    };
                }
                params.push(pattern);
                if self.current_token == Token::Comma {
                    self.next_token();
                    if self.current_token == Token::RParen {
                        break;
                    }
                } else {
                    break;
                }
            }
        }
        self.expect(Token::RParen)?;
        let block_res = self.parse_block_statement();
        
        self.in_async = old_async;
        self.in_generator = old_gen;
        self.in_function = old_func;
        
        if let Statement::Block(s) = block_res? {
            let is_simple = rest.is_none() && params.iter().all(|p| matches!(p, BindingPattern::Identifier(_)));
            let mut names = Vec::new();
            for param in &params {
                Self::collect_bound_names_from_pattern(param, &mut names);
            }
            if let Some(rest_pattern) = &rest {
                Self::collect_bound_names_from_pattern(rest_pattern, &mut names);
            }
            let mut seen = HashSet::new();
            let has_duplicates = names.iter().any(|name| !seen.insert(name.clone()));
            let has_use_strict = Self::contains_use_strict_directive(&s);

            if has_duplicates && (!is_simple || self.strict_mode) {
                return Err("SyntaxError: Duplicate parameter names are not allowed".to_string());
            }
            if has_use_strict && !is_simple {
                return Err("SyntaxError: Non-simple parameter list with use strict is not allowed".to_string());
            }
            Ok((params, rest, s))
        } else {
            unreachable!()
        }
    }

    fn collect_bound_names_from_pattern(pattern: &BindingPattern, names: &mut Vec<String>) {
        match pattern {
            BindingPattern::Identifier(name) => names.push(name.clone()),
            BindingPattern::AssignmentPattern { left, .. } => {
                Self::collect_bound_names_from_pattern(left, names);
            }
            BindingPattern::ArrayPattern { elements, rest } => {
                for element in elements.iter().flatten() {
                    Self::collect_bound_names_from_pattern(&element.pattern, names);
                }
                if let Some(rest_pattern) = rest {
                    Self::collect_bound_names_from_pattern(rest_pattern, names);
                }
            }
            BindingPattern::ObjectPattern { properties, rest } => {
                for property in properties {
                    Self::collect_bound_names_from_pattern(&property.pattern, names);
                }
                if let Some(rest_pattern) = rest {
                    Self::collect_bound_names_from_pattern(rest_pattern, names);
                }
            }
        }
    }

    fn contains_use_strict_directive(body: &[Statement]) -> bool {
        for statement in body {
            match statement {
                Statement::ExpressionStatement(Expression::StringLiteral(value)) => {
                    if value == "use strict" {
                        return true;
                    }
                }
                Statement::ExpressionStatement(_) => break,
                _ => break,
            }
        }
        false
    }
    fn parse_class_expression(&mut self, _allow_in: bool) -> Result<Expression, String> {
        self.next_token(); let mut id = None;
        if let Token::Identifier(ref name) = self.current_token { id = Some(name.clone()); self.next_token(); }
        let mut super_class = None;
        if self.current_token == Token::Extends { self.next_token(); super_class = Some(Box::new(self.parse_expression(14, true)?)); }
        let body = self.parse_class_body()?; Ok(Expression::ClassExpression { id, super_class, body })
    }

    fn parse_object_property_key(&mut self, allow_in: bool) -> Result<Expression, String> {
        if self.current_token == Token::LBracket {
            self.next_token();
            let e = self.parse_expression(1, allow_in)?;
            self.expect(Token::RBracket)?;
            return Ok(e);
        }

        let key = match &self.current_token {
            Token::Identifier(id) | Token::String(id) => Expression::StringLiteral(id.clone()),
            Token::PrivateIdentifier(id) => Expression::PrivateIdentifier(id.clone()),
            Token::Number(n) => Expression::NumberLiteral(*n),
            Token::Static | Token::Class | Token::Function | Token::Async | Token::Catch | Token::While | Token::Do | Token::If | Token::Else | Token::For | Token::Let | Token::Const | Token::Var | Token::Return | Token::Yield | Token::Await | Token::New | Token::This | Token::Throw | Token::Try | Token::Finally | Token::Break | Token::Continue | Token::Switch | Token::Case | Token::Default | Token::Extends | Token::Super | Token::With | Token::Typeof | Token::Void | Token::Delete | Token::Instanceof | Token::In | Token::Import | Token::Export => {
                let name = format!("{:?}", self.current_token).to_lowercase();
                Expression::StringLiteral(name)
            }
            _ => return Err(format!("SyntaxError: Key {:?}", self.current_token)),
        };
        self.next_token();
        Ok(key)
    }

    fn parse_object_literal(&mut self, allow_in: bool) -> Result<Expression, String> {
        self.next_token(); let mut props = Vec::new();
        while self.current_token != Token::RBrace && self.current_token != Token::Eof {
            if self.current_token == Token::Ellipsis {
                self.next_token();
                let expr = self.parse_expression(1, allow_in)?;
                props.push(ObjectLiteralElement::Spread(expr));
            } else {
                let is_accessor_prefix = matches!(&self.current_token, Token::Identifier(s) if s == "get" || s == "set");
                if is_accessor_prefix {
                    let mut trial = self.clone();
                    let is_setter = matches!(&trial.current_token, Token::Identifier(s) if s == "set");
                    trial.next_token();
                    if trial.parse_object_property_key(allow_in).is_ok() && trial.current_token == Token::LParen {
                        self.next_token();
                        let key = self.parse_object_property_key(allow_in)?;
                        let (params, rest, body_stmts) = self.parse_function_params_and_body(false, false)?;
                        if is_setter && params.len() != 1 {
                            return Err("SyntaxError: Setter must have exactly one parameter".into());
                        }
                        let value = Expression::FunctionExpression {
                            name: None,
                            parameters: params,
                            rest_parameter: rest,
                            body: body_stmts,
                            is_async: false,
                            is_generator: false,
                        };
                        props.push(ObjectLiteralElement::Property { key, value });
                        if self.current_token == Token::Comma { self.next_token(); } else { break; }
                        continue;
                    }
                }
                let mut is_async = false;
                if self.current_token == Token::Async {
                    let mut trial = self.clone();
                    trial.next_token();
                    if !matches!(trial.current_token, Token::Colon | Token::LParen | Token::Comma | Token::RBrace) {
                        self.next_token();
                        is_async = true;
                    }
                }
                let is_generator = if self.current_token == Token::Star {
                    self.next_token();
                    true
                } else {
                    false
                };
                let key = self.parse_object_property_key(allow_in)?;
                let value = if self.current_token == Token::Colon {
                    if is_async || is_generator {
                        return Err("SyntaxError: Invalid property".into());
                    }
                    self.next_token();
                    self.parse_expression(1, allow_in)?
                } else if self.current_token == Token::LParen {
                    let (params, rest, body_stmts) = self.parse_function_params_and_body(is_async, is_generator)?;
                    Expression::FunctionExpression { name: None, parameters: params, rest_parameter: rest, body: body_stmts, is_async, is_generator }
                } else if self.current_token == Token::Assign {
                    if is_async || is_generator {
                        return Err("SyntaxError: Invalid property".into());
                    }
                    self.next_token();
                    let value = self.parse_expression(1, allow_in)?;
                    props.push(ObjectLiteralElement::AssignmentProperty { key, value });
                    if self.current_token == Token::Comma { self.next_token(); } else { break; }
                    continue;
                } else {
                    if is_async || is_generator {
                        return Err("SyntaxError: Invalid shorthand".into());
                    }
                    if let Expression::StringLiteral(ref s) = key {
                        Expression::Identifier(s.clone())
                    } else {
                        return Err("SyntaxError: Shorthand".into());
                    }
                };
                props.push(ObjectLiteralElement::Property { key, value });
            }
            if self.current_token == Token::Comma { self.next_token(); } else { break; }
        }
        self.expect(Token::RBrace)?; Ok(Expression::ObjectLiteral { properties: props })
    }

    fn parse_array_literal(&mut self, allow_in: bool) -> Result<Expression, String> {
        self.next_token();
        let mut elements = Vec::new();
        while self.current_token != Token::RBracket && self.current_token != Token::Eof {
            if self.current_token == Token::Comma {
                elements.push(Expression::UndefinedLiteral);
                self.next_token();
            } else {
                if self.current_token == Token::Ellipsis {
                    self.next_token();
                    elements.push(Expression::SpreadElement { argument: Box::new(self.parse_expression(1, allow_in)?) });
                } else {
                    elements.push(self.parse_expression(1, allow_in)?);
                }
                if self.current_token == Token::Comma {
                    self.next_token();
                    if self.current_token == Token::RBracket {
                        break;
                    }
                } else {
                    break;
                }
            }
        }
        self.expect(Token::RBracket)?;
        Ok(Expression::ArrayLiteral { elements })
    }

    fn current_precedence(&self) -> u8 {
        match &self.current_token {
            Token::Comma => 1,
            Token::Assign | Token::PlusAssign | Token::MinusAssign | Token::StarAssign | Token::ExpAssign | Token::SlashAssign | Token::PercentAssign | Token::BitAndAssign | Token::BitOrAssign | Token::BitXorAssign | Token::LShiftAssign | Token::RShiftAssign | Token::URShiftAssign => 2,
            Token::Question => 3, Token::Or | Token::Coalesce => 4, Token::And => 5, Token::BitOr => 6, Token::BitXor => 7, Token::BitAnd => 8,
            Token::Eq | Token::StrictEq | Token::NotEq | Token::StrictNotEq | Token::Lt | Token::Gt | Token::Lte | Token::Gte | Token::Instanceof | Token::In => 9,
            Token::LShift | Token::RShift | Token::URShift => 10, Token::Plus | Token::Minus => 11, Token::Star | Token::Slash | Token::Percent => 12, Token::Exp => 13, 
            Token::LParen => 14,
            Token::Dot | Token::LBracket | Token::PlusPlus | Token::MinusMinus | Token::TemplateNoSubstitution(_) | Token::TemplateHead(_) => 15, 
            _ => 0,
        }
    }

    fn parse_import_declaration(&mut self) -> Result<Statement, String> {
        self.expect(Token::Import)?;
        let mut specifiers = Vec::new();

        if let Token::String(s) = &self.current_token {
            let source = s.clone();
            self.next_token();
            return Ok(Statement::ImportDeclaration { specifiers, source });
        }

        if let Token::Identifier(id) = &self.current_token {
            specifiers.push(ImportSpecifier::Default(id.clone()));
            self.next_token();
            if self.current_token == Token::Comma {
                self.next_token();
            }
        }

        if self.current_token == Token::Star {
            self.next_token();
            self.expect(Token::Identifier("as".to_string()))?;
            if let Token::Identifier(id) = &self.current_token {
                specifiers.push(ImportSpecifier::Namespace(id.clone()));
                self.next_token();
            }
        } else if self.current_token == Token::LBrace {
            self.next_token();
            while self.current_token != Token::RBrace {
                if matches!(self.current_token, Token::Identifier(_) | Token::Default) {
                    let imported = match &self.current_token {
                        Token::Identifier(id) => id.clone(),
                        Token::Default => "default".to_string(),
                        _ => unreachable!(),
                    };
                    self.next_token();
                    let local = if self.current_token == Token::Identifier("as".to_string()) {
                        self.next_token();
                        match &self.current_token {
                            Token::Identifier(id) => {
                                let s = id.clone();
                                self.next_token();
                                s
                            }
                            Token::Default => {
                                self.next_token();
                                "default".to_string()
                            }
                            _ => return Err("Expected identifier after as".to_string()),
                        }
                    } else {
                        imported.clone()
                    };
                    specifiers.push(ImportSpecifier::Named(local, imported));
                }
                if self.current_token == Token::Comma { self.next_token(); } else { break; }
            }
            self.expect(Token::RBrace)?;
        }

        self.expect(Token::Identifier("from".to_string()))?;
        if let Token::String(source) = &self.current_token {
            let s = source.clone(); self.next_token();
            Ok(Statement::ImportDeclaration { specifiers, source: s })
        } else {
            Err("Expected string literal for module source".to_string())
        }
    }

    fn parse_export_declaration(&mut self) -> Result<Statement, String> {
        self.expect(Token::Export)?;
        let mut is_default = false;
        if self.current_token == Token::Default {
            self.next_token();
            if self.current_token == Token::Class {
                return Ok(Statement::ExportDeclaration { 
                    declaration: Some(Box::new(self.parse_class_declaration()?)), 
                    specifiers: vec![], source: None, is_default: true 
                });
            }
            if matches!(self.current_token, Token::Function | Token::Async) {
                let func_expr = self.parse_function_expression(true)?;
                return Ok(Statement::ExportDeclaration { 
                    declaration: Some(Box::new(Statement::ExpressionStatement(func_expr))), 
                    specifiers: vec![], source: None, is_default: true 
                });
            }
            let expr = self.parse_expression(0, true)?;
            return Ok(Statement::ExportDeclaration { 
                declaration: Some(Box::new(Statement::ExpressionStatement(expr))), 
                specifiers: vec![], source: None, is_default: true 
            });
        }

        if self.current_token == Token::Var || self.current_token == Token::Let || self.current_token == Token::Const || self.current_token == Token::Class || matches!(self.current_token, Token::Function | Token::Async) {
            let decl = self.parse_statement()?;
            return Ok(Statement::ExportDeclaration { 
                declaration: Some(Box::new(decl)), 
                specifiers: vec![], source: None, is_default: false 
            });
        }

        let mut specifiers = Vec::new();
        let mut source = None;

        if self.current_token == Token::Star {
            self.next_token();
            let mut alias = None;
            if self.current_token == Token::Identifier("as".to_string()) {
                self.next_token();
                if let Token::Identifier(id) = &self.current_token {
                    alias = Some(id.clone()); self.next_token();
                }
            }
            specifiers.push(ExportSpecifier::All(alias));
        } else if self.current_token == Token::LBrace {
            self.next_token();
            while self.current_token != Token::RBrace {
                if matches!(self.current_token, Token::Identifier(_) | Token::Default) {
                    let local = match &self.current_token {
                        Token::Identifier(id) => id.clone(),
                        Token::Default => "default".to_string(),
                        _ => unreachable!(),
                    };
                    self.next_token();
                    let exported = if self.current_token == Token::Identifier("as".to_string()) {
                        self.next_token();
                        match &self.current_token {
                            Token::Identifier(id) => {
                                let s = id.clone();
                                self.next_token();
                                s
                            }
                            Token::Default => {
                                self.next_token();
                                "default".to_string()
                            }
                            _ => return Err("Expected identifier after as".to_string()),
                        }
                    } else {
                        local.clone()
                    };
                    specifiers.push(ExportSpecifier::Named(local, exported));
                }
                if self.current_token == Token::Comma { self.next_token(); } else { break; }
            }
            self.expect(Token::RBrace)?;
        }

        if self.current_token == Token::Identifier("from".to_string()) {
            self.next_token();
            if let Token::String(s) = &self.current_token {
                source = Some(s.clone()); self.next_token();
            }
        }

        Ok(Statement::ExportDeclaration { declaration: None, specifiers, source, is_default })
    }
}
