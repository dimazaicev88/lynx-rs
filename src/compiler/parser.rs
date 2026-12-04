use super::ast::{Expr, ExprKind, Statement, Type};
use super::error::CompileError;
use super::lexer::{Token, TokenKind};

pub(crate) struct Parser {
    tokens: Vec<Token>,
    position: usize,
}

impl Parser {
    pub(crate) fn new(tokens: Vec<Token>) -> Self {
        Self {
            tokens,
            position: 0,
        }
    }

    fn current(&self) -> &Token {
        &self.tokens[self.position]
    }

    fn at(&self, text: &str) -> bool {
        self.current().text == text
    }

    fn at_kind(&self, kind: TokenKind) -> bool {
        self.current().kind == kind
    }

    fn advance(&mut self) -> &Token {
        let position = self.position;
        if !self.at_kind(TokenKind::Eof) {
            self.position += 1;
        }
        &self.tokens[position]
    }

    fn consume(&mut self, text: &str) -> bool {
        if self.at(text) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn error_current(&self, message: impl Into<String>) -> CompileError {
        CompileError::new(message, self.current().line, self.current().column)
    }

    fn expect(&mut self, text: &str) -> Result<(), CompileError> {
        if self.consume(text) {
            Ok(())
        } else {
            Err(self.error_current(format!("expected `{text}`")))
        }
    }

    fn expect_identifier(&mut self) -> Result<Token, CompileError> {
        if self.at_kind(TokenKind::Ident) {
            Ok(self.advance().clone())
        } else {
            Err(self.error_current("expected identifier"))
        }
    }

    pub(crate) fn parse_program(&mut self) -> Result<Vec<Statement>, CompileError> {
        let mut statements = Vec::new();
        while self.consume(";") {}
        while !self.at_kind(TokenKind::Eof) {
            statements.push(self.parse_statement()?);
            while self.consume(";") {}
        }
        Ok(statements)
    }

    fn parse_statement(&mut self) -> Result<Statement, CompileError> {
        if self.at("if") {
            self.parse_if_statement()
        } else if self.at("for") {
            self.parse_for_statement()
        } else if self.at("break") || self.at("continue") {
            let keyword = self.advance().clone();
            self.finish_statement()?;
            let (line, column) = (keyword.line, keyword.column);
            if keyword.text == "break" {
                Ok(Statement::Break { line, column })
            } else {
                Ok(Statement::Continue { line, column })
            }
        } else if self.at("val") || self.at("var") {
            self.parse_declaration()
        } else if self.at("{") {
            self.parse_block()
        } else {
            let statement = self.parse_simple_statement()?;
            self.finish_statement()?;
            Ok(statement)
        }
    }

    fn parse_simple_statement(&mut self) -> Result<Statement, CompileError> {
        if self.at_kind(TokenKind::Ident)
            && self
                .tokens
                .get(self.position + 1)
                .is_some_and(|token| token.text == "=")
        {
            let name = self.advance().clone();
            self.advance();
            let value = self.parse_expression(0)?;
            Ok(Statement::Assignment {
                name: name.text,
                value,
                line: name.line,
                column: name.column,
            })
        } else {
            Ok(Statement::Expression(self.parse_expression(0)?))
        }
    }

    fn parse_for_statement(&mut self) -> Result<Statement, CompileError> {
        self.expect("for")?;
        if self.at("{") {
            return Ok(Statement::For {
                initializer: None,
                condition: None,
                post: None,
                body: self.parse_for_body()?,
            });
        }

        let initializer = if self.consume(";") {
            None
        } else if self.at("val") || self.at("var") {
            let declaration = self.parse_declaration_statement()?;
            self.expect(";")?;
            Some(Box::new(declaration))
        } else {
            let statement = self.parse_simple_statement()?;
            if self.consume(";") {
                Some(Box::new(statement))
            } else {
                let Statement::Expression(condition) = statement else {
                    return Err(self.error_current("expected `;` after for initializer"));
                };
                return Ok(Statement::For {
                    initializer: None,
                    condition: Some(condition),
                    post: None,
                    body: self.parse_for_body()?,
                });
            }
        };

        let condition = if self.consume(";") {
            None
        } else {
            let condition = self.parse_expression(0)?;
            self.expect(";")?;
            Some(condition)
        };
        let post = if self.at("{") {
            None
        } else {
            Some(Box::new(self.parse_simple_statement()?))
        };
        Ok(Statement::For {
            initializer,
            condition,
            post,
            body: self.parse_for_body()?,
        })
    }

    fn parse_for_body(&mut self) -> Result<Vec<Statement>, CompileError> {
        match self.parse_block()? {
            Statement::Block(statements) => Ok(statements),
            _ => unreachable!(),
        }
    }

    fn parse_if_statement(&mut self) -> Result<Statement, CompileError> {
        self.expect("if")?;
        let condition = self.parse_expression(0)?;
        let then_branch = match self.parse_block()? {
            Statement::Block(statements) => statements,
            _ => unreachable!(),
        };
        let else_branch = if self.consume("else") {
            if self.at("if") {
                Some(Box::new(self.parse_if_statement()?))
            } else {
                Some(Box::new(self.parse_block()?))
            }
        } else {
            None
        };
        Ok(Statement::If {
            condition,
            then_branch,
            else_branch,
        })
    }

    fn parse_block(&mut self) -> Result<Statement, CompileError> {
        self.expect("{")?;
        let mut statements = Vec::new();
        while self.consume(";") {}
        while !self.at("}") && !self.at_kind(TokenKind::Eof) {
            statements.push(self.parse_statement()?);
            while self.consume(";") {}
        }
        self.expect("}")?;
        Ok(Statement::Block(statements))
    }

    fn parse_declaration(&mut self) -> Result<Statement, CompileError> {
        let declaration = self.parse_declaration_statement()?;
        self.finish_statement()?;
        Ok(declaration)
    }

    fn parse_declaration_statement(&mut self) -> Result<Statement, CompileError> {
        let keyword = self.advance().clone();
        let mutable = keyword.text == "var";
        let name = self.expect_identifier()?;
        if is_reserved_word(&name.text) {
            return Err(CompileError::new(
                format!(
                    "reserved word `{}` cannot be used as a variable name",
                    name.text
                ),
                name.line,
                name.column,
            ));
        }
        let annotation = if self.consume(":") {
            Some(self.parse_type()?)
        } else {
            None
        };
        let initializer = if self.consume("=") {
            Some(self.parse_expression(0)?)
        } else {
            None
        };

        if !mutable && initializer.is_none() {
            return Err(CompileError::new(
                format!("val `{}` must have an initializer", name.text),
                keyword.line,
                keyword.column,
            ));
        }
        if mutable && annotation.is_none() && initializer.is_none() {
            return Err(CompileError::new(
                format!(
                    "var `{}` without an initializer must have a type annotation",
                    name.text
                ),
                keyword.line,
                keyword.column,
            ));
        }

        Ok(Statement::Declaration {
            name: name.text,
            mutable,
            annotation,
            initializer,
            line: keyword.line,
            column: keyword.column,
        })
    }

    fn finish_statement(&mut self) -> Result<(), CompileError> {
        if self.consume(";")
            || self.at("}")
            || self.at_kind(TokenKind::Eof)
            || self.current().newline_before
        {
            Ok(())
        } else {
            Err(self.error_current("expected `;` or a line break after statement"))
        }
    }

    fn parse_type(&mut self) -> Result<Type, CompileError> {
        let mut ty = if self.consume("[") {
            let element = self.parse_type()?;
            self.expect("]")?;
            Type::Array(Box::new(element))
        } else {
            let name = self.expect_identifier()?;
            match name.text.as_str() {
                "Number" => Type::Number,
                "String" => Type::String,
                "Boolean" => Type::Boolean,
                "Any" => Type::Any,
                "Unknown" => Type::Unknown,
                "Null" => Type::Null,
                "Array" => {
                    if self.consume("<") {
                        let element = self.parse_type()?;
                        self.expect(">")?;
                        Type::Array(Box::new(element))
                    } else {
                        Type::Array(Box::new(Type::Unknown))
                    }
                }
                _ => {
                    return Err(CompileError::new(
                        format!("unknown type `{}`", name.text),
                        name.line,
                        name.column,
                    ));
                }
            }
        };
        if self.consume("?") {
            ty = Type::Nullable(Box::new(ty));
        }
        Ok(ty)
    }

    fn parse_expression(&mut self, minimum_precedence: u8) -> Result<Expr, CompileError> {
        let mut left = self.parse_prefix()?;
        while let Some(precedence) = binary_precedence(&self.current().text) {
            if precedence < minimum_precedence {
                break;
            }
            let operator = self.advance().clone();
            let right = self.parse_expression(precedence + 1)?;
            let line = left.line;
            let column = left.column;
            left = Expr {
                kind: ExprKind::Binary {
                    left: Box::new(left),
                    operator: operator.text,
                    right: Box::new(right),
                },
                line,
                column,
            };
        }
        Ok(left)
    }

    fn parse_prefix(&mut self) -> Result<Expr, CompileError> {
        if self.at("+") || self.at("-") || self.at("!") {
            let operator = self.advance().clone();
            let value = self.parse_expression(7)?;
            return Ok(Expr {
                kind: ExprKind::Unary {
                    operator: operator.text,
                    value: Box::new(value),
                },
                line: operator.line,
                column: operator.column,
            });
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Result<Expr, CompileError> {
        let mut expression = self.parse_primary()?;
        loop {
            if self.consume("(") {
                let arguments = self.parse_arguments()?;
                let line = expression.line;
                let column = expression.column;
                expression = Expr {
                    kind: ExprKind::Call {
                        callee: Box::new(expression),
                        arguments,
                    },
                    line,
                    column,
                };
            } else if self.consume("[") {
                let index = self.parse_expression(0)?;
                self.expect("]")?;
                let line = expression.line;
                let column = expression.column;
                expression = Expr {
                    kind: ExprKind::Index {
                        target: Box::new(expression),
                        index: Box::new(index),
                    },
                    line,
                    column,
                };
            } else if self.consume(".") {
                let name = self.expect_identifier()?;
                let line = expression.line;
                let column = expression.column;
                expression = Expr {
                    kind: ExprKind::Property {
                        target: Box::new(expression),
                        name: name.text,
                    },
                    line,
                    column,
                };
            } else {
                break;
            }
        }
        Ok(expression)
    }

    fn parse_arguments(&mut self) -> Result<Vec<Expr>, CompileError> {
        let mut arguments = Vec::new();
        if self.consume(")") {
            return Ok(arguments);
        }
        loop {
            arguments.push(self.parse_expression(0)?);
            if self.consume(")") {
                break;
            }
            self.expect(",")?;
        }
        Ok(arguments)
    }

    fn parse_primary(&mut self) -> Result<Expr, CompileError> {
        let token = self.advance().clone();
        let kind = match token.kind {
            TokenKind::Number => ExprKind::Number(token.text),
            TokenKind::String => ExprKind::String(token.text),
            TokenKind::Ident => match token.text.as_str() {
                "true" => ExprKind::Boolean(true),
                "false" => ExprKind::Boolean(false),
                "null" => ExprKind::Null,
                "val" | "var" => {
                    return Err(CompileError::new(
                        format!("unexpected keyword `{}`", token.text),
                        token.line,
                        token.column,
                    ));
                }
                _ => ExprKind::Variable(token.text),
            },
            TokenKind::Symbol if token.text == "(" => {
                let expression = self.parse_expression(0)?;
                self.expect(")")?;
                return Ok(expression);
            }
            TokenKind::Symbol if token.text == "[" => {
                let mut elements = Vec::new();
                if !self.consume("]") {
                    loop {
                        elements.push(self.parse_expression(0)?);
                        if self.consume("]") {
                            break;
                        }
                        self.expect(",")?;
                    }
                }
                ExprKind::Array(elements)
            }
            TokenKind::Eof => {
                return Err(self.error_current("expected expression, found end of file"));
            }
            _ => {
                return Err(CompileError::new(
                    format!("expected expression, found `{}`", token.text),
                    token.line,
                    token.column,
                ));
            }
        };
        Ok(Expr {
            kind,
            line: token.line,
            column: token.column,
        })
    }
}

fn is_reserved_word(name: &str) -> bool {
    matches!(
        name,
        "as" | "async"
            | "await"
            | "break"
            | "case"
            | "catch"
            | "class"
            | "const"
            | "continue"
            | "contract"
            | "default"
            | "delete"
            | "do"
            | "else"
            | "enum"
            | "export"
            | "extends"
            | "fallthrough"
            | "false"
            | "for"
            | "fun"
            | "function"
            | "if"
            | "impl"
            | "implements"
            | "import"
            | "in"
            | "instanceof"
            | "interface"
            | "is"
            | "let"
            | "match"
            | "new"
            | "null"
            | "of"
            | "package"
            | "private"
            | "protected"
            | "public"
            | "raise"
            | "return"
            | "static"
            | "super"
            | "switch"
            | "this"
            | "throws"
            | "true"
            | "try"
            | "type"
            | "typeof"
            | "val"
            | "var"
            | "void"
            | "while"
            | "yield"
    )
}

pub(crate) fn binary_precedence(operator: &str) -> Option<u8> {
    match operator {
        "||" => Some(1),
        "&&" => Some(2),
        "==" | "!=" | "===" | "!==" => Some(3),
        "<" | "<=" | ">" | ">=" => Some(4),
        "+" | "-" => Some(5),
        "*" | "/" | "%" => Some(6),
        _ => None,
    }
}
