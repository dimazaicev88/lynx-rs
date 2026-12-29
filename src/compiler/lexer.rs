use super::error::CompileError;

/// Вид лексемы: идентификатор, число, строка, символ или конец файла.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum TokenKind {
    Ident,
    Number,
    String,
    Symbol,
    Eof,
}

/// Лексема исходного кода с текстом и позицией.
#[derive(Clone, Debug)]
pub(crate) struct Token {
    /// Вид лексемы.
    pub(crate) kind: TokenKind,
    /// Исходный текст лексемы.
    pub(crate) text: String,
    /// Номер строки начала лексемы (начиная с 1).
    pub(crate) line: usize,
    /// Номер столбца начала лексемы (начиная с 1).
    pub(crate) column: usize,
    /// `true`, если перед лексемой есть перенос строки (для ограничения точки с запятой).
    pub(crate) newline_before: bool,
}

/// Лексический анализатор, разбивающий исходный текст на лексемы.
pub(crate) struct Lexer<'a> {
    /// Исходный текст.
    source: &'a str,
    /// Итератор символов с их смещениями.
    chars: std::str::CharIndices<'a>,
    /// Текущий символ (смещение + символ).
    current: Option<(usize, char)>,
    /// Текущая строка (начиная с 1).
    line: usize,
    /// Текущий столбец (начиная с 1).
    column: usize,
}

impl<'a> Lexer<'a> {
    /// Создаёт лексер для исходного текста, позиция — начало файла.
    pub(crate) fn new(source: &'a str) -> Self {
        let mut chars = source.char_indices();
        let current = chars.next();
        Self {
            source,
            chars,
            current,
            line: 1,
            column: 1,
        }
    }
    /// Переходит к следующему символу, обновляя строку и столбец; возвращает пройденный символ.
    fn advance(&mut self) -> Option<(usize, char)> {
        let old = self.current.take()?;
        self.current = self.chars.next();
        if old.1 == '\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
        Some(old)
    }
    /// Возвращает текущий символ, не перемещаясь.
    fn peek(&self) -> Option<char> {
        self.current.map(|(_, ch)| ch)
    }
    /// Возвращает символ, следующий за текущим, не перемещаясь.
    fn peek_next(&self) -> Option<char> {
        let mut chars = self.source[self.current?.0..].chars();
        chars.next()?;
        chars.next()
    }
    /// Создаёт ошибку компиляции в текущей позиции.
    fn error(&self, message: impl Into<String>) -> CompileError {
        CompileError::new(message, self.line, self.column)
    }
    /// Разбивает весь исходный текст на лексемы; возвращает ошибку при недопустимом символе или незакрытом литерале/комментарии.
    pub(crate) fn tokenize(mut self) -> Result<Vec<Token>, CompileError> {
        let mut tokens = Vec::new();
        let mut newline_before = false;

        while let Some(ch) = self.peek() {
            if ch.is_whitespace() {
                if ch == '\n' {
                    newline_before = true;
                }
                self.advance();
                continue;
            }

            if ch == '/' && self.peek_next() == Some('/') {
                self.advance();
                self.advance();
                while self.peek().is_some_and(|next| next != '\n') {
                    self.advance();
                }
                continue;
            }

            if ch == '/' && self.peek_next() == Some('*') {
                let start_line = self.line;
                let start_column = self.column;
                self.advance();
                self.advance();
                let mut closed = false;
                while let Some(next) = self.peek() {
                    if next == '\n' {
                        newline_before = true;
                    }
                    if next == '*' && self.peek_next() == Some('/') {
                        self.advance();
                        self.advance();
                        closed = true;
                        break;
                    }
                    self.advance();
                }
                if !closed {
                    return Err(CompileError::new(
                        "unterminated block comment",
                        start_line,
                        start_column,
                    ));
                }
                continue;
            }

            let line = self.line;
            let column = self.column;
            let start = self
                .current
                .map(|(index, _)| index)
                .unwrap_or(self.source.len());
            let kind = if ch.is_alphabetic() || ch == '_' || ch == '$' {
                self.advance();
                while self
                    .peek()
                    .is_some_and(|next| next.is_alphanumeric() || next == '_' || next == '$')
                {
                    self.advance();
                }
                TokenKind::Ident
            } else if ch.is_ascii_digit() {
                self.advance();
                while self.peek().is_some_and(|next| next.is_ascii_digit()) {
                    self.advance();
                }
                if self.peek() == Some('.')
                    && self.peek_next().is_some_and(|next| next.is_ascii_digit())
                {
                    self.advance();
                    while self.peek().is_some_and(|next| next.is_ascii_digit()) {
                        self.advance();
                    }
                }
                TokenKind::Number
            } else if ch == '"' {
                self.advance();
                let mut terminated = false;
                while let Some(next) = self.peek() {
                    if next == '"' {
                        self.advance();
                        terminated = true;
                        break;
                    }
                    if next == '\n' || next == '\r' {
                        break;
                    }
                    if next == '\\' {
                        self.advance();
                        if self.peek().is_none() {
                            break;
                        }
                    }
                    self.advance();
                }
                if !terminated {
                    return Err(CompileError::new(
                        "unterminated string literal",
                        line,
                        column,
                    ));
                }
                TokenKind::String
            } else {
                const THREE_CHAR_SYMBOLS: [&str; 3] = ["===", "!==", "..."];
                const TWO_CHAR_SYMBOLS: [&str; 7] = ["==", "!=", "<=", ">=", "&&", "||", "->"];
                let remaining = &self.source[start..];
                let length = if THREE_CHAR_SYMBOLS
                    .iter()
                    .any(|symbol| remaining.starts_with(symbol))
                {
                    3
                } else if TWO_CHAR_SYMBOLS
                    .iter()
                    .any(|symbol| remaining.starts_with(symbol))
                {
                    2
                } else if "{}()[];,:.=+-*/%!<>?@".contains(ch) {
                    1
                } else {
                    return Err(self.error(format!("unexpected character `{ch}`")));
                };
                for _ in 0..length {
                    self.advance();
                }
                TokenKind::Symbol
            };

            let end = self
                .current
                .map(|(index, _)| index)
                .unwrap_or(self.source.len());
            tokens.push(Token {
                kind,
                text: self.source[start..end].to_string(),
                line,
                column,
                newline_before,
            });
            newline_before = false;
        }

        tokens.push(Token {
            kind: TokenKind::Eof,
            text: String::new(),
            line: self.line,
            column: self.column,
            newline_before,
        });
        Ok(tokens)
    }
}
