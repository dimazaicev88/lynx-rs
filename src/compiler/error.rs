/// Ошибка компиляции с привязкой к позиции в исходном коде.
#[derive(Debug)]
pub struct CompileError {
    /// Текст сообщения об ошибке.
    message: String,
    /// Номер строки (начиная с 1).
    line: usize,
    /// Номер столбца (начиная с 1).
    column: usize,
    /// Индекс модуля в проекте; 0 — основной файл.
    module: usize,
}
impl CompileError {
    /// Создаёт ошибку для основного модуля (модуль 0).
    pub(crate) fn new(message: impl Into<String>, line: usize, column: usize) -> Self {
        Self {
            message: message.into(),
            line,
            column,
            module: 0,
        }
    }
    /// Привязывает ошибку к модулю с указанным индексом.
    pub(crate) fn set_module(&mut self, module: usize) {
        self.module = module;
    }
    /// Возвращает индекс модуля, в котором возникла ошибка.
    pub(crate) fn module(&self) -> usize {
        self.module
    }
    /// Форматирует ошибку с указанием позиции, сообщения и фрагмента исходной строки с указателем на столбец.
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
