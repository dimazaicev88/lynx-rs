#[derive(Debug)]
pub struct CompileError {
    message: String,
    line: usize,
    column: usize,
}
impl CompileError {
    pub(crate) fn new(message: impl Into<String>, line: usize, column: usize) -> Self {
        Self {
            message: message.into(),
            line,
            column,
        }
    }
    pub fn render(&self, source_name: &str, source: &str) -> String {
        let line = source
            .lines()
            .nth(self.line.saturating_sub(1))
            .unwrap_or("");
        format!(
            "{source_name}:{}:{}: error: {}\n{}\n{:>width$}^",
            self.line,
            self.column,
            self.message,
            line,
            "",
            width = self.column.saturating_sub(1)
        )
    }
}
