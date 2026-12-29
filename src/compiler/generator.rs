use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use super::ast::{
    Argument, CatchClause, EnumVariant, EnumVariantFields, Expr, ExprKind, FunctionBody, MatchArm,
    Parameter, Pattern, ReflectionOperation, Statement, Type, TypeField, TypeInitializer,
    TypeMethod, TypeParameter, Visibility, extension_setter_symbol, extension_symbol,
};
use super::env;
use super::metadata::{MetadataNodeId, MetadataTable, MetadataValue};
use super::parser::binary_precedence;

/// Заменяет символы, недопустимые в JS-идентификаторе, на `$`, оставляя буквы, цифры, `_` и `$`.
pub(crate) fn js_symbol(name: &str) -> String {
    name.chars()
        .map(|character| {
            if character.is_alphanumeric() || character == '_' || character == '$' {
                character
            } else {
                '$'
            }
        })
        .collect()
}

/// JS-хелпер `$withError`: оборачивает ошибку, добавляя контекст (`rootCause`, `context`).
const ERROR_HELPER: &str = "function $withError(action, message) {\n    try {\n        return action();\n    } catch (error) {\n        const wrapped = Object.assign(Object.create(Object.getPrototypeOf(error)), error);\n        wrapped.rootCause = error.rootCause ?? error;\n        wrapped.context = error.context === undefined ? [message] : [...error.context, message];\n        throw wrapped;\n    }\n}\n";

/// JS-классы вариантов ошибки чтения переменных окружения (`EnvError$*`).
const ENV_ERROR_HELPER: &str = "class EnvError$Missing {\n    constructor(variable, field) {\n        this.$tag = 0;\n        this.$envError = 0;\n        this._0 = variable;\n        this._1 = field;\n    }\n}\nclass EnvError$InvalidNumber {\n    constructor(variable, field, value) {\n        this.$tag = 1;\n        this.$envError = 1;\n        this._0 = variable;\n        this._1 = field;\n        this._2 = value;\n    }\n}\nclass EnvError$InvalidBoolean {\n    constructor(variable, field, value) {\n        this.$tag = 2;\n        this.$envError = 2;\n        this._0 = variable;\n        this._1 = field;\n        this._2 = value;\n    }\n}\n";

/// JS-хелпер `$descriptor`: объект отражения с доступом к полям, методам и метаданным.
const REFLECTION_HELPER: &str = "function $descriptor(name, fields, extensions, methods, metadata) {\n    return {\n        name,\n        fields,\n        extensions,\n        methods,\n        metadata,\n        field(name) {\n            return this.fields.find((field) => field.name === name) ?? null;\n        },\n        method(name) {\n            return this.methods.find((method) => method.name === name) ?? null;\n        },\n        get(schema) {\n            const entry = this.metadata.find((entry) => entry[0] === schema);\n            return entry === undefined ? null : entry[1];\n        },\n        all(schema) {\n            return this.metadata.filter((entry) => entry[0] === schema).map((entry) => entry[1]);\n        },\n        has(schema) {\n            return this.metadata.some((entry) => entry[0] === schema);\n        },\n    };\n}\n";

/// Определение контракта, собранное генератором из всех операторов программы.
#[derive(Clone)]
struct ContractDefinition {
    /// Параметры типа контракта.
    type_parameters: Vec<TypeParameter>,
    /// Родительские контракты.
    parents: Vec<Type>,
    /// Методы контракта.
    methods: Vec<TypeMethod>,
}

/// Расширение типа: инициализатор и методы, включая реализации методов контрактов.
#[derive(Clone, Default)]
struct TypeExtension {
    /// Инициализатор расширения.
    initializer: Option<TypeInitializer>,
    /// Методы расширения.
    methods: Vec<TypeMethod>,
}

/// Данные типа для генерации отражения.
#[derive(Clone)]
struct ReflectionType {
    /// Индекс модуля объявления.
    module: usize,
    /// Номер строки объявления.
    line: usize,
    /// Номер столбца объявления.
    column: usize,
    /// Поля типа.
    fields: Vec<TypeField>,
}

/// Данные контракта для генерации отражения.
#[derive(Clone)]
struct ReflectionContract {
    /// Индекс модуля объявления.
    module: usize,
    /// Номер строки объявления.
    line: usize,
    /// Номер столбца объявления.
    column: usize,
    /// Методы контракта.
    methods: Vec<TypeMethod>,
}

/// Данные одного расширения типа для генерации отражения.
#[derive(Clone)]
struct ReflectionExtension {
    /// Индекс модуля объявления.
    module: usize,
    /// Номер строки объявления.
    line: usize,
    /// Номер столбца объявления.
    column: usize,
    /// Методы расширения.
    methods: Vec<TypeMethod>,
}

/// Контекст генерации: собранные из программы объявления и состояние генерации.
#[derive(Default)]
struct Context {
    /// Параметры обычных функций по имени.
    functions: HashMap<String, Vec<Parameter>>,
    /// Поля типов по имени.
    types: HashMap<String, Vec<TypeField>>,
    /// Расширения типов по имени.
    extensions: HashMap<String, TypeExtension>,
    /// Определения контрактов по имени.
    contracts: HashMap<String, ContractDefinition>,
    /// Параметры методов по имени метода или `Тип.метод`.
    method_parameters: HashMap<String, Vec<Parameter>>,
    /// Варианты перечислений по имени.
    enums: HashMap<String, Vec<EnumVariant>>,
    /// Имена JS-функций вызовов расширений по позиции вызова.
    extension_calls: HashMap<(usize, usize, usize), String>,
    /// Имена JS-геттеров расширений по позиции чтения свойства.
    extension_getters: HashMap<(usize, usize, usize), String>,
    /// Имена JS-сеттеров расширений по позиции присваивания.
    extension_setters: HashMap<(usize, usize, usize), String>,
    /// Таблица проверенных метаданных.
    metadata_table: MetadataTable,
    /// Метаданные, запрошенные во время выполнения (включаются в отражение).
    runtime_metadata_queries: HashSet<String>,
    /// Данные типов для отражения по имени.
    reflection_types: HashMap<String, ReflectionType>,
    /// Данные контрактов для отражения по имени.
    reflection_contracts: HashMap<String, ReflectionContract>,
    /// Данные расширений для отражения по имени типа.
    reflection_extensions: HashMap<String, Vec<ReflectionExtension>>,
    /// `true`, если в коде используется отражение (нужен хелпер `$descriptor`).
    reflection_used: Cell<bool>,
    /// Параметры функций-расширений по их уникальному символу.
    extension_parameters: HashMap<String, Vec<Parameter>>,
    /// `true`, пока генерируется тело функции-расширения (`self` не заменяется на `this`).
    extension_self: Cell<bool>,
    /// `true`, когда генерируется модуль — публичные объявления экспортируются.
    export_public: bool,
    /// `true`, если используется хелпер `$withError`.
    error_helper_used: Cell<bool>,
    /// `true`, если используются классы `EnvError$*`.
    env_error_used: Cell<bool>,
}

/// Генератор JS-кода по AST программы Lynx.
pub(crate) struct Generator {
    /// Накапливаемый вывод.
    output: String,
    /// Текущий уровень отступа.
    indent: usize,
    /// Контекст генерации.
    context: Context,
}

impl Generator {
    /// Создаёт генератор с данными, собранными проверяющим (вызовы/геттеры/сеттеры расширений, метаданные, запросы отражения).
    pub(crate) fn new(
        extension_calls: HashMap<(usize, usize, usize), String>,
        extension_getters: HashMap<(usize, usize, usize), String>,
        extension_setters: HashMap<(usize, usize, usize), String>,
        metadata_table: MetadataTable,
        runtime_metadata_queries: HashSet<String>,
    ) -> Self {
        Self {
            output: String::new(),
            indent: 0,
            context: Context {
                extension_calls,
                extension_getters,
                extension_setters,
                metadata_table,
                runtime_metadata_queries,
                ..Context::default()
            },
        }
    }

    /// Генерирует JS-код для однофайловой программы.
    pub(crate) fn generate(self, statements: &[Statement]) -> String {
        self.generate_selected(statements, statements, false)
    }

    /// Генерирует JS-код модуля: все операторы программы участвуют в контексте, выводятся только `selected`, публичное экспортируется.
    pub(crate) fn generate_module(
        self,
        statements: &[Statement],
        selected: &[Statement],
    ) -> String {
        self.generate_selected(statements, selected, true)
    }

    /// Собирает контекст из всех операторов и генерирует код для `selected`, добавляя используемые JS-хелперы в начало вывода.
    fn generate_selected(
        mut self,
        statements: &[Statement],
        selected: &[Statement],
        export_public: bool,
    ) -> String {
        self.context.export_public = export_public;
        self.context.functions = statements
            .iter()
            .filter_map(|statement| match statement {
                Statement::Function {
                    name,
                    receiver: None,
                    parameters,
                    ..
                } => Some((name.clone(), parameters.clone())),
                _ => None,
            })
            .collect();
        for statement in statements {
            if let Statement::Function {
                name,
                receiver: Some(_),
                parameters,
                line,
                column,
                module,
                ..
            } = statement
            {
                self.context.extension_parameters.insert(
                    extension_symbol(name, *module, *line, *column),
                    parameters.clone(),
                );
            }
        }
        self.context.types = statements
            .iter()
            .filter_map(|statement| match statement {
                Statement::Type { name, fields, .. } => Some((name.clone(), fields.clone())),
                _ => None,
            })
            .collect();
        self.context.contracts = statements
            .iter()
            .filter_map(|statement| match statement {
                Statement::Contract {
                    name,
                    type_parameters,
                    parents,
                    methods,
                    ..
                } => Some((
                    name.clone(),
                    ContractDefinition {
                        type_parameters: type_parameters.clone(),
                        parents: parents.clone(),
                        methods: methods.clone(),
                    },
                )),
                _ => None,
            })
            .collect();
        for statement in statements {
            let Statement::ExtendType {
                name,
                contracts,
                initializer,
                methods,
                ..
            } = statement
            else {
                continue;
            };
            let mut all_methods = methods.clone();
            for contract in contracts {
                for method in contract_methods(contract, &self.context) {
                    if !matches!(method.body, FunctionBody::Abstract)
                        && !all_methods.iter().any(|other| other.name == method.name)
                    {
                        all_methods.push(method);
                    }
                }
            }
            let extension = self.context.extensions.entry(name.clone()).or_default();
            if initializer.is_some() {
                extension.initializer = initializer.clone();
            }
            extension.methods.extend(all_methods.clone());
            for method in all_methods {
                self.context
                    .method_parameters
                    .insert(method.name.clone(), method.parameters.clone());
                self.context
                    .method_parameters
                    .insert(format!("{name}.{}", method.name), method.parameters.clone());
            }
        }
        for statement in statements {
            match statement {
                Statement::Type {
                    name,
                    fields,
                    module,
                    line,
                    column,
                    ..
                } => {
                    self.context.reflection_types.insert(
                        name.clone(),
                        ReflectionType {
                            module: *module,
                            line: *line,
                            column: *column,
                            fields: fields.clone(),
                        },
                    );
                }
                Statement::Contract {
                    name,
                    methods,
                    module,
                    line,
                    column,
                    ..
                } => {
                    self.context.reflection_contracts.insert(
                        name.clone(),
                        ReflectionContract {
                            module: *module,
                            line: *line,
                            column: *column,
                            methods: methods.clone(),
                        },
                    );
                }
                Statement::ExtendType {
                    name,
                    methods,
                    module,
                    line,
                    column,
                    ..
                } => {
                    self.context
                        .reflection_extensions
                        .entry(name.clone())
                        .or_default()
                        .push(ReflectionExtension {
                            module: *module,
                            line: *line,
                            column: *column,
                            methods: methods.clone(),
                        });
                }
                _ => {}
            }
        }
        self.context.enums = statements
            .iter()
            .filter_map(|statement| match statement {
                Statement::Enum { name, variants, .. } => Some((name.clone(), variants.clone())),
                _ => None,
            })
            .collect();
        self.context
            .enums
            .entry(env::ENV_ERROR.to_string())
            .or_insert_with(env::error_variants);
        self.statements(selected);
        let output = if self.context.reflection_used.get() {
            format!("{REFLECTION_HELPER}{}", self.output)
        } else {
            self.output
        };
        let output = if self.context.env_error_used.get() {
            format!("{ENV_ERROR_HELPER}{output}")
        } else {
            output
        };
        if self.context.error_helper_used.get() {
            format!("{ERROR_HELPER}\n{output}")
        } else {
            output
        }
    }

    /// Генерирует код для последовательности операторов.
    fn statements(&mut self, statements: &[Statement]) {
        for statement in statements {
            self.statement(statement);
        }
    }

    /// Генерирует код для одного оператора.
    fn statement(&mut self, statement: &Statement) {
        let padding = "    ".repeat(self.indent);
        match statement {
            Statement::Package { .. }
            | Statement::Import { .. }
            | Statement::Metadata { .. }
            | Statement::Contract { .. }
            | Statement::ExtendType { .. } => {}
            Statement::Type {
                name,
                fields,
                visibility,
                module,
                ..
            } => self.type_declaration(name, fields, *visibility, *module),
            Statement::Enum {
                name,
                variants,
                visibility,
                ..
            } => self.enum_declaration(name, variants, *visibility),
            Statement::Function {
                name,
                receiver,
                parameters,
                body,
                line,
                column,
                module,
                visibility,
                ..
            } => {
                let is_extension = receiver.is_some();
                let name = if is_extension {
                    extension_symbol(name, *module, *line, *column)
                } else {
                    name.clone()
                };
                self.function(&name, parameters, body, is_extension, *visibility);
            }
            Statement::ExtensionProperty {
                name,
                ty: _,
                receiver: _,
                mutable: _,
                getter,
                setter,
                line,
                column,
                module,
                visibility,
            } => {
                self.function(
                    &extension_symbol(name, *module, *line, *column),
                    &[],
                    getter,
                    true,
                    *visibility,
                );
                if let Some(setter) = setter {
                    let parameter = Parameter {
                        name: setter.parameter.clone(),
                        ty: Type::Void,
                        default: None,
                        variadic: false,
                        metadata: Vec::new(),
                        line: setter.line,
                        column: setter.column,
                    };
                    self.function(
                        &extension_setter_symbol(name, *module, *line, *column),
                        &[parameter],
                        &setter.body,
                        true,
                        *visibility,
                    );
                }
            }
            Statement::Declaration {
                name,
                mutable,
                initializer,
                ..
            } => {
                let keyword = if *mutable { "let" } else { "const" };
                self.output.push_str(&padding);
                self.output.push_str(keyword);
                self.output.push(' ');
                self.output.push_str(name);
                if let Some(initializer) = initializer {
                    self.output.push_str(" = ");
                    self.output
                        .push_str(&expression(initializer, 0, &self.context));
                }
                self.output.push_str(";\n");
            }
            Statement::Assignment { name, value, .. } => {
                self.output.push_str(&format!(
                    "{padding}{name} = {};\n",
                    expression(value, 0, &self.context)
                ));
            }
            Statement::FieldAssignment {
                target,
                name,
                value,
                line,
                column,
            } => {
                if let Some(setter) =
                    self.context
                        .extension_setters
                        .get(&(target.module, *line, *column))
                {
                    self.output.push_str(&format!(
                        "{padding}{setter}({}, {});\n",
                        expression(target, 0, &self.context),
                        expression(value, 0, &self.context)
                    ));
                } else {
                    self.output.push_str(&format!(
                        "{padding}{}.{} = {};\n",
                        expression(target, 8, &self.context),
                        name,
                        expression(value, 0, &self.context)
                    ));
                }
            }
            Statement::Return { value, .. } => {
                self.output.push_str(&padding);
                self.output.push_str("return");
                if let Some(value) = value {
                    self.output.push(' ');
                    self.output.push_str(&expression(value, 0, &self.context));
                }
                self.output.push_str(";\n");
            }
            Statement::Raise { value, .. } => {
                self.output.push_str(&format!(
                    "{padding}throw {};\n",
                    expression(value, 0, &self.context)
                ));
            }
            Statement::Try { body, catches, .. } => self.try_statement(body, catches),
            Statement::Expression(expr) => {
                self.output.push_str(&format!(
                    "{padding}{};\n",
                    expression(expr, 0, &self.context)
                ));
            }
            Statement::Block(statements) => {
                self.output.push_str(&format!("{padding}{{\n"));
                self.indent += 1;
                self.statements(statements);
                self.indent -= 1;
                self.output.push_str(&format!("{padding}}}\n"));
            }
            Statement::If {
                condition,
                then_branch,
                else_branch,
            } => self.if_statement(condition, then_branch, else_branch.as_deref(), false),
            Statement::For {
                initializer,
                condition,
                post,
                body,
            } => self.for_statement(
                initializer.as_deref(),
                condition.as_ref(),
                post.as_deref(),
                body,
            ),
            Statement::Break { .. } => self.output.push_str(&format!("{padding}break;\n")),
            Statement::Continue { .. } => {
                self.output.push_str(&format!("{padding}continue;\n"));
            }
        }
    }

    /// Генерирует JS-класс типа: конструктор из полей или инициализатора расширения, метод `fromEnv` при наличии метаданных `core.Env`, методы расширений.
    fn type_declaration(
        &mut self,
        name: &str,
        fields: &[TypeField],
        visibility: Visibility,
        module: usize,
    ) {
        let padding = "    ".repeat(self.indent);
        let extension = self
            .context
            .extensions
            .get(name)
            .cloned()
            .unwrap_or_default();
        let has_env = fields.iter().any(|field| {
            self.context
                .metadata_table
                .get((module, field.line, field.column), env::ENV_SCHEMA)
                .is_some()
        });
        if has_env {
            self.context.env_error_used.set(true);
        }
        let js_name = js_symbol(name);
        let export = if self.context.export_public && visibility == Visibility::Public {
            "export "
        } else {
            ""
        };
        self.output
            .push_str(&format!("{padding}{export}class {js_name} {{\n"));
        if let Some(initializer) = &extension.initializer {
            let parameters = js_parameters(&initializer.parameters, &self.context);
            self.output
                .push_str(&format!("{padding}    constructor({parameters}) {{\n"));
            self.indent += 2;
            for field in fields {
                if let Some(default) = &field.default {
                    self.output.push_str(&format!(
                        "{}this.{} = {};\n",
                        "    ".repeat(self.indent),
                        field.name,
                        expression(default, 0, &self.context)
                    ));
                }
            }
            self.statements(&initializer.body);
            self.indent -= 2;
            self.output.push_str(&format!("{padding}    }}\n"));
        } else {
            let parameters = fields
                .iter()
                .map(|field| {
                    let default = field
                        .default
                        .as_ref()
                        .map(|default| format!(" = {}", expression(default, 0, &self.context)))
                        .unwrap_or_default();
                    format!("{}{default}", field.name)
                })
                .collect::<Vec<_>>()
                .join(", ");
            self.output
                .push_str(&format!("{padding}    constructor({parameters}) {{\n"));
            for field in fields {
                self.output
                    .push_str(&format!("{padding}        this.{0} = {0};\n", field.name));
            }
            self.output.push_str(&format!("{padding}    }}\n"));
        }
        self.indent += 1;
        if has_env {
            self.generate_from_env_method(
                name,
                &js_name,
                fields,
                module,
                extension.initializer.as_ref(),
            );
        }
        for method in extension.methods {
            self.type_method(&method);
        }
        self.indent -= 1;
        self.output.push_str(&format!("{padding}}}\n"));
    }

    /// Генерирует статический метод `fromEnv`: читает переменные окружения для полей с метаданными `core.Env`, валидирует и приводит их к типам полей, бросая `EnvError*`.
    fn generate_from_env_method(
        &mut self,
        name: &str,
        js_name: &str,
        fields: &[TypeField],
        module: usize,
        initializer: Option<&TypeInitializer>,
    ) {
        let padding = "    ".repeat(self.indent);
        self.output
            .push_str(&format!("{padding}static {}() {{\n", env::FROM_ENV));
        self.indent += 1;
        let display_name = name.rsplit('.').next().unwrap_or(name);
        for field in fields {
            let Some(metadata) = self
                .context
                .metadata_table
                .get((module, field.line, field.column), env::ENV_SCHEMA)
            else {
                continue;
            };
            let padding = "    ".repeat(self.indent);
            let variable = js_string_literal(metadata.string("name"));
            let field_path = js_string_literal(&format!("{display_name}.{}", field.name));
            self.output.push_str(&format!(
                "{padding}let {} = process.env[{variable}];\n",
                field.name
            ));
            self.output
                .push_str(&format!("{padding}if ({} === undefined) {{\n", field.name));
            self.indent += 1;
            let padding = "    ".repeat(self.indent);
            if let Some(default) = &field.default {
                self.output.push_str(&format!(
                    "{padding}{} = {};\n",
                    field.name,
                    expression(default, 0, &self.context)
                ));
            } else if metadata.boolean("required") && !matches!(field.ty, Type::Nullable(_)) {
                self.output.push_str(&format!(
                    "{padding}throw new EnvError$Missing({variable}, {field_path});\n"
                ));
            } else {
                self.output
                    .push_str(&format!("{padding}{} = null;\n", field.name));
            }
            self.indent -= 1;
            let value_type = match &field.ty {
                Type::Nullable(inner) => inner.as_ref(),
                other => other,
            };
            if matches!(value_type, Type::Number | Type::Boolean) {
                let padding = "    ".repeat(self.indent);
                self.output.push_str(&format!("{padding}}} else {{\n"));
                self.indent += 1;
                let padding = "    ".repeat(self.indent);
                if matches!(value_type, Type::Number) {
                    self.output.push_str(&format!(
                        "{padding}const $number_{0} = Number({0});\n",
                        field.name
                    ));
                    self.output.push_str(&format!(
                        "{padding}if ({0}.trim() === \"\" || !Number.isFinite($number_{0})) {{\n",
                        field.name
                    ));
                    self.output.push_str(&format!(
                        "{padding}    throw new EnvError$InvalidNumber({variable}, {field_path}, {});\n",
                        field.name
                    ));
                    self.output.push_str(&format!("{padding}}}\n"));
                    self.output
                        .push_str(&format!("{padding}{0} = $number_{0};\n", field.name));
                } else {
                    self.output.push_str(&format!(
                        "{padding}if ({0} !== \"true\" && {0} !== \"false\") {{\n",
                        field.name
                    ));
                    self.output.push_str(&format!(
                        "{padding}    throw new EnvError$InvalidBoolean({variable}, {field_path}, {});\n",
                        field.name
                    ));
                    self.output.push_str(&format!("{padding}}}\n"));
                    self.output
                        .push_str(&format!("{padding}{0} = {0} === \"true\";\n", field.name));
                }
                self.indent -= 1;
            }
            let padding = "    ".repeat(self.indent);
            self.output.push_str(&format!("{padding}}}\n"));
        }
        let arguments = if let Some(initializer) = initializer {
            initializer
                .parameters
                .iter()
                .map(|parameter| {
                    let field = fields.iter().find(|field| field.name == parameter.name);
                    if let Some(field) = field {
                        if self
                            .context
                            .metadata_table
                            .get((module, field.line, field.column), env::ENV_SCHEMA)
                            .is_some()
                        {
                            field.name.clone()
                        } else if let Some(default) = &field.default {
                            expression(default, 0, &self.context)
                        } else {
                            "undefined".to_string()
                        }
                    } else {
                        "undefined".to_string()
                    }
                })
                .collect::<Vec<_>>()
        } else {
            fields
                .iter()
                .map(|field| {
                    if self
                        .context
                        .metadata_table
                        .get((module, field.line, field.column), env::ENV_SCHEMA)
                        .is_some()
                    {
                        field.name.clone()
                    } else {
                        expression(field.default.as_ref().unwrap(), 0, &self.context)
                    }
                })
                .collect::<Vec<_>>()
        };
        let padding = "    ".repeat(self.indent);
        self.output.push_str(&format!(
            "{padding}return new {js_name}({});\n",
            arguments.join(", ")
        ));
        self.indent -= 1;
        self.output.push_str(&format!("{padding}}}\n"));
    }

    /// Генерирует JS-метод класса из метода типа или расширения.
    fn type_method(&mut self, method: &TypeMethod) {
        let padding = "    ".repeat(self.indent);
        let parameters = js_parameters(&method.parameters, &self.context);
        let static_keyword = if method.is_static { "static " } else { "" };
        self.output.push_str(&format!(
            "{padding}{static_keyword}{}({parameters}) {{\n",
            method.name
        ));
        self.indent += 1;
        match &method.body {
            FunctionBody::Block(statements) => self.statements(statements),
            FunctionBody::Expression(expression_body) => {
                let padding = "    ".repeat(self.indent);
                self.output.push_str(&format!(
                    "{padding}return {};\n",
                    expression(expression_body, 0, &self.context)
                ));
            }
            FunctionBody::Abstract => unreachable!(),
        }
        self.indent -= 1;
        self.output.push_str(&format!("{padding}}}\n"));
    }

    /// Генерирует варианты перечисления: единичный вариант как замороженный объект с `$tag`, варианты с полями — как классы.
    fn enum_declaration(
        &mut self,
        enum_name: &str,
        variants: &[EnumVariant],
        visibility: Visibility,
    ) {
        let padding = "    ".repeat(self.indent);
        let export = self.context.export_public && visibility == Visibility::Public;
        let enum_name = js_symbol(enum_name);
        for (tag, variant) in variants.iter().enumerate() {
            let name = format!("{}${}", js_symbol(&enum_name), variant.name);
            match &variant.fields {
                EnumVariantFields::Unit => {
                    let export_keyword = if export { "export " } else { "" };
                    self.output.push_str(&format!(
                        "{padding}{export_keyword}const {name} = Object.freeze({{ $tag: {tag} }});\n\n"
                    ));
                }
                EnumVariantFields::Tuple(fields) => {
                    let parameters = (0..fields.len())
                        .map(|index| format!("_{index}"))
                        .collect::<Vec<_>>();
                    self.enum_class(&name, tag, &parameters, &parameters, &padding, export);
                }
                EnumVariantFields::Struct(fields) => {
                    let parameters = fields
                        .iter()
                        .map(|field| field.name.clone())
                        .collect::<Vec<_>>();
                    self.enum_class(&name, tag, &parameters, &parameters, &padding, export);
                }
            }
        }
    }

    /// Генерирует JS-класс одного варианта перечисления с присваиванием `$tag` и полей в конструкторе.
    fn enum_class(
        &mut self,
        name: &str,
        tag: usize,
        parameters: &[String],
        fields: &[String],
        padding: &str,
        export: bool,
    ) {
        let export = if export { "export " } else { "" };
        self.output.push_str(&format!(
            "{padding}{export}class {name} {{\n{padding}    constructor({}) {{\n",
            parameters.join(", ")
        ));
        self.output
            .push_str(&format!("{padding}        this.$tag = {tag};\n"));
        for (parameter, field) in parameters.iter().zip(fields) {
            self.output
                .push_str(&format!("{padding}        this.{field} = {parameter};\n"));
        }
        self.output
            .push_str(&format!("{padding}    }}\n{padding}}}\n\n"));
    }

    /// Генерирует JS-функцию из объявления функции; функции-расширения получают первым параметром `self`.
    fn function(
        &mut self,
        name: &str,
        parameters: &[Parameter],
        body: &FunctionBody,
        is_extension: bool,
        visibility: Visibility,
    ) {
        let padding = "    ".repeat(self.indent);
        let previous_self = self.context.extension_self.replace(is_extension);
        let mut parameters = parameters
            .iter()
            .map(|parameter| {
                let mut result = String::new();
                if parameter.variadic {
                    result.push_str("...");
                }
                result.push_str(&parameter.name);
                if let Some(default) = &parameter.default {
                    result.push_str(" = ");
                    result.push_str(&expression(default, 0, &self.context));
                }
                result
            })
            .collect::<Vec<_>>();
        if is_extension {
            parameters.insert(0, "self".to_string());
        }
        let parameters = parameters.join(", ");
        let name = js_symbol(name);
        let export = if self.context.export_public && visibility == Visibility::Public {
            "export "
        } else {
            ""
        };
        self.output.push_str(&format!(
            "{padding}{export}function {name}({parameters}) {{\n"
        ));
        self.indent += 1;
        match body {
            FunctionBody::Block(statements) => self.statements(statements),
            FunctionBody::Expression(expression_body) => {
                let padding = "    ".repeat(self.indent);
                self.output.push_str(&format!(
                    "{padding}return {};\n",
                    expression(expression_body, 0, &self.context)
                ));
            }
            FunctionBody::Abstract => unreachable!(),
        }
        self.indent -= 1;
        self.output.push_str(&format!("{padding}}}\n"));
        self.context.extension_self.set(previous_self);
    }

    /// Генерирует блок `try` с цепочкой `if/else if` по типам ошибок и повторным выбросом непойманной ошибки.
    fn try_statement(&mut self, body: &[Statement], catches: &[CatchClause]) {
        let padding = "    ".repeat(self.indent);
        self.output.push_str(&format!("{padding}try {{\n"));
        self.indent += 1;
        self.statements(body);
        self.indent -= 1;
        self.output
            .push_str(&format!("{padding}}} catch ($error) {{\n"));
        self.indent += 1;
        for (index, catch) in catches.iter().enumerate() {
            let padding = "    ".repeat(self.indent);
            let keyword = if index == 0 { "if" } else { "else if" };
            let condition = catch_condition(catch, &self.context);
            self.output
                .push_str(&format!("{padding}{keyword} ({condition}) {{\n"));
            self.indent += 1;
            let binding_padding = "    ".repeat(self.indent);
            self.output.push_str(&format!(
                "{binding_padding}const {} = $error;\n",
                catch.error_name
            ));
            if let Some(variant_name) = &catch.variant {
                let variant = self
                    .context
                    .enums
                    .get(&catch.error_type)
                    .and_then(|variants| {
                        variants
                            .iter()
                            .find(|variant| variant.name == *variant_name)
                    })
                    .unwrap();
                for (index, binding) in catch.bindings.iter().enumerate() {
                    let Some(name) = &binding.name else {
                        continue;
                    };
                    let field = match (&variant.fields, &binding.field) {
                        (EnumVariantFields::Tuple(_), _) => format!("_{index}"),
                        (EnumVariantFields::Struct(_), Some(field)) => field.clone(),
                        _ => continue,
                    };
                    self.output.push_str(&format!(
                        "{binding_padding}const {name} = $error.{field};\n"
                    ));
                }
            }
            self.statements(&catch.body);
            self.indent -= 1;
            self.output.push_str(&format!("{padding}}}\n"));
        }
        let padding = "    ".repeat(self.indent);
        self.output.push_str(&format!(
            "{padding}else {{\n{padding}    throw $error;\n{padding}}}\n"
        ));
        self.indent -= 1;
        self.output
            .push_str(&format!("{}}}\n", "    ".repeat(self.indent)));
    }

    /// Генерирует цикл: `while` без инициализации и пост-итерации, иначе классический `for`.
    fn for_statement(
        &mut self,
        initializer: Option<&Statement>,
        condition: Option<&Expr>,
        post: Option<&Statement>,
        body: &[Statement],
    ) {
        let padding = "    ".repeat(self.indent);
        self.output.push_str(&padding);
        if initializer.is_none() && post.is_none() {
            let condition = condition
                .map(|condition| expression(condition, 0, &self.context))
                .unwrap_or_else(|| "true".to_string());
            self.output.push_str(&format!("while ({condition}) {{\n"));
        } else {
            let initializer = initializer
                .map(|statement| for_component(statement, &self.context))
                .unwrap_or_default();
            let condition = condition
                .map(|condition| expression(condition, 0, &self.context))
                .unwrap_or_default();
            let post = post
                .map(|statement| for_component(statement, &self.context))
                .unwrap_or_default();
            self.output
                .push_str(&format!("for ({initializer}; {condition}; {post}) {{\n"));
        }
        self.indent += 1;
        self.statements(body);
        self.indent -= 1;
        self.output.push_str(&format!("{padding}}}\n"));
    }

    /// Генерирует условный оператор; вложенный `if` в ветви `else` выводится в одну строку (`else if`).
    fn if_statement(
        &mut self,
        condition: &Expr,
        then_branch: &[Statement],
        else_branch: Option<&Statement>,
        inline: bool,
    ) {
        let padding = "    ".repeat(self.indent);
        if !inline {
            self.output.push_str(&padding);
        }
        self.output.push_str(&format!(
            "if ({}) {{\n",
            expression(condition, 0, &self.context)
        ));
        self.indent += 1;
        self.statements(then_branch);
        self.indent -= 1;
        self.output.push_str(&padding);
        self.output.push('}');

        if let Some(else_branch) = else_branch {
            match else_branch {
                Statement::If {
                    condition,
                    then_branch,
                    else_branch,
                } => {
                    self.output.push_str(" else ");
                    self.if_statement(condition, then_branch, else_branch.as_deref(), true);
                    return;
                }
                Statement::Block(statements) => {
                    self.output.push_str(" else {\n");
                    self.indent += 1;
                    self.statements(statements);
                    self.indent -= 1;
                    self.output.push_str(&padding);
                    self.output.push('}');
                }
                _ => unreachable!(),
            }
        }
        self.output.push('\n');
    }
}

/// Возвращает методы контракта с учётом родительских контрактов и подстановки аргументов типа; методы наследника переопределяют одноимённые родительские.
fn contract_methods(contract: &Type, context: &Context) -> Vec<TypeMethod> {
    let Type::Named { name, arguments } = contract else {
        unreachable!();
    };
    let definition = context.contracts.get(name).unwrap();
    let generic_arguments: HashMap<String, Type> = definition
        .type_parameters
        .iter()
        .map(|parameter| parameter.name.clone())
        .zip(arguments.iter().cloned())
        .collect();
    let mut methods = Vec::new();
    for parent in &definition.parents {
        let parent = resolve_type(parent, &generic_arguments);
        methods.extend(contract_methods(&parent, context));
    }
    for method in &definition.methods {
        let method = resolve_method(method, &generic_arguments);
        methods.retain(|other| other.name != method.name);
        methods.push(method);
    }
    methods
}

/// Подставляет аргументы типа в сигнатуру метода: ограничения параметров типа, типы параметров, возвращаемый тип и `throws`.
fn resolve_method(method: &TypeMethod, arguments: &HashMap<String, Type>) -> TypeMethod {
    let mut method = method.clone();
    for parameter in &mut method.type_parameters {
        for constraint in &mut parameter.constraints {
            *constraint = resolve_type(constraint, arguments);
        }
    }
    for parameter in &mut method.parameters {
        parameter.ty = resolve_type(&parameter.ty, arguments);
    }
    method.return_type = resolve_type(&method.return_type, arguments);
    method.throws = method
        .throws
        .iter()
        .map(|error| resolve_type(error, arguments))
        .collect();
    method
}

/// Подставляет аргументы типа в тип: имена параметров типа заменяются соответствующими аргументами рекурсивно.
fn resolve_type(ty: &Type, arguments: &HashMap<String, Type>) -> Type {
    match ty {
        Type::Named {
            name,
            arguments: args,
        } if args.is_empty() => arguments.get(name).cloned().unwrap_or_else(|| ty.clone()),
        Type::Named {
            name,
            arguments: args,
        } => Type::Named {
            name: name.clone(),
            arguments: args
                .iter()
                .map(|argument| resolve_type(argument, arguments))
                .collect(),
        },
        Type::Array(inner) => Type::Array(Box::new(resolve_type(inner, arguments))),
        Type::Nullable(inner) => Type::Nullable(Box::new(resolve_type(inner, arguments))),
        Type::Function {
            type_parameters,
            parameters,
            result,
            throws,
        } => Type::Function {
            type_parameters: type_parameters
                .iter()
                .map(|parameter| TypeParameter {
                    constraints: parameter
                        .constraints
                        .iter()
                        .map(|constraint| resolve_type(constraint, arguments))
                        .collect(),
                    ..parameter.clone()
                })
                .collect(),
            parameters: parameters
                .iter()
                .map(|parameter| resolve_type(parameter, arguments))
                .collect(),
            result: Box::new(resolve_type(result, arguments)),
            throws: throws
                .iter()
                .map(|error| resolve_type(error, arguments))
                .collect(),
        },
        _ => ty.clone(),
    }
}

/// Формирует JS-условие для ветви `catch`: по `$envError`-тегу для `EnvError`, иначе по `$tag`/классу вариантов перечисления.
fn catch_condition(catch: &CatchClause, context: &Context) -> String {
    if catch.error_type == env::ENV_ERROR {
        return match &catch.variant {
            Some(variant) => format!(
                "$error?.$envError === {}",
                env::error_variant_tag(variant).unwrap()
            ),
            None => "$error?.$envError !== undefined".to_string(),
        };
    }
    let variants = context.enums.get(&catch.error_type).unwrap();
    if let Some(variant_name) = &catch.variant {
        let variant = variants
            .iter()
            .find(|variant| variant.name == *variant_name)
            .unwrap();
        return variant_catch_condition(&catch.error_type, variant);
    }
    if variants.is_empty() {
        return "false".to_string();
    }
    variants
        .iter()
        .map(|variant| variant_catch_condition(&catch.error_type, variant))
        .collect::<Vec<_>>()
        .join(" || ")
}

/// Формирует JS-условие проверки одного варианта перечисления; учитывает обёрнутые `$withError` ошибки через `rootCause`.
fn variant_catch_condition(enum_name: &str, variant: &EnumVariant) -> String {
    let name = format!("{}${}", js_symbol(enum_name), variant.name);
    if matches!(variant.fields, EnumVariantFields::Unit) {
        format!("$error === {name} || $error.rootCause === {name}")
    } else {
        format!("$error instanceof {name}")
    }
}

/// Формирует JS-строковый литерал с экранированием.
fn js_string_literal(value: &str) -> String {
    format!("{value:?}")
}

/// Формирует список параметров JS-функции: вариативные через `...`, значения по умолчанию через `=`.
fn js_parameters(parameters: &[Parameter], context: &Context) -> String {
    parameters
        .iter()
        .map(|parameter| {
            let mut result = String::new();
            if parameter.variadic {
                result.push_str("...");
            }
            result.push_str(&parameter.name);
            if let Some(default) = &parameter.default {
                result.push_str(" = ");
                result.push_str(&expression(default, 0, context));
            }
            result
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Генерирует компонент заголовка цикла `for` (объявление, присваивание или выражение) без завершающей точки с запятой.
fn for_component(statement: &Statement, context: &Context) -> String {
    match statement {
        Statement::Declaration {
            name,
            mutable,
            initializer,
            ..
        } => {
            let keyword = if *mutable { "let" } else { "const" };
            let initializer = initializer
                .as_ref()
                .map(|initializer| format!(" = {}", expression(initializer, 0, context)))
                .unwrap_or_default();
            format!("{keyword} {name}{initializer}")
        }
        Statement::Assignment { name, value, .. } => {
            format!("{name} = {}", expression(value, 0, context))
        }
        Statement::FieldAssignment {
            target,
            name,
            value,
            line,
            column,
        } => {
            if let Some(setter) = context
                .extension_setters
                .get(&(target.module, *line, *column))
            {
                format!(
                    "{setter}({}, {})",
                    expression(target, 0, context),
                    expression(value, 0, context)
                )
            } else {
                format!(
                    "{}.{} = {}",
                    expression(target, 8, context),
                    name,
                    expression(value, 0, context)
                )
            }
        }
        Statement::Expression(expr) => expression(expr, 0, context),
        _ => unreachable!(),
    }
}

/// Генерирует JS-код выражения; `parent_precedence` — приоритет внешней операции, при меньшем приоритете выражение оборачивается в скобки.
fn expression(expr: &Expr, parent_precedence: u8, context: &Context) -> String {
    match &expr.kind {
        ExprKind::Number(value) | ExprKind::String(value) => value.clone(),
        ExprKind::Boolean(value) => value.to_string(),
        ExprKind::Null => "null".to_string(),
        ExprKind::Variable(name) if name == "self" => {
            if context.extension_self.get() {
                "self".to_string()
            } else {
                "this".to_string()
            }
        }
        ExprKind::Variable(name) => js_symbol(name),
        ExprKind::Array(elements) => format!(
            "[{}]",
            elements
                .iter()
                .map(|element| expression(element, 0, context))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        ExprKind::Unary { operator, value } => {
            format!("{operator}{}", expression(value, 7, context))
        }
        ExprKind::Binary {
            left,
            operator,
            right,
        } => {
            let precedence = binary_precedence(operator).unwrap();
            let js_operator = match operator.as_str() {
                "==" => "===",
                "!=" => "!==",
                other => other,
            };
            let result = format!(
                "{} {js_operator} {}",
                expression(left, precedence, context),
                expression(right, precedence + 1, context)
            );
            if precedence < parent_precedence {
                format!("({result})")
            } else {
                result
            }
        }
        ExprKind::TypeCheck {
            value,
            checked_type,
            negated,
        } => {
            let check = match checked_type {
                Type::Number => {
                    format!("typeof ({}) === \"number\"", expression(value, 0, context))
                }
                Type::String => {
                    format!("typeof ({}) === \"string\"", expression(value, 0, context))
                }
                Type::Boolean => {
                    format!("typeof ({}) === \"boolean\"", expression(value, 0, context))
                }
                Type::Null => format!("{} === null", expression(value, 4, context)),
                Type::Array(_) => format!("Array.isArray({})", expression(value, 0, context)),
                Type::Named { name, .. } => {
                    format!(
                        "{} instanceof {}",
                        expression(value, 4, context),
                        js_symbol(name)
                    )
                }
                _ => unreachable!(),
            };
            let result = if *negated {
                format!("!({check})")
            } else {
                check
            };
            if 4 < parent_precedence {
                format!("({result})")
            } else {
                result
            }
        }
        ExprKind::Call { callee, arguments } => {
            if let ExprKind::Property { target, name } = &callee.kind
                && name == "error"
            {
                context.error_helper_used.set(true);
                return format!(
                    "$withError(() => {}, {})",
                    expression(target, 0, context),
                    expression(&arguments[0].value, 0, context)
                );
            }
            if let Some(symbol) =
                context
                    .extension_calls
                    .get(&(expr.module, expr.line, expr.column))
            {
                let ExprKind::Property { target, .. } = &callee.kind else {
                    unreachable!();
                };
                let parameters = context.extension_parameters.get(symbol);
                let arguments = call_arguments(arguments, parameters, context);
                let receiver = expression(target, 0, context);
                let separator = if arguments.is_empty() { "" } else { ", " };
                return format!("{symbol}({receiver}{separator}{arguments})");
            }
            if let ExprKind::Variable(type_name) = &callee.kind
                && let Some(initializer) = context
                    .extensions
                    .get(type_name)
                    .and_then(|extension| extension.initializer.as_ref())
            {
                return format!(
                    "new {}({})",
                    js_symbol(type_name),
                    call_arguments(arguments, Some(&initializer.parameters), context)
                );
            }
            if let ExprKind::Variable(type_name) = &callee.kind
                && context.extensions.contains_key(type_name)
                && context
                    .types
                    .get(type_name)
                    .is_some_and(|fields| fields.is_empty())
            {
                return format!("new {}()", js_symbol(type_name));
            }
            if let ExprKind::Property { target, name } = &callee.kind {
                if let ExprKind::Variable(enum_name) = &target.kind {
                    if let Some(variants) = context.enums.get(enum_name) {
                        let variant = variants
                            .iter()
                            .find(|variant| variant.name == *name)
                            .unwrap();
                        let arguments = enum_arguments(arguments, &variant.fields, context);
                        return format!("new {}${name}({arguments})", js_symbol(enum_name));
                    }
                }
            }
            let parameters = match &callee.kind {
                ExprKind::Variable(name) => context.functions.get(name),
                ExprKind::Property { target, name } => {
                    if let ExprKind::Variable(type_name) = &target.kind {
                        let key = format!("{type_name}.{name}");
                        context
                            .method_parameters
                            .get(&key)
                            .or_else(|| context.method_parameters.get(name))
                    } else {
                        context.method_parameters.get(name)
                    }
                }
                _ => None,
            };
            let callee = match &callee.kind {
                ExprKind::Variable(name) if name == "println" => "console.log".to_string(),
                ExprKind::Variable(name) if name == "toString" => "String".to_string(),
                _ => expression(callee, 8, context),
            };
            format!(
                "{callee}({})",
                call_arguments(arguments, parameters, context)
            )
        }
        ExprKind::MetadataOf { arguments } => reflection_metadata_of(arguments, context),
        ExprKind::ReflectionQuery {
            target,
            schema,
            operation,
        } => {
            let Type::Named { name: schema, .. } = schema else {
                unreachable!();
            };
            let operation = match operation {
                ReflectionOperation::Get => "get",
                ReflectionOperation::All => "all",
                ReflectionOperation::Has => "has",
            };
            format!(
                "{}.{}({})",
                expression(target, 8, context),
                operation,
                js_string_literal(schema)
            )
        }
        ExprKind::Lambda {
            type_parameters: _,
            parameters,
            body,
        } => {
            let parameters = parameters
                .iter()
                .map(|parameter| parameter.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            let lambda = format!("({parameters}) => {}", expression(body, 0, context));
            if parent_precedence > 0 {
                format!("({lambda})")
            } else {
                lambda
            }
        }
        ExprKind::Match { target, arms } => match_expression(expr, target, arms, context),
        ExprKind::Propagate { value } => expression(value, parent_precedence, context),
        ExprKind::StructLiteral { name, arguments } => {
            let fields = context.types.get(name).unwrap();
            format!(
                "new {}({})",
                js_symbol(name),
                type_literal_arguments(arguments, fields, context)
            )
        }
        ExprKind::Index { target, index } => {
            format!(
                "({}[{}] ?? null)",
                expression(target, 8, context),
                expression(index, 0, context)
            )
        }
        ExprKind::Property { target, name } => {
            if let Some(getter) =
                context
                    .extension_getters
                    .get(&(expr.module, expr.line, expr.column))
            {
                return format!("{getter}({})", expression(target, 0, context));
            }
            if let ExprKind::Variable(enum_name) = &target.kind {
                if context.enums.contains_key(enum_name) {
                    return format!("{}${name}", js_symbol(enum_name));
                }
            }
            format!("{}.{}", expression(target, 8, context), name)
        }
    }
}

/// Генерирует выражение `metadataof(Имя)` — дескриптор отражения типа или контракта.
fn reflection_metadata_of(arguments: &[Argument], context: &Context) -> String {
    context.reflection_used.set(true);
    let ExprKind::Variable(name) = &arguments[0].value.kind else {
        unreachable!();
    };
    if let Some(ty) = context.reflection_types.get(name) {
        let fields = ty
            .fields
            .iter()
            .map(|field| reflection_member(field, ty.module, context))
            .collect::<Vec<_>>()
            .join(", ");
        let extensions = context
            .reflection_extensions
            .get(name)
            .map(|extensions| {
                extensions
                    .iter()
                    .map(|extension| {
                        let methods = extension
                            .methods
                            .iter()
                            .map(|method| reflection_method(method, extension.module, context))
                            .collect::<Vec<_>>()
                            .join(", ");
                        format!(
                            "$descriptor(null, [], [], [{methods}], {})",
                            reflection_metadata(
                                (extension.module, extension.line, extension.column),
                                context
                            )
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        format!(
            "$descriptor(null, [{fields}], [{extensions}], [], {})",
            reflection_metadata((ty.module, ty.line, ty.column), context)
        )
    } else if let Some(contract) = context.reflection_contracts.get(name) {
        let methods = contract
            .methods
            .iter()
            .map(|method| reflection_method(method, contract.module, context))
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "$descriptor(null, [], [], [{methods}], {})",
            reflection_metadata((contract.module, contract.line, contract.column), context)
        )
    } else {
        unreachable!();
    }
}

/// Генерирует дескриптор отражения поля.
fn reflection_member(field: &TypeField, module: usize, context: &Context) -> String {
    format!(
        "$descriptor({}, [], [], [], {})",
        js_string_literal(&field.name),
        reflection_metadata((module, field.line, field.column), context)
    )
}

/// Генерирует дескриптор отражения метода.
fn reflection_method(method: &TypeMethod, module: usize, context: &Context) -> String {
    format!(
        "$descriptor({}, [], [], [], {})",
        js_string_literal(&method.name),
        reflection_metadata((module, method.line, method.column), context)
    )
}

/// Генерирует массив метаданных узла, включая только метаданные, запрошенные во время выполнения.
fn reflection_metadata(node: MetadataNodeId, context: &Context) -> String {
    let values = context
        .metadata_table
        .all(node)
        .iter()
        .filter(|metadata| {
            context
                .runtime_metadata_queries
                .contains(metadata.canonical_name())
        })
        .map(|metadata| {
            let values = metadata
                .entries()
                .map(|(name, value)| {
                    format!("{}: {}", js_string_literal(name), reflection_value(value))
                })
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "[{}, {{{values}}}]",
                js_string_literal(metadata.canonical_name())
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!("[{values}]")
}

/// Генерирует JS-представление значения метаданных.
fn reflection_value(value: &MetadataValue) -> String {
    match value {
        MetadataValue::String(value) => js_string_literal(value),
        MetadataValue::Number(value) => value.clone(),
        MetadataValue::Boolean(value) => value.to_string(),
        MetadataValue::Null => "null".to_string(),
        MetadataValue::Array(values) => format!(
            "[{}]",
            values
                .iter()
                .map(reflection_value)
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// Формирует список аргументов вызова: именованные аргументы ставятся на позиции параметров, пропуски заполняются `undefined`, вариативные аргументы идут последними.
fn call_arguments(
    arguments: &[Argument],
    parameters: Option<&Vec<Parameter>>,
    context: &Context,
) -> String {
    let Some(parameters) = parameters else {
        return arguments
            .iter()
            .map(|argument| expression(&argument.value, 0, context))
            .collect::<Vec<_>>()
            .join(", ");
    };

    let mut slots = vec![None; parameters.len()];
    let mut variadic_arguments = Vec::new();
    let mut positional_index = 0;
    for argument in arguments {
        if let Some(name) = &argument.name {
            let index = parameters
                .iter()
                .position(|parameter| parameter.name == *name)
                .unwrap();
            slots[index] = Some(argument);
        } else {
            let parameter = &parameters[positional_index];
            if parameter.variadic {
                variadic_arguments.push(argument);
            } else {
                slots[positional_index] = Some(argument);
                positional_index += 1;
            }
        }
    }

    let mut last = slots
        .iter()
        .rposition(|slot| slot.is_some())
        .map_or(0, |index| index + 1);
    if !variadic_arguments.is_empty() {
        last = parameters.len() - 1;
    }
    let mut output = Vec::new();
    for slot in slots.into_iter().take(last) {
        output.push(
            slot.map(|argument| expression(&argument.value, 0, context))
                .unwrap_or_else(|| "undefined".to_string()),
        );
    }
    output.extend(
        variadic_arguments
            .iter()
            .map(|argument| expression(&argument.value, 0, context)),
    );
    output.join(", ")
}

/// Формирует аргументы конструктора из литерала структуры: по именам полей типа, пропуски — `undefined`.
fn type_literal_arguments(
    arguments: &[Argument],
    fields: &[TypeField],
    context: &Context,
) -> String {
    let mut slots = vec![None; fields.len()];
    for argument in arguments {
        let name = argument.name.as_ref().unwrap();
        let index = fields.iter().position(|field| field.name == *name).unwrap();
        slots[index] = Some(argument);
    }
    let last = slots
        .iter()
        .rposition(|slot| slot.is_some())
        .map_or(0, |index| index + 1);
    slots
        .into_iter()
        .take(last)
        .map(|argument| {
            argument
                .map(|argument| expression(&argument.value, 0, context))
                .unwrap_or_else(|| "undefined".to_string())
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Формирует аргументы конструктора варианта перечисления: позиционно для кортежных, по именам полей для структурных.
fn enum_arguments(arguments: &[Argument], fields: &EnumVariantFields, context: &Context) -> String {
    match fields {
        EnumVariantFields::Tuple(_) => arguments
            .iter()
            .map(|argument| expression(&argument.value, 0, context))
            .collect::<Vec<_>>()
            .join(", "),
        EnumVariantFields::Struct(fields) => {
            let mut slots = vec![None; fields.len()];
            let mut positional_index = 0;
            for argument in arguments {
                let index = if let Some(name) = &argument.name {
                    fields.iter().position(|field| field.name == *name).unwrap()
                } else {
                    let index = positional_index;
                    positional_index += 1;
                    index
                };
                slots[index] = Some(argument);
            }
            slots
                .iter()
                .map(|argument| expression(&argument.unwrap().value, 0, context))
                .collect::<Vec<_>>()
                .join(", ")
        }
        EnumVariantFields::Unit => String::new(),
    }
}

/// Генерирует выражение `match`: цепочку сравнений для образцов-значений либо `switch` по `$tag` для образцов-вариантов.
fn match_expression(
    expression_node: &Expr,
    target: &Expr,
    arms: &[MatchArm],
    context: &Context,
) -> String {
    if arms
        .iter()
        .any(|arm| matches!(arm.pattern, Pattern::Value(_)))
        || !arms
            .iter()
            .any(|arm| matches!(arm.pattern, Pattern::Variant { .. }))
    {
        return value_match_expression(expression_node, target, arms, context);
    }
    let temporary = format!("$match_{}_{}", expression_node.line, expression_node.column);
    let mut output = format!(
        "(() => {{\n    const {temporary} = {};\n    switch ({temporary}.$tag) {{\n",
        expression(target, 0, context)
    );
    for arm in arms {
        match &arm.pattern {
            Pattern::Wildcard => output.push_str("        default: {\n"),
            Pattern::Value(_) => unreachable!(),
            Pattern::Variant {
                enum_name,
                variant_name,
                bindings,
                ..
            } => {
                let variants = context.enums.get(enum_name).unwrap();
                let (tag, variant) = variants
                    .iter()
                    .enumerate()
                    .find(|(_, variant)| variant.name == *variant_name)
                    .unwrap();
                output.push_str(&format!("        case {tag}: {{\n"));
                for (index, binding) in bindings.iter().enumerate() {
                    let Some(name) = &binding.name else {
                        continue;
                    };
                    let field = match (&variant.fields, &binding.field) {
                        (EnumVariantFields::Tuple(_), _) => format!("_{index}"),
                        (EnumVariantFields::Struct(_), Some(field)) => field.clone(),
                        _ => continue,
                    };
                    output.push_str(&format!(
                        "            const {name} = {temporary}.{field};\n"
                    ));
                }
            }
        }
        output.push_str(&format!(
            "            return {};\n        }}\n",
            expression(&arm.body, 0, context)
        ));
    }
    output.push_str("    }\n})()");
    output
}

/// Генерирует `match` по образцам-значениям: немедленно вызываемая функция с цепочкой `if/else` и обязательной ветвью по умолчанию.
fn value_match_expression(
    expression_node: &Expr,
    target: &Expr,
    arms: &[MatchArm],
    context: &Context,
) -> String {
    let temporary = format!("$match_{}_{}", expression_node.line, expression_node.column);
    let mut output = format!(
        "(() => {{\n    const {temporary} = {};\n",
        expression(target, 0, context)
    );
    let mut has_conditions = false;
    for arm in arms {
        match &arm.pattern {
            Pattern::Value(pattern) => {
                let keyword = if has_conditions { "else if" } else { "if" };
                output.push_str(&format!(
                    "    {keyword} ({temporary} === {}) {{\n",
                    expression(pattern, 4, context)
                ));
                output.push_str(&format!(
                    "        return {};\n    }}\n",
                    expression(&arm.body, 0, context)
                ));
                has_conditions = true;
            }
            Pattern::Wildcard => {
                if has_conditions {
                    output.push_str("    else {\n");
                } else {
                    output.push_str("    {\n");
                }
                output.push_str(&format!(
                    "        return {};\n    }}\n",
                    expression(&arm.body, 0, context)
                ));
            }
            Pattern::Variant { .. } => unreachable!(),
        }
    }
    output.push_str("})()");
    output
}
