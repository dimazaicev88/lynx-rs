use super::ast::{
    Argument, CatchClause, EnumField, EnumVariant, EnumVariantFields, Expr, ExprKind,
    ExtensionSetter, FunctionBody, MatchArm, MetadataTarget, MetadataUsage, Parameter, Pattern,
    PatternBinding, ReflectionOperation, Statement, Type, TypeField, TypeInitializer, TypeMethod,
    TypeParameter, Visibility,
};
use super::error::CompileError;
use super::lexer::{Token, TokenKind};

/// Рекурсивно-спусковой парсер программы Lynx по лексемам.
pub(crate) struct Parser {
    /// Лексемы исходного кода.
    tokens: Vec<Token>,
    /// Индекс текущей лексемы.
    position: usize,
    /// Видимость текущего объявления (наследуется вложенными объявлениями на время разбора).
    visibility: Visibility,
}

impl Parser {
    /// Создаёт парсер по списку лексем.
    pub(crate) fn new(tokens: Vec<Token>) -> Self {
        Self {
            tokens,
            position: 0,
            visibility: Visibility::Public,
        }
    }

    /// Возвращает текущую лексему.
    fn current(&self) -> &Token {
        &self.tokens[self.position]
    }

    /// Возвращает `true`, если текущая лексема имеет указанный текст.
    fn at(&self, text: &str) -> bool {
        self.current().text == text
    }

    /// Возвращает `true`, если текущая лексема имеет указанный вид.
    fn at_kind(&self, kind: TokenKind) -> bool {
        self.current().kind == kind
    }

    /// Переходит к следующей лексеме и возвращает текущую; на конце файла не перемещается.
    fn advance(&mut self) -> &Token {
        let position = self.position;
        if !self.at_kind(TokenKind::Eof) {
            self.position += 1;
        }
        &self.tokens[position]
    }

    /// Поглощает текущую лексему, если её текст совпадает; возвращает `true`, если поглощена.
    fn consume(&mut self, text: &str) -> bool {
        if self.at(text) {
            self.advance();
            true
        } else {
            false
        }
    }

    /// Создаёт ошибку в позиции текущей лексемы.
    fn error_current(&self, message: impl Into<String>) -> CompileError {
        CompileError::new(message, self.current().line, self.current().column)
    }

    /// Требует лексему с указанным текстом, иначе возвращает ошибку.
    fn expect(&mut self, text: &str) -> Result<(), CompileError> {
        if self.consume(text) {
            Ok(())
        } else {
            Err(self.error_current(format!("expected `{text}`")))
        }
    }

    /// Требует лексему-идентификатор и возвращает её; иначе ошибка.
    fn expect_identifier(&mut self) -> Result<Token, CompileError> {
        if self.at_kind(TokenKind::Ident) {
            Ok(self.advance().clone())
        } else {
            Err(self.error_current("expected identifier"))
        }
    }

    /// Разбирает программу целиком: последовательность операторов до конца файла.
    pub(crate) fn parse_program(&mut self) -> Result<Vec<Statement>, CompileError> {
        let mut statements = Vec::new();
        while self.consume(";") {}
        while !self.at_kind(TokenKind::Eof) {
            statements.push(self.parse_statement()?);
            while self.consume(";") {}
        }
        Ok(statements)
    }

    /// Разбирает один оператор верхнего уровня: метаданные, модификатор видимости и проверки их допустимости.
    fn parse_statement(&mut self) -> Result<Statement, CompileError> {
        let metadata = self.parse_metadata()?;
        let visibility = if self.consume("public") {
            Visibility::Public
        } else if self.consume("private") {
            Visibility::Private
        } else {
            Visibility::Public
        };
        if visibility == Visibility::Private && self.at("extend") {
            return Err(self.error_current("a type extension cannot be private"));
        }
        if visibility == Visibility::Private && (self.at("package") || self.at("import")) {
            return Err(self.error_current("package and import cannot have visibility"));
        }
        if !metadata.is_empty()
            && !matches!(
                self.current().text.as_str(),
                "contract" | "extend" | "type" | "fun"
            )
        {
            return Err(CompileError::new(
                "metadata cannot be applied to this declaration",
                metadata[0].line,
                metadata[0].column,
            ));
        }
        let previous = std::mem::replace(&mut self.visibility, visibility);
        let result = self.parse_statement_inner(metadata);
        self.visibility = previous;
        result
    }

    /// Разбирает оператор по ключевому слову (без метаданных и видимости).
    fn parse_statement_inner(
        &mut self,
        metadata: Vec<MetadataUsage>,
    ) -> Result<Statement, CompileError> {
        if self.at("package") {
            self.parse_package()
        } else if self.at("import") {
            self.parse_import()
        } else if self.at("metadata") || self.at("runtime") {
            self.parse_metadata_declaration()
        } else if self.at("contract") {
            self.parse_contract(metadata)
        } else if self.at("extend") {
            self.parse_extend_type(metadata)
        } else if self.at("type") {
            self.parse_type_declaration(metadata)
        } else if self.at("enum") {
            self.parse_enum()
        } else if self.at("fun") {
            self.parse_function(metadata)
        } else if self.at("raise") {
            let keyword = self.advance().clone();
            let value = self.parse_expression(0)?;
            self.finish_statement()?;
            Ok(Statement::Raise {
                value,
                line: keyword.line,
                column: keyword.column,
            })
        } else if self.at("try") {
            self.parse_try()
        } else if self.at("return") {
            let keyword = self.advance().clone();
            let value = if self.at(";")
                || self.at("}")
                || self.at_kind(TokenKind::Eof)
                || self.current().newline_before
            {
                None
            } else {
                Some(self.parse_expression(0)?)
            };
            self.finish_statement()?;
            Ok(Statement::Return {
                value,
                line: keyword.line,
                column: keyword.column,
            })
        } else if self.at("if") {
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
        } else if (self.at("val") || self.at("var")) && self.extension_property_ahead() {
            self.parse_extension_property()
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

    /// Разбирает объявление пакета.
    fn parse_package(&mut self) -> Result<Statement, CompileError> {
        let keyword = self.advance().clone();
        let path = self.parse_qualified_name()?;
        self.finish_statement()?;
        Ok(Statement::Package {
            path,
            line: keyword.line,
            column: keyword.column,
        })
    }

    /// Разбирает импорт: `import пакет`, `import пакет.Имя`, `import пакет.{A, B}` или `import пакет as Псевдоним`.
    fn parse_import(&mut self) -> Result<Statement, CompileError> {
        let keyword = self.advance().clone();
        let mut path = vec![self.expect_identifier()?.text];
        while self.at(".")
            && self
                .tokens
                .get(self.position + 1)
                .is_some_and(|token| token.kind == TokenKind::Ident)
        {
            self.advance();
            path.push(self.expect_identifier()?.text);
        }
        let mut names = Vec::new();
        let mut alias = None;
        if self.consume("as") {
            alias = Some(self.expect_identifier()?.text);
        } else {
            if self.consume(".") {
                self.expect("{")?;
                loop {
                    names.push(self.expect_identifier()?.text);
                    if self.consume("}") {
                        break;
                    }
                    self.expect(",")?;
                }
            } else {
                let Some(name) = path.pop() else {
                    return Err(CompileError::new(
                        "an import requires a declaration name",
                        keyword.line,
                        keyword.column,
                    ));
                };
                names.push(name);
            }
            if path.is_empty() {
                return Err(CompileError::new(
                    "an import requires a package path",
                    keyword.line,
                    keyword.column,
                ));
            }
        }
        self.finish_statement()?;
        Ok(Statement::Import {
            module: path,
            names,
            alias,
            line: keyword.line,
            column: keyword.column,
        })
    }

    /// Разбирает цепочку применений метаданных (`@Имя(...)`) перед объявлением.
    fn parse_metadata(&mut self) -> Result<Vec<MetadataUsage>, CompileError> {
        let mut metadata = Vec::new();
        while self.at("@") {
            let marker = self.advance().clone();
            let name = self.expect_identifier()?;
            let arguments = if self.consume("(") {
                self.parse_arguments()?
            } else {
                Vec::new()
            };
            metadata.push(MetadataUsage {
                name: name.text,
                arguments,
                line: marker.line,
                column: marker.column,
            });
        }
        Ok(metadata)
    }

    /// Разбирает объявление метаданных (`[runtime] metadata Имя targets[...] { параметры }`).
    fn parse_metadata_declaration(&mut self) -> Result<Statement, CompileError> {
        let retained_at_runtime = self.consume("runtime");
        let keyword = self.current().clone();
        self.expect("metadata")?;
        let name = self.expect_identifier()?;
        self.expect("targets")?;
        self.expect("[")?;
        let mut targets = Vec::new();
        if !self.consume("]") {
            loop {
                let token = self.expect_identifier()?;
                let target = match token.text.as_str() {
                    "Method" => MetadataTarget::Method,
                    "Type" => MetadataTarget::Type,
                    "ExtendType" => MetadataTarget::ExtendType,
                    "Contract" => MetadataTarget::Contract,
                    "ContractMethod" => MetadataTarget::ContractMethod,
                    "ExtendTypeMethod" => MetadataTarget::ExtendTypeMethod,
                    "TypeField" => MetadataTarget::TypeField,
                    "Initializer" => MetadataTarget::Initializer,
                    "Parameter" => MetadataTarget::Parameter,
                    _ => {
                        return Err(CompileError::new(
                            format!("unknown metadata target `{}`", token.text),
                            token.line,
                            token.column,
                        ));
                    }
                };
                targets.push(target);
                if self.consume("]") {
                    break;
                }
                if self.at_kind(TokenKind::Eof) {
                    return Err(self.error_current("expected `]` after metadata targets"));
                }
                self.expect(",")?;
                if self.consume("]") {
                    break;
                }
            }
        }
        self.expect("{")?;
        let mut parameters = Vec::new();
        while !self.at("}") && !self.at_kind(TokenKind::Eof) {
            while self.consume(",") || self.consume(";") {}
            if self.at("}") {
                break;
            }
            let parameter_name = self.expect_identifier()?;
            self.expect(":")?;
            let ty = self.parse_type()?;
            let variadic = self.consume("...");
            let default = if self.consume("=") {
                Some(self.parse_expression(0)?)
            } else {
                None
            };
            if variadic && default.is_some() {
                return Err(CompileError::new(
                    "a variadic parameter cannot have a default value",
                    parameter_name.line,
                    parameter_name.column,
                ));
            }
            parameters.push(Parameter {
                name: parameter_name.text,
                ty,
                default,
                variadic,
                metadata: Vec::new(),
                line: parameter_name.line,
                column: parameter_name.column,
            });
            if !self.consume(",")
                && !self.consume(";")
                && !self.at("}")
                && !self.current().newline_before
            {
                return Err(self.error_current("expected a line break between metadata parameters"));
            }
        }
        self.expect("}")?;
        Ok(Statement::Metadata {
            name: name.text,
            visibility: self.visibility,
            module: 0,
            targets,
            parameters,
            retained_at_runtime,
            line: keyword.line,
            column: keyword.column,
        })
    }

    /// Разбирает квалифицированное имя через точку: `A.B.C`.
    fn parse_qualified_name(&mut self) -> Result<Vec<String>, CompileError> {
        let mut path = vec![self.expect_identifier()?.text];
        while self.consume(".") {
            path.push(self.expect_identifier()?.text);
        }
        Ok(path)
    }

    /// Разбирает простой оператор: выражение либо присваивание переменной или полю.
    fn parse_simple_statement(&mut self) -> Result<Statement, CompileError> {
        let target = self.parse_expression(0)?;
        if !self.consume("=") {
            return Ok(Statement::Expression(target));
        }

        let value = self.parse_expression(0)?;
        let line = target.line;
        let column = target.column;
        match target.kind {
            ExprKind::Variable(name) => Ok(Statement::Assignment {
                name,
                value,
                line,
                column,
            }),
            ExprKind::Property { target, name } => Ok(Statement::FieldAssignment {
                target: *target,
                name,
                value,
                line,
                column,
            }),
            _ => Err(CompileError::new("invalid assignment target", line, column)),
        }
    }

    /// Разбирает цикл `for` во всех формах: `for {}`, `for условие {}`, `for (init; условие; post) {}`.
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

    /// Разбирает тело цикла — блок операторов без обёртки `Statement::Block`.
    fn parse_for_body(&mut self) -> Result<Vec<Statement>, CompileError> {
        match self.parse_block()? {
            Statement::Block(statements) => Ok(statements),
            _ => unreachable!(),
        }
    }

    /// Разбирает параметры типа `<T: Контракт1 + Контракт2, R>`; пустой список, если `<` отсутствует.
    fn parse_type_parameters(&mut self) -> Result<Vec<TypeParameter>, CompileError> {
        let mut parameters = Vec::new();
        if !self.consume("<") {
            return Ok(parameters);
        }
        loop {
            if self.at_kind(TokenKind::Eof) {
                return Err(self.error_current("expected `>` after type parameters"));
            }
            let name = self.expect_identifier()?;
            let mut constraints = Vec::new();
            if self.consume(":") {
                loop {
                    constraints.push(self.parse_type()?);
                    if !self.consume("+") {
                        break;
                    }
                }
            }
            parameters.push(TypeParameter {
                name: name.text,
                constraints,
                line: name.line,
                column: name.column,
            });
            if self.consume(">") {
                break;
            }
            if !self.consume(",") {
                return Err(self.error_current("expected `,` or `>` after type parameter"));
            }
        }
        Ok(parameters)
    }

    /// Разбирает объявление контракта: имя, параметры типа, родители, свойства и методы.
    fn parse_contract(&mut self, metadata: Vec<MetadataUsage>) -> Result<Statement, CompileError> {
        let keyword = self.advance().clone();
        let name = self.expect_identifier()?;
        let type_parameters = self.parse_type_parameters()?;
        let mut parents = Vec::new();
        if self.consume(":") {
            loop {
                parents.push(self.parse_type()?);
                if !self.consume(",") {
                    break;
                }
            }
        }
        self.expect("{")?;
        let mut properties = Vec::new();
        let mut methods = Vec::new();
        while !self.at("}") && !self.at_kind(TokenKind::Eof) {
            while self.consume(";") {}
            if self.at("}") {
                break;
            }
            let member_metadata = self.parse_metadata()?;
            if self.at("fun") {
                methods.push(self.parse_type_method(member_metadata, false, true)?);
                continue;
            }
            let property_name = self.expect_identifier()?;
            self.expect(":")?;
            let ty = self.parse_type()?;
            properties.push(TypeField {
                name: property_name.text,
                ty,
                mutable: false,
                default: None,
                metadata: member_metadata,
                line: property_name.line,
                column: property_name.column,
            });
            if !self.consume(",")
                && !self.consume(";")
                && !self.at("}")
                && !self.at("fun")
                && !self.current().newline_before
            {
                return Err(self.error_current("expected a line break between contract members"));
            }
        }
        self.expect("}")?;
        Ok(Statement::Contract {
            name: name.text,
            visibility: self.visibility,
            module: 0,
            type_parameters,
            parents,
            properties,
            methods,
            metadata,
            line: keyword.line,
            column: keyword.column,
        })
    }

    /// Разбирает расширение типа: контракты, единственный инициализатор `init` и методы (включая `static fun`).
    fn parse_extend_type(
        &mut self,
        metadata: Vec<MetadataUsage>,
    ) -> Result<Statement, CompileError> {
        let keyword = self.advance().clone();
        self.expect("type")?;
        let name = self.expect_identifier()?;
        let type_parameters = self.parse_type_parameters()?;
        let mut contracts = Vec::new();
        if self.consume(":") {
            loop {
                contracts.push(self.parse_type()?);
                if !self.consume(",") {
                    break;
                }
            }
        }
        self.expect("{")?;
        let mut initializer = None;
        let mut methods = Vec::new();
        while !self.at("}") && !self.at_kind(TokenKind::Eof) {
            while self.consume(";") {}
            if self.at("}") {
                break;
            }
            let member_metadata = self.parse_metadata()?;
            let is_static = self.consume("static");
            if self.at("fun") {
                methods.push(self.parse_type_method(member_metadata, is_static, false)?);
            } else if !is_static && self.at("init") {
                let init_keyword = self.advance().clone();
                let parameters = self.parse_parameters()?;
                let body = match self.parse_block()? {
                    Statement::Block(statements) => statements,
                    _ => unreachable!(),
                };
                if initializer.is_some() {
                    return Err(CompileError::new(
                        "a type can have only one initializer",
                        init_keyword.line,
                        init_keyword.column,
                    ));
                }
                initializer = Some(TypeInitializer {
                    parameters,
                    body,
                    metadata: member_metadata,
                    line: init_keyword.line,
                    column: init_keyword.column,
                });
            } else {
                return Err(self.error_current("expected `init`, `fun` or `static fun`"));
            }
        }
        self.expect("}")?;
        Ok(Statement::ExtendType {
            name: name.text,
            module: 0,
            type_parameters,
            contracts,
            initializer,
            methods,
            metadata,
            line: keyword.line,
            column: keyword.column,
        })
    }

    /// Разбирает список типов ошибок `throws { A, B }`; пустой список, если `throws` отсутствует.
    fn parse_throws(&mut self) -> Result<Vec<Type>, CompileError> {
        if !self.consume("throws") {
            return Ok(Vec::new());
        }
        self.expect("{")?;
        let mut errors = Vec::new();
        if !self.consume("}") {
            loop {
                errors.push(self.parse_type()?);
                if self.consume("}") {
                    break;
                }
                self.expect(",")?;
            }
        }
        Ok(errors)
    }

    /// Разбирает метод типа или расширения: параметры типа, параметры, возвращаемый тип, `throws` и тело (блок, выражение через `=` или абстрактное, если разрешено).
    fn parse_type_method(
        &mut self,
        metadata: Vec<MetadataUsage>,
        is_static: bool,
        allow_abstract: bool,
    ) -> Result<TypeMethod, CompileError> {
        let keyword = self.advance().clone();
        let type_parameters = self.parse_type_parameters()?;
        let name = self.expect_identifier()?;
        let parameters = self.parse_parameters()?;
        let return_type = if self.consume(":") {
            self.parse_type()?
        } else {
            Type::Void
        };
        let throws = self.parse_throws()?;
        let body = if self.at("{") {
            match self.parse_block()? {
                Statement::Block(statements) => FunctionBody::Block(statements),
                _ => unreachable!(),
            }
        } else if self.consume("=") {
            let body = FunctionBody::Expression(self.parse_expression(0)?);
            self.finish_statement()?;
            body
        } else if allow_abstract {
            self.finish_statement()?;
            FunctionBody::Abstract
        } else {
            return Err(self.error_current("expected a method body"));
        };
        Ok(TypeMethod {
            name: name.text,
            type_parameters,
            parameters,
            return_type,
            throws,
            body,
            is_static,
            metadata,
            line: keyword.line,
            column: keyword.column,
        })
    }

    /// Разбирает объявление типа: параметры типа и поля с метаданными и значениями по умолчанию; фигурные скобки могут отсутствовать (тип без полей).
    fn parse_type_declaration(
        &mut self,
        metadata: Vec<MetadataUsage>,
    ) -> Result<Statement, CompileError> {
        let keyword = self.advance().clone();
        let name = self.expect_identifier()?;
        let type_parameters = self.parse_type_parameters()?;
        if !self.consume("{") {
            self.finish_statement()?;
            return Ok(Statement::Type {
                name: name.text,
                visibility: self.visibility,
                module: 0,
                type_parameters,
                fields: Vec::new(),
                metadata,
                line: keyword.line,
                column: keyword.column,
            });
        }
        let mut fields = Vec::new();
        while !self.at("}") && !self.at_kind(TokenKind::Eof) {
            while self.consume(",") || self.consume(";") {}
            if self.at("}") {
                break;
            }
            let field_metadata = self.parse_metadata()?;
            let mutable = self.consume("var");
            if self.consume("val") {
                return Err(self.error_current(
                    "val cannot be used for type fields; fields are immutable by default",
                ));
            }
            let field_name = self.expect_identifier()?;
            self.expect(":")?;
            let ty = self.parse_type()?;
            let default = if self.consume("=") {
                Some(self.parse_expression(0)?)
            } else {
                None
            };
            fields.push(TypeField {
                name: field_name.text,
                ty,
                mutable,
                default,
                metadata: field_metadata,
                line: field_name.line,
                column: field_name.column,
            });
            if !self.consume(",")
                && !self.consume(";")
                && !self.at("}")
                && !self.current().newline_before
            {
                return Err(self.error_current("expected a line break between type fields"));
            }
        }
        self.expect("}")?;
        Ok(Statement::Type {
            name: name.text,
            visibility: self.visibility,
            module: 0,
            type_parameters,
            fields,
            metadata,
            line: keyword.line,
            column: keyword.column,
        })
    }

    /// Разбирает объявление перечисления с вариантами: без полей, кортежными `(A, B)` или именованными `{ a: A }`.
    fn parse_enum(&mut self) -> Result<Statement, CompileError> {
        let keyword = self.advance().clone();
        let name = self.expect_identifier()?;
        let type_parameters = self.parse_type_parameters()?;
        self.expect("{")?;
        let mut variants = Vec::new();
        while !self.at("}") && !self.at_kind(TokenKind::Eof) {
            let variant_name = self.expect_identifier()?;
            let fields = if self.consume("(") {
                let mut fields = Vec::new();
                if !self.consume(")") {
                    loop {
                        fields.push(self.parse_type()?);
                        if self.consume(")") {
                            break;
                        }
                        self.expect(",")?;
                    }
                }
                EnumVariantFields::Tuple(fields)
            } else if self.consume("{") {
                let mut fields = Vec::new();
                while !self.at("}") && !self.at_kind(TokenKind::Eof) {
                    let field_name = self.expect_identifier()?;
                    self.expect(":")?;
                    fields.push(EnumField {
                        name: field_name.text,
                        ty: self.parse_type()?,
                    });
                    if !self.consume(",") && !self.consume(";") {
                        break;
                    }
                }
                self.expect("}")?;
                EnumVariantFields::Struct(fields)
            } else {
                EnumVariantFields::Unit
            };
            variants.push(EnumVariant {
                name: variant_name.text,
                fields,
                line: variant_name.line,
                column: variant_name.column,
            });
            if !self.consume(",") && !self.consume(";") {
                break;
            }
        }
        self.expect("}")?;
        Ok(Statement::Enum {
            name: name.text,
            visibility: self.visibility,
            module: 0,
            type_parameters,
            variants,
            line: keyword.line,
            column: keyword.column,
        })
    }

    /// Пробует разобрать тип получателя функции-расширения (`Тип.`); при неудаче откатывает позицию.
    fn parse_extension_receiver(&mut self) -> Result<Option<Type>, CompileError> {
        let checkpoint = self.position;
        let receiver = self.parse_type();
        if let Ok(receiver) = receiver
            && self.consume(".")
        {
            return Ok(Some(receiver));
        }
        self.position = checkpoint;
        Ok(None)
    }

    /// Определяет по превью, что `val`/`var` начинает расширяемое свойство (`Тип.имя`), а не объявление переменной.
    fn extension_property_ahead(&mut self) -> bool {
        let checkpoint = self.position;
        self.advance();
        let result = self.parse_type().is_ok() && self.consume(".");
        self.position = checkpoint;
        result
    }

    /// Разбирает расширяемое свойство: тип получателя, геттер и опциональный сеттер с проверками `val`/`var`.
    fn parse_extension_property(&mut self) -> Result<Statement, CompileError> {
        let keyword = self.advance().clone();
        let mutable = keyword.text == "var";
        let receiver = self.parse_type()?;
        self.expect(".")?;
        let name = self.expect_identifier()?;
        self.expect(":")?;
        let ty = self.parse_type()?;
        self.expect("get")?;
        self.expect("(")?;
        self.expect(")")?;
        let getter = if self.at("{") {
            match self.parse_block()? {
                Statement::Block(statements) => FunctionBody::Block(statements),
                _ => unreachable!(),
            }
        } else {
            self.expect("=")?;
            let body = FunctionBody::Expression(self.parse_expression(0)?);
            self.finish_statement()?;
            body
        };
        let setter = if self.consume("set") {
            let line = self.current().line;
            let column = self.current().column;
            self.expect("(")?;
            let parameter = self.expect_identifier()?;
            self.expect(")")?;
            let body = match self.parse_block()? {
                Statement::Block(statements) => FunctionBody::Block(statements),
                _ => unreachable!(),
            };
            Some(ExtensionSetter {
                parameter: parameter.text,
                body,
                line,
                column,
            })
        } else {
            None
        };
        if !mutable && setter.is_some() {
            return Err(self.error_current("a val extension property cannot have a setter"));
        }
        if mutable && setter.is_none() {
            return Err(CompileError::new(
                "a var extension property requires a setter",
                keyword.line,
                keyword.column,
            ));
        }
        Ok(Statement::ExtensionProperty {
            receiver,
            name: name.text,
            visibility: self.visibility,
            module: 0,
            ty,
            mutable,
            getter,
            setter,
            line: keyword.line,
            column: keyword.column,
        })
    }

    /// Разбирает объявление функции, включая функции-расширения с типом получателя; имя не должно быть зарезервированным словом.
    fn parse_function(&mut self, metadata: Vec<MetadataUsage>) -> Result<Statement, CompileError> {
        let keyword = self.advance().clone();
        let type_parameters = self.parse_type_parameters()?;
        let receiver = self.parse_extension_receiver()?;
        let name = self.expect_identifier()?;
        if is_reserved_word(&name.text) {
            return Err(CompileError::new(
                format!(
                    "reserved word `{}` cannot be used as a function name",
                    name.text
                ),
                name.line,
                name.column,
            ));
        }
        let parameters = self.parse_parameters()?;
        let return_type = if self.consume(":") {
            self.parse_type()?
        } else {
            Type::Void
        };
        let throws = self.parse_throws()?;
        let body = if self.at("{") {
            match self.parse_block()? {
                Statement::Block(statements) => FunctionBody::Block(statements),
                _ => unreachable!(),
            }
        } else {
            self.expect("=")?;
            let body = FunctionBody::Expression(self.parse_expression(0)?);
            self.finish_statement()?;
            body
        };
        Ok(Statement::Function {
            name: name.text,
            visibility: self.visibility,
            module: 0,
            receiver,
            type_parameters,
            parameters,
            return_type,
            throws,
            body,
            metadata,
            line: keyword.line,
            column: keyword.column,
        })
    }

    /// Разбирает список параметров функции: метаданные, типы, значения по умолчанию; вариативный параметр обязан быть последним.
    fn parse_parameters(&mut self) -> Result<Vec<Parameter>, CompileError> {
        self.expect("(")?;
        let mut parameters = Vec::new();
        if self.consume(")") {
            return Ok(parameters);
        }
        loop {
            let metadata = self.parse_metadata()?;
            let name = self.expect_identifier()?;
            self.expect(":")?;
            let ty = self.parse_type()?;
            let variadic = self.consume("...");
            let default = if self.consume("=") {
                Some(self.parse_expression(0)?)
            } else {
                None
            };
            if variadic && default.is_some() {
                return Err(CompileError::new(
                    "a variadic parameter cannot have a default value",
                    name.line,
                    name.column,
                ));
            }
            if variadic && !self.at(")") {
                return Err(CompileError::new(
                    "a variadic parameter must be the last parameter",
                    name.line,
                    name.column,
                ));
            }
            parameters.push(Parameter {
                name: name.text,
                ty,
                default,
                variadic,
                metadata,
                line: name.line,
                column: name.column,
            });
            if self.consume(")") {
                break;
            }
            self.expect(",")?;
            if self.consume(")") {
                break;
            }
        }
        Ok(parameters)
    }

    /// Разбирает блок `try` с одной или несколькими ветвями `catch` с привязками полей.
    fn parse_try(&mut self) -> Result<Statement, CompileError> {
        let keyword = self.advance().clone();
        let body = match self.parse_block()? {
            Statement::Block(statements) => statements,
            _ => unreachable!(),
        };
        let mut catches = Vec::new();
        while self.consume("catch") {
            self.expect("(")?;
            let error_name = self.expect_identifier()?;
            self.expect(":")?;
            let error_type = self.expect_identifier()?;
            let variant = if self.consume(".") {
                Some(self.expect_identifier()?.text)
            } else {
                None
            };
            let mut bindings = Vec::new();
            if self.consume("(") {
                if !self.consume(")") {
                    loop {
                        let binding = self.expect_identifier()?;
                        bindings.push(PatternBinding {
                            field: None,
                            name: if binding.text == "_" {
                                None
                            } else {
                                Some(binding.text)
                            },
                            line: binding.line,
                            column: binding.column,
                        });
                        if self.consume(")") {
                            break;
                        }
                        self.expect(",")?;
                    }
                }
            } else if self.consume("{") {
                while !self.at("}") && !self.at_kind(TokenKind::Eof) {
                    let field = self.expect_identifier()?;
                    let binding = if self.consume("=") {
                        self.expect_identifier()?
                    } else {
                        field.clone()
                    };
                    bindings.push(PatternBinding {
                        field: Some(field.text),
                        name: if binding.text == "_" {
                            None
                        } else {
                            Some(binding.text)
                        },
                        line: field.line,
                        column: field.column,
                    });
                    if !self.consume(",") {
                        break;
                    }
                }
                self.expect("}")?;
            }
            self.expect(")")?;
            if variant.is_none() && !bindings.is_empty() {
                return Err(CompileError::new(
                    "catch bindings require an enum variant",
                    error_name.line,
                    error_name.column,
                ));
            }
            let catch_body = match self.parse_block()? {
                Statement::Block(statements) => statements,
                _ => unreachable!(),
            };
            catches.push(CatchClause {
                error_name: error_name.text,
                error_type: error_type.text,
                variant,
                bindings,
                body: catch_body,
                line: error_type.line,
                column: error_type.column,
            });
        }
        if catches.is_empty() {
            return Err(CompileError::new(
                "try requires at least one catch clause",
                keyword.line,
                keyword.column,
            ));
        }
        Ok(Statement::Try {
            body,
            catches,
            line: keyword.line,
            column: keyword.column,
        })
    }

    /// Разбирает условный оператор `if` с вложенными `else if` и блоком `else`.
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

    /// Разбирает блок `{ ... }` операторов.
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

    /// Разбирает объявление переменной/константы и завершающий разделитель оператора.
    fn parse_declaration(&mut self) -> Result<Statement, CompileError> {
        let declaration = self.parse_declaration_statement()?;
        self.finish_statement()?;
        Ok(declaration)
    }

    /// Разбирает объявление переменной/константы без завершающего разделителя; проверяет обязательность инициализатора и аннотации типа.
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
            module: 0,
            mutable,
            annotation,
            initializer,
            line: keyword.line,
            column: keyword.column,
        })
    }

    /// Требует завершения оператора: `;`, `}`, конец файла или перенос строки.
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

    /// Разбирает тип: примитивы, `Array<T>`, `[T]`, функциональные типы `(A) -> B throws {...}`, именованные с аргументами и `?` в конце.
    fn parse_type(&mut self) -> Result<Type, CompileError> {
        let type_parameters = self.parse_type_parameters()?;
        if !type_parameters.is_empty() && !self.at("(") {
            return Err(self.error_current("expected `(` after type parameters"));
        }
        let mut ty = if self.consume("[") {
            let element = self.parse_type()?;
            self.expect("]")?;
            Type::Array(Box::new(element))
        } else if self.consume("(") {
            let mut parameters = Vec::new();
            if !self.consume(")") {
                loop {
                    parameters.push(self.parse_type()?);
                    if self.consume(")") {
                        break;
                    }
                    self.expect(",")?;
                    if self.consume(")") {
                        break;
                    }
                }
            }
            self.expect("->")?;
            let result = self.parse_type()?;
            let throws = self.parse_throws()?;
            Type::Function {
                type_parameters,
                parameters,
                result: Box::new(result),
                throws,
            }
        } else {
            let name = self.expect_identifier()?;
            match name.text.as_str() {
                "Number" => Type::Number,
                "String" => Type::String,
                "Boolean" => Type::Boolean,
                "Any" => Type::Any,
                "Unknown" => Type::Unknown,
                "Null" => Type::Null,
                "Void" => Type::Void,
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
                    let mut arguments = Vec::new();
                    if self.consume("<") {
                        loop {
                            arguments.push(self.parse_type()?);
                            if self.consume(">") {
                                break;
                            }
                            self.expect(",")?;
                        }
                    }
                    Type::Named {
                        name: name.text,
                        arguments,
                    }
                }
            }
        };
        if self.consume("?") {
            ty = Type::Nullable(Box::new(ty));
        }
        Ok(ty)
    }

    /// Разбирает выражение с Pratt-разбором: префикс и цепочка инфиксных операций с приоритетом не ниже `minimum_precedence`, включая `is`/`!is`.
    fn parse_expression(&mut self, minimum_precedence: u8) -> Result<Expr, CompileError> {
        let mut left = self.parse_prefix()?;
        loop {
            let is_type_check = self.at("is")
                || (self.at("!")
                    && self
                        .tokens
                        .get(self.position + 1)
                        .is_some_and(|token| token.text == "is"));
            if is_type_check {
                if 4 < minimum_precedence {
                    break;
                }
                let negated = self.consume("!");
                self.expect("is")?;
                let checked_type = self.parse_type()?;
                let line = left.line;
                let column = left.column;
                left = Expr {
                    module: 0,
                    kind: ExprKind::TypeCheck {
                        value: Box::new(left),
                        checked_type,
                        negated,
                    },
                    line,
                    column,
                };
                continue;
            }
            let Some(precedence) = binary_precedence(&self.current().text) else {
                break;
            };
            if precedence < minimum_precedence {
                break;
            }
            let operator = self.advance().clone();
            let right = self.parse_expression(precedence + 1)?;
            let line = left.line;
            let column = left.column;
            left = Expr {
                module: 0,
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

    /// Разбирает префиксную часть выражения: `match`, унарные операции или первичное выражение.
    fn parse_prefix(&mut self) -> Result<Expr, CompileError> {
        if self.at("match") {
            return self.parse_match();
        }
        if self.at("+") || self.at("-") || self.at("!") {
            let operator = self.advance().clone();
            let value = self.parse_expression(7)?;
            return Ok(Expr {
                module: 0,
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

    /// Разбирает выражение `match` с ветвями `образец -> выражение`.
    fn parse_match(&mut self) -> Result<Expr, CompileError> {
        let keyword = self.advance().clone();
        let target = self.parse_expression(0)?;
        self.expect("{")?;
        let mut arms = Vec::new();
        while !self.at("}") && !self.at_kind(TokenKind::Eof) {
            let pattern = self.parse_pattern()?;
            self.expect("->")?;
            let body = self.parse_expression(0)?;
            arms.push(MatchArm { pattern, body });
            if !self.consume(",") && !self.consume(";") {
                break;
            }
        }
        self.expect("}")?;
        Ok(Expr {
            module: 0,
            kind: ExprKind::Match {
                target: Box::new(target),
                arms,
            },
            line: keyword.line,
            column: keyword.column,
        })
    }

    /// Разбирает образец `match`: `_`, выражение-значение или `Перечисление.Вариант` с кортежными/именованными привязками.
    fn parse_pattern(&mut self) -> Result<Pattern, CompileError> {
        if self.at("_") {
            self.advance();
            return Ok(Pattern::Wildcard);
        }
        let is_variant = self.at_kind(TokenKind::Ident)
            && self
                .current()
                .text
                .chars()
                .next()
                .is_some_and(char::is_uppercase)
            && self
                .tokens
                .get(self.position + 1)
                .is_some_and(|token| token.text == ".");
        if !is_variant {
            return Ok(Pattern::Value(self.parse_expression(0)?));
        }
        let name = self.expect_identifier()?;
        self.expect(".")?;
        let variant = self.expect_identifier()?;
        let bindings = if self.consume("(") {
            let mut bindings = Vec::new();
            if !self.consume(")") {
                loop {
                    let binding = self.expect_identifier()?;
                    bindings.push(PatternBinding {
                        field: None,
                        name: if binding.text == "_" {
                            None
                        } else {
                            Some(binding.text)
                        },
                        line: binding.line,
                        column: binding.column,
                    });
                    if self.consume(")") {
                        break;
                    }
                    self.expect(",")?;
                }
            }
            bindings
        } else if self.consume("{") {
            let mut bindings = Vec::new();
            while !self.at("}") && !self.at_kind(TokenKind::Eof) {
                let field = self.expect_identifier()?;
                let binding = if self.consume("=") {
                    self.expect_identifier()?
                } else {
                    field.clone()
                };
                bindings.push(PatternBinding {
                    field: Some(field.text),
                    name: if binding.text == "_" {
                        None
                    } else {
                        Some(binding.text)
                    },
                    line: field.line,
                    column: field.column,
                });
                if !self.consume(",") {
                    break;
                }
            }
            self.expect("}")?;
            bindings
        } else {
            Vec::new()
        };
        Ok(Pattern::Variant {
            enum_name: name.text,
            variant_name: variant.text,
            bindings,
            line: name.line,
            column: name.column,
        })
    }

    /// Определяет, начинается ли за текущей позицией литерал структуры: `{` сразу или за именем поля.
    fn at_struct_literal(&self, expression: &Expr) -> bool {
        let ExprKind::Variable(name) = &expression.kind else {
            return false;
        };
        if !self.at("{") || !name.chars().next().is_some_and(char::is_uppercase) {
            return false;
        }
        let Some(next) = self.tokens.get(self.position + 1) else {
            return false;
        };
        next.text == "}"
            || (next.kind == TokenKind::Ident
                && self
                    .tokens
                    .get(self.position + 2)
                    .is_some_and(|token| token.text == ":"))
    }

    /// Разбирает литерал структуры `{ поле: значение, ... }`.
    fn parse_struct_literal(
        &mut self,
        name: String,
        line: usize,
        column: usize,
    ) -> Result<Expr, CompileError> {
        self.expect("{")?;
        let mut arguments = Vec::new();
        while !self.at("}") && !self.at_kind(TokenKind::Eof) {
            let field = self.expect_identifier()?;
            self.expect(":")?;
            let value = self.parse_expression(0)?;
            arguments.push(Argument {
                name: Some(field.text),
                value,
                line: field.line,
                column: field.column,
            });
            if !self.consume(",")
                && !self.consume(";")
                && !self.at("}")
                && !self.current().newline_before
            {
                return Err(self.error_current("expected a line break between fields"));
            }
        }
        self.expect("}")?;
        Ok(Expr {
            module: 0,
            kind: ExprKind::StructLiteral { name, arguments },
            line,
            column,
        })
    }

    /// Разбирает постфиксную цепочку выражения: литералы структур, вызовы, индексацию, доступ к свойству (включая запросы отражения `get<...>()` и т.п.), оператор `?`.
    fn parse_postfix(&mut self) -> Result<Expr, CompileError> {
        let mut expression = self.parse_primary()?;
        loop {
            if self.at_struct_literal(&expression) {
                let ExprKind::Variable(name) = &expression.kind else {
                    unreachable!();
                };
                expression =
                    self.parse_struct_literal(name.clone(), expression.line, expression.column)?;
            } else if self.at("(") {
                let line = self.current().line;
                let column = self.current().column;
                let is_metadata_of = matches!(
                    &expression.kind,
                    ExprKind::Variable(name) if name == "metadataOf"
                );
                self.advance();
                let arguments = self.parse_arguments()?;
                expression = Expr {
                    module: 0,
                    kind: if is_metadata_of {
                        ExprKind::MetadataOf { arguments }
                    } else {
                        ExprKind::Call {
                            callee: Box::new(expression),
                            arguments,
                        }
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
                    module: 0,
                    kind: ExprKind::Index {
                        target: Box::new(expression),
                        index: Box::new(index),
                    },
                    line,
                    column,
                };
            } else if self.consume(".") {
                let name = self.expect_identifier()?;
                let operation = if self.at("<") {
                    match name.text.as_str() {
                        "get" => Some(ReflectionOperation::Get),
                        "all" => Some(ReflectionOperation::All),
                        "has" => Some(ReflectionOperation::Has),
                        _ => None,
                    }
                } else {
                    None
                };
                if let Some(operation) = operation {
                    self.expect("<")?;
                    let schema = self.parse_type()?;
                    self.expect(">")?;
                    let line = self.current().line;
                    let column = self.current().column;
                    self.expect("(")?;
                    self.expect(")")?;
                    expression = Expr {
                        module: 0,
                        kind: ExprKind::ReflectionQuery {
                            target: Box::new(expression),
                            schema,
                            operation,
                        },
                        line,
                        column,
                    };
                } else {
                    let line = expression.line;
                    let column = expression.column;
                    expression = Expr {
                        module: 0,
                        kind: ExprKind::Property {
                            target: Box::new(expression),
                            name: name.text,
                        },
                        line,
                        column,
                    };
                }
            } else if self.consume("?") {
                let line = expression.line;
                let column = expression.column;
                expression = Expr {
                    module: 0,
                    kind: ExprKind::Propagate {
                        value: Box::new(expression),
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

    /// Разбирает список аргументов вызова с поддержкой именованных (`имя = значение`).
    fn parse_arguments(&mut self) -> Result<Vec<Argument>, CompileError> {
        let mut arguments = Vec::new();
        if self.consume(")") {
            return Ok(arguments);
        }
        loop {
            if self.at_kind(TokenKind::Ident)
                && self
                    .tokens
                    .get(self.position + 1)
                    .is_some_and(|token| token.text == "=")
            {
                let name = self.advance().clone();
                self.advance();
                arguments.push(Argument {
                    name: Some(name.text),
                    value: self.parse_expression(0)?,
                    line: name.line,
                    column: name.column,
                });
            } else {
                let value = self.parse_expression(0)?;
                arguments.push(Argument {
                    name: None,
                    line: value.line,
                    column: value.column,
                    value,
                });
            }
            if self.consume(")") {
                break;
            }
            self.expect(",")?;
        }
        Ok(arguments)
    }

    /// Разбирает лямбду `{ [параметры типа] параметры -> выражение }`.
    fn parse_lambda(&mut self) -> Result<Expr, CompileError> {
        let type_parameters = self.parse_type_parameters()?;
        let mut parameters = Vec::new();
        if !self.consume("->") {
            loop {
                let name = self.expect_identifier()?;
                self.expect(":")?;
                let ty = self.parse_type()?;
                parameters.push(Parameter {
                    name: name.text,
                    ty,
                    default: None,
                    variadic: false,
                    metadata: Vec::new(),
                    line: name.line,
                    column: name.column,
                });
                if self.consume("->") {
                    break;
                }
                if !self.consume(",") {
                    return Err(self.error_current("expected `,` or `->` after lambda parameter"));
                }
            }
        }
        let body = self.parse_expression(0)?;
        self.expect("}")?;
        let line = parameters
            .first()
            .map_or_else(|| body.line, |parameter| parameter.line);
        let column = parameters
            .first()
            .map_or_else(|| body.column, |parameter| parameter.column);
        Ok(Expr {
            module: 0,
            kind: ExprKind::Lambda {
                type_parameters,
                parameters,
                body: Box::new(body),
            },
            line,
            column,
        })
    }

    /// Разбирает первичное выражение: литералы, переменные, скобки, лямбды и массивы.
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
            TokenKind::Symbol if token.text == "{" => {
                return self.parse_lambda();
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
            module: 0,
            kind,
            line: token.line,
            column: token.column,
        })
    }
}

/// Возвращает `true`, если имя является зарезервированным словом и не может использоваться как имя функции или переменной.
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
            | "extend"
            | "extends"
            | "fallthrough"
            | "false"
            | "for"
            | "fun"
            | "function"
            | "if"
            | "implements"
            | "init"
            | "import"
            | "in"
            | "instanceof"
            | "interface"
            | "is"
            | "let"
            | "match"
            | "metadata"
            | "new"
            | "null"
            | "of"
            | "package"
            | "private"
            | "protected"
            | "public"
            | "raise"
            | "return"
            | "runtime"
            | "static"
            | "super"
            | "switch"
            | "targets"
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

/// Возвращает приоритет бинарного оператора; `None` для неоператорных лексем.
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

#[cfg(test)]
mod tests {
    use super::super::ast::{
        ExprKind, MetadataTarget, ReflectionOperation, Statement, Type, Visibility,
    };
    use super::super::error::CompileError;
    use super::super::lexer::Lexer;
    use super::Parser;

    fn parse(source: &str) -> Result<Vec<Statement>, CompileError> {
        let tokens = Lexer::new(source).tokenize()?;
        Parser::new(tokens).parse_program()
    }

    fn assert_parse_error(source: &str, expected: &str) {
        let error = parse(source).unwrap_err();
        let rendered = error.render("<test>", source);
        assert!(
            rendered.contains(expected),
            "expected error containing `{expected}`, got:\n{rendered}"
        );
    }

    #[test]
    fn parses_metadata_declarations_with_square_bracket_targets() {
        let statements = parse(
            "private runtime metadata Env targets[Type, TypeField, Initializer, Parameter,] {\n\
                 name: String\n\
                 required: Boolean = true;\n\
                 tags: [String] = [\"dev\", \"prod\"],\n\
             }\n\
             metadata Empty targets[] {}",
        )
        .unwrap();

        let Statement::Metadata {
            name,
            visibility,
            targets,
            parameters,
            retained_at_runtime,
            ..
        } = &statements[0]
        else {
            panic!("expected metadata declaration");
        };
        assert_eq!(name, "Env");
        assert_eq!(*visibility, Visibility::Private);
        assert!(*retained_at_runtime);
        assert_eq!(
            targets,
            &[
                MetadataTarget::Type,
                MetadataTarget::TypeField,
                MetadataTarget::Initializer,
                MetadataTarget::Parameter,
            ]
        );
        assert_eq!(parameters.len(), 3);
        assert_eq!(parameters[0].name, "name");
        assert_eq!(parameters[0].ty, Type::String);
        assert!(parameters[0].default.is_none());
        assert_eq!(parameters[1].name, "required");
        assert!(parameters[1].default.is_some());
        assert_eq!(parameters[2].ty.to_string(), "Array<String>");
        let ExprKind::Array(elements) = &parameters[2].default.as_ref().unwrap().kind else {
            panic!("expected array default");
        };
        assert_eq!(elements.len(), 2);

        let Statement::Metadata {
            name,
            targets,
            parameters,
            retained_at_runtime,
            ..
        } = &statements[1]
        else {
            panic!("expected empty metadata declaration");
        };
        assert_eq!(name, "Empty");
        assert!(targets.is_empty());
        assert!(parameters.is_empty());
        assert!(!retained_at_runtime);
    }

    #[test]
    fn parses_metadata_on_all_supported_declaration_kinds() {
        let statements = parse(
            "@Route(\"type\") public type Config {\n\
                 @Route(\"field\") value: String\n\
             }\n\
             @Route(\"contract\") contract Api {\n\
                 @Route(\"contract method\") fun current(): String\n\
             }\n\
             @Route(\"extend\") extend type Config {\n\
                 @Inject init(@Inject value: String, @Inject other: String) {\n\
                     self.value = value\n\
                 }\n\
                 @Route(\"extend method\") static fun load(): String = \"value\"\n\
             }\n\
             @Route(\"function\") fun run(@Inject value: String): String = value",
        )
        .unwrap();

        let Statement::Type {
            metadata, fields, ..
        } = &statements[0]
        else {
            panic!("expected type");
        };
        assert_eq!(metadata[0].name, "Route");
        assert_eq!(fields[0].metadata[0].name, "Route");
        assert!(matches!(
            metadata[0].arguments[0].value.kind,
            ExprKind::String(_)
        ));

        let Statement::Contract {
            metadata, methods, ..
        } = &statements[1]
        else {
            panic!("expected contract");
        };
        assert_eq!(metadata.len(), 1);
        assert_eq!(methods[0].metadata[0].name, "Route");

        let Statement::ExtendType {
            metadata,
            initializer: Some(initializer),
            methods,
            ..
        } = &statements[2]
        else {
            panic!("expected type extension with initializer");
        };
        assert_eq!(metadata[0].name, "Route");
        assert_eq!(initializer.metadata[0].name, "Inject");
        assert_eq!(initializer.parameters.len(), 2);
        assert!(
            initializer
                .parameters
                .iter()
                .all(|parameter| parameter.metadata[0].name == "Inject")
        );
        assert_eq!(methods[0].metadata[0].name, "Route");
        assert!(methods[0].is_static);

        let Statement::Function {
            metadata,
            parameters,
            ..
        } = &statements[3]
        else {
            panic!("expected function");
        };
        assert_eq!(metadata[0].name, "Route");
        assert_eq!(parameters[0].metadata[0].name, "Inject");
    }

    #[test]
    fn parses_named_metadata_arguments_and_multiple_usages() {
        let statements = parse(
            "@Route(\"/users\", flags = [true, false])\n\
             @Cache\n\
             contract Users {}",
        )
        .unwrap();
        let Statement::Contract { metadata, .. } = &statements[0] else {
            panic!("expected contract");
        };
        assert_eq!(metadata.len(), 2);
        assert_eq!(metadata[0].line, 1);
        assert_eq!(metadata[0].column, 1);
        assert_eq!(metadata[1].line, 2);
        assert_eq!(metadata[0].arguments.len(), 2);
        assert!(metadata[0].arguments[0].name.is_none());
        assert_eq!(metadata[0].arguments[1].name.as_deref(), Some("flags"));
        let ExprKind::Array(elements) = &metadata[0].arguments[1].value.kind else {
            panic!("expected metadata array argument");
        };
        assert_eq!(elements.len(), 2);
        assert!(metadata[1].arguments.is_empty());
    }

    #[test]
    fn parses_metadata_of_and_typed_reflection_queries() {
        let statements = parse(
            "val info = metadataOf(Config)\n\
             val one = info.get<Route>()\n\
             val many = info.all<Route>()\n\
             val present = info.has<Route>()",
        )
        .unwrap();
        let Statement::Declaration {
            initializer: Some(initializer),
            ..
        } = &statements[0]
        else {
            panic!("expected metadataOf declaration");
        };
        assert!(matches!(
            &initializer.kind,
            ExprKind::MetadataOf { arguments } if arguments.len() == 1
        ));
        for (index, operation) in [
            ReflectionOperation::Get,
            ReflectionOperation::All,
            ReflectionOperation::Has,
        ]
        .into_iter()
        .enumerate()
        {
            let Statement::Declaration {
                initializer: Some(initializer),
                ..
            } = &statements[index + 1]
            else {
                panic!("expected reflection declaration");
            };
            assert!(matches!(
                &initializer.kind,
                ExprKind::ReflectionQuery { schema: Type::Named { name, arguments, .. }, operation: actual, .. }
                    if name == "Route" && arguments.is_empty() && *actual == operation
            ));
        }
    }

    #[test]
    fn reports_incomplete_metadata_syntax() {
        for (source, expected) in [
            ("@", "expected identifier"),
            ("@Env( type User", "expected `,`"),
            ("@Env(name = ) type User", "expected expression, found `)`"),
            ("metadata Env targets(TypeField) {}", "expected `[`"),
            (
                "metadata Env targets[TypeField",
                "expected `]` after metadata targets",
            ),
            (
                "metadata Env targets[Unknown] {}",
                "unknown metadata target `Unknown`",
            ),
            (
                "metadata Env targets[TypeField] { name String }",
                "expected `:`",
            ),
            ("@Env val value = 1", "metadata cannot be applied"),
            ("runtime type User", "expected `metadata`"),
        ] {
            assert_parse_error(source, expected);
        }
    }

    #[test]
    fn parses_generic_type_methods_and_extension_function() {
        let statements = parse(
            "type Box<T> { value: T }\n\
             extend type Box<T> {\n\
                 fun <R: Contract1 + Contract2> map(value: R): R = value\n\
                 static fun <R> of(value: R): R = value\n\
             }\n\
             fun <T, R> Box<T>.identity(value: R): R = value",
        )
        .unwrap();

        let Statement::ExtendType { methods, .. } = &statements[1] else {
            panic!("expected type extension");
        };
        assert_eq!(methods.len(), 2);
        assert_eq!(methods[0].type_parameters.len(), 1);
        assert_eq!(methods[0].type_parameters[0].name, "R");
        assert_eq!(methods[0].type_parameters[0].constraints.len(), 2);
        assert_eq!(methods[1].type_parameters.len(), 1);
        assert_eq!(methods[1].type_parameters[0].name, "R");

        let Statement::Function {
            type_parameters,
            receiver: Some(Type::Named { name, arguments }),
            ..
        } = &statements[2]
        else {
            panic!("expected generic extension function");
        };
        assert_eq!(type_parameters.len(), 2);
        assert_eq!(type_parameters[0].name, "T");
        assert_eq!(type_parameters[1].name, "R");
        assert_eq!(name, "Box");
        assert_eq!(arguments.len(), 1);
    }

    #[test]
    fn parses_generic_lambda_and_function_type() {
        let statements = parse("val identity: <T>(T) -> T = { <T> value: T -> value }").unwrap();

        let Statement::Declaration {
            annotation:
                Some(Type::Function {
                    type_parameters: annotation_parameters,
                    ..
                }),
            initializer: Some(initializer),
            ..
        } = &statements[0]
        else {
            panic!("expected generic function annotation");
        };
        assert_eq!(annotation_parameters.len(), 1);
        assert_eq!(annotation_parameters[0].name, "T");

        let ExprKind::Lambda {
            type_parameters,
            parameters,
            ..
        } = &initializer.kind
        else {
            panic!("expected generic lambda");
        };
        assert_eq!(type_parameters.len(), 1);
        assert_eq!(type_parameters[0].name, "T");
        assert_eq!(parameters.len(), 1);
        assert_eq!(parameters[0].ty.to_string(), "T");
    }

    #[test]
    fn reports_incomplete_generic_syntax() {
        for (source, expected) in [
            ("type Box<T", "expected `,` or `>` after type parameter"),
            ("type Box<T,", "expected `>` after type parameters"),
            (
                "val identity = { <T> value: T value }",
                "expected `,` or `->` after lambda parameter",
            ),
            (
                "val identity: <T> T = { <T> value: T -> value }",
                "expected `(` after type parameters",
            ),
        ] {
            assert_parse_error(source, expected);
        }
    }
}
