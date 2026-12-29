use std::collections::HashMap;

/// Идентификатор узла AST в таблице метаданных: (индекс модуля, строка, столбец).
pub(crate) type MetadataNodeId = (usize, usize, usize);

/// Значение аргумента метаданных после проверки типов.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MetadataValue {
    String(String),
    Number(String),
    Boolean(bool),
    Null,
    Array(Vec<MetadataValue>),
}

/// Экземпляр метаданных, привязанный к узлу AST: каноническое имя и значения аргументов в порядке объявления параметров.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CheckedMetadata {
    /// Каноническое (полное) имя объявления метаданных.
    canonical_name: String,
    /// Имена параметров в порядке объявления в `metadata`-блоке.
    parameter_names: Vec<String>,
    /// Значения аргументов, соответствующие `parameter_names` позиционно.
    values: Vec<MetadataValue>,
}

#[allow(dead_code)]
impl CheckedMetadata {
    /// Создаёт экземпляр метаданных; количество имён параметров должно совпадать с количеством значений.
    pub(crate) fn new(
        canonical_name: String,
        parameter_names: Vec<String>,
        values: Vec<MetadataValue>,
    ) -> Self {
        debug_assert_eq!(parameter_names.len(), values.len());
        Self {
            canonical_name,
            parameter_names,
            values,
        }
    }

    /// Возвращает каноническое имя объявления метаданных.
    pub(crate) fn canonical_name(&self) -> &str {
        &self.canonical_name
    }

    /// Возвращает все значения аргументов в порядке объявления параметров.
    pub(crate) fn values(&self) -> &[MetadataValue] {
        &self.values
    }

    /// Возвращает итератор пар (имя параметра, значение).
    pub(crate) fn entries(&self) -> impl Iterator<Item = (&str, &MetadataValue)> {
        self.parameter_names
            .iter()
            .map(String::as_str)
            .zip(self.values.iter())
    }

    /// Возвращает значение аргумента по имени параметра.
    pub(crate) fn value(&self, name: &str) -> Option<&MetadataValue> {
        self.parameter_names
            .iter()
            .position(|parameter| parameter == name)
            .map(|index| &self.values[index])
    }

    /// Возвращает строковое значение аргумента; паникует, если аргумент отсутствует или не строка.
    pub(crate) fn string(&self, name: &str) -> &str {
        match self.value(name) {
            Some(MetadataValue::String(value)) => value,
            _ => panic!("checked metadata parameter `{name}` is not a string"),
        }
    }

    /// Возвращает числовое значение аргумента; паникует, если аргумент отсутствует или не число.
    pub(crate) fn number(&self, name: &str) -> f64 {
        match self.value(name) {
            Some(MetadataValue::Number(value)) => value
                .parse()
                .expect("checked metadata number must be valid"),
            _ => panic!("checked metadata parameter `{name}` is not a number"),
        }
    }

    /// Возвращает логическое значение аргумента; паникует, если аргумент отсутствует или не логическое.
    pub(crate) fn boolean(&self, name: &str) -> bool {
        match self.value(name) {
            Some(MetadataValue::Boolean(value)) => *value,
            _ => panic!("checked metadata parameter `{name}` is not a boolean"),
        }
    }

    /// Возвращает `true`, если аргумент присутствует и равен `null`.
    pub(crate) fn is_null(&self, name: &str) -> bool {
        matches!(self.value(name), Some(MetadataValue::Null))
    }

    /// Возвращает массив значений аргумента; паникует, если аргумент отсутствует или не массив.
    pub(crate) fn array(&self, name: &str) -> &[MetadataValue] {
        match self.value(name) {
            Some(MetadataValue::Array(values)) => values,
            _ => panic!("checked metadata parameter `{name}` is not an array"),
        }
    }
}

/// Таблица проверенных метаданных, индексированная по узлам AST.
#[derive(Clone, Debug, Default)]
pub(crate) struct MetadataTable {
    /// Экземпляры метаданных по идентификатору узла AST.
    values: HashMap<MetadataNodeId, Vec<CheckedMetadata>>,
}

#[allow(dead_code)]
impl MetadataTable {
    /// Добавляет экземпляр метаданных к узлу AST.
    pub(crate) fn insert(&mut self, node: MetadataNodeId, metadata: CheckedMetadata) {
        self.values.entry(node).or_default().push(metadata);
    }

    /// Возвращает метаданные с указанным каноническим именем для узла AST.
    pub(crate) fn get(
        &self,
        node: MetadataNodeId,
        canonical_name: &str,
    ) -> Option<&CheckedMetadata> {
        self.values
            .get(&node)?
            .iter()
            .find(|metadata| metadata.canonical_name == canonical_name)
    }

    /// Возвращает все метаданные узла AST (пустой срез, если их нет).
    pub(crate) fn all(&self, node: MetadataNodeId) -> &[CheckedMetadata] {
        self.values.get(&node).map_or(&[], Vec::as_slice)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::{MetadataNodeId, MetadataTable, MetadataValue};
    use crate::compiler::ast::Statement;
    use crate::compiler::checker::Checker;
    use crate::compiler::lexer::Lexer;
    use crate::compiler::parser::Parser;
    use crate::compiler::project::{ResolvedProject, load_project};

    static PROJECT_ID: AtomicUsize = AtomicUsize::new(0);

    fn check(source: &str) -> (Vec<Statement>, MetadataTable) {
        let tokens = Lexer::new(source).tokenize().unwrap();
        let statements = Parser::new(tokens).parse_program().unwrap();
        let mut checker = Checker::new();
        checker.check_program(&statements).unwrap();
        (statements, checker.metadata_table)
    }

    fn check_project(files: &[(&str, &str)]) -> (ResolvedProject, MetadataTable) {
        let id = PROJECT_ID.fetch_add(1, Ordering::Relaxed);
        let root = PathBuf::from("target")
            .join("metadata-tests")
            .join(id.to_string());
        for (path, source) in files {
            let path = root.join("src").join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, source).unwrap();
        }
        let project = load_project(&root.join("src/app/main/Main.lynx")).unwrap();
        let mut checker = Checker::new();
        checker.set_extension_visibility(project.visible_extensions.clone());
        checker.check_program(&project.statements).unwrap();
        let table = checker.metadata_table;
        std::fs::remove_dir_all(root).unwrap();
        (project, table)
    }

    fn assert_marker(table: &MetadataTable, node: MetadataNodeId) {
        assert!(table.get(node, "Marker").is_some(), "missing node {node:?}");
    }

    #[test]
    fn normalizes_named_arguments_defaults_and_arrays() {
        let source = "metadata Env targets[TypeField] {\n\
                          name: String\n\
                          required: Boolean = true\n\
                          retries: Number = -1\n\
                          tags: [String] = [\"default\"]\n\
                          note: String? = null\n\
                      }\n\
                      type Config {\n\
                          @Env(tags = [\"one\", \"two\"], required = false, name = \"DB_HOST\") host: String\n\
                          @Env(\"DB_PORT\") port: Number\n\
                      }";
        let (statements, table) = check(source);
        let Statement::Type { fields, module, .. } = &statements[1] else {
            panic!("expected config type");
        };
        let first = table
            .get((*module, fields[0].line, fields[0].column), "Env")
            .unwrap();

        assert_eq!(first.canonical_name(), "Env");
        assert_eq!(first.string("name"), "DB_HOST");
        assert!(!first.boolean("required"));
        assert_eq!(first.number("retries"), -1.0);
        assert!(first.is_null("note"));
        assert_eq!(
            first.array("tags"),
            &[
                MetadataValue::String("one".to_string()),
                MetadataValue::String("two".to_string()),
            ]
        );
        assert_eq!(
            first.values(),
            &[
                MetadataValue::String("DB_HOST".to_string()),
                MetadataValue::Boolean(false),
                MetadataValue::Number("-1".to_string()),
                MetadataValue::Array(vec![
                    MetadataValue::String("one".to_string()),
                    MetadataValue::String("two".to_string()),
                ]),
                MetadataValue::Null,
            ]
        );

        let second = table
            .get((*module, fields[1].line, fields[1].column), "Env")
            .unwrap();
        assert_eq!(second.string("name"), "DB_PORT");
        assert!(second.boolean("required"));
        assert_eq!(second.number("retries"), -1.0);
        assert_eq!(
            second.array("tags"),
            &[MetadataValue::String("default".to_string())]
        );
        assert!(second.is_null("note"));

        assert_eq!(fields[0].metadata[0].arguments.len(), 3);
        assert_eq!(
            fields[0].metadata[0].arguments[0].name.as_deref(),
            Some("tags")
        );
        assert_eq!(fields[1].metadata[0].arguments.len(), 1);
    }

    #[test]
    fn keys_metadata_by_each_declaration_and_parameter_node() {
        let source = "metadata Marker targets[Type, TypeField, Contract, ContractMethod, ExtendType, ExtendTypeMethod, Initializer, Parameter, Method] {}\n\
                      @Marker type User { @Marker value: String }\n\
                      @Marker contract Named { @Marker fun name(@Marker prefix: String): String }\n\
                      @Marker extend type User {\n\
                          @Marker init(@Marker value: String) { self.value = value }\n\
                          @Marker fun name(@Marker prefix: String): String = prefix + self.value\n\
                      }\n\
                      @Marker fun run(@Marker value: String): String = value";
        let (statements, table) = check(source);

        let Statement::Type {
            fields,
            module,
            line,
            column,
            ..
        } = &statements[1]
        else {
            panic!("expected type");
        };
        assert_marker(&table, (*module, *line, *column));
        assert_marker(&table, (*module, fields[0].line, fields[0].column));

        let Statement::Contract {
            methods,
            module,
            line,
            column,
            ..
        } = &statements[2]
        else {
            panic!("expected contract");
        };
        assert_marker(&table, (*module, *line, *column));
        assert_marker(&table, (*module, methods[0].line, methods[0].column));
        assert_marker(
            &table,
            (
                *module,
                methods[0].parameters[0].line,
                methods[0].parameters[0].column,
            ),
        );

        let Statement::ExtendType {
            initializer,
            methods,
            module,
            line,
            column,
            ..
        } = &statements[3]
        else {
            panic!("expected extension");
        };
        assert_marker(&table, (*module, *line, *column));
        let initializer = initializer.as_ref().unwrap();
        assert_marker(&table, (*module, initializer.line, initializer.column));
        assert_marker(
            &table,
            (
                *module,
                initializer.parameters[0].line,
                initializer.parameters[0].column,
            ),
        );
        assert_marker(&table, (*module, methods[0].line, methods[0].column));
        assert_marker(
            &table,
            (
                *module,
                methods[0].parameters[0].line,
                methods[0].parameters[0].column,
            ),
        );

        let Statement::Function {
            parameters,
            module,
            line,
            column,
            ..
        } = &statements[4]
        else {
            panic!("expected function");
        };
        assert_marker(&table, (*module, *line, *column));
        assert_marker(&table, (*module, parameters[0].line, parameters[0].column));
    }

    #[test]
    fn separates_equal_source_positions_in_different_modules() {
        let (project, table) = check_project(&[
            (
                "app/main/Main.lynx",
                "package app.main\nimport app.first.First\nimport app.second.Second",
            ),
            (
                "app/meta/Metadata.lynx",
                "package app.meta\npublic metadata Env targets[Type] { name: String }",
            ),
            (
                "app/first/First.lynx",
                "package app.first\nimport app.meta.Env\n@Env(name = \"first\") type First",
            ),
            (
                "app/second/Second.lynx",
                "package app.second\nimport app.meta.Env\n@Env(name = \"other\") type Second",
            ),
        ]);
        let mut nodes = Vec::new();
        for name in ["app.first.First", "app.second.Second"] {
            let statement = project
                .statements
                .iter()
                .find(|statement| matches!(statement, Statement::Type { name: actual, .. } if actual == name))
                .unwrap();
            let Statement::Type {
                module,
                line,
                column,
                ..
            } = statement
            else {
                unreachable!();
            };
            nodes.push((*module, *line, *column));
        }

        assert_ne!(nodes[0].0, nodes[1].0);
        assert_eq!(nodes[0].1, nodes[1].1);
        assert_eq!(nodes[0].2, nodes[1].2);
        assert_eq!(
            table.get(nodes[0], "app.meta.Env").unwrap().string("name"),
            "first"
        );
        assert_eq!(
            table.get(nodes[1], "app.meta.Env").unwrap().string("name"),
            "other"
        );
    }
}
