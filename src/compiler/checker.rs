use std::collections::{HashMap, HashSet};

use super::ast::{
    Argument, CatchClause, EnumVariant, EnumVariantFields, Expr, ExprKind, FunctionBody, MatchArm,
    MetadataTarget, MetadataUsage, Parameter, Pattern, ReflectionOperation, Statement, Type,
    TypeField, TypeInitializer, TypeMethod, TypeParameter, Visibility, extension_setter_symbol,
    extension_symbol,
};
use super::env;
use super::error::CompileError;
use super::metadata::{CheckedMetadata, MetadataNodeId, MetadataTable, MetadataValue};
use super::reflection;

/// Параметр вызываемой сущности во внутреннем представлении проверяющего.
#[derive(Clone)]
struct CallableParameter {
    /// Имя параметра.
    name: String,
    /// Тип параметра; вариативный параметр хранит тип элемента (массив образуется на уровень выше).
    ty: Type,
    /// `true`, если у параметра есть значение по умолчанию.
    has_default: bool,
    /// `true` для вариативного параметра (`...`).
    variadic: bool,
}

/// Вызываемая сущность (функция, метод, конструктор) во внутреннем представлении.
#[derive(Clone)]
struct Callable {
    /// Параметры.
    parameters: Vec<CallableParameter>,
    /// Возвращаемый тип.
    result: Type,
    /// Типы ошибок в `throws`.
    throws: Vec<Type>,
}

impl Callable {
    /// Возвращает функциональный тип, соответствующий вызываемой сущности.
    fn ty(&self) -> Type {
        Type::Function {
            type_parameters: Vec::new(),
            parameters: self
                .parameters
                .iter()
                .map(|parameter| parameter.ty.clone())
                .collect(),
            result: Box::new(self.result.clone()),
            throws: self.throws.clone(),
        }
    }
}

/// Объявленная функция-расширение.
#[derive(Clone)]
struct ExtensionFunctionInfo {
    /// Тип получателя.
    receiver: Type,
    /// Параметры типа функции.
    type_parameters: Vec<TypeParameter>,
    /// Сигнатура вызова.
    callable: Callable,
    /// Уникальное имя JS-символа.
    symbol: String,
    /// Индекс модуля объявления.
    module: usize,
    /// Видимость объявления.
    visibility: Visibility,
}

/// Найденная функция-расширение с подставленными аргументами типа.
struct ResolvedExtensionFunction {
    /// Информация о расширении.
    extension: ExtensionFunctionInfo,
    /// Выведенные аргументы типа по именам параметров.
    generic_arguments: HashMap<String, Type>,
}

/// Кандидат функции-расширения, подходящий под тип получателя.
struct MatchedExtensionFunction {
    /// Индекс кандидата в списке одноимённых расширений.
    index: usize,
    /// Тип получателя после подстановки аргументов типа.
    resolved_receiver: Type,
    /// Выведенные аргументы типа.
    generic_arguments: HashMap<String, Type>,
    /// Специфичность получателя (0 — голый параметр типа, 1 — обобщённый тип, 2 — конкретный тип).
    specificity: u8,
}

/// Объявленное расширяемое свойство.
#[derive(Clone)]
struct ExtensionPropertyInfo {
    /// Тип получателя.
    receiver: Type,
    /// Тип значения свойства.
    ty: Type,
    /// `true`, если свойство изменяемо (есть сеттер).
    mutable: bool,
    /// Индекс модуля объявления.
    module: usize,
    /// Видимость объявления.
    visibility: Visibility,
    /// Уникальное имя JS-функции геттера.
    getter_symbol: String,
    /// Уникальное имя JS-функции сеттера.
    setter_symbol: String,
}

/// Информация о контракте.
#[derive(Clone)]
struct ContractInfo {
    /// Параметры типа контракта.
    type_parameters: Vec<TypeParameter>,
    /// Родительские контракты.
    parents: Vec<Type>,
    /// Свойства контракта.
    properties: Vec<TypeField>,
    /// Методы контракта по имени.
    methods: HashMap<String, TypeMethod>,
}

/// Информация о типе (включая контракты, представленные как TypeInfo с наследованными членами).
#[derive(Clone)]
struct TypeInfo {
    /// Параметры типа.
    type_parameters: Vec<TypeParameter>,
    /// Поля типа.
    fields: Vec<TypeField>,
    /// Инициализатор расширения.
    initializer: Option<TypeInitializer>,
    /// `true`, если для типа объявлено расширение.
    has_extension: bool,
    /// Методы типа по имени (включая методы реализуемых контрактов).
    methods: HashMap<String, TypeMethod>,
    /// Имена методов, полученных из контрактов по умолчанию: имя метода → имя контракта.
    default_methods: HashMap<String, String>,
    /// Реализуемые контракты.
    implemented_contracts: Vec<Type>,
}

/// Информация о перечислении.
#[derive(Clone)]
struct EnumInfo {
    /// Параметры типа перечисления.
    type_parameters: Vec<TypeParameter>,
    /// Варианты перечисления.
    variants: Vec<EnumVariant>,
}

/// Объявление метаданных.
#[derive(Clone)]
struct MetadataInfo {
    /// Допустимые виды узлов.
    targets: Vec<MetadataTarget>,
    /// Параметры объявления.
    parameters: Vec<Parameter>,
    /// `true`, если метаданные сохраняются во время выполнения.
    retained_at_runtime: bool,
}

/// Переменная в области видимости.
#[derive(Clone)]
struct Variable {
    /// Объявленный тип.
    ty: Type,
    /// Тип после сужения в текущей ветви; `None`, если сужение не применялось.
    narrowed_ty: Option<Type>,
    /// `true` для изменяемой переменной (`var`).
    mutable: bool,
    /// `true`, если переменная инициализирована гарантированно.
    initialized: bool,
    /// Сигнатура функции для вызова по имени; `None` для обычных переменных.
    callable: Option<Callable>,
}

/// Проверяющий типы: собирает объявления, проверяет типы выражений и операторов, заполняет таблицу метаданных и карты расширений.
pub(crate) struct Checker {
    /// Стек областей видимости переменных; элемент 0 — глобальная.
    scopes: Vec<HashMap<String, Variable>>,
    /// Объявления метаданных по имени.
    metadata_schemas: HashMap<String, MetadataInfo>,
    /// Типы по имени.
    types: HashMap<String, TypeInfo>,
    /// Контракты по имени.
    contracts: HashMap<String, ContractInfo>,
    /// Перечисления по имени.
    enums: HashMap<String, EnumInfo>,
    /// Функции-расширения по имени (список кандидатов).
    extension_functions: HashMap<String, Vec<ExtensionFunctionInfo>>,
    /// Расширяемые свойства по имени (список кандидатов).
    extension_properties: HashMap<String, Vec<ExtensionPropertyInfo>>,
    /// Имена JS-функций вызовов расширений по позиции вызова (модуль, строка, столбец).
    pub(crate) extension_calls: HashMap<(usize, usize, usize), String>,
    /// Имена JS-геттеров расширений по позиции чтения свойства.
    pub(crate) extension_getters: HashMap<(usize, usize, usize), String>,
    /// Имена JS-сеттеров расширений по позиции присваивания.
    pub(crate) extension_setters: HashMap<(usize, usize, usize), String>,
    /// Таблица проверенных метаданных.
    pub(crate) metadata_table: MetadataTable,
    /// Метаданные, запрошенные запросами отражения (включаются в генерацию).
    pub(crate) runtime_metadata_queries: HashSet<String>,
    /// Видимые расширения: (модуль-потребитель, модуль-владелец, имя расширения).
    visible_extensions: HashSet<(usize, usize, String)>,
    /// Индекс текущего проверяемого модуля.
    current_module: usize,
    /// Текущая глубина вложенности циклов (для `break`/`continue`).
    loop_depth: usize,
    /// Ожидаемый возвращаемый тип текущей функции.
    return_type: Option<Type>,
    /// Типы ошибок, объявленные в `throws` текущей функции.
    current_throws: Vec<Type>,
    /// Стек ошибок, собираемых внутри проверяемых блоков `try`.
    try_errors: Vec<Vec<Type>>,
    /// Стек ошибок, подавляемых оператором `?`.
    suppressed_errors: Vec<Vec<Type>>,
    /// Ошибки, собираемые внутри лямбды вместо немедленной проверки `throws`.
    collected_errors: Option<Vec<Type>>,
    /// `true`, пока проверяется тело инициализатора (разрешает запись в `self`).
    in_initializer: bool,
    /// Действующие параметры типа: имя → ограничения.
    type_parameters: HashMap<String, Vec<Type>>,
}

impl Checker {
    /// Создаёт проверяющий с встроенными схемами: `core.Env`, `EnvError`, дескрипторы отражения и функции `println`/`toString`.
    pub(crate) fn new() -> Self {
        let mut checker = Self {
            scopes: vec![HashMap::new()],
            metadata_schemas: HashMap::new(),
            types: HashMap::new(),
            contracts: HashMap::new(),
            enums: HashMap::new(),
            extension_functions: HashMap::new(),
            extension_properties: HashMap::new(),
            extension_calls: HashMap::new(),
            extension_getters: HashMap::new(),
            extension_setters: HashMap::new(),
            metadata_table: MetadataTable::default(),
            runtime_metadata_queries: HashSet::new(),
            visible_extensions: HashSet::new(),
            current_module: 0,
            loop_depth: 0,
            return_type: None,
            current_throws: Vec::new(),
            try_errors: Vec::new(),
            suppressed_errors: Vec::new(),
            collected_errors: None,
            in_initializer: false,
            type_parameters: HashMap::new(),
        };
        checker.metadata_schemas.insert(
            env::ENV_SCHEMA.to_string(),
            MetadataInfo {
                targets: vec![MetadataTarget::TypeField],
                parameters: env::parameters(),
                retained_at_runtime: false,
            },
        );
        checker.enums.insert(
            env::ENV_ERROR.to_string(),
            EnumInfo {
                type_parameters: Vec::new(),
                variants: env::error_variants(),
            },
        );
        for name in [
            reflection::TYPE_INFO,
            reflection::CONTRACT_INFO,
            reflection::EXTENSION_INFO,
            reflection::FIELD_INFO,
            reflection::METHOD_INFO,
        ] {
            checker
                .types
                .insert(name.to_string(), reflection_descriptor(name));
        }
        for (name, result) in [("println", Type::Void), ("toString", Type::String)] {
            let callable = Callable {
                parameters: vec![CallableParameter {
                    name: "value".to_string(),
                    ty: Type::Any,
                    has_default: false,
                    variadic: false,
                }],
                result,
                throws: Vec::new(),
            };
            checker.scopes[0].insert(
                name.to_string(),
                Variable {
                    ty: callable.ty(),
                    mutable: false,
                    initialized: true,
                    narrowed_ty: None,
                    callable: Some(callable),
                },
            );
        }
        checker
    }

    /// Устанавливает видимые расширения, собранные резолвером проекта.
    pub(crate) fn set_extension_visibility(
        &mut self,
        visible_extensions: HashSet<(usize, usize, String)>,
    ) {
        self.visible_extensions = visible_extensions;
    }

    /// Проверяет программу; при ошибке привязывает её к текущему модулю.
    pub(crate) fn check_program(&mut self, statements: &[Statement]) -> Result<(), CompileError> {
        let mut result = self.check_program_inner(statements);
        if let Err(error) = &mut result {
            error.set_module(self.current_module);
        }
        result
    }

    /// Проверяет программу в несколько проходов: регистрация метаданных, типов, контрактов, перечислений, расширений и функций, затем проверка тел.
    fn check_program_inner(&mut self, statements: &[Statement]) -> Result<(), CompileError> {
        for statement in statements {
            self.current_module = statement_module(statement);
            let Statement::Metadata {
                name,
                targets,
                parameters,
                retained_at_runtime,
                line,
                column,
                ..
            } = statement
            else {
                continue;
            };
            if self.name_is_declared(name) {
                return Err(CompileError::new(
                    format!("name `{name}` is already declared in this scope"),
                    *line,
                    *column,
                ));
            }
            for (index, target) in targets.iter().enumerate() {
                if targets[..index].contains(target) {
                    return Err(CompileError::new(
                        format!("metadata target `{target}` is listed more than once"),
                        *line,
                        *column,
                    ));
                }
            }
            for (index, parameter) in parameters.iter().enumerate() {
                if parameters[..index]
                    .iter()
                    .any(|other| other.name == parameter.name)
                {
                    return Err(CompileError::new(
                        format!("parameter `{}` is already declared", parameter.name),
                        parameter.line,
                        parameter.column,
                    ));
                }
                if parameter.variadic {
                    return Err(CompileError::new(
                        "metadata parameters cannot be variadic",
                        parameter.line,
                        parameter.column,
                    ));
                }
                validate_metadata_parameter_type(parameter)?;
                if let Some(default) = &parameter.default {
                    validate_metadata_constant(default, &parameter.ty)?;
                }
            }
            self.metadata_schemas.insert(
                name.clone(),
                MetadataInfo {
                    targets: targets.clone(),
                    parameters: parameters.clone(),
                    retained_at_runtime: *retained_at_runtime,
                },
            );
        }

        for statement in statements {
            self.current_module = statement_module(statement);
            let Statement::Type {
                name,
                type_parameters,
                fields,
                line,
                column,
                ..
            } = statement
            else {
                continue;
            };
            if self.name_is_declared(name) {
                return Err(CompileError::new(
                    format!("name `{name}` is already declared in this scope"),
                    *line,
                    *column,
                ));
            }
            check_unique_names(type_parameters, "type parameter", *line, *column)?;
            for (index, field) in fields.iter().enumerate() {
                if fields[..index].iter().any(|other| other.name == field.name) {
                    return Err(CompileError::new(
                        format!("field `{}` is already declared", field.name),
                        field.line,
                        field.column,
                    ));
                }
            }
            self.types.insert(
                name.clone(),
                TypeInfo {
                    type_parameters: type_parameters.clone(),
                    fields: fields.clone(),
                    initializer: None,
                    has_extension: false,
                    methods: HashMap::new(),
                    default_methods: HashMap::new(),
                    implemented_contracts: Vec::new(),
                },
            );
        }

        for statement in statements {
            self.current_module = statement_module(statement);
            let Statement::Contract {
                name,
                type_parameters,
                parents,
                properties,
                methods,
                line,
                column,
                ..
            } = statement
            else {
                continue;
            };
            if self.name_is_declared(name) {
                return Err(CompileError::new(
                    format!("name `{name}` is already declared in this scope"),
                    *line,
                    *column,
                ));
            }
            check_unique_names(type_parameters, "type parameter", *line, *column)?;
            for (index, property) in properties.iter().enumerate() {
                if properties[..index]
                    .iter()
                    .any(|other| other.name == property.name)
                {
                    return Err(CompileError::new(
                        format!("property `{}` is already declared", property.name),
                        property.line,
                        property.column,
                    ));
                }
            }
            let mut method_map = HashMap::new();
            for method in methods {
                if method_map
                    .insert(method.name.clone(), method.clone())
                    .is_some()
                {
                    return Err(CompileError::new(
                        format!("method `{}` is already declared", method.name),
                        method.line,
                        method.column,
                    ));
                }
            }
            self.contracts.insert(
                name.clone(),
                ContractInfo {
                    type_parameters: type_parameters.clone(),
                    parents: parents.clone(),
                    properties: properties.clone(),
                    methods: method_map,
                },
            );
        }

        for statement in statements {
            self.current_module = statement_module(statement);
            let Statement::Enum {
                name,
                type_parameters,
                variants,
                line,
                column,
                ..
            } = statement
            else {
                continue;
            };
            if self.name_is_declared(name) {
                return Err(CompileError::new(
                    format!("name `{name}` is already declared in this scope"),
                    *line,
                    *column,
                ));
            }
            check_unique_names(type_parameters, "type parameter", *line, *column)?;
            for (index, variant) in variants.iter().enumerate() {
                if variants[..index]
                    .iter()
                    .any(|other| other.name == variant.name)
                {
                    return Err(CompileError::new(
                        format!("variant `{}` is already declared", variant.name),
                        variant.line,
                        variant.column,
                    ));
                }
            }
            self.enums.insert(
                name.clone(),
                EnumInfo {
                    type_parameters: type_parameters.clone(),
                    variants: variants.clone(),
                },
            );
        }

        for statement in statements {
            self.current_module = statement_module(statement);
            self.validate_declaration_types(statement)?;
        }

        for statement in statements {
            self.current_module = statement_module(statement);
            let Statement::ExtendType {
                name,
                type_parameters,
                contracts,
                initializer,
                methods,
                line,
                column,
                ..
            } = statement
            else {
                continue;
            };
            let Some(info) = self.types.get(name) else {
                return Err(CompileError::new(
                    format!("unknown type `{name}`"),
                    *line,
                    *column,
                ));
            };
            if !type_parameters_match(&info.type_parameters, type_parameters) {
                return Err(CompileError::new(
                    format!("type parameters must match the declaration of `{name}`"),
                    *line,
                    *column,
                ));
            }
            if initializer.is_some() && info.initializer.is_some() {
                return Err(CompileError::new(
                    format!("type `{name}` already has an initializer"),
                    *line,
                    *column,
                ));
            }
            for method in methods {
                if info.methods.contains_key(&method.name)
                    || methods
                        .iter()
                        .filter(|other| other.name == method.name)
                        .count()
                        > 1
                {
                    return Err(CompileError::new(
                        format!(
                            "method `{}` is already declared for type `{name}`",
                            method.name
                        ),
                        method.line,
                        method.column,
                    ));
                }
            }
            {
                let info = self.types.get_mut(name).unwrap();
                info.has_extension = true;
                if let Some(initializer) = initializer {
                    info.initializer = Some(initializer.clone());
                }
                for method in methods {
                    info.methods.insert(method.name.clone(), method.clone());
                }
            }
            let previous_parameters = self.set_type_parameters(type_parameters);
            let result = (|| {
                for contract in contracts {
                    self.implement_contract(name, contract, *line, *column)?;
                }
                Ok(())
            })();
            self.type_parameters = previous_parameters;
            result?;
        }

        for statement in statements {
            self.current_module = statement_module(statement);
            let Statement::Function {
                name,
                receiver,
                visibility,
                module,
                type_parameters,
                parameters,
                return_type,
                throws,
                line,
                column,
                ..
            } = statement
            else {
                continue;
            };
            if receiver.is_none() && !type_parameters.is_empty() {
                return Err(CompileError::new(
                    "generic functions are not supported yet",
                    *line,
                    *column,
                ));
            }
            let callable = Callable {
                parameters: parameters
                    .iter()
                    .map(|parameter| CallableParameter {
                        name: parameter.name.clone(),
                        ty: parameter.ty.clone(),
                        has_default: parameter.default.is_some(),
                        variadic: parameter.variadic,
                    })
                    .collect(),
                result: return_type.clone(),
                throws: throws.clone(),
            };
            if let Some(receiver) = receiver {
                let previous_parameters = std::mem::take(&mut self.type_parameters);
                let result = (|| {
                    self.type_parameters =
                        extended_type_parameters(&HashMap::new(), type_parameters)?;
                    self.validate_type_parameters(type_parameters)?;
                    self.validate_receiver(receiver, *line, *column)
                })();
                self.type_parameters = previous_parameters;
                result?;
                let candidates = self.extension_functions.get(name);
                if candidates.is_some_and(|candidates| {
                    candidates.iter().any(|candidate| {
                        extension_receivers_equivalent(
                            &candidate.receiver,
                            receiver,
                            &candidate.type_parameters,
                            type_parameters,
                        ) && (self.extension_is_visible(
                            candidate.module,
                            candidate.visibility,
                            name,
                            *module,
                        ) || self.extension_is_visible(
                            *module,
                            *visibility,
                            name,
                            candidate.module,
                        ))
                    })
                }) {
                    return Err(CompileError::new(
                        format!(
                            "extension function `{name}` is already declared for receiver `{receiver}`"
                        ),
                        *line,
                        *column,
                    ));
                }
                self.extension_functions
                    .entry(name.clone())
                    .or_default()
                    .push(ExtensionFunctionInfo {
                        receiver: receiver.clone(),
                        type_parameters: type_parameters.clone(),
                        callable,
                        symbol: extension_symbol(name, *module, *line, *column),
                        module: *module,
                        visibility: *visibility,
                    });
            } else {
                if self.name_is_declared(name) {
                    return Err(CompileError::new(
                        format!("name `{name}` is already declared in this scope"),
                        *line,
                        *column,
                    ));
                }
                self.scopes[0].insert(
                    name.clone(),
                    Variable {
                        ty: callable.ty(),
                        mutable: false,
                        initialized: true,
                        narrowed_ty: None,
                        callable: Some(callable),
                    },
                );
            }
        }

        for statement in statements {
            self.current_module = statement_module(statement);
            let Statement::ExtensionProperty {
                receiver,
                name,
                ty,
                mutable,
                line,
                column,
                visibility,
                module,
                ..
            } = statement
            else {
                continue;
            };
            self.validate_receiver(receiver, *line, *column)?;
            if *ty == Type::Void {
                return Err(CompileError::new(
                    "Void cannot be used as an extension property type",
                    *line,
                    *column,
                ));
            }
            let candidates = self.extension_properties.get(name);
            if candidates.is_some_and(|candidates| {
                candidates.iter().any(|candidate| {
                    candidate.receiver == *receiver
                        && (self.extension_is_visible(
                            candidate.module,
                            candidate.visibility,
                            name,
                            *module,
                        ) || self.extension_is_visible(
                            *module,
                            *visibility,
                            name,
                            candidate.module,
                        ))
                })
            }) {
                return Err(CompileError::new(
                    format!(
                        "extension property `{name}` is already declared for receiver `{receiver}`"
                    ),
                    *line,
                    *column,
                ));
            }
            self.extension_properties
                .entry(name.clone())
                .or_default()
                .push(ExtensionPropertyInfo {
                    receiver: receiver.clone(),
                    ty: ty.clone(),
                    mutable: *mutable,
                    module: *module,
                    visibility: *visibility,
                    getter_symbol: extension_symbol(name, *module, *line, *column),
                    setter_symbol: extension_setter_symbol(name, *module, *line, *column),
                });
        }

        for statement in statements {
            self.current_module = statement_module(statement);
            self.check_metadata_statement(statement)?;
        }

        self.register_env_methods(statements)?;

        for statement in statements {
            self.current_module = statement_module(statement);
            match statement {
                Statement::Contract { .. } => self.check_contract(statement)?,
                Statement::ExtendType { .. } => self.check_extend_type(statement)?,
                Statement::Type { .. } => self.check_type_declaration(statement)?,
                Statement::Function { .. } => self.check_function(statement)?,
                Statement::ExtensionProperty { .. } => self.check_extension_property(statement)?,
                Statement::Metadata { .. } | Statement::Enum { .. } => {}
                _ => self.check_statement(statement)?,
            }
        }
        Ok(())
    }

    /// Возвращает `true`, если имя занято объявлением на верхнем уровне.
    fn name_is_declared(&self, name: &str) -> bool {
        self.metadata_schemas.contains_key(name)
            || self.types.contains_key(name)
            || self.contracts.contains_key(name)
            || self.enums.contains_key(name)
            || self.scopes[0].contains_key(name)
    }

    /// Устанавливает действующие параметры типа, возвращая предыдущее значение для восстановления.
    fn set_type_parameters(&mut self, parameters: &[TypeParameter]) -> HashMap<String, Vec<Type>> {
        let current = parameters
            .iter()
            .map(|parameter| (parameter.name.clone(), parameter.constraints.clone()))
            .collect();
        std::mem::replace(&mut self.type_parameters, current)
    }

    /// Проверяет типы в объявлениях типа, контракта или перечисления: ограничения параметров типа и все вложенные типы.
    fn validate_declaration_types(&mut self, statement: &Statement) -> Result<(), CompileError> {
        let type_parameters = match statement {
            Statement::Type {
                type_parameters, ..
            }
            | Statement::Contract {
                type_parameters, ..
            }
            | Statement::Enum {
                type_parameters, ..
            } => type_parameters,
            _ => return Ok(()),
        };
        let previous_parameters = self.set_type_parameters(type_parameters);
        let result = (|| {
            self.validate_type_parameters(type_parameters)?;
            match statement {
                Statement::Type { fields, .. } => {
                    for field in fields {
                        self.validate_type(&field.ty, field.line, field.column)?;
                    }
                }
                Statement::Contract {
                    parents,
                    properties,
                    methods,
                    line,
                    column,
                    ..
                } => {
                    for parent in parents {
                        self.validate_type(parent, *line, *column)?;
                    }
                    for property in properties {
                        self.validate_type(&property.ty, property.line, property.column)?;
                    }
                    for method in methods {
                        if !method.type_parameters.is_empty() {
                            return Err(CompileError::new(
                                "generic contract methods are not supported yet",
                                method.line,
                                method.column,
                            ));
                        }
                        self.validate_callable_types(
                            &method.parameters,
                            &method.return_type,
                            &method.throws,
                            method.line,
                            method.column,
                        )?;
                    }
                }
                Statement::Enum { variants, .. } => {
                    for variant in variants {
                        match &variant.fields {
                            EnumVariantFields::Unit => {}
                            EnumVariantFields::Tuple(fields) => {
                                for ty in fields {
                                    self.validate_type(ty, variant.line, variant.column)?;
                                }
                            }
                            EnumVariantFields::Struct(fields) => {
                                for field in fields {
                                    self.validate_type(&field.ty, variant.line, variant.column)?;
                                }
                            }
                        }
                    }
                }
                _ => unreachable!(),
            }
            Ok(())
        })();
        self.type_parameters = previous_parameters;
        result
    }

    /// Проверяет ограничения параметров типа в текущей области действующих параметров.
    fn validate_type_parameters(&self, parameters: &[TypeParameter]) -> Result<(), CompileError> {
        self.validate_type_parameters_in_scope(parameters, &self.type_parameters)
    }

    /// Проверяет ограничения параметров типа в заданной области: ограничение должно быть известным контрактом без повторов.
    fn validate_type_parameters_in_scope(
        &self,
        parameters: &[TypeParameter],
        scope: &HashMap<String, Vec<Type>>,
    ) -> Result<(), CompileError> {
        for parameter in parameters {
            for (index, constraint) in parameter.constraints.iter().enumerate() {
                let Type::Named { name, .. } = constraint else {
                    return Err(CompileError::new(
                        format!(
                            "constraint for type parameter `{}` must be a contract, found {constraint}",
                            parameter.name
                        ),
                        parameter.line,
                        parameter.column,
                    ));
                };
                if !self.contracts.contains_key(name) {
                    return Err(CompileError::new(
                        format!("unknown contract `{name}`"),
                        parameter.line,
                        parameter.column,
                    ));
                }
                if parameter.constraints[..index].contains(constraint) {
                    return Err(CompileError::new(
                        format!(
                            "constraint `{constraint}` is listed more than once for type parameter `{}`",
                            parameter.name
                        ),
                        parameter.line,
                        parameter.column,
                    ));
                }
                self.validate_type_in_scope(constraint, parameter.line, parameter.column, scope)?;
            }
        }
        Ok(())
    }

    /// Проверяет типы параметров, возвращаемый тип и типы ошибок вызываемой сущности.
    fn validate_callable_types(
        &self,
        parameters: &[Parameter],
        return_type: &Type,
        throws: &[Type],
        line: usize,
        column: usize,
    ) -> Result<(), CompileError> {
        for parameter in parameters {
            self.validate_type(&parameter.ty, parameter.line, parameter.column)?;
        }
        self.validate_type(return_type, line, column)?;
        for error in throws {
            self.validate_type(error, line, column)?;
        }
        Ok(())
    }

    /// Проверяет тип в текущей области действующих параметров типа.
    fn validate_type(&self, ty: &Type, line: usize, column: usize) -> Result<(), CompileError> {
        self.validate_type_in_scope(ty, line, column, &self.type_parameters)
    }

    /// Рекурсивно проверяет тип в заданной области: именованные типы существуют, аргументы совпадают по количеству и удовлетворяют ограничениям.
    fn validate_type_in_scope(
        &self,
        ty: &Type,
        line: usize,
        column: usize,
        scope: &HashMap<String, Vec<Type>>,
    ) -> Result<(), CompileError> {
        match ty {
            Type::Array(element) | Type::Nullable(element) => {
                self.validate_type_in_scope(element, line, column, scope)?;
            }
            Type::Function {
                type_parameters,
                parameters,
                result,
                throws,
            } => {
                let scope = extended_type_parameters(scope, type_parameters)?;
                self.validate_type_parameters_in_scope(type_parameters, &scope)?;
                for parameter in parameters {
                    self.validate_type_in_scope(parameter, line, column, &scope)?;
                }
                self.validate_type_in_scope(result, line, column, &scope)?;
                for error in throws {
                    self.validate_type_in_scope(error, line, column, &scope)?;
                }
            }
            Type::Named { name, arguments } => {
                for argument in arguments {
                    self.validate_type_in_scope(argument, line, column, scope)?;
                }
                if arguments.is_empty() && scope.contains_key(name) {
                    return Ok(());
                }
                if let Some(info) = self.types.get(name) {
                    self.validate_generic_arguments_in_scope(
                        "type",
                        name,
                        &info.type_parameters,
                        arguments,
                        line,
                        column,
                        scope,
                    )?;
                } else if let Some(info) = self.contracts.get(name) {
                    self.validate_generic_arguments_in_scope(
                        "contract",
                        name,
                        &info.type_parameters,
                        arguments,
                        line,
                        column,
                        scope,
                    )?;
                } else if let Some(info) = self.enums.get(name) {
                    self.validate_generic_arguments_in_scope(
                        "enum",
                        name,
                        &info.type_parameters,
                        arguments,
                        line,
                        column,
                        scope,
                    )?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Проверяет аргументы типа объявления в текущей области.
    fn validate_generic_arguments(
        &self,
        kind: &str,
        name: &str,
        parameters: &[TypeParameter],
        arguments: &[Type],
        line: usize,
        column: usize,
    ) -> Result<(), CompileError> {
        self.validate_generic_arguments_in_scope(
            kind,
            name,
            parameters,
            arguments,
            line,
            column,
            &self.type_parameters,
        )
    }

    /// Проверяет количество аргументов типа и их соответствие ограничениям параметров.
    #[allow(clippy::too_many_arguments)]
    fn validate_generic_arguments_in_scope(
        &self,
        kind: &str,
        name: &str,
        parameters: &[TypeParameter],
        arguments: &[Type],
        line: usize,
        column: usize,
        scope: &HashMap<String, Vec<Type>>,
    ) -> Result<(), CompileError> {
        if arguments.len() != parameters.len() {
            return Err(CompileError::new(
                format!("wrong number of generic arguments for {kind} `{name}`"),
                line,
                column,
            ));
        }
        let substitutions: HashMap<String, Type> = parameters
            .iter()
            .map(|parameter| parameter.name.clone())
            .zip(arguments.iter().cloned())
            .collect();
        for (parameter, argument) in parameters.iter().zip(arguments) {
            for constraint in &parameter.constraints {
                let constraint = resolve_generics(constraint, &substitutions);
                if !self.is_assignable_in_scope(&constraint, argument, scope) {
                    return Err(CompileError::new(
                        format!(
                            "generic argument `{argument}` does not satisfy constraint `{constraint}` for type parameter `{}` of {kind} `{name}`",
                            parameter.name
                        ),
                        line,
                        column,
                    ));
                }
            }
        }
        Ok(())
    }

    /// Проверяет тип получателя расширения: тип корректен, не `Void` и все имена типов известны.
    fn validate_receiver(
        &self,
        receiver: &Type,
        line: usize,
        column: usize,
    ) -> Result<(), CompileError> {
        self.validate_type(receiver, line, column)?;
        if *receiver == Type::Void {
            return Err(CompileError::new(
                "Void cannot be used as an extension receiver",
                line,
                column,
            ));
        }
        self.validate_receiver_type_names(receiver, line, column)
    }

    /// Проверяет имена типов в получателе расширения в текущей области.
    fn validate_receiver_type_names(
        &self,
        receiver: &Type,
        line: usize,
        column: usize,
    ) -> Result<(), CompileError> {
        self.validate_receiver_type_names_in_scope(receiver, line, column, &self.type_parameters)
    }

    /// Проверяет имена типов в получателе расширения в заданной области; каждое имя должно быть типом, контрактом, перечислением или параметром типа.
    fn validate_receiver_type_names_in_scope(
        &self,
        receiver: &Type,
        line: usize,
        column: usize,
        scope: &HashMap<String, Vec<Type>>,
    ) -> Result<(), CompileError> {
        match receiver {
            Type::Named { name, arguments } => {
                if arguments.is_empty() && scope.contains_key(name) {
                    return Ok(());
                }
                if !self.types.contains_key(name)
                    && !self.contracts.contains_key(name)
                    && !self.enums.contains_key(name)
                {
                    return Err(CompileError::new(
                        format!("unknown extension receiver type `{name}`"),
                        line,
                        column,
                    ));
                }
                for argument in arguments {
                    self.validate_receiver_type_names_in_scope(argument, line, column, scope)?;
                }
            }
            Type::Array(inner) | Type::Nullable(inner) => {
                self.validate_receiver_type_names_in_scope(inner, line, column, scope)?;
            }
            Type::Function {
                type_parameters,
                parameters,
                result,
                throws,
            } => {
                let scope = extended_type_parameters(scope, type_parameters)?;
                for parameter in parameters {
                    self.validate_receiver_type_names_in_scope(parameter, line, column, &scope)?;
                }
                self.validate_receiver_type_names_in_scope(result, line, column, &scope)?;
                for error in throws {
                    self.validate_receiver_type_names_in_scope(error, line, column, &scope)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Проверяет применения метаданных на всех допустимых узлах объявления.
    fn check_metadata_statement(&mut self, statement: &Statement) -> Result<(), CompileError> {
        match statement {
            Statement::Type {
                metadata,
                fields,
                module,
                line,
                column,
                ..
            } => {
                self.check_metadata_usages(
                    metadata,
                    MetadataTarget::Type,
                    (*module, *line, *column),
                )?;
                for field in fields {
                    self.check_metadata_usages(
                        &field.metadata,
                        MetadataTarget::TypeField,
                        (*module, field.line, field.column),
                    )?;
                }
            }
            Statement::Contract {
                metadata,
                properties,
                methods,
                module,
                line,
                column,
                ..
            } => {
                self.check_metadata_usages(
                    metadata,
                    MetadataTarget::Contract,
                    (*module, *line, *column),
                )?;
                for property in properties {
                    if let Some(usage) = property.metadata.first() {
                        return Err(CompileError::new(
                            "metadata cannot be applied to contract properties yet",
                            usage.line,
                            usage.column,
                        ));
                    }
                }
                for method in methods {
                    self.check_metadata_usages(
                        &method.metadata,
                        MetadataTarget::ContractMethod,
                        (*module, method.line, method.column),
                    )?;
                    self.check_metadata_parameters(*module, &method.parameters)?;
                }
            }
            Statement::ExtendType {
                metadata,
                initializer,
                methods,
                module,
                line,
                column,
                ..
            } => {
                self.check_metadata_usages(
                    metadata,
                    MetadataTarget::ExtendType,
                    (*module, *line, *column),
                )?;
                if let Some(initializer) = initializer {
                    self.check_metadata_usages(
                        &initializer.metadata,
                        MetadataTarget::Initializer,
                        (*module, initializer.line, initializer.column),
                    )?;
                    self.check_metadata_parameters(*module, &initializer.parameters)?;
                }
                for method in methods {
                    self.check_metadata_usages(
                        &method.metadata,
                        MetadataTarget::ExtendTypeMethod,
                        (*module, method.line, method.column),
                    )?;
                    self.check_metadata_parameters(*module, &method.parameters)?;
                }
            }
            Statement::Function {
                metadata,
                receiver,
                parameters,
                module,
                line,
                column,
                ..
            } => {
                if receiver.is_some() && !metadata.is_empty() {
                    return Err(CompileError::new(
                        "metadata cannot be applied to extension functions yet",
                        metadata[0].line,
                        metadata[0].column,
                    ));
                }
                if receiver.is_none() {
                    self.check_metadata_usages(
                        metadata,
                        MetadataTarget::Method,
                        (*module, *line, *column),
                    )?;
                }
                self.check_metadata_parameters(*module, parameters)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Проверяет метаданные параметров функции, метода или инициализатора.
    fn check_metadata_parameters(
        &mut self,
        module: usize,
        parameters: &[Parameter],
    ) -> Result<(), CompileError> {
        for parameter in parameters {
            self.check_metadata_usages(
                &parameter.metadata,
                MetadataTarget::Parameter,
                (module, parameter.line, parameter.column),
            )?;
        }
        Ok(())
    }

    /// Проверяет цепочку применений метаданных к узлу: схема существует, узел допустим для неё, аргументы нормализуются и заносятся в таблицу.
    fn check_metadata_usages(
        &mut self,
        usages: &[MetadataUsage],
        target: MetadataTarget,
        node: MetadataNodeId,
    ) -> Result<(), CompileError> {
        let mut applied = HashSet::new();
        for usage in usages {
            if !applied.insert(&usage.name) {
                return Err(CompileError::new(
                    format!("metadata `{}` is applied more than once", usage.name),
                    usage.line,
                    usage.column,
                ));
            }
            let schema_name =
                if usage.name == "Env" && !self.metadata_schemas.contains_key(&usage.name) {
                    env::ENV_SCHEMA
                } else {
                    usage.name.as_str()
                };
            let Some(schema) = self.metadata_schemas.get(schema_name).cloned() else {
                return Err(CompileError::new(
                    format!("unknown metadata `{}`", usage.name),
                    usage.line,
                    usage.column,
                ));
            };
            if !schema.targets.contains(&target) {
                return Err(CompileError::new(
                    format!(
                        "metadata `{}` cannot be applied to target `{target}`",
                        usage.name
                    ),
                    usage.line,
                    usage.column,
                ));
            }
            let metadata = self.normalize_metadata_arguments(usage, schema_name, &schema)?;
            self.metadata_table.insert(node, metadata);
        }
        Ok(())
    }

    /// Нормализует аргументы применения метаданных: ставит именованные на позиции параметров, подставляет значения по умолчанию, проверяет константность.
    fn normalize_metadata_arguments(
        &self,
        usage: &MetadataUsage,
        canonical_name: &str,
        schema: &MetadataInfo,
    ) -> Result<CheckedMetadata, CompileError> {
        let mut values: Vec<Option<MetadataValue>> = vec![None; schema.parameters.len()];
        let mut positional_index = 0;
        let mut has_named = false;
        for argument in &usage.arguments {
            let index = if let Some(name) = &argument.name {
                has_named = true;
                let Some(index) = schema
                    .parameters
                    .iter()
                    .position(|parameter| parameter.name == *name)
                else {
                    return Err(CompileError::new(
                        format!("unknown parameter `{name}` of metadata `{}`", usage.name),
                        argument.line,
                        argument.column,
                    ));
                };
                index
            } else {
                if has_named {
                    return Err(CompileError::new(
                        "positional arguments cannot follow named arguments",
                        argument.line,
                        argument.column,
                    ));
                }
                if positional_index == schema.parameters.len() {
                    return Err(CompileError::new(
                        format!("too many arguments for metadata `{}`", usage.name),
                        argument.line,
                        argument.column,
                    ));
                }
                let index = positional_index;
                positional_index += 1;
                index
            };
            if values[index].is_some() {
                return Err(CompileError::new(
                    format!(
                        "parameter `{}` is passed more than once",
                        schema.parameters[index].name
                    ),
                    argument.line,
                    argument.column,
                ));
            }
            validate_metadata_constant(&argument.value, &schema.parameters[index].ty)?;
            values[index] = Some(normalize_metadata_value(&argument.value));
        }
        for (index, parameter) in schema.parameters.iter().enumerate() {
            if values[index].is_some() {
                continue;
            }
            let Some(default) = &parameter.default else {
                return Err(CompileError::new(
                    format!(
                        "missing argument for parameter `{}` of metadata `{}`",
                        parameter.name, usage.name
                    ),
                    usage.line,
                    usage.column,
                ));
            };
            values[index] = Some(normalize_metadata_value(default));
        }
        Ok(CheckedMetadata::new(
            canonical_name.to_string(),
            schema
                .parameters
                .iter()
                .map(|parameter| parameter.name.clone())
                .collect(),
            values
                .into_iter()
                .map(|value| value.expect("all checked metadata arguments must have values"))
                .collect(),
        ))
    }

    /// Регистрирует метод `fromEnv` для типов с полями, помеченными `@Env`; проверяет допустимость типов полей и возможность генерации метода.
    fn register_env_methods(&mut self, statements: &[Statement]) -> Result<(), CompileError> {
        for statement in statements {
            self.current_module = statement_module(statement);
            let Statement::Type {
                name,
                type_parameters,
                fields,
                module,
                line,
                column,
                ..
            } = statement
            else {
                continue;
            };
            let has_env = fields.iter().any(|field| {
                self.metadata_table
                    .get((*module, field.line, field.column), env::ENV_SCHEMA)
                    .is_some()
            });
            if !has_env {
                continue;
            }
            let info = self.types.get(name).unwrap().clone();
            if info.methods.contains_key(env::FROM_ENV) {
                return Err(CompileError::new(
                    format!(
                        "method `{}` is already declared for type `{name}`",
                        env::FROM_ENV
                    ),
                    *line,
                    *column,
                ));
            }
            for field in fields {
                let Some(metadata) = self
                    .metadata_table
                    .get((*module, field.line, field.column), env::ENV_SCHEMA)
                else {
                    continue;
                };
                let value_type = match &field.ty {
                    Type::Nullable(inner) => inner.as_ref(),
                    other => other,
                };
                if !matches!(value_type, Type::String | Type::Number | Type::Boolean) {
                    return Err(CompileError::new(
                        format!(
                            "field `{}.{}` has unsupported @Env type `{}`; expected String, Number, Boolean, or a nullable variant",
                            name, field.name, field.ty
                        ),
                        field.line,
                        field.column,
                    ));
                }
                if !metadata.boolean("required")
                    && field.default.is_none()
                    && !matches!(field.ty, Type::Nullable(_))
                {
                    return Err(CompileError::new(
                        format!(
                            "optional @Env field `{}.{}` must be nullable or have a default value",
                            name, field.name
                        ),
                        field.line,
                        field.column,
                    ));
                }
            }
            if let Some(initializer) = &info.initializer {
                for parameter in &initializer.parameters {
                    let field = fields.iter().find(|field| field.name == parameter.name);
                    let has_env_value = field.is_some_and(|field| {
                        self.metadata_table
                            .get((*module, field.line, field.column), env::ENV_SCHEMA)
                            .is_some()
                    });
                    let has_field_default = field.is_some_and(|field| field.default.is_some());
                    if !has_env_value && !has_field_default && parameter.default.is_none() {
                        return Err(CompileError::new(
                            format!(
                                "initializer parameter `{}` of `{name}` must have @Env or a default value to generate `{}`",
                                parameter.name,
                                env::FROM_ENV
                            ),
                            parameter.line,
                            parameter.column,
                        ));
                    }
                }
            } else if let Some(field) = fields.iter().find(|field| {
                field.default.is_none()
                    && self
                        .metadata_table
                        .get((*module, field.line, field.column), env::ENV_SCHEMA)
                        .is_none()
            }) {
                return Err(CompileError::new(
                    format!(
                        "field `{}.{}` must have @Env or a default value to generate `{}`",
                        name,
                        field.name,
                        env::FROM_ENV
                    ),
                    field.line,
                    field.column,
                ));
            }
            let method = TypeMethod {
                name: env::FROM_ENV.to_string(),
                type_parameters: Vec::new(),
                parameters: Vec::new(),
                return_type: Type::Named {
                    name: name.clone(),
                    arguments: type_parameters
                        .iter()
                        .map(|parameter| Type::Named {
                            name: parameter.name.clone(),
                            arguments: Vec::new(),
                        })
                        .collect(),
                },
                throws: vec![env::error_type()],
                body: FunctionBody::Abstract,
                is_static: true,
                metadata: Vec::new(),
                line: *line,
                column: *column,
            };
            self.types
                .get_mut(name)
                .unwrap()
                .methods
                .insert(env::FROM_ENV.to_string(), method);
        }
        Ok(())
    }

    /// Проверяет объявление контракта: собирает члены с учётом родителей и проверяет тела методов по умолчанию.
    fn check_contract(&mut self, statement: &Statement) -> Result<(), CompileError> {
        let Statement::Contract {
            name,
            type_parameters,
            properties,
            methods,
            line,
            column,
            ..
        } = statement
        else {
            unreachable!();
        };
        let contract_type = Type::Named {
            name: name.clone(),
            arguments: type_parameters
                .iter()
                .map(|parameter| Type::Named {
                    name: parameter.name.clone(),
                    arguments: Vec::new(),
                })
                .collect(),
        };
        let previous_parameters = self.set_type_parameters(type_parameters);
        let members = self.collect_contract_members(&contract_type, *line, *column);
        self.type_parameters = previous_parameters;
        let (properties_with_parents, methods_with_parents) = members?;
        for property in properties {
            if property.ty == Type::Void {
                return Err(CompileError::new(
                    "Void cannot be used as a property type",
                    property.line,
                    property.column,
                ));
            }
        }
        let info = TypeInfo {
            type_parameters: type_parameters.clone(),
            fields: properties_with_parents,
            initializer: None,
            has_extension: false,
            methods: methods_with_parents
                .iter()
                .map(|method| (method.name.clone(), method.clone()))
                .collect(),
            default_methods: HashMap::new(),
            implemented_contracts: Vec::new(),
        };
        for method in methods {
            if matches!(method.body, FunctionBody::Abstract) {
                continue;
            }
            self.check_type_callable(
                name,
                &info,
                &method.type_parameters,
                &method.parameters,
                &method.return_type,
                &method.throws,
                &method.body,
                true,
                false,
                &method.name,
                method.line,
                method.column,
            )?;
        }
        Ok(())
    }

    /// Собирает свойства и методы контракта с учётом родительских контрактов и подстановки аргументов типа.
    fn collect_contract_members(
        &self,
        contract: &Type,
        line: usize,
        column: usize,
    ) -> Result<(Vec<TypeField>, Vec<TypeMethod>), CompileError> {
        self.collect_contract_members_inner(contract, line, column, &mut Vec::new())
    }

    /// Рекурсивно собирает члены контракта; обнаруживает циклическое наследование, члены потомка переопределяют одноимённые родительские.
    fn collect_contract_members_inner(
        &self,
        contract: &Type,
        line: usize,
        column: usize,
        visiting: &mut Vec<String>,
    ) -> Result<(Vec<TypeField>, Vec<TypeMethod>), CompileError> {
        let Type::Named { name, arguments } = contract else {
            return Err(CompileError::new(
                format!("expected a contract type, found {contract}"),
                line,
                column,
            ));
        };
        let Some(info) = self.contracts.get(name) else {
            return Err(CompileError::new(
                format!("unknown contract `{name}`"),
                line,
                column,
            ));
        };
        if visiting.contains(name) {
            return Err(CompileError::new(
                format!("cyclic contract inheritance involving `{name}`"),
                line,
                column,
            ));
        }
        self.validate_generic_arguments(
            "contract",
            name,
            &info.type_parameters,
            arguments,
            line,
            column,
        )?;
        visiting.push(name.clone());
        let generic_arguments: HashMap<String, Type> = info
            .type_parameters
            .iter()
            .map(|parameter| parameter.name.clone())
            .zip(arguments.iter().cloned())
            .collect();
        let mut properties = Vec::new();
        let mut methods = Vec::new();
        for parent in &info.parents {
            let parent = resolve_generics(parent, &generic_arguments);
            let (parent_properties, parent_methods) =
                self.collect_contract_members_inner(&parent, line, column, visiting)?;
            properties.extend(parent_properties);
            methods.extend(parent_methods);
        }
        for property in &info.properties {
            let mut property = property.clone();
            property.ty = resolve_generics(&property.ty, &generic_arguments);
            properties.retain(|other| other.name != property.name);
            properties.push(property);
        }
        for method in info.methods.values() {
            let method = resolve_method_generics(method, &generic_arguments);
            methods.retain(|other| other.name != method.name);
            methods.push(method);
        }
        visiting.pop();
        Ok((properties, methods))
    }

    /// Проверяет реализацию контракта типом: свойства и методы присутствуют и совместимы по сигнатуре; реализации по умолчанию из контрактов подставляются.
    fn implement_contract(
        &mut self,
        type_name: &str,
        contract: &Type,
        line: usize,
        column: usize,
    ) -> Result<(), CompileError> {
        let contract_name = match contract {
            Type::Named { name, .. } => name.clone(),
            _ => unreachable!(),
        };
        let (properties, methods) = self.collect_contract_members(contract, line, column)?;
        let info = self.types.get(type_name).unwrap().clone();
        for property in properties {
            let Some(field) = info.fields.iter().find(|field| field.name == property.name) else {
                return Err(CompileError::new(
                    format!(
                        "type `{type_name}` does not provide property `{}` required by contract `{contract_name}`",
                        property.name
                    ),
                    property.line,
                    property.column,
                ));
            };
            if field.ty != property.ty {
                return Err(CompileError::new(
                    format!(
                        "property `{}` has type {}, expected {}",
                        property.name, field.ty, property.ty
                    ),
                    field.line,
                    field.column,
                ));
            }
        }

        let mut names = methods
            .iter()
            .map(|method| method.name.clone())
            .collect::<Vec<_>>();
        names.sort();
        names.dedup();
        for name in names {
            let requirements = methods
                .iter()
                .filter(|method| method.name == name)
                .cloned()
                .collect::<Vec<_>>();
            let existing = info.methods.get(&name).cloned();
            let existing_is_default = info.default_methods.contains_key(&name);
            let defaults = requirements
                .iter()
                .filter(|method| !matches!(method.body, FunctionBody::Abstract))
                .cloned()
                .collect::<Vec<_>>();
            let chosen = if let Some(existing) = existing.clone()
                && (!existing_is_default || defaults.is_empty())
            {
                existing
            } else {
                if defaults.len() > 1 || (existing_is_default && !defaults.is_empty()) {
                    return Err(CompileError::new(
                        format!(
                            "conflicting default implementations of method `{name}` for type `{type_name}`"
                        ),
                        line,
                        column,
                    ));
                }
                if let Some(method) = defaults.into_iter().next() {
                    method
                } else if let Some(existing) = existing {
                    existing
                } else {
                    return Err(CompileError::new(
                        format!(
                            "type `{type_name}` does not implement method `{name}` required by contract `{contract_name}`"
                        ),
                        line,
                        column,
                    ));
                }
            };
            for required in requirements {
                check_method_signature(type_name, &chosen, &required)?;
            }
            let info = self.types.get_mut(type_name).unwrap();
            if !info.methods.contains_key(&name) {
                info.methods.insert(name.clone(), chosen);
                info.default_methods.insert(name, contract_name.clone());
            }
        }
        let info = self.types.get_mut(type_name).unwrap();
        if !info.implemented_contracts.contains(contract) {
            info.implemented_contracts.push(contract.clone());
        }
        Ok(())
    }

    /// Проверяет расширение типа: инициализатор и методы.
    fn check_extend_type(&mut self, statement: &Statement) -> Result<(), CompileError> {
        let Statement::ExtendType {
            name,
            initializer,
            methods,
            ..
        } = statement
        else {
            unreachable!();
        };
        let info = self.types.get(name).unwrap().clone();
        if let Some(initializer) = initializer {
            let body = FunctionBody::Block(initializer.body.clone());
            self.check_type_callable(
                name,
                &info,
                &[],
                &initializer.parameters,
                &Type::Void,
                &[],
                &body,
                true,
                true,
                "init",
                initializer.line,
                initializer.column,
            )?;
        }
        for method in methods {
            self.check_type_callable(
                name,
                &info,
                &method.type_parameters,
                &method.parameters,
                &method.return_type,
                &method.throws,
                &method.body,
                !method.is_static,
                false,
                &method.name,
                method.line,
                method.column,
            )?;
        }
        Ok(())
    }

    /// Проверяет вызываемую сущность типа (метод, инициализатор, метод контракта) в изолированной области видимости.
    #[allow(clippy::too_many_arguments)]
    fn check_type_callable(
        &mut self,
        type_name: &str,
        info: &TypeInfo,
        method_type_parameters: &[TypeParameter],
        parameters: &[Parameter],
        return_type: &Type,
        throws: &[Type],
        body: &FunctionBody,
        has_self: bool,
        is_initializer: bool,
        name: &str,
        line: usize,
        column: usize,
    ) -> Result<(), CompileError> {
        let initial_scopes = self.scopes.clone();
        let previous_return = self.return_type.replace(return_type.clone());
        let previous_throws = std::mem::replace(&mut self.current_throws, throws.to_vec());
        let previous_initializer = self.in_initializer;
        let previous_parameters = self.set_type_parameters(&info.type_parameters);
        self.in_initializer = is_initializer;
        self.scopes.push(HashMap::new());
        let result = (|| {
            self.type_parameters =
                extended_type_parameters(&self.type_parameters, method_type_parameters)?;
            self.validate_type_parameters(method_type_parameters)?;
            self.validate_callable_types(parameters, return_type, throws, line, column)?;
            self.validate_throws(throws, line, column)?;
            if has_self {
                let self_type = Type::Named {
                    name: type_name.to_string(),
                    arguments: info
                        .type_parameters
                        .iter()
                        .map(|parameter| Type::Named {
                            name: parameter.name.clone(),
                            arguments: Vec::new(),
                        })
                        .collect(),
                };
                self.scopes.last_mut().unwrap().insert(
                    "self".to_string(),
                    Variable {
                        ty: self_type,
                        mutable: false,
                        initialized: true,
                        narrowed_ty: None,
                        callable: None,
                    },
                );
            }
            for parameter in parameters {
                if parameter.ty == Type::Void {
                    return Err(CompileError::new(
                        "Void cannot be used as a parameter type",
                        parameter.line,
                        parameter.column,
                    ));
                }
                if self
                    .lookup(&parameter.name)
                    .is_some_and(|variable| variable.callable.is_some())
                {
                    return Err(CompileError::new(
                        format!("parameter `{}` conflicts with a function", parameter.name),
                        parameter.line,
                        parameter.column,
                    ));
                }
                if self.scopes.last().unwrap().contains_key(&parameter.name) {
                    return Err(CompileError::new(
                        format!("parameter `{}` is already declared", parameter.name),
                        parameter.line,
                        parameter.column,
                    ));
                }
                if let Some(default) = &parameter.default {
                    let actual = self.check_expression(default, Some(&parameter.ty))?;
                    if !self.is_assignable(&parameter.ty, &actual) {
                        return Err(type_mismatch(&parameter.ty, &actual, default));
                    }
                }
                let ty = if parameter.variadic {
                    Type::Array(Box::new(parameter.ty.clone()))
                } else {
                    parameter.ty.clone()
                };
                self.scopes.last_mut().unwrap().insert(
                    parameter.name.clone(),
                    Variable {
                        ty,
                        mutable: false,
                        initialized: true,
                        narrowed_ty: None,
                        callable: None,
                    },
                );
            }
            match body {
                FunctionBody::Block(statements) => {
                    self.check_statements(statements)?;
                    if *return_type != Type::Void && !guarantees_return(statements) {
                        return Err(CompileError::new(
                            format!("method `{name}` must return a value on all paths"),
                            line,
                            column,
                        ));
                    }
                }
                FunctionBody::Expression(expression) => {
                    let actual = self.check_expression(expression, Some(return_type))?;
                    if *return_type == Type::Void || actual == Type::Void {
                        return Err(CompileError::new(
                            "an expression-bodied method must return a value",
                            expression.line,
                            expression.column,
                        ));
                    }
                    if !self.is_assignable(return_type, &actual) {
                        return Err(type_mismatch(return_type, &actual, expression));
                    }
                }
                FunctionBody::Abstract => {}
            }
            Ok(())
        })();
        self.return_type = previous_return;
        self.current_throws = previous_throws;
        self.in_initializer = previous_initializer;
        self.type_parameters = previous_parameters;
        self.scopes = initial_scopes;
        result
    }

    /// Проверяет объявление типа: типы полей и их значения по умолчанию.
    fn check_type_declaration(&mut self, statement: &Statement) -> Result<(), CompileError> {
        let Statement::Type {
            type_parameters,
            fields,
            ..
        } = statement
        else {
            unreachable!();
        };
        let previous_parameters = self.set_type_parameters(type_parameters);
        let result = (|| {
            for field in fields {
                if field.ty == Type::Void {
                    return Err(CompileError::new(
                        "Void cannot be used as a field type",
                        field.line,
                        field.column,
                    ));
                }
                if let Some(default) = &field.default {
                    let actual = self.check_expression(default, Some(&field.ty))?;
                    if actual == Type::Void {
                        return Err(CompileError::new(
                            "a Void expression cannot be used as a default value",
                            default.line,
                            default.column,
                        ));
                    }
                    if !self.is_assignable(&field.ty, &actual) {
                        return Err(type_mismatch(&field.ty, &actual, default));
                    }
                }
            }
            Ok(())
        })();
        self.type_parameters = previous_parameters;
        result
    }

    /// Проверяет `throws`: каждый тип ошибки — перечисление без повторов.
    fn validate_throws(
        &self,
        throws: &[Type],
        line: usize,
        column: usize,
    ) -> Result<(), CompileError> {
        for (index, error) in throws.iter().enumerate() {
            let Type::Named { name, .. } = error else {
                return Err(CompileError::new(
                    format!("throws requires an enum type, found {error}"),
                    line,
                    column,
                ));
            };
            if !self.enums.contains_key(name) {
                return Err(CompileError::new(
                    format!("throws requires an enum type, found {error}"),
                    line,
                    column,
                ));
            }
            if throws[..index].contains(error) {
                return Err(CompileError::new(
                    format!("error type `{error}` is listed more than once in throws"),
                    line,
                    column,
                ));
            }
        }
        Ok(())
    }

    /// Проверяет объявление функции или функции-расширения: сигнатуру, параметры и тело с анализом возвратов.
    fn check_function(&mut self, statement: &Statement) -> Result<(), CompileError> {
        let Statement::Function {
            name,
            receiver,
            type_parameters,
            parameters,
            return_type,
            throws,
            body,
            line,
            column,
            ..
        } = statement
        else {
            unreachable!();
        };
        let initial_scopes = self.scopes.clone();
        self.scopes.push(HashMap::new());
        let previous_return = self.return_type.replace(return_type.clone());
        let previous_throws = std::mem::replace(&mut self.current_throws, throws.clone());
        let previous_parameters = std::mem::take(&mut self.type_parameters);
        let result = (|| {
            self.type_parameters = extended_type_parameters(&HashMap::new(), type_parameters)?;
            self.validate_type_parameters(type_parameters)?;
            self.validate_callable_types(parameters, return_type, throws, *line, *column)?;
            if let Some(receiver) = receiver {
                self.validate_type(receiver, *line, *column)?;
                self.scopes.last_mut().unwrap().insert(
                    "self".to_string(),
                    Variable {
                        ty: receiver.clone(),
                        mutable: false,
                        initialized: true,
                        narrowed_ty: None,
                        callable: None,
                    },
                );
            }
            self.validate_throws(throws, *line, *column)?;
            for parameter in parameters {
                if parameter.ty == Type::Void {
                    return Err(CompileError::new(
                        "Void cannot be used as a parameter type",
                        parameter.line,
                        parameter.column,
                    ));
                }
                if self
                    .lookup(&parameter.name)
                    .is_some_and(|variable| variable.callable.is_some())
                {
                    return Err(CompileError::new(
                        format!("parameter `{}` conflicts with a function", parameter.name),
                        parameter.line,
                        parameter.column,
                    ));
                }
                if self.scopes.last().unwrap().contains_key(&parameter.name) {
                    return Err(CompileError::new(
                        format!("parameter `{}` is already declared", parameter.name),
                        parameter.line,
                        parameter.column,
                    ));
                }
                if let Some(default) = &parameter.default {
                    let actual = self.check_expression(default, Some(&parameter.ty))?;
                    if actual == Type::Void {
                        return Err(CompileError::new(
                            "a Void expression cannot be used as a default value",
                            default.line,
                            default.column,
                        ));
                    }
                    if !self.is_assignable(&parameter.ty, &actual) {
                        return Err(type_mismatch(&parameter.ty, &actual, default));
                    }
                }
                let ty = if parameter.variadic {
                    Type::Array(Box::new(parameter.ty.clone()))
                } else {
                    parameter.ty.clone()
                };
                self.scopes.last_mut().unwrap().insert(
                    parameter.name.clone(),
                    Variable {
                        ty,
                        mutable: false,
                        initialized: true,
                        narrowed_ty: None,
                        callable: None,
                    },
                );
            }

            match body {
                FunctionBody::Block(statements) => {
                    self.check_statements(statements)?;
                    if *return_type != Type::Void && !guarantees_return(statements) {
                        return Err(CompileError::new(
                            format!("function `{name}` must return a value on all paths"),
                            *line,
                            *column,
                        ));
                    }
                }
                FunctionBody::Expression(expression) => {
                    let actual = self.check_expression(expression, Some(return_type))?;
                    if *return_type == Type::Void || actual == Type::Void {
                        return Err(CompileError::new(
                            "an expression-bodied function must return a value",
                            expression.line,
                            expression.column,
                        ));
                    }
                    if !self.is_assignable(return_type, &actual) {
                        return Err(type_mismatch(return_type, &actual, expression));
                    }
                }
                FunctionBody::Abstract => unreachable!(),
            }
            Ok(())
        })();
        self.return_type = previous_return;
        self.current_throws = previous_throws;
        self.type_parameters = previous_parameters;
        self.scopes = initial_scopes;
        result
    }

    /// Проверяет расширяемое свойство, сводя геттер и сеттер к проверке функций-расширений.
    fn check_extension_property(&mut self, statement: &Statement) -> Result<(), CompileError> {
        let Statement::ExtensionProperty {
            receiver,
            name,
            ty,
            getter,
            setter,
            line,
            column,
            module,
            ..
        } = statement
        else {
            unreachable!();
        };
        self.check_function(&Statement::Function {
            name: name.clone(),
            visibility: Visibility::Private,
            module: *module,
            receiver: Some(receiver.clone()),
            type_parameters: Vec::new(),
            parameters: Vec::new(),
            return_type: ty.clone(),
            throws: Vec::new(),
            body: getter.clone(),
            metadata: Vec::new(),
            line: *line,
            column: *column,
        })?;
        if let Some(setter) = setter {
            self.check_function(&Statement::Function {
                name: name.clone(),
                visibility: Visibility::Private,
                module: *module,
                receiver: Some(receiver.clone()),
                type_parameters: Vec::new(),
                parameters: vec![Parameter {
                    name: setter.parameter.clone(),
                    ty: ty.clone(),
                    default: None,
                    variadic: false,
                    metadata: Vec::new(),
                    line: setter.line,
                    column: setter.column,
                }],
                return_type: Type::Void,
                throws: Vec::new(),
                body: setter.body.clone(),
                metadata: Vec::new(),
                line: setter.line,
                column: setter.column,
            })?;
        }
        Ok(())
    }

    /// Проверяет последовательность операторов.
    fn check_statements(&mut self, statements: &[Statement]) -> Result<(), CompileError> {
        for statement in statements {
            self.current_module = statement_module(statement);
            self.check_statement(statement)?;
        }
        Ok(())
    }

    /// Проверяет оператор: объявления только на верхнем уровне, присваивания, ветвления с сужением типов, циклы, `raise`/`try`.
    fn check_statement(&mut self, statement: &Statement) -> Result<(), CompileError> {
        match statement {
            Statement::Package { .. } | Statement::Import { .. } => Ok(()),
            Statement::Metadata { line, column, .. } => Err(CompileError::new(
                "metadata declarations can only be declared at the top level",
                *line,
                *column,
            )),
            Statement::Contract { line, column, .. } => Err(CompileError::new(
                "contracts can only be declared at the top level",
                *line,
                *column,
            )),
            Statement::ExtendType { line, column, .. } => Err(CompileError::new(
                "type extensions can only be declared at the top level",
                *line,
                *column,
            )),
            Statement::Type { line, column, .. } => Err(CompileError::new(
                "types can only be declared at the top level",
                *line,
                *column,
            )),
            Statement::Enum { line, column, .. } => Err(CompileError::new(
                "enums can only be declared at the top level",
                *line,
                *column,
            )),
            Statement::Function { line, column, .. } => Err(CompileError::new(
                "functions can only be declared at the top level",
                *line,
                *column,
            )),
            Statement::ExtensionProperty { line, column, .. } => Err(CompileError::new(
                "extension properties can only be declared at the top level",
                *line,
                *column,
            )),
            Statement::Declaration {
                name,
                mutable,
                annotation,
                initializer,
                line,
                column,
                ..
            } => {
                if self.metadata_schemas.contains_key(name)
                    || self.types.contains_key(name)
                    || self.contracts.contains_key(name)
                    || self.enums.contains_key(name)
                    || self
                        .lookup(name)
                        .is_some_and(|variable| variable.callable.is_some())
                {
                    return Err(CompileError::new(
                        format!("cannot redeclare function `{name}` as a variable"),
                        *line,
                        *column,
                    ));
                }
                if annotation.as_ref() == Some(&Type::Void) {
                    return Err(CompileError::new(
                        "Void cannot be used as a variable type",
                        *line,
                        *column,
                    ));
                }
                if let Some(annotation) = annotation {
                    self.validate_type(annotation, *line, *column)?;
                }
                if self.scopes.last().unwrap().contains_key(name) {
                    return Err(CompileError::new(
                        format!("name `{name}` is already declared in this scope"),
                        *line,
                        *column,
                    ));
                }

                let (ty, initialized) = if let Some(initializer) = initializer {
                    let inferred = self.check_expression(initializer, annotation.as_ref())?;
                    if inferred == Type::Void {
                        return Err(CompileError::new(
                            "a Void expression cannot be used as an initializer",
                            initializer.line,
                            initializer.column,
                        ));
                    }
                    if let Some(annotation) = annotation {
                        if !self.is_assignable(annotation, &inferred) {
                            return Err(type_mismatch(annotation, &inferred, initializer));
                        }
                        (annotation.clone(), true)
                    } else {
                        (inferred, true)
                    }
                } else {
                    (annotation.clone().unwrap(), false)
                };

                self.scopes.last_mut().unwrap().insert(
                    name.clone(),
                    Variable {
                        ty,
                        mutable: *mutable,
                        initialized,
                        narrowed_ty: None,
                        callable: None,
                    },
                );
                Ok(())
            }
            Statement::Assignment {
                name,
                value,
                line,
                column,
            } => {
                let Some(variable) = self.lookup(name) else {
                    return Err(CompileError::new(
                        format!("unknown variable `{name}`"),
                        *line,
                        *column,
                    ));
                };
                if !variable.mutable {
                    return Err(CompileError::new(
                        format!("cannot assign to immutable val `{name}`"),
                        *line,
                        *column,
                    ));
                }
                let ty = variable.ty.clone();
                let value_type = self.check_expression(value, Some(&ty))?;
                if !self.is_assignable(&ty, &value_type) {
                    return Err(type_mismatch(&ty, &value_type, value));
                }
                let variable = self.lookup_mut(name).unwrap();
                variable.initialized = true;
                variable.narrowed_ty = None;
                Ok(())
            }
            Statement::FieldAssignment {
                target,
                name,
                value,
                line,
                column,
            } => {
                let target_type = self.check_expression(target, None)?;
                if target_type == Type::Any {
                    self.check_expression(value, None)?;
                    return Ok(());
                }
                if let Type::Named {
                    name: type_name,
                    arguments,
                } = &target_type
                    && let Some(info) = self.types.get(type_name).cloned()
                    && let Some(field) = info.fields.iter().find(|field| field.name == *name)
                {
                    let initializing_self = self.in_initializer
                        && matches!(&target.kind, ExprKind::Variable(name) if name == "self");
                    if !field.mutable && !initializing_self {
                        return Err(CompileError::new(
                            format!("cannot assign to immutable field `{type_name}.{name}`"),
                            *line,
                            *column,
                        ));
                    }
                    let generic_arguments: HashMap<String, Type> = info
                        .type_parameters
                        .iter()
                        .map(|parameter| parameter.name.clone())
                        .zip(arguments.iter().cloned())
                        .collect();
                    let field_type = resolve_generics(&field.ty, &generic_arguments);
                    let value_type = self.check_expression(value, Some(&field_type))?;
                    if !self.is_assignable(&field_type, &value_type) {
                        return Err(type_mismatch(&field_type, &value_type, value));
                    }
                    return Ok(());
                }
                let Some(extension) = self.find_extension_property(
                    &target_type,
                    name,
                    target.module,
                    *line,
                    *column,
                )?
                else {
                    return Err(CompileError::new(
                        format!("type `{target_type}` has no property `{name}`"),
                        *line,
                        *column,
                    ));
                };
                if !extension.mutable {
                    return Err(CompileError::new(
                        format!("extension property `{name}` is read-only"),
                        *line,
                        *column,
                    ));
                }
                let value_type = self.check_expression(value, Some(&extension.ty))?;
                if !self.is_assignable(&extension.ty, &value_type) {
                    return Err(type_mismatch(&extension.ty, &value_type, value));
                }
                self.extension_setters
                    .insert((target.module, *line, *column), extension.setter_symbol);
                Ok(())
            }
            Statement::Return {
                value,
                line,
                column,
            } => {
                let Some(return_type) = self.return_type.clone() else {
                    return Err(CompileError::new(
                        "return can only be used inside a function",
                        *line,
                        *column,
                    ));
                };
                match (return_type, value) {
                    (Type::Void, None) => Ok(()),
                    (Type::Void, Some(value)) => Err(CompileError::new(
                        "a Void function cannot return a value",
                        value.line,
                        value.column,
                    )),
                    (return_type, None) => Err(CompileError::new(
                        format!("function must return a value of type {return_type}"),
                        *line,
                        *column,
                    )),
                    (return_type, Some(value)) => {
                        let actual = self.check_expression(value, Some(&return_type))?;
                        if actual == Type::Void {
                            return Err(CompileError::new(
                                "a Void expression cannot be returned",
                                value.line,
                                value.column,
                            ));
                        }
                        if !self.is_assignable(&return_type, &actual) {
                            return Err(type_mismatch(&return_type, &actual, value));
                        }
                        Ok(())
                    }
                }
            }
            Statement::Raise {
                value,
                line,
                column,
            } => {
                let actual = self.check_expression(value, None)?;
                if !self.is_enum_type(&actual) {
                    return Err(CompileError::new(
                        format!("raise requires an enum error, found {actual}"),
                        value.line,
                        value.column,
                    ));
                }
                self.record_or_require_errors(vec![actual], *line, *column)
            }
            Statement::Try {
                body,
                catches,
                line,
                column,
            } => self.check_try(body, catches, *line, *column),
            Statement::Expression(expression) => {
                self.check_expression(expression, None)?;
                Ok(())
            }
            Statement::Block(statements) => self.check_block(statements),
            Statement::If {
                condition,
                then_branch,
                else_branch,
            } => {
                let condition_type = self.check_expression(condition, None)?;
                if condition_type != Type::Boolean && condition_type != Type::Any {
                    return Err(CompileError::new(
                        format!("if condition must be Boolean, found {condition_type}"),
                        condition.line,
                        condition.column,
                    ));
                }

                let true_narrowings = self.condition_narrowings(condition, true);
                let false_narrowings = self.condition_narrowings(condition, false);
                let initial_scopes = self.scopes.clone();

                self.apply_narrowings(&true_narrowings);
                self.check_block(then_branch)?;
                let then_scopes = self.scopes.clone();
                let then_terminates = guarantees_return(then_branch);

                self.scopes = initial_scopes.clone();
                self.apply_narrowings(&false_narrowings);
                if let Some(else_branch) = else_branch {
                    self.check_statement(else_branch)?;
                }
                let else_scopes = self.scopes.clone();
                let else_terminates = else_branch
                    .as_deref()
                    .is_some_and(statement_guarantees_return);

                if then_terminates {
                    self.scopes = else_scopes;
                } else if else_terminates {
                    self.scopes = then_scopes;
                } else {
                    self.merge_branch_states(initial_scopes, then_scopes, else_scopes);
                }
                Ok(())
            }
            Statement::For {
                initializer,
                condition,
                post,
                body,
            } => self.check_for(
                initializer.as_deref(),
                condition.as_ref(),
                post.as_deref(),
                body,
            ),
            Statement::Break { line, column } => {
                if self.loop_depth == 0 {
                    Err(CompileError::new(
                        "break can only be used inside a loop",
                        *line,
                        *column,
                    ))
                } else {
                    Ok(())
                }
            }
            Statement::Continue { line, column } => {
                if self.loop_depth == 0 {
                    Err(CompileError::new(
                        "continue can only be used inside a loop",
                        *line,
                        *column,
                    ))
                } else {
                    Ok(())
                }
            }
        }
    }

    /// Проверяет цикл `for` в отдельной области видимости: инициализатор, условие, тело с учётом сужений и пост-итерацию.
    fn check_for(
        &mut self,
        initializer: Option<&Statement>,
        condition: Option<&Expr>,
        post: Option<&Statement>,
        body: &[Statement],
    ) -> Result<(), CompileError> {
        self.scopes.push(HashMap::new());
        let result = (|| {
            if let Some(initializer) = initializer {
                self.check_statement(initializer)?;
            }
            if let Some(condition) = condition {
                let condition_type = self.check_expression(condition, None)?;
                if condition_type != Type::Boolean && condition_type != Type::Any {
                    return Err(CompileError::new(
                        format!("for condition must be Boolean, found {condition_type}"),
                        condition.line,
                        condition.column,
                    ));
                }
            }

            let body_narrowings = condition
                .map(|condition| self.condition_narrowings(condition, true))
                .unwrap_or_default();
            let initial_scopes = self.scopes.clone();
            self.apply_narrowings(&body_narrowings);
            self.loop_depth += 1;
            let body_result = self.check_block(body);
            self.loop_depth -= 1;
            body_result?;
            self.scopes = initial_scopes.clone();

            if let Some(post) = post {
                match post {
                    Statement::Assignment { .. } | Statement::FieldAssignment { .. } => {
                        self.check_statement(post)?;
                    }
                    Statement::Expression(expression)
                        if matches!(&expression.kind, ExprKind::Call { .. }) =>
                    {
                        self.check_statement(post)?;
                    }
                    Statement::Expression(expression) => {
                        return Err(CompileError::new(
                            "for post-statement must be an assignment or function call",
                            expression.line,
                            expression.column,
                        ));
                    }
                    _ => unreachable!(),
                }
                self.scopes = initial_scopes;
            }
            Ok(())
        })();
        self.scopes.pop();
        result
    }

    /// Проверяет блок операторов в новой области видимости.
    fn check_block(&mut self, statements: &[Statement]) -> Result<(), CompileError> {
        self.scopes.push(HashMap::new());
        let result = self.check_statements(statements);
        self.scopes.pop();
        result
    }

    /// Выбирает единственный наиболее специфичный кандидат из списка (тип получателя, индекс); при нескольких несравнимых — ошибка неоднозначности.
    fn select_extension_candidate(
        &self,
        candidates: Vec<(&Type, usize)>,
        description: &str,
        line: usize,
        column: usize,
    ) -> Result<Option<usize>, CompileError> {
        if candidates.is_empty() {
            return Ok(None);
        }
        let most_specific = candidates
            .iter()
            .filter(|(receiver, _)| {
                !candidates.iter().any(|(other, _)| {
                    *other != *receiver
                        && self.is_assignable(receiver, other)
                        && !self.is_assignable(other, receiver)
                })
            })
            .map(|(_, index)| *index)
            .collect::<Vec<_>>();
        if most_specific.len() == 1 {
            Ok(Some(most_specific[0]))
        } else {
            Err(CompileError::new(
                format!("ambiguous {description}"),
                line,
                column,
            ))
        }
    }

    /// Выбирает единственный наиболее специфичный кандидат функции-расширения с учётом выведенных аргументов типа.
    fn select_generic_extension_candidate(
        &self,
        candidates: &[MatchedExtensionFunction],
        description: &str,
        line: usize,
        column: usize,
    ) -> Result<Option<usize>, CompileError> {
        if candidates.is_empty() {
            return Ok(None);
        }
        let specificity = candidates
            .iter()
            .map(|candidate| candidate.specificity)
            .max()
            .unwrap();
        let most_specific = candidates
            .iter()
            .enumerate()
            .filter(|(_, candidate)| candidate.specificity == specificity)
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        let most_specific = most_specific
            .iter()
            .filter(|index| {
                !most_specific.iter().any(|other| {
                    let candidate = &candidates[**index];
                    let other = &candidates[*other];
                    other.resolved_receiver != candidate.resolved_receiver
                        && self
                            .is_assignable(&candidate.resolved_receiver, &other.resolved_receiver)
                        && !self
                            .is_assignable(&other.resolved_receiver, &candidate.resolved_receiver)
                })
            })
            .copied()
            .collect::<Vec<_>>();
        if most_specific.len() == 1 {
            Ok(Some(most_specific[0]))
        } else {
            Err(CompileError::new(
                format!("ambiguous {description}"),
                line,
                column,
            ))
        }
    }

    /// Определяет видимость расширения из модуля-кандидата в текущий модуль.
    fn extension_is_visible(
        &self,
        candidate_module: usize,
        visibility: Visibility,
        name: &str,
        current_module: usize,
    ) -> bool {
        if candidate_module == current_module {
            return true;
        }
        if self.visible_extensions.is_empty() {
            return true;
        }
        visibility == Visibility::Public
            && self.visible_extensions.contains(&(
                current_module,
                candidate_module,
                name.to_string(),
            ))
    }

    /// Ищет подходящую функцию-расширение по имени и типу получателя, выводя аргументы типа; ошибка при неоднозначности.
    fn find_extension_function(
        &self,
        receiver: &Type,
        name: &str,
        module: usize,
        line: usize,
        column: usize,
    ) -> Result<Option<ResolvedExtensionFunction>, CompileError> {
        let Some(candidates) = self.extension_functions.get(name) else {
            return Ok(None);
        };
        let mut applicable = Vec::new();
        for (index, candidate) in candidates.iter().enumerate() {
            if !self.extension_is_visible(candidate.module, candidate.visibility, name, module) {
                continue;
            }
            let generic_receiver =
                contains_generic_parameter(&candidate.receiver, &candidate.type_parameters);
            let mut generic_arguments = HashMap::new();
            let matches = if generic_receiver {
                match_receiver_template(
                    &candidate.receiver,
                    receiver,
                    &candidate.type_parameters,
                    &mut generic_arguments,
                )
            } else {
                self.is_assignable(&candidate.receiver, receiver)
            };
            let resolved_receiver = resolve_generics(&candidate.receiver, &generic_arguments);
            if matches && self.is_assignable(&resolved_receiver, receiver) {
                applicable.push(MatchedExtensionFunction {
                    index,
                    resolved_receiver,
                    generic_arguments,
                    specificity: extension_receiver_specificity(candidate),
                });
            }
        }
        let Some(index) = self.select_generic_extension_candidate(
            &applicable,
            &format!("extension function `{name}` for receiver `{receiver}`"),
            line,
            column,
        )?
        else {
            return Ok(None);
        };
        let matched = &applicable[index];
        Ok(Some(ResolvedExtensionFunction {
            extension: candidates[matched.index].clone(),
            generic_arguments: matched.generic_arguments.clone(),
        }))
    }

    /// Ищет подходящее расширяемое свойство по имени и типу получателя; ошибка при неоднозначности.
    fn find_extension_property(
        &self,
        receiver: &Type,
        name: &str,
        module: usize,
        line: usize,
        column: usize,
    ) -> Result<Option<ExtensionPropertyInfo>, CompileError> {
        let Some(candidates) = self.extension_properties.get(name) else {
            return Ok(None);
        };
        let applicable = candidates
            .iter()
            .enumerate()
            .filter(|(_, candidate)| {
                self.extension_is_visible(candidate.module, candidate.visibility, name, module)
                    && self.is_assignable(&candidate.receiver, receiver)
            })
            .map(|(index, candidate)| (&candidate.receiver, index))
            .collect();
        let Some(index) = self.select_extension_candidate(
            applicable,
            &format!("extension property `{name}` for receiver `{receiver}`"),
            line,
            column,
        )?
        else {
            return Ok(None);
        };
        Ok(Some(candidates[index].clone()))
    }

    /// Проверяет присваиваемость типов в текущей области действующих параметров типа.
    fn is_assignable(&self, target: &Type, source: &Type) -> bool {
        self.is_assignable_in_scope(target, source, &self.type_parameters)
    }

    /// Проверяет присваиваемость функциональных типов с выводом аргументов типа; возвращает `None`, если хотя бы один из типов не функциональный.
    fn function_types_assignable(
        &self,
        target: &Type,
        source: &Type,
        scope: &HashMap<String, Vec<Type>>,
    ) -> Option<bool> {
        let Type::Function {
            type_parameters: target_type_parameters,
            parameters: target_parameters,
            result: target_result,
            throws: target_throws,
        } = target
        else {
            return None;
        };
        let Type::Function {
            type_parameters: source_type_parameters,
            parameters: source_parameters,
            result: source_result,
            throws: source_throws,
        } = source
        else {
            return None;
        };
        if target_type_parameters.is_empty() && !source_type_parameters.is_empty() {
            let mut substitutions = HashMap::new();
            for (template, actual) in source_parameters.iter().zip(target_parameters) {
                infer_generics(template, actual, source_type_parameters, &mut substitutions);
            }
            infer_generics(
                source_result,
                target_result,
                source_type_parameters,
                &mut substitutions,
            );
            for (template, actual) in source_throws.iter().zip(target_throws) {
                infer_generics(template, actual, source_type_parameters, &mut substitutions);
            }
            if source_type_parameters
                .iter()
                .any(|parameter| !substitutions.contains_key(&parameter.name))
            {
                return Some(false);
            }
            let arguments = source_type_parameters
                .iter()
                .map(|parameter| substitutions[&parameter.name].clone())
                .collect::<Vec<_>>();
            if self
                .validate_generic_arguments_in_scope(
                    "function type",
                    "",
                    source_type_parameters,
                    &arguments,
                    1,
                    1,
                    scope,
                )
                .is_err()
            {
                return Some(false);
            }
            return Some(
                source_parameters.len() == target_parameters.len()
                    && source_throws.len() == target_throws.len()
                    && source_parameters.iter().zip(target_parameters).all(
                        |(parameter, target)| {
                            resolve_generics(parameter, &substitutions) == *target
                        },
                    )
                    && resolve_generics(source_result, &substitutions) == **target_result
                    && source_throws
                        .iter()
                        .zip(target_throws)
                        .all(|(error, target)| resolve_generics(error, &substitutions) == *target),
            );
        }
        if source_type_parameters.is_empty() || target_type_parameters.is_empty() {
            return Some(false);
        }
        if source_type_parameters.len() != target_type_parameters.len() {
            return Some(false);
        }
        let substitutions: HashMap<String, Type> = source_type_parameters
            .iter()
            .zip(target_type_parameters)
            .map(|(source, target)| {
                (
                    source.name.clone(),
                    Type::Named {
                        name: target.name.clone(),
                        arguments: Vec::new(),
                    },
                )
            })
            .collect();
        Some(
            source_parameters.len() == target_parameters.len()
                && source_throws.len() == target_throws.len()
                && source_parameters
                    .iter()
                    .zip(target_parameters)
                    .all(|(parameter, target)| {
                        resolve_generics(parameter, &substitutions) == *target
                    })
                && resolve_generics(source_result, &substitutions) == **target_result
                && source_throws
                    .iter()
                    .zip(target_throws)
                    .all(|(error, target)| resolve_generics(error, &substitutions) == *target)
                && source_type_parameters
                    .iter()
                    .zip(target_type_parameters)
                    .all(|(source, target)| {
                        source
                            .constraints
                            .iter()
                            .map(|constraint| resolve_generics(constraint, &substitutions))
                            .eq(target.constraints.iter().cloned())
                    }),
        )
    }

    /// Полная проверка присваиваемости с учётом контрактов: тип реализует контракт цели, если он или его контракты наследуют целевой.
    fn is_assignable_in_scope(
        &self,
        target: &Type,
        source: &Type,
        type_parameters: &HashMap<String, Vec<Type>>,
    ) -> bool {
        if is_assignable(target, source) {
            return true;
        }
        if let Some(assignable) = self.function_types_assignable(target, source, type_parameters) {
            return assignable;
        }
        let Type::Named {
            name: contract_name,
            arguments: contract_arguments,
        } = target
        else {
            return false;
        };
        if !self.contracts.contains_key(contract_name) {
            return false;
        }
        match source {
            Type::Named {
                name: source_name,
                arguments,
            } if arguments.is_empty() && type_parameters.contains_key(source_name) => {
                type_parameters[source_name].iter().any(|constraint| {
                    self.contract_matches(
                        constraint,
                        contract_name,
                        contract_arguments,
                        &mut Vec::new(),
                    )
                })
            }
            Type::Named {
                name: source_name,
                arguments: source_arguments,
            } if self.types.contains_key(source_name) => {
                let info = self.types.get(source_name).unwrap();
                let generic_arguments: HashMap<String, Type> = info
                    .type_parameters
                    .iter()
                    .map(|parameter| parameter.name.clone())
                    .zip(source_arguments.iter().cloned())
                    .collect();
                info.implemented_contracts.iter().any(|implemented| {
                    let implemented = resolve_generics(implemented, &generic_arguments);
                    self.contract_matches(
                        &implemented,
                        contract_name,
                        contract_arguments,
                        &mut Vec::new(),
                    )
                })
            }
            Type::Named {
                name: source_name,
                arguments: source_arguments,
            } if self.contracts.contains_key(source_name) => self.contract_matches(
                &Type::Named {
                    name: source_name.clone(),
                    arguments: source_arguments.clone(),
                },
                contract_name,
                contract_arguments,
                &mut Vec::new(),
            ),
            _ => false,
        }
    }

    /// Определяет, совпадает ли тип с контрактом (по имени и аргументам) или наследует его через родителей.
    fn contract_matches(
        &self,
        source: &Type,
        target_name: &str,
        target_arguments: &[Type],
        visiting: &mut Vec<String>,
    ) -> bool {
        let Type::Named { name, arguments } = source else {
            return false;
        };
        if name == target_name && arguments == target_arguments {
            return true;
        }
        if visiting.contains(name) {
            return false;
        }
        let Some(info) = self.contracts.get(name) else {
            return false;
        };
        visiting.push(name.clone());
        let generic_arguments: HashMap<String, Type> = info
            .type_parameters
            .iter()
            .map(|parameter| parameter.name.clone())
            .zip(arguments.iter().cloned())
            .collect();
        let result = info.parents.iter().any(|parent| {
            let parent = resolve_generics(parent, &generic_arguments);
            self.contract_matches(&parent, target_name, target_arguments, visiting)
        });
        visiting.pop();
        result
    }

    /// Возвращает `true`, если тип — именованное перечисление.
    fn is_enum_type(&self, ty: &Type) -> bool {
        matches!(ty, Type::Named { name, .. } if self.enums.contains_key(name))
    }

    /// Регистрирует ошибки из `raise` внутри `try` либо проверяет их объявление в `throws`.
    fn record_or_require_errors(
        &mut self,
        errors: Vec<Type>,
        line: usize,
        column: usize,
    ) -> Result<(), CompileError> {
        if let Some(try_errors) = self.try_errors.last_mut() {
            for error in errors {
                if !try_errors.contains(&error) {
                    try_errors.push(error);
                }
            }
            Ok(())
        } else {
            self.require_errors(errors, line, column)
        }
    }

    /// Требует объявления ошибок в `throws` текущей функции (или собирает их, если идёт проверка лямбды).
    fn require_errors(
        &mut self,
        errors: Vec<Type>,
        line: usize,
        column: usize,
    ) -> Result<(), CompileError> {
        for error in errors {
            if let Some(collected) = &mut self.collected_errors {
                if !collected.contains(&error) {
                    collected.push(error);
                }
            } else if !self.current_throws.contains(&error) {
                return Err(CompileError::new(
                    format!("error type `{error}` is not declared in throws"),
                    line,
                    column,
                ));
            }
        }
        Ok(())
    }

    /// Обрабатывает ошибки вызова: регистрирует их в `try` или подавляет их (`?`), иначе требует проброса.
    fn handle_call_result(
        &mut self,
        result: Type,
        errors: Vec<Type>,
        call: &Expr,
    ) -> Result<Type, CompileError> {
        if errors.is_empty() {
            return Ok(result);
        }
        if let Some(try_errors) = self.try_errors.last_mut() {
            for error in errors {
                if !try_errors.contains(&error) {
                    try_errors.push(error);
                }
            }
            return Ok(result);
        }
        if let Some(suppressed) = self.suppressed_errors.last_mut() {
            for error in errors {
                if !suppressed.contains(&error) {
                    suppressed.push(error);
                }
            }
            return Ok(result);
        }
        Err(CompileError::new(
            "errors from this call must be propagated with `?` or handled with try/catch",
            call.line,
            call.column,
        ))
    }

    /// Проверяет выражение с оператором `?`: собирает ошибки вызова и регистрирует их в объемлющем `try` или `throws`.
    fn check_propagate(&mut self, value: &Expr, expression: &Expr) -> Result<Type, CompileError> {
        self.suppressed_errors.push(Vec::new());
        let result = self.check_expression(value, None);
        let errors = self.suppressed_errors.pop().unwrap();
        let ty = result?;
        self.record_or_require_errors(errors, expression.line, expression.column)?;
        Ok(ty)
    }

    /// Проверяет блок `try`: собирает ошибки тела, проверяет ветви `catch` с привязками и требует покрытия всех ошибок.
    fn check_try(
        &mut self,
        body: &[Statement],
        catches: &[CatchClause],
        line: usize,
        column: usize,
    ) -> Result<(), CompileError> {
        self.try_errors.push(Vec::new());
        let body_result = self.check_block(body);
        let errors = self.try_errors.pop().unwrap();
        body_result?;

        let mut seen = Vec::new();
        let mut fully_caught = Vec::new();
        let mut caught_variants = Vec::new();
        for catch in catches {
            let key = (catch.error_type.clone(), catch.variant.clone());
            if seen.contains(&key) {
                return Err(CompileError::new(
                    "duplicate catch clause",
                    catch.line,
                    catch.column,
                ));
            }
            seen.push(key);
            let Some(info) = self.enums.get(&catch.error_type).cloned() else {
                return Err(CompileError::new(
                    format!("catch requires an enum error, found `{}`", catch.error_type),
                    catch.line,
                    catch.column,
                ));
            };
            self.scopes.push(HashMap::new());
            let result = (|| {
                self.bind_pattern_variable(
                    &catch.error_name,
                    &Type::Named {
                        name: catch.error_type.clone(),
                        arguments: Vec::new(),
                    },
                    catch.line,
                    catch.column,
                )?;
                if let Some(variant_name) = &catch.variant {
                    caught_variants.push((catch.error_type.clone(), variant_name.clone()));
                    let Some(variant) = info
                        .variants
                        .iter()
                        .find(|variant| variant.name == *variant_name)
                    else {
                        return Err(CompileError::new(
                            format!(
                                "enum `{}` has no variant `{variant_name}`",
                                catch.error_type
                            ),
                            catch.line,
                            catch.column,
                        ));
                    };
                    match &variant.fields {
                        EnumVariantFields::Unit if !catch.bindings.is_empty() => {
                            return Err(CompileError::new(
                                "unit variant catch cannot have bindings",
                                catch.line,
                                catch.column,
                            ));
                        }
                        EnumVariantFields::Unit => {}
                        EnumVariantFields::Tuple(fields) => {
                            if fields.len() != catch.bindings.len() {
                                return Err(CompileError::new(
                                    format!(
                                        "variant `{variant_name}` catch expects {} bindings",
                                        fields.len()
                                    ),
                                    catch.line,
                                    catch.column,
                                ));
                            }
                            for (binding, field) in catch.bindings.iter().zip(fields) {
                                if let Some(name) = &binding.name {
                                    self.bind_pattern_variable(
                                        name,
                                        field,
                                        binding.line,
                                        binding.column,
                                    )?;
                                }
                            }
                        }
                        EnumVariantFields::Struct(fields) => {
                            for binding in &catch.bindings {
                                let Some(field_name) = &binding.field else {
                                    return Err(CompileError::new(
                                        "struct variant catch requires named fields",
                                        binding.line,
                                        binding.column,
                                    ));
                                };
                                let Some(field) =
                                    fields.iter().find(|field| field.name == *field_name)
                                else {
                                    return Err(CompileError::new(
                                        format!("unknown field `{field_name}`"),
                                        binding.line,
                                        binding.column,
                                    ));
                                };
                                if let Some(name) = &binding.name {
                                    self.bind_pattern_variable(
                                        name,
                                        &field.ty,
                                        binding.line,
                                        binding.column,
                                    )?;
                                }
                            }
                        }
                    }
                } else {
                    fully_caught.push(catch.error_type.clone());
                }
                self.check_statements(&catch.body)
            })();
            self.scopes.pop();
            result?;
        }

        let uncovered = errors
            .into_iter()
            .filter(|error| {
                let Type::Named { name, .. } = error else {
                    return true;
                };
                if fully_caught.contains(name) {
                    return false;
                }
                self.enums.get(name).is_some_and(|info| {
                    info.variants.iter().any(|variant| {
                        !caught_variants.contains(&(name.clone(), variant.name.clone()))
                    })
                })
            })
            .collect();
        self.require_errors(uncovered, line, column)
    }

    /// Ищет переменную от внутренней области к внешним.
    fn lookup(&self, name: &str) -> Option<&Variable> {
        self.scopes.iter().rev().find_map(|scope| scope.get(name))
    }

    /// Ищет изменяемую ссылку на переменную от внутренней области к внешним.
    fn lookup_mut(&mut self, name: &str) -> Option<&mut Variable> {
        self.scopes
            .iter_mut()
            .rev()
            .find_map(|scope| scope.get_mut(name))
    }

    /// Возвращает тип переменной, суженный до целевого; `None` для изменяемых переменных.
    fn narrowed_to(&self, name: &str, target: &Type) -> Option<Type> {
        let variable = self.lookup(name)?;
        if variable.mutable {
            return None;
        }
        let current = variable.narrowed_ty.as_ref().unwrap_or(&variable.ty);
        self.intersect_types(current, target)
    }

    /// Возвращает тип переменной без `Null`; `None` для изменяемых переменных.
    fn narrowed_non_null(&self, name: &str) -> Option<Type> {
        let variable = self.lookup(name)?;
        if variable.mutable {
            return None;
        }
        let current = variable.narrowed_ty.as_ref().unwrap_or(&variable.ty);
        Some(without_null(current))
    }

    /// Пересекает текущий тип переменной с целевым для сужения.
    fn intersect_types(&self, current: &Type, target: &Type) -> Option<Type> {
        if matches!(current, Type::Any | Type::Unknown) {
            return Some(target.clone());
        }
        if current == target {
            return Some(current.clone());
        }
        if let Type::Nullable(inner) = current {
            if *target == Type::Null {
                return Some(Type::Null);
            }
            return self.intersect_types(inner, target);
        }
        if self.is_assignable(target, current) {
            return Some(current.clone());
        }
        if self.is_assignable(current, target) {
            return Some(target.clone());
        }
        None
    }

    /// Проверяет, что тип поддерживает проверку `is` во время выполнения.
    fn validate_runtime_type_check(
        &self,
        checked_type: &Type,
        expression: &Expr,
    ) -> Result<(), CompileError> {
        let supported = match checked_type {
            Type::Number | Type::String | Type::Boolean | Type::Null => true,
            Type::Array(element) => **element == Type::Unknown,
            Type::Named { name, arguments } => {
                arguments.is_empty()
                    && !reflection::is_descriptor(name)
                    && self
                        .types
                        .get(name)
                        .is_some_and(|info| info.type_parameters.is_empty())
            }
            _ => false,
        };
        if supported {
            Ok(())
        } else {
            Err(CompileError::new(
                format!("type `{checked_type}` cannot be checked at runtime"),
                expression.line,
                expression.column,
            ))
        }
    }

    /// Вычисляет сужения типов переменных для условия: `is`/`!is`, сравнения с `null`, `&&`/`||`, `!`.
    fn condition_narrowings(&self, condition: &Expr, when_true: bool) -> HashMap<String, Type> {
        let mut narrowings = HashMap::new();
        match &condition.kind {
            ExprKind::Unary { operator, value } if operator == "!" => {
                return self.condition_narrowings(value, !when_true);
            }
            ExprKind::Binary {
                left,
                operator,
                right,
            } if (operator == "&&" && when_true) || (operator == "||" && !when_true) => {
                narrowings = self.condition_narrowings(left, when_true);
                narrowings.extend(self.condition_narrowings(right, when_true));
            }
            ExprKind::Binary {
                left,
                operator,
                right,
            } if matches!(operator.as_str(), "==" | "!=" | "===" | "!==") => {
                let name = if matches!(&right.kind, ExprKind::Null) {
                    match &left.kind {
                        ExprKind::Variable(name) => Some(name),
                        _ => None,
                    }
                } else if matches!(&left.kind, ExprKind::Null) {
                    match &right.kind {
                        ExprKind::Variable(name) => Some(name),
                        _ => None,
                    }
                } else {
                    None
                };
                if let Some(name) = name {
                    let non_null = when_true == matches!(operator.as_str(), "!=" | "!==");
                    let narrowed = if non_null {
                        self.narrowed_non_null(name)
                    } else {
                        self.narrowed_to(name, &Type::Null)
                    };
                    if let Some(narrowed) = narrowed {
                        narrowings.insert(name.clone(), narrowed);
                    }
                }
            }
            ExprKind::TypeCheck {
                value,
                checked_type,
                negated,
            } => {
                if let ExprKind::Variable(name) = &value.kind {
                    let matches_type = when_true != *negated;
                    let narrowed = if matches_type {
                        self.narrowed_to(name, checked_type)
                    } else if *checked_type == Type::Null {
                        self.narrowed_non_null(name)
                    } else {
                        None
                    };
                    if let Some(narrowed) = narrowed {
                        narrowings.insert(name.clone(), narrowed);
                    }
                }
            }
            _ => {}
        }
        narrowings
    }

    /// Применяет сужения типов к переменным.
    fn apply_narrowings(&mut self, narrowings: &HashMap<String, Type>) {
        for (name, narrowed) in narrowings {
            if let Some(variable) = self.lookup_mut(name) {
                variable.narrowed_ty = if variable.ty == *narrowed {
                    None
                } else {
                    Some(narrowed.clone())
                };
            }
        }
    }

    /// Объединяет состояния областей видимости после ветвей `if`: инициализация только если в обеих ветвях, типы — общий супертип.
    fn merge_branch_states(
        &mut self,
        initial: Vec<HashMap<String, Variable>>,
        then_state: Vec<HashMap<String, Variable>>,
        else_state: Vec<HashMap<String, Variable>>,
    ) {
        self.scopes = initial;
        for (scope_index, scope) in self.scopes.iter_mut().enumerate() {
            for (name, variable) in scope {
                let then_variable = &then_state[scope_index][name];
                let else_variable = &else_state[scope_index][name];
                variable.initialized = then_variable.initialized && else_variable.initialized;
                if variable.mutable {
                    variable.narrowed_ty = None;
                    continue;
                }
                let then_type = then_variable
                    .narrowed_ty
                    .as_ref()
                    .unwrap_or(&then_variable.ty);
                let else_type = else_variable
                    .narrowed_ty
                    .as_ref()
                    .unwrap_or(&else_variable.ty);
                let merged = if then_type == else_type {
                    then_type.clone()
                } else {
                    common_type(then_type, else_type)
                };
                variable.narrowed_ty = if merged == variable.ty {
                    None
                } else {
                    Some(merged)
                };
            }
        }
    }

    /// Проверяет литерал структуры: поля по именам, вывод аргументов типа из ожидаемого типа и значений.
    fn check_struct_literal(
        &mut self,
        type_name: &str,
        arguments: &[Argument],
        expression: &Expr,
        expected: Option<&Type>,
    ) -> Result<Type, CompileError> {
        if reflection::is_descriptor(type_name) {
            return Err(CompileError::new(
                format!("reflection descriptor `{type_name}` cannot be constructed"),
                expression.line,
                expression.column,
            ));
        }
        let Some(info) = self.types.get(type_name).cloned() else {
            return Err(CompileError::new(
                format!("unknown type `{type_name}`"),
                expression.line,
                expression.column,
            ));
        };
        if info.initializer.is_some() {
            return Err(CompileError::new(
                format!(
                    "type `{type_name}` with an initializer must be constructed with `{type_name}(...)`"
                ),
                expression.line,
                expression.column,
            ));
        }
        let mut generic_arguments = HashMap::new();
        if let Some(Type::Named { name, arguments }) = expected
            && name == type_name
            && arguments.len() == info.type_parameters.len()
        {
            for (parameter, argument) in info.type_parameters.iter().zip(arguments) {
                generic_arguments.insert(parameter.name.clone(), argument.clone());
            }
        }

        let mut assigned = vec![false; info.fields.len()];
        for argument in arguments {
            let Some(field_name) = &argument.name else {
                return Err(CompileError::new(
                    "type literal fields must be named",
                    argument.line,
                    argument.column,
                ));
            };
            let Some(index) = info
                .fields
                .iter()
                .position(|field| field.name == *field_name)
            else {
                return Err(CompileError::new(
                    format!("type `{type_name}` has no field `{field_name}`"),
                    argument.line,
                    argument.column,
                ));
            };
            if assigned[index] {
                return Err(CompileError::new(
                    format!("field `{field_name}` is passed more than once"),
                    argument.line,
                    argument.column,
                ));
            }
            assigned[index] = true;
            self.check_enum_argument(
                argument,
                &info.fields[index].ty,
                &info.type_parameters,
                &mut generic_arguments,
            )?;
        }
        for (index, field) in info.fields.iter().enumerate() {
            if !assigned[index] && field.default.is_none() {
                return Err(CompileError::new(
                    format!("missing field `{}`", field.name),
                    expression.line,
                    expression.column,
                ));
            }
        }

        let mut resolved_arguments = Vec::new();
        for parameter in &info.type_parameters {
            let Some(argument) = generic_arguments.get(&parameter.name) else {
                return Err(CompileError::new(
                    format!("cannot infer generic argument `{}`", parameter.name),
                    expression.line,
                    expression.column,
                ));
            };
            resolved_arguments.push(argument.clone());
        }
        self.validate_generic_arguments(
            "type",
            type_name,
            &info.type_parameters,
            &resolved_arguments,
            expression.line,
            expression.column,
        )?;
        Ok(Type::Named {
            name: type_name.to_string(),
            arguments: resolved_arguments,
        })
    }

    /// Проверяет доступ к единичному варианту перечисления (`Перечисление.Вариант`).
    fn check_enum_unit(
        &self,
        enum_name: &str,
        variant_name: &str,
        expression: &Expr,
        expected: Option<&Type>,
    ) -> Result<Type, CompileError> {
        let info = self.enums.get(enum_name).unwrap();
        let Some(variant) = info
            .variants
            .iter()
            .find(|variant| variant.name == variant_name)
        else {
            return Err(CompileError::new(
                format!("enum `{enum_name}` has no variant `{variant_name}`"),
                expression.line,
                expression.column,
            ));
        };
        if !matches!(variant.fields, EnumVariantFields::Unit) {
            return Err(CompileError::new(
                format!("variant `{enum_name}.{variant_name}` requires arguments"),
                expression.line,
                expression.column,
            ));
        }
        self.enum_result_type(info, enum_name, expected, expression)
    }

    /// Формирует тип результата обращения к варианту перечисления: из ожидаемого типа либо без аргументов типа для негенерических перечислений.
    fn enum_result_type(
        &self,
        info: &EnumInfo,
        enum_name: &str,
        expected: Option<&Type>,
        expression: &Expr,
    ) -> Result<Type, CompileError> {
        if info.type_parameters.is_empty() {
            return Ok(Type::Named {
                name: enum_name.to_string(),
                arguments: Vec::new(),
            });
        }
        if let Some(Type::Named { name, arguments }) = expected {
            if name == enum_name && arguments.len() == info.type_parameters.len() {
                self.validate_generic_arguments(
                    "enum",
                    enum_name,
                    &info.type_parameters,
                    arguments,
                    expression.line,
                    expression.column,
                )?;
                return Ok(Type::Named {
                    name: enum_name.to_string(),
                    arguments: arguments.clone(),
                });
            }
        }
        Err(CompileError::new(
            format!("cannot infer generic arguments for enum `{enum_name}`"),
            expression.line,
            expression.column,
        ))
    }

    /// Проверяет вызов конструктора варианта перечисления: количество и имена аргументов, вывод аргументов типа.
    fn check_enum_constructor(
        &mut self,
        enum_name: &str,
        variant_name: &str,
        arguments: &[Argument],
        call: &Expr,
        expected: Option<&Type>,
    ) -> Result<Type, CompileError> {
        let info = self.enums.get(enum_name).unwrap().clone();
        let Some(variant) = info
            .variants
            .iter()
            .find(|variant| variant.name == variant_name)
            .cloned()
        else {
            return Err(CompileError::new(
                format!("enum `{enum_name}` has no variant `{variant_name}`"),
                call.line,
                call.column,
            ));
        };
        if matches!(variant.fields, EnumVariantFields::Unit) {
            return Err(CompileError::new(
                format!("unit variant `{enum_name}.{variant_name}` is not callable"),
                call.line,
                call.column,
            ));
        }

        let mut generic_arguments = HashMap::new();
        if let Some(Type::Named { name, arguments }) = expected {
            if name == enum_name && arguments.len() == info.type_parameters.len() {
                for (parameter, argument) in info.type_parameters.iter().zip(arguments) {
                    generic_arguments.insert(parameter.name.clone(), argument.clone());
                }
            }
        }

        match &variant.fields {
            EnumVariantFields::Tuple(fields) => {
                if arguments.len() != fields.len() {
                    return Err(CompileError::new(
                        format!(
                            "variant `{enum_name}.{variant_name}` expects {} arguments, found {}",
                            fields.len(),
                            arguments.len()
                        ),
                        call.line,
                        call.column,
                    ));
                }
                for (argument, field) in arguments.iter().zip(fields) {
                    if argument.name.is_some() {
                        return Err(CompileError::new(
                            "tuple variant fields cannot be passed by name",
                            argument.line,
                            argument.column,
                        ));
                    }
                    self.check_enum_argument(
                        argument,
                        field,
                        &info.type_parameters,
                        &mut generic_arguments,
                    )?;
                }
            }
            EnumVariantFields::Struct(fields) => {
                let mut assigned = vec![false; fields.len()];
                let mut positional_index = 0;
                for argument in arguments {
                    let index = if let Some(name) = &argument.name {
                        let Some(index) = fields.iter().position(|field| field.name == *name)
                        else {
                            return Err(CompileError::new(
                                format!("unknown field `{name}`"),
                                argument.line,
                                argument.column,
                            ));
                        };
                        index
                    } else {
                        if positional_index >= fields.len() {
                            return Err(CompileError::new(
                                "too many arguments for struct variant",
                                argument.line,
                                argument.column,
                            ));
                        }
                        let index = positional_index;
                        positional_index += 1;
                        index
                    };
                    if assigned[index] {
                        return Err(CompileError::new(
                            format!("field `{}` is passed more than once", fields[index].name),
                            argument.line,
                            argument.column,
                        ));
                    }
                    assigned[index] = true;
                    self.check_enum_argument(
                        argument,
                        &fields[index].ty,
                        &info.type_parameters,
                        &mut generic_arguments,
                    )?;
                }
                for (index, field) in fields.iter().enumerate() {
                    if !assigned[index] {
                        return Err(CompileError::new(
                            format!("missing field `{}`", field.name),
                            call.line,
                            call.column,
                        ));
                    }
                }
            }
            EnumVariantFields::Unit => unreachable!(),
        }

        let mut resolved_arguments = Vec::new();
        for parameter in &info.type_parameters {
            let Some(argument) = generic_arguments.get(&parameter.name) else {
                return Err(CompileError::new(
                    format!("cannot infer generic argument `{}`", parameter.name),
                    call.line,
                    call.column,
                ));
            };
            resolved_arguments.push(argument.clone());
        }
        self.validate_generic_arguments(
            "enum",
            enum_name,
            &info.type_parameters,
            &resolved_arguments,
            call.line,
            call.column,
        )?;
        Ok(Type::Named {
            name: enum_name.to_string(),
            arguments: resolved_arguments,
        })
    }

    /// Проверяет один аргумент варианта/конструктора с выводом аргументов типа по шаблону.
    fn check_enum_argument(
        &mut self,
        argument: &Argument,
        template: &Type,
        type_parameters: &[TypeParameter],
        generic_arguments: &mut HashMap<String, Type>,
    ) -> Result<(), CompileError> {
        let resolved = resolve_generics(template, generic_arguments);
        let expected = if contains_generic_parameter(&resolved, type_parameters) {
            None
        } else {
            Some(&resolved)
        };
        let actual = self.check_expression(&argument.value, expected)?;
        if actual == Type::Void {
            return Err(CompileError::new(
                "a Void expression cannot be passed as an argument",
                argument.value.line,
                argument.value.column,
            ));
        }
        infer_generics(template, &actual, type_parameters, generic_arguments);
        let resolved = resolve_generics(template, generic_arguments);
        if !self.is_assignable(&resolved, &actual)
            || (resolved != actual && contains_generic_parameter(&resolved, type_parameters))
        {
            return Err(type_mismatch(&resolved, &actual, &argument.value));
        }
        Ok(())
    }

    /// Проверяет `match` по значениям: типы образцов совместимы с целевым, требуется завершающий wildcard-образец.
    fn check_value_match(
        &mut self,
        target: &Expr,
        target_type: &Type,
        arms: &[MatchArm],
        expected: Option<&Type>,
    ) -> Result<Type, CompileError> {
        let mut result_type = None;
        let mut wildcard = false;
        for (index, arm) in arms.iter().enumerate() {
            self.scopes.push(HashMap::new());
            let arm_result = (|| {
                match &arm.pattern {
                    Pattern::Wildcard => {
                        if index + 1 != arms.len() {
                            return Err(CompileError::new(
                                "wildcard match arm must be last",
                                arm.body.line,
                                arm.body.column,
                            ));
                        }
                        wildcard = true;
                    }
                    Pattern::Value(pattern) => {
                        let pattern_type = self.check_expression(pattern, Some(target_type))?;
                        if !self.is_assignable(target_type, &pattern_type) {
                            return Err(type_mismatch(target_type, &pattern_type, pattern));
                        }
                    }
                    Pattern::Variant { line, column, .. } => {
                        return Err(CompileError::new(
                            format!(
                                "enum variant pattern cannot match a value of type {target_type}"
                            ),
                            *line,
                            *column,
                        ));
                    }
                }
                self.check_expression(&arm.body, expected)
            })();
            self.scopes.pop();
            let arm_type = arm_result?;
            result_type = Some(match result_type {
                None => arm_type,
                Some(current) => common_type(&current, &arm_type),
            });
        }
        if !wildcard {
            return Err(CompileError::new(
                "match with value patterns requires a wildcard arm",
                target.line,
                target.column,
            ));
        }
        Ok(result_type.unwrap_or(Type::Unknown))
    }

    /// Проверяет `match`: по значениям либо по вариантам перечисления с привязками и обязательной исчерпываемостью.
    fn check_match(
        &mut self,
        target: &Expr,
        arms: &[MatchArm],
        expected: Option<&Type>,
    ) -> Result<Type, CompileError> {
        let target_type = self.check_expression(target, None)?;
        let is_enum =
            matches!(&target_type, Type::Named { name, .. } if self.enums.contains_key(name));
        let has_value_patterns = arms
            .iter()
            .any(|arm| matches!(arm.pattern, Pattern::Value(_)));
        if !is_enum || has_value_patterns {
            return self.check_value_match(target, &target_type, arms, expected);
        }
        let Type::Named {
            name: enum_name,
            arguments: enum_arguments,
        } = &target_type
        else {
            return Err(CompileError::new(
                format!("match requires an enum value, found {target_type}"),
                target.line,
                target.column,
            ));
        };
        let Some(info) = self.enums.get(enum_name).cloned() else {
            return Err(CompileError::new(
                format!("match requires an enum value, found {target_type}"),
                target.line,
                target.column,
            ));
        };
        let generic_arguments: HashMap<String, Type> = info
            .type_parameters
            .iter()
            .map(|parameter| parameter.name.clone())
            .zip(enum_arguments.iter().cloned())
            .collect();
        let mut covered = vec![false; info.variants.len()];
        let mut wildcard = false;
        let mut result_type = None;

        for arm in arms {
            self.scopes.push(HashMap::new());
            let arm_result = (|| {
                match &arm.pattern {
                    Pattern::Wildcard => wildcard = true,
                    Pattern::Value(_) => unreachable!(),
                    Pattern::Variant {
                        enum_name: pattern_enum,
                        variant_name,
                        bindings,
                        line,
                        column,
                    } => {
                        if pattern_enum != enum_name {
                            return Err(CompileError::new(
                                format!(
                                    "pattern belongs to enum `{pattern_enum}`, expected `{enum_name}`"
                                ),
                                *line,
                                *column,
                            ));
                        }
                        let Some(variant_index) = info
                            .variants
                            .iter()
                            .position(|variant| variant.name == *variant_name)
                        else {
                            return Err(CompileError::new(
                                format!("enum `{enum_name}` has no variant `{variant_name}`"),
                                *line,
                                *column,
                            ));
                        };
                        if covered[variant_index] {
                            return Err(CompileError::new(
                                format!("variant `{variant_name}` is already matched"),
                                *line,
                                *column,
                            ));
                        }
                        covered[variant_index] = true;
                        let variant = &info.variants[variant_index];
                        match (&variant.fields, bindings.as_slice()) {
                            (EnumVariantFields::Unit, []) => {}
                            (EnumVariantFields::Unit, _) => {
                                return Err(CompileError::new(
                                    "unit variant pattern cannot have bindings",
                                    *line,
                                    *column,
                                ));
                            }
                            (EnumVariantFields::Tuple(fields), _) => {
                                if bindings.len() != fields.len() {
                                    return Err(CompileError::new(
                                        format!(
                                            "variant `{variant_name}` pattern expects {} bindings",
                                            fields.len()
                                        ),
                                        *line,
                                        *column,
                                    ));
                                }
                                for (binding, field) in bindings.iter().zip(fields) {
                                    if let Some(name) = &binding.name {
                                        self.bind_pattern_variable(
                                            name,
                                            &resolve_generics(field, &generic_arguments),
                                            binding.line,
                                            binding.column,
                                        )?;
                                    }
                                }
                            }
                            (EnumVariantFields::Struct(fields), _) => {
                                let mut assigned = vec![false; fields.len()];
                                for binding in bindings {
                                    let Some(field_name) = &binding.field else {
                                        return Err(CompileError::new(
                                            "struct variant pattern requires named fields",
                                            binding.line,
                                            binding.column,
                                        ));
                                    };
                                    let Some(index) =
                                        fields.iter().position(|field| field.name == *field_name)
                                    else {
                                        return Err(CompileError::new(
                                            format!("unknown field `{field_name}`"),
                                            binding.line,
                                            binding.column,
                                        ));
                                    };
                                    if assigned[index] {
                                        return Err(CompileError::new(
                                            format!(
                                                "field `{field_name}` is matched more than once"
                                            ),
                                            binding.line,
                                            binding.column,
                                        ));
                                    }
                                    assigned[index] = true;
                                    if let Some(name) = &binding.name {
                                        self.bind_pattern_variable(
                                            name,
                                            &resolve_generics(
                                                &fields[index].ty,
                                                &generic_arguments,
                                            ),
                                            binding.line,
                                            binding.column,
                                        )?;
                                    }
                                }
                                for (index, field) in fields.iter().enumerate() {
                                    if !assigned[index] {
                                        return Err(CompileError::new(
                                            format!(
                                                "field `{}` is missing from pattern",
                                                field.name
                                            ),
                                            *line,
                                            *column,
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }
                self.check_expression(&arm.body, expected)
            })();
            self.scopes.pop();
            let arm_type = arm_result?;
            result_type = Some(match result_type {
                None => arm_type,
                Some(current) => common_type(&current, &arm_type),
            });
        }

        if !wildcard && !covered.iter().all(|covered| *covered) {
            return Err(CompileError::new(
                format!("match on `{enum_name}` is not exhaustive"),
                target.line,
                target.column,
            ));
        }
        Ok(result_type.unwrap_or(Type::Unknown))
    }

    /// Вводит переменную образца в текущую область видимости.
    fn bind_pattern_variable(
        &mut self,
        name: &str,
        ty: &Type,
        line: usize,
        column: usize,
    ) -> Result<(), CompileError> {
        if self
            .lookup(name)
            .is_some_and(|variable| variable.callable.is_some())
        {
            return Err(CompileError::new(
                format!("pattern variable `{name}` conflicts with a function"),
                line,
                column,
            ));
        }
        if self.scopes.last().unwrap().contains_key(name) {
            return Err(CompileError::new(
                format!("pattern variable `{name}` is already declared"),
                line,
                column,
            ));
        }
        self.scopes.last_mut().unwrap().insert(
            name.to_string(),
            Variable {
                ty: ty.clone(),
                mutable: false,
                initialized: true,
                narrowed_ty: None,
                callable: None,
            },
        );
        Ok(())
    }

    /// Проверяет `metadataOf(Имя)`: аргумент — имя типа или контракта; возвращает соответствующий дескриптор отражения.
    fn check_metadata_of(
        &mut self,
        arguments: &[Argument],
        expression: &Expr,
    ) -> Result<Type, CompileError> {
        if arguments.len() != 1 || arguments[0].name.is_some() {
            return Err(CompileError::new(
                "metadataOf expects one positional type or contract argument",
                expression.line,
                expression.column,
            ));
        }
        let ExprKind::Variable(name) = &arguments[0].value.kind else {
            return Err(CompileError::new(
                "metadataOf expects a type or contract name",
                arguments[0].value.line,
                arguments[0].value.column,
            ));
        };
        if self.types.contains_key(name) && !reflection::is_descriptor(name) {
            Ok(Type::Named {
                name: reflection::TYPE_INFO.to_string(),
                arguments: Vec::new(),
            })
        } else if self.contracts.contains_key(name) {
            Ok(Type::Named {
                name: reflection::CONTRACT_INFO.to_string(),
                arguments: Vec::new(),
            })
        } else {
            Err(CompileError::new(
                format!("metadataOf target `{name}` is not a type or contract"),
                arguments[0].value.line,
                arguments[0].value.column,
            ))
        }
    }

    /// Проверяет запрос отражения `get/all/has<Схема>()`: цель — дескриптор, схема сохраняется во время выполнения; тип результата зависит от операции.
    fn check_reflection_query(
        &mut self,
        target: &Expr,
        schema: &Type,
        operation: ReflectionOperation,
        expression: &Expr,
    ) -> Result<Type, CompileError> {
        let target_type = self.check_expression(target, None)?;
        let Type::Named {
            name: descriptor, ..
        } = &target_type
        else {
            return Err(CompileError::new(
                format!("type `{target_type}` does not support metadata reflection"),
                target.line,
                target.column,
            ));
        };
        if !reflection::is_descriptor(descriptor) {
            return Err(CompileError::new(
                format!("type `{target_type}` does not support metadata reflection"),
                target.line,
                target.column,
            ));
        }
        let Type::Named {
            name: schema_name,
            arguments,
        } = schema
        else {
            return Err(CompileError::new(
                "reflection expects a metadata schema type",
                expression.line,
                expression.column,
            ));
        };
        if !arguments.is_empty() {
            return Err(CompileError::new(
                "generic metadata schemas are not supported",
                expression.line,
                expression.column,
            ));
        }
        let schema_name =
            if schema_name == "Env" && !self.metadata_schemas.contains_key(schema_name) {
                env::ENV_SCHEMA
            } else {
                schema_name.as_str()
            };
        let Some(schema) = self.metadata_schemas.get(schema_name) else {
            return Err(CompileError::new(
                format!("unknown metadata `{schema_name}`"),
                expression.line,
                expression.column,
            ));
        };
        if !schema.retained_at_runtime {
            return Err(CompileError::new(
                format!(
                    "metadata `{schema_name}` is not retained at runtime; declare it as `runtime metadata {schema_name}`"
                ),
                expression.line,
                expression.column,
            ));
        }
        self.runtime_metadata_queries
            .insert(schema_name.to_string());
        let schema_type = Type::Named {
            name: schema_name.to_string(),
            arguments: Vec::new(),
        };
        Ok(match operation {
            ReflectionOperation::Get => Type::Nullable(Box::new(schema_type)),
            ReflectionOperation::All => Type::Array(Box::new(schema_type)),
            ReflectionOperation::Has => Type::Boolean,
        })
    }

    /// Проверяет вызов: методы типа и контрактов, конструкторы типов и вариантов перечислений, функции-расширения, обычные функции и значения-функции.
    fn check_call(
        &mut self,
        callee: &Expr,
        arguments: &[Argument],
        call: &Expr,
        expected: Option<&Type>,
    ) -> Result<Type, CompileError> {
        if let ExprKind::Property { target, name } = &callee.kind
            && name == "error"
        {
            if arguments.len() != 1 || arguments[0].name.is_some() {
                return Err(CompileError::new(
                    "error expects one positional String argument",
                    call.line,
                    call.column,
                ));
            }
            self.check_argument(&arguments[0], Some(&Type::String))?;
            return self.check_expression(target, expected);
        }
        if let ExprKind::Variable(type_name) = &callee.kind
            && self.types.contains_key(type_name)
        {
            return self.check_type_constructor(type_name, arguments, call, expected);
        }
        if let ExprKind::Property { target, name } = &callee.kind {
            if let ExprKind::Variable(enum_name) = &target.kind
                && self.enums.contains_key(enum_name)
            {
                return self.check_enum_constructor(enum_name, name, arguments, call, expected);
            }
            if let ExprKind::Variable(type_name) = &target.kind
                && self.types.contains_key(type_name)
            {
                return self
                    .check_type_method_call(type_name, name, None, arguments, call, expected);
            }
            let receiver_type = self.check_expression(target, None)?;
            if let Type::Named {
                name: type_name, ..
            } = &receiver_type
                && self.types.contains_key(type_name)
                && self
                    .types
                    .get(type_name)
                    .is_some_and(|info| info.methods.contains_key(name))
            {
                return self.check_type_method_call(
                    type_name,
                    name,
                    Some(receiver_type.clone()),
                    arguments,
                    call,
                    expected,
                );
            }
            if matches!(&receiver_type, Type::Named { name: type_name, .. } if self.contracts.contains_key(type_name))
            {
                let (_, methods) =
                    self.collect_contract_members(&receiver_type, call.line, call.column)?;
                if methods.iter().any(|method| method.name == *name) {
                    return self.check_contract_method_call(&receiver_type, name, arguments, call);
                }
            }
            return self.check_extension_function_call(
                &receiver_type,
                name,
                arguments,
                call,
                expected,
            );
        }
        let ExprKind::Variable(name) = &callee.kind else {
            return Err(CompileError::new(
                "only named functions and function variables can be called",
                callee.line,
                callee.column,
            ));
        };
        let Some(variable) = self.lookup(name) else {
            return Err(CompileError::new(
                format!("unknown function `{name}`"),
                callee.line,
                callee.column,
            ));
        };
        if !variable.initialized {
            return Err(CompileError::new(
                format!("variable `{name}` is used before initialization"),
                callee.line,
                callee.column,
            ));
        }
        let ty = variable
            .narrowed_ty
            .clone()
            .unwrap_or_else(|| variable.ty.clone());
        let callable = variable.callable.clone();

        if ty == Type::Any {
            for argument in arguments {
                if argument.name.is_some() {
                    return Err(CompileError::new(
                        "named arguments require a statically known function",
                        argument.line,
                        argument.column,
                    ));
                }
                self.check_argument(argument, None)?;
            }
            return Ok(Type::Any);
        }

        let Type::Function {
            type_parameters,
            parameters,
            result,
            throws,
        } = ty
        else {
            return Err(CompileError::new(
                format!("type `{ty}` is not callable"),
                callee.line,
                callee.column,
            ));
        };

        if let Some(callable) = callable {
            let mut assigned = vec![false; callable.parameters.len()];
            let mut positional_index = 0;
            let mut saw_named = false;
            for argument in arguments {
                if let Some(argument_name) = &argument.name {
                    saw_named = true;
                    let Some(index) = callable
                        .parameters
                        .iter()
                        .position(|parameter| parameter.name == *argument_name)
                    else {
                        return Err(CompileError::new(
                            format!("unknown parameter `{argument_name}`"),
                            argument.line,
                            argument.column,
                        ));
                    };
                    if callable.parameters[index].variadic {
                        return Err(CompileError::new(
                            "a variadic parameter cannot be passed by name",
                            argument.line,
                            argument.column,
                        ));
                    }
                    if assigned[index] {
                        return Err(CompileError::new(
                            format!("parameter `{argument_name}` is passed more than once"),
                            argument.line,
                            argument.column,
                        ));
                    }
                    assigned[index] = true;
                    self.check_argument(argument, Some(&callable.parameters[index].ty))?;
                } else {
                    if saw_named {
                        return Err(CompileError::new(
                            "positional arguments cannot follow named arguments",
                            argument.line,
                            argument.column,
                        ));
                    }
                    if positional_index >= callable.parameters.len() {
                        return Err(CompileError::new(
                            format!("too many arguments in call to `{name}`"),
                            argument.line,
                            argument.column,
                        ));
                    }
                    let parameter = &callable.parameters[positional_index];
                    self.check_argument(argument, Some(&parameter.ty))?;
                    if !parameter.variadic {
                        assigned[positional_index] = true;
                        positional_index += 1;
                    }
                }
            }
            for (index, parameter) in callable.parameters.iter().enumerate() {
                if !assigned[index] && !parameter.has_default && !parameter.variadic {
                    return Err(CompileError::new(
                        format!("missing argument for parameter `{}`", parameter.name),
                        call.line,
                        call.column,
                    ));
                }
            }
            self.handle_call_result(callable.result, callable.throws, call)
        } else {
            if !type_parameters.is_empty() {
                if arguments.len() != parameters.len() {
                    return Err(CompileError::new(
                        format!(
                            "function value expects {} arguments, found {}",
                            parameters.len(),
                            arguments.len()
                        ),
                        call.line,
                        call.column,
                    ));
                }
                if arguments.iter().any(|argument| argument.name.is_some()) {
                    return Err(CompileError::new(
                        "named arguments are not supported for function values",
                        arguments
                            .iter()
                            .find(|argument| argument.name.is_some())
                            .unwrap()
                            .line,
                        arguments
                            .iter()
                            .find(|argument| argument.name.is_some())
                            .unwrap()
                            .column,
                    ));
                }
                let callable = Callable {
                    parameters: parameters
                        .iter()
                        .map(|ty| CallableParameter {
                            name: String::new(),
                            ty: ty.clone(),
                            has_default: false,
                            variadic: false,
                        })
                        .collect(),
                    result: result.as_ref().clone(),
                    throws: throws.clone(),
                };
                let mut generic_arguments = HashMap::new();
                if let Some(expected) = expected
                    && !matches!(expected, Type::Any | Type::Unknown)
                {
                    infer_generics(
                        result.as_ref(),
                        expected,
                        &type_parameters,
                        &mut generic_arguments,
                    );
                }
                let result = self.check_generic_callable(
                    name,
                    &callable,
                    arguments,
                    call,
                    &type_parameters,
                    &mut generic_arguments,
                )?;
                let resolved_arguments = type_parameters
                    .iter()
                    .map(|parameter| generic_arguments[&parameter.name].clone())
                    .collect::<Vec<_>>();
                self.validate_generic_arguments(
                    "function value",
                    name,
                    &type_parameters,
                    &resolved_arguments,
                    call.line,
                    call.column,
                )?;
                self.validate_type(&result, call.line, call.column)?;
                return Ok(result);
            }
            if arguments.len() != parameters.len() {
                return Err(CompileError::new(
                    format!(
                        "function value expects {} arguments, found {}",
                        parameters.len(),
                        arguments.len()
                    ),
                    call.line,
                    call.column,
                ));
            }
            for (argument, parameter) in arguments.iter().zip(&parameters) {
                if argument.name.is_some() {
                    return Err(CompileError::new(
                        "named arguments are not supported for function values",
                        argument.line,
                        argument.column,
                    ));
                }
                self.check_argument(argument, Some(parameter))?;
            }
            self.handle_call_result(*result, throws, call)
        }
    }

    /// Проверяет вызов функции-расширения: выбор кандидата, вывод аргументов типа, регистрация символа вызова.
    fn check_extension_function_call(
        &mut self,
        receiver: &Type,
        name: &str,
        arguments: &[Argument],
        call: &Expr,
        expected: Option<&Type>,
    ) -> Result<Type, CompileError> {
        let Some(ResolvedExtensionFunction {
            extension,
            mut generic_arguments,
        }) = self.find_extension_function(receiver, name, call.module, call.line, call.column)?
        else {
            return Err(CompileError::new(
                format!("type `{receiver}` has no method `{name}`"),
                call.line,
                call.column,
            ));
        };
        if let Some(expected) = expected
            && !matches!(expected, Type::Any | Type::Unknown)
        {
            infer_generics(
                &extension.callable.result,
                expected,
                &extension.type_parameters,
                &mut generic_arguments,
            );
        }
        let result = self.check_generic_callable(
            name,
            &extension.callable,
            arguments,
            call,
            &extension.type_parameters,
            &mut generic_arguments,
        )?;
        let resolved_arguments = extension
            .type_parameters
            .iter()
            .map(|parameter| generic_arguments[&parameter.name].clone())
            .collect::<Vec<_>>();
        self.validate_generic_arguments(
            "extension function",
            name,
            &extension.type_parameters,
            &resolved_arguments,
            call.line,
            call.column,
        )?;
        self.validate_type(&result, call.line, call.column)?;
        self.extension_calls
            .insert((call.module, call.line, call.column), extension.symbol);
        Ok(result)
    }

    /// Проверяет вызов конструктора типа через инициализатор расширения.
    fn check_type_constructor(
        &mut self,
        type_name: &str,
        arguments: &[Argument],
        call: &Expr,
        expected: Option<&Type>,
    ) -> Result<Type, CompileError> {
        let info = self.types.get(type_name).unwrap().clone();
        let parameters = if let Some(initializer) = &info.initializer {
            initializer.parameters.clone()
        } else if info.has_extension && info.fields.is_empty() {
            Vec::new()
        } else {
            return Err(CompileError::new(
                format!("type `{type_name}` has no initializer; use a type literal"),
                call.line,
                call.column,
            ));
        };
        let result = Type::Named {
            name: type_name.to_string(),
            arguments: info
                .type_parameters
                .iter()
                .map(|parameter| Type::Named {
                    name: parameter.name.clone(),
                    arguments: Vec::new(),
                })
                .collect(),
        };
        let callable = callable_from_parameters(&parameters, result, Vec::new());
        let mut generic_arguments = HashMap::new();
        if let Some(Type::Named { name, arguments }) = expected
            && name == type_name
            && arguments.len() == info.type_parameters.len()
        {
            for (parameter, argument) in info.type_parameters.iter().zip(arguments) {
                generic_arguments.insert(parameter.name.clone(), argument.clone());
            }
        }
        let result = self.check_generic_callable(
            type_name,
            &callable,
            arguments,
            call,
            &info.type_parameters,
            &mut generic_arguments,
        )?;
        self.validate_type(&result, call.line, call.column)?;
        Ok(result)
    }

    /// Проверяет вызов метода контракта.
    fn check_contract_method_call(
        &mut self,
        receiver: &Type,
        method_name: &str,
        arguments: &[Argument],
        call: &Expr,
    ) -> Result<Type, CompileError> {
        let (_, methods) = self.collect_contract_members(receiver, call.line, call.column)?;
        let Some(method) = methods.iter().find(|method| method.name == method_name) else {
            return Err(CompileError::new(
                format!("contract has no method `{method_name}`"),
                call.line,
                call.column,
            ));
        };
        let callable = callable_from_parameters(
            &method.parameters,
            method.return_type.clone(),
            method.throws.clone(),
        );
        self.check_generic_callable(
            method_name,
            &callable,
            arguments,
            call,
            &[],
            &mut HashMap::new(),
        )
    }

    /// Проверяет вызов метода типа (статического или экземплярного) с выводом аргументов типа.
    fn check_type_method_call(
        &mut self,
        type_name: &str,
        method_name: &str,
        receiver: Option<Type>,
        arguments: &[Argument],
        call: &Expr,
        expected: Option<&Type>,
    ) -> Result<Type, CompileError> {
        let info = self.types.get(type_name).unwrap().clone();
        let Some(method) = info.methods.get(method_name).cloned() else {
            return Err(CompileError::new(
                format!("type `{type_name}` has no method `{method_name}`"),
                call.line,
                call.column,
            ));
        };
        if receiver.is_none() && !method.is_static {
            return Err(CompileError::new(
                format!("method `{type_name}.{method_name}` requires an instance"),
                call.line,
                call.column,
            ));
        }
        if receiver.is_some() && method.is_static {
            return Err(CompileError::new(
                format!(
                    "static method `{type_name}.{method_name}` must be called through the type"
                ),
                call.line,
                call.column,
            ));
        }
        let type_parameters =
            if receiver.is_none() && !method_uses_outer_type_parameters(&info, &method) {
                method.type_parameters.clone()
            } else {
                info.type_parameters
                    .iter()
                    .chain(method.type_parameters.iter())
                    .cloned()
                    .collect()
            };
        let mut generic_arguments = HashMap::new();
        if let Some(Type::Named { arguments, .. }) = &receiver {
            for (parameter, argument) in info.type_parameters.iter().zip(arguments) {
                generic_arguments.insert(parameter.name.clone(), argument.clone());
            }
        }
        if let Some(expected) = expected
            && !matches!(expected, Type::Any | Type::Unknown)
        {
            infer_generics(
                &method.return_type,
                expected,
                &type_parameters,
                &mut generic_arguments,
            );
        }
        let callable = callable_from_parameters(
            &method.parameters,
            method.return_type.clone(),
            method.throws.clone(),
        );
        let result = self.check_generic_callable(
            method_name,
            &callable,
            arguments,
            call,
            &type_parameters,
            &mut generic_arguments,
        )?;
        let resolved_arguments = type_parameters
            .iter()
            .map(|parameter| generic_arguments[&parameter.name].clone())
            .collect::<Vec<_>>();
        self.validate_generic_arguments(
            "method",
            method_name,
            &type_parameters,
            &resolved_arguments,
            call.line,
            call.column,
        )?;
        self.validate_type(&result, call.line, call.column)?;
        Ok(result)
    }

    /// Проверяет аргументы обобщённой вызываемой сущности: позиционные и именованные аргументы, вывод всех аргументов типа, обработка ошибок.
    fn check_generic_callable(
        &mut self,
        name: &str,
        callable: &Callable,
        arguments: &[Argument],
        call: &Expr,
        type_parameters: &[TypeParameter],
        generic_arguments: &mut HashMap<String, Type>,
    ) -> Result<Type, CompileError> {
        let mut assigned = vec![false; callable.parameters.len()];
        let mut positional_index = 0;
        let mut saw_named = false;
        for argument in arguments {
            let index = if let Some(argument_name) = &argument.name {
                saw_named = true;
                let Some(index) = callable
                    .parameters
                    .iter()
                    .position(|parameter| parameter.name == *argument_name)
                else {
                    return Err(CompileError::new(
                        format!("unknown parameter `{argument_name}`"),
                        argument.line,
                        argument.column,
                    ));
                };
                if callable.parameters[index].variadic {
                    return Err(CompileError::new(
                        "a variadic parameter cannot be passed by name",
                        argument.line,
                        argument.column,
                    ));
                }
                index
            } else {
                if saw_named {
                    return Err(CompileError::new(
                        "positional arguments cannot follow named arguments",
                        argument.line,
                        argument.column,
                    ));
                }
                if positional_index >= callable.parameters.len() {
                    return Err(CompileError::new(
                        format!("too many arguments in call to `{name}`"),
                        argument.line,
                        argument.column,
                    ));
                }
                positional_index
            };
            if assigned[index] {
                return Err(CompileError::new(
                    format!(
                        "parameter `{}` is passed more than once",
                        callable.parameters[index].name
                    ),
                    argument.line,
                    argument.column,
                ));
            }
            let parameter = &callable.parameters[index];
            self.check_enum_argument(argument, &parameter.ty, type_parameters, generic_arguments)?;
            if !parameter.variadic {
                assigned[index] = true;
            }
            if argument.name.is_none() && !parameter.variadic {
                positional_index += 1;
            }
        }
        for (index, parameter) in callable.parameters.iter().enumerate() {
            if !assigned[index] && !parameter.has_default && !parameter.variadic {
                return Err(CompileError::new(
                    format!("missing argument for parameter `{}`", parameter.name),
                    call.line,
                    call.column,
                ));
            }
        }
        for parameter in type_parameters {
            if !generic_arguments.contains_key(&parameter.name) {
                return Err(CompileError::new(
                    format!("cannot infer generic argument `{}`", parameter.name),
                    call.line,
                    call.column,
                ));
            }
        }
        let result = resolve_generics(&callable.result, generic_arguments);
        let errors = callable
            .throws
            .iter()
            .map(|error| resolve_generics(error, generic_arguments))
            .collect();
        self.handle_call_result(result, errors, call)
    }

    /// Проверяет один аргумент вызова на соответствие ожидаемому типу.
    fn check_argument(
        &mut self,
        argument: &Argument,
        expected: Option<&Type>,
    ) -> Result<(), CompileError> {
        let actual = self.check_expression(&argument.value, expected)?;
        if actual == Type::Void {
            return Err(CompileError::new(
                "a Void expression cannot be passed as an argument",
                argument.value.line,
                argument.value.column,
            ));
        }
        if let Some(expected) = expected {
            if !self.is_assignable(expected, &actual) {
                return Err(type_mismatch(expected, &actual, &argument.value));
            }
        }
        Ok(())
    }

    /// Проверяет выражение и возвращает его тип; `expected` подсказывает ожидаемый тип для вывода.
    fn check_expression(
        &mut self,
        expression: &Expr,
        expected: Option<&Type>,
    ) -> Result<Type, CompileError> {
        self.current_module = expression.module;
        match &expression.kind {
            ExprKind::Number(_) => Ok(Type::Number),
            ExprKind::String(_) => Ok(Type::String),
            ExprKind::Boolean(_) => Ok(Type::Boolean),
            ExprKind::Null => Ok(Type::Null),
            ExprKind::Variable(name) => {
                let Some(variable) = self.lookup(name) else {
                    return Err(CompileError::new(
                        format!("unknown variable `{name}`"),
                        expression.line,
                        expression.column,
                    ));
                };
                if !variable.initialized {
                    return Err(CompileError::new(
                        format!("variable `{name}` is used before initialization"),
                        expression.line,
                        expression.column,
                    ));
                }
                Ok(variable
                    .narrowed_ty
                    .clone()
                    .unwrap_or_else(|| variable.ty.clone()))
            }
            ExprKind::Array(elements) => {
                if elements.is_empty() {
                    return Ok(match expected {
                        Some(Type::Array(element)) => Type::Array(element.clone()),
                        Some(Type::Nullable(inner)) if matches!(inner.as_ref(), Type::Array(_)) => {
                            inner.as_ref().clone()
                        }
                        _ => Type::Array(Box::new(Type::Unknown)),
                    });
                }
                let expected_element = match expected {
                    Some(Type::Array(element)) => Some(element.as_ref()),
                    Some(Type::Nullable(inner)) => match inner.as_ref() {
                        Type::Array(element) => Some(element.as_ref()),
                        _ => None,
                    },
                    _ => None,
                };
                let mut element_type = Type::Null;
                for (index, element) in elements.iter().enumerate() {
                    let ty = self.check_expression(element, expected_element)?;
                    if ty == Type::Void {
                        return Err(CompileError::new(
                            "a Void expression cannot be an array element",
                            element.line,
                            element.column,
                        ));
                    }
                    element_type = if index == 0 {
                        ty
                    } else {
                        common_type(&element_type, &ty)
                    };
                }
                Ok(Type::Array(Box::new(element_type)))
            }
            ExprKind::Unary { operator, value } => {
                let ty = self.check_expression(value, None)?;
                if ty == Type::Any {
                    return Ok(if operator == "!" {
                        Type::Boolean
                    } else {
                        Type::Any
                    });
                }
                match (operator.as_str(), ty) {
                    ("+" | "-", Type::Number) => Ok(Type::Number),
                    ("!", Type::Boolean) => Ok(Type::Boolean),
                    ("+" | "-", ty) => {
                        Err(operator_type_error(operator, "Number", &ty, expression))
                    }
                    ("!", ty) => Err(operator_type_error(operator, "Boolean", &ty, expression)),
                    _ => unreachable!(),
                }
            }
            ExprKind::Binary {
                left,
                operator,
                right,
            } => {
                let left_type = self.check_expression(left, None)?;
                let right_type = if matches!(operator.as_str(), "&&" | "||") {
                    let initial_scopes = self.scopes.clone();
                    let narrowings = self.condition_narrowings(left, operator == "&&");
                    self.apply_narrowings(&narrowings);
                    let result = self.check_expression(right, None);
                    self.scopes = initial_scopes;
                    result?
                } else {
                    self.check_expression(right, None)?
                };
                check_binary(operator, &left_type, &right_type, expression)
            }
            ExprKind::TypeCheck {
                value,
                checked_type,
                ..
            } => {
                self.check_expression(value, None)?;
                self.validate_runtime_type_check(checked_type, expression)?;
                Ok(Type::Boolean)
            }
            ExprKind::Call { callee, arguments } => {
                self.check_call(callee, arguments, expression, expected)
            }
            ExprKind::MetadataOf { arguments } => self.check_metadata_of(arguments, expression),
            ExprKind::ReflectionQuery {
                target,
                schema,
                operation,
            } => self.check_reflection_query(target, schema, *operation, expression),
            ExprKind::Lambda {
                type_parameters,
                parameters,
                body,
            } => {
                self.scopes.push(HashMap::new());
                let previous_collected = self.collected_errors.replace(Vec::new());
                let previous_parameters = std::mem::take(&mut self.type_parameters);
                let result = (|| {
                    self.type_parameters =
                        extended_type_parameters(&previous_parameters, type_parameters)?;
                    self.validate_type_parameters(type_parameters)?;
                    for parameter in parameters {
                        if parameter.ty == Type::Void {
                            return Err(CompileError::new(
                                "Void cannot be used as a parameter type",
                                parameter.line,
                                parameter.column,
                            ));
                        }
                        self.validate_type(&parameter.ty, parameter.line, parameter.column)?;
                        if self
                            .lookup(&parameter.name)
                            .is_some_and(|variable| variable.callable.is_some())
                        {
                            return Err(CompileError::new(
                                format!("parameter `{}` conflicts with a function", parameter.name),
                                parameter.line,
                                parameter.column,
                            ));
                        }
                        if self.scopes.last().unwrap().contains_key(&parameter.name) {
                            return Err(CompileError::new(
                                format!("parameter `{}` is already declared", parameter.name),
                                parameter.line,
                                parameter.column,
                            ));
                        }
                        self.scopes.last_mut().unwrap().insert(
                            parameter.name.clone(),
                            Variable {
                                ty: parameter.ty.clone(),
                                mutable: false,
                                initialized: true,
                                narrowed_ty: None,
                                callable: None,
                            },
                        );
                    }
                    let actual = self.check_expression(body, None)?;
                    if actual == Type::Void {
                        return Err(CompileError::new(
                            "a lambda body must produce a value",
                            body.line,
                            body.column,
                        ));
                    }
                    Ok(actual)
                })();
                let throws = self.collected_errors.take().unwrap();
                self.collected_errors = previous_collected;
                self.type_parameters = previous_parameters;
                self.scopes.pop();
                Ok(Type::Function {
                    type_parameters: type_parameters.clone(),
                    parameters: parameters
                        .iter()
                        .map(|parameter| parameter.ty.clone())
                        .collect(),
                    result: Box::new(result?),
                    throws,
                })
            }
            ExprKind::Match { target, arms } => self.check_match(target, arms, expected),
            ExprKind::Propagate { value } => self.check_propagate(value, expression),
            ExprKind::StructLiteral { name, arguments } => {
                self.check_struct_literal(name, arguments, expression, expected)
            }
            ExprKind::Index { target, index } => {
                let target_type = self.check_expression(target, None)?;
                let index_type = self.check_expression(index, None)?;
                if index_type != Type::Number && index_type != Type::Any {
                    return Err(operator_type_error("index", "Number", &index_type, index));
                }
                match target_type {
                    Type::Array(element) => Ok(Type::Nullable(element)),
                    Type::String => Ok(Type::Nullable(Box::new(Type::String))),
                    Type::Any => Ok(Type::Nullable(Box::new(Type::Any))),
                    ty => Err(CompileError::new(
                        format!("type `{ty}` does not support indexing"),
                        target.line,
                        target.column,
                    )),
                }
            }
            ExprKind::Property { target, name } => {
                if let ExprKind::Variable(enum_name) = &target.kind {
                    if self.enums.contains_key(enum_name) {
                        return self.check_enum_unit(enum_name, name, expression, expected);
                    }
                }
                let target_type = self.check_expression(target, None)?;
                if let Type::Named {
                    name: type_name,
                    arguments,
                } = &target_type
                    && let Some(info) = self.types.get(type_name)
                    && let Some(field) = info.fields.iter().find(|field| field.name == *name)
                {
                    let generic_arguments: HashMap<String, Type> = info
                        .type_parameters
                        .iter()
                        .map(|parameter| parameter.name.clone())
                        .zip(arguments.iter().cloned())
                        .collect();
                    return Ok(resolve_generics(&field.ty, &generic_arguments));
                }
                if let Type::Named { name: schema, .. } = &target_type
                    && let Some(info) = self.metadata_schemas.get(schema)
                    && let Some(parameter) = info
                        .parameters
                        .iter()
                        .find(|parameter| parameter.name == *name)
                {
                    return Ok(parameter.ty.clone());
                }
                if matches!(&target_type, Type::Named { name, .. } if self.contracts.contains_key(name))
                {
                    let (properties, _) = self.collect_contract_members(
                        &target_type,
                        expression.line,
                        expression.column,
                    )?;
                    if let Some(property) =
                        properties.iter().find(|property| property.name == *name)
                    {
                        return Ok(property.ty.clone());
                    }
                }
                if name == "length"
                    && matches!(&target_type, Type::Array(_) | Type::String | Type::Any)
                {
                    return Ok(Type::Number);
                }
                if let Some(extension) = self.find_extension_property(
                    &target_type,
                    name,
                    expression.module,
                    expression.line,
                    expression.column,
                )? {
                    self.extension_getters.insert(
                        (expression.module, expression.line, expression.column),
                        extension.getter_symbol,
                    );
                    return Ok(extension.ty);
                }
                Err(CompileError::new(
                    format!("type `{target_type}` has no property `{name}`"),
                    expression.line,
                    expression.column,
                ))
            }
        }
    }
}

/// Возвращает индекс модуля оператора.
fn statement_module(statement: &Statement) -> usize {
    match statement {
        Statement::Type { module, .. }
        | Statement::Metadata { module, .. }
        | Statement::Contract { module, .. }
        | Statement::Enum { module, .. }
        | Statement::ExtendType { module, .. }
        | Statement::Function { module, .. }
        | Statement::ExtensionProperty { module, .. }
        | Statement::Declaration { module, .. } => *module,
        Statement::Expression(expression) => expression.module,
        Statement::Assignment { value, .. } | Statement::Raise { value, .. } => value.module,
        Statement::FieldAssignment { target, .. } => target.module,
        Statement::Return {
            value: Some(value), ..
        } => value.module,
        Statement::If { condition, .. } => condition.module,
        Statement::For {
            condition: Some(condition),
            ..
        } => condition.module,
        _ => 0,
    }
}

/// Подставляет аргументы типа в сигнатуру метода: ограничения параметров типа, типы параметров, возвращаемый тип и `throws`.
fn resolve_method_generics(method: &TypeMethod, arguments: &HashMap<String, Type>) -> TypeMethod {
    let mut method = method.clone();
    for parameter in &mut method.type_parameters {
        for constraint in &mut parameter.constraints {
            *constraint = resolve_generics(constraint, arguments);
        }
    }
    for parameter in &mut method.parameters {
        parameter.ty = resolve_generics(&parameter.ty, arguments);
    }
    method.return_type = resolve_generics(&method.return_type, arguments);
    method.throws = method
        .throws
        .iter()
        .map(|error| resolve_generics(error, arguments))
        .collect();
    method
}

/// Проверяет, что реализация метода совместима по сигнатуре с требованием контракта (имена, типы, вариативность, значения по умолчанию).
fn check_method_signature(
    type_name: &str,
    actual: &TypeMethod,
    required: &TypeMethod,
) -> Result<(), CompileError> {
    let compatible = actual.parameters.len() == required.parameters.len()
        && actual
            .parameters
            .iter()
            .zip(&required.parameters)
            .all(|(actual, required)| {
                actual.name == required.name
                    && actual.ty == required.ty
                    && actual.variadic == required.variadic
                    && actual.default.is_some() == required.default.is_some()
            })
        && actual.return_type == required.return_type
        && actual.throws == required.throws;
    if compatible {
        return Ok(());
    }
    Err(CompileError::new(
        format!(
            "method `{}` of type `{type_name}` has an incompatible contract signature",
            required.name
        ),
        required.line,
        required.column,
    ))
}

/// Строит вызываемую сущность из списка параметров AST.
fn callable_from_parameters(parameters: &[Parameter], result: Type, throws: Vec<Type>) -> Callable {
    Callable {
        parameters: parameters
            .iter()
            .map(|parameter| CallableParameter {
                name: parameter.name.clone(),
                ty: parameter.ty.clone(),
                has_default: parameter.default.is_some(),
                variadic: parameter.variadic,
            })
            .collect(),
        result,
        throws,
    }
}

/// Расширяет область действующих параметров типа новыми параметрами; ошибка при повторе имени.
fn extended_type_parameters(
    outer: &HashMap<String, Vec<Type>>,
    parameters: &[TypeParameter],
) -> Result<HashMap<String, Vec<Type>>, CompileError> {
    let mut extended = outer.clone();
    for (index, parameter) in parameters.iter().enumerate() {
        if extended.contains_key(&parameter.name)
            || parameters[..index]
                .iter()
                .any(|other| other.name == parameter.name)
        {
            return Err(CompileError::new(
                format!("type parameter `{}` is already declared", parameter.name),
                parameter.line,
                parameter.column,
            ));
        }
        extended.insert(parameter.name.clone(), parameter.constraints.clone());
    }
    Ok(extended)
}

/// Проверяет уникальность имён параметров типа.
fn check_unique_names(
    parameters: &[TypeParameter],
    kind: &str,
    line: usize,
    column: usize,
) -> Result<(), CompileError> {
    for (index, parameter) in parameters.iter().enumerate() {
        if parameters[..index]
            .iter()
            .any(|other| other.name == parameter.name)
        {
            return Err(CompileError::new(
                format!("{kind} `{}` is already declared", parameter.name),
                line,
                column,
            ));
        }
    }
    Ok(())
}

/// Сравнивает списки параметров типа по именам и ограничениям.
fn type_parameters_match(left: &[TypeParameter], right: &[TypeParameter]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(left, right)| left.name == right.name && left.constraints == right.constraints)
}

/// Вычисляет специфичность получателя расширения: 2 — конкретный тип, 1 — обобщённый тип, 0 — голый параметр типа.
fn extension_receiver_specificity(candidate: &ExtensionFunctionInfo) -> u8 {
    if !contains_generic_parameter(&candidate.receiver, &candidate.type_parameters) {
        return 2;
    }
    if let Type::Named { name, arguments } = &candidate.receiver
        && arguments.is_empty()
        && candidate
            .type_parameters
            .iter()
            .any(|parameter| parameter.name == *name)
    {
        return 0;
    }
    1
}

/// Сопоставляет шаблон получателя с фактическим типом, выводя аргументы типа по параметрам шаблона.
fn match_receiver_template(
    template: &Type,
    actual: &Type,
    parameters: &[TypeParameter],
    arguments: &mut HashMap<String, Type>,
) -> bool {
    match template {
        Type::Named {
            name,
            arguments: args,
        } if args.is_empty() && parameters.iter().any(|parameter| parameter.name == *name) => {
            if let Some(existing) = arguments.get(name) {
                existing == actual
            } else {
                arguments.insert(name.clone(), actual.clone());
                true
            }
        }
        Type::Named {
            name,
            arguments: template_arguments,
        } => {
            if let Type::Named {
                name: actual_name,
                arguments: actual_arguments,
            } = actual
            {
                name == actual_name
                    && template_arguments.len() == actual_arguments.len()
                    && template_arguments
                        .iter()
                        .zip(actual_arguments)
                        .all(|(template, actual)| {
                            match_receiver_template(template, actual, parameters, arguments)
                        })
            } else {
                false
            }
        }
        Type::Array(template) => {
            if let Type::Array(actual) = actual {
                match_receiver_template(template, actual, parameters, arguments)
            } else {
                false
            }
        }
        Type::Nullable(template) => {
            if let Type::Nullable(actual) = actual {
                match_receiver_template(template, actual, parameters, arguments)
            } else {
                match_receiver_template(template, actual, parameters, arguments)
            }
        }
        Type::Function {
            parameters: template_parameters,
            result: template_result,
            throws: template_throws,
            ..
        } => {
            if let Type::Function {
                parameters: actual_parameters,
                result: actual_result,
                throws: actual_throws,
                ..
            } = actual
            {
                template_parameters.len() == actual_parameters.len()
                    && template_throws.len() == actual_throws.len()
                    && template_parameters.iter().zip(actual_parameters).all(
                        |(template, actual)| {
                            match_receiver_template(template, actual, parameters, arguments)
                        },
                    )
                    && match_receiver_template(
                        template_result,
                        actual_result,
                        parameters,
                        arguments,
                    )
                    && template_throws
                        .iter()
                        .zip(actual_throws)
                        .all(|(template, actual)| {
                            match_receiver_template(template, actual, parameters, arguments)
                        })
            } else {
                false
            }
        }
        _ => template == actual,
    }
}

/// Определяет эквивалентность двух типов получателей расширений для проверки дубликатов: учитывает позиции параметров типа.
fn extension_receivers_equivalent(
    left: &Type,
    right: &Type,
    left_generics: &[TypeParameter],
    right_generics: &[TypeParameter],
) -> bool {
    let left_generic = matches!(
        left,
        Type::Named { name, arguments }
            if arguments.is_empty() && left_generics.iter().any(|parameter| parameter.name == *name)
    );
    let right_generic = matches!(
        right,
        Type::Named { name, arguments }
            if arguments.is_empty() && right_generics.iter().any(|parameter| parameter.name == *name)
    );
    if left_generic || right_generic {
        return left_generic && right_generic;
    }
    match (left, right) {
        (
            Type::Named {
                name: left_name,
                arguments: left_arguments,
            },
            Type::Named {
                name: right_name,
                arguments: right_arguments,
            },
        ) => {
            left_name == right_name
                && left_arguments.len() == right_arguments.len()
                && left_arguments
                    .iter()
                    .zip(right_arguments)
                    .all(|(left, right)| {
                        extension_receivers_equivalent(left, right, left_generics, right_generics)
                    })
        }
        (Type::Array(left), Type::Array(right)) | (Type::Nullable(left), Type::Nullable(right)) => {
            extension_receivers_equivalent(left, right, left_generics, right_generics)
        }
        (
            Type::Function {
                type_parameters: left_type_parameters,
                parameters: left_function_parameters,
                result: left_result,
                throws: left_throws,
            },
            Type::Function {
                type_parameters: right_type_parameters,
                parameters: right_function_parameters,
                result: right_result,
                throws: right_throws,
            },
        ) => {
            left_type_parameters == right_type_parameters
                && left_function_parameters.len() == right_function_parameters.len()
                && left_throws.len() == right_throws.len()
                && left_function_parameters
                    .iter()
                    .zip(right_function_parameters)
                    .all(|(left, right)| {
                        extension_receivers_equivalent(left, right, left_generics, right_generics)
                    })
                && extension_receivers_equivalent(
                    left_result,
                    right_result,
                    left_generics,
                    right_generics,
                )
                && left_throws.iter().zip(right_throws).all(|(left, right)| {
                    extension_receivers_equivalent(left, right, left_generics, right_generics)
                })
        }
        _ => left == right,
    }
}

/// Определяет, использует ли метод внешние параметры типа типа (в сигнатуре или ограничениях).
fn method_uses_outer_type_parameters(info: &TypeInfo, method: &TypeMethod) -> bool {
    info.type_parameters.iter().any(|parameter| {
        let parameters = std::slice::from_ref(parameter);
        method
            .parameters
            .iter()
            .any(|method_parameter| contains_generic_parameter(&method_parameter.ty, parameters))
            || contains_generic_parameter(&method.return_type, parameters)
            || method
                .throws
                .iter()
                .any(|error| contains_generic_parameter(error, parameters))
            || method.type_parameters.iter().any(|method_parameter| {
                method_parameter
                    .constraints
                    .iter()
                    .any(|constraint| contains_generic_parameter(constraint, parameters))
            })
    })
}

/// Определяет, упоминает ли тип какой-либо из параметров типа.
fn contains_generic_parameter(ty: &Type, parameters: &[TypeParameter]) -> bool {
    match ty {
        Type::Named { name, arguments } => {
            (arguments.is_empty() && parameters.iter().any(|parameter| parameter.name == *name))
                || arguments
                    .iter()
                    .any(|argument| contains_generic_parameter(argument, parameters))
        }
        Type::Array(inner) | Type::Nullable(inner) => contains_generic_parameter(inner, parameters),
        Type::Function {
            type_parameters,
            parameters: function_parameters,
            result,
            throws,
        } => {
            type_parameters.iter().any(|parameter| {
                parameter
                    .constraints
                    .iter()
                    .any(|constraint| contains_generic_parameter(constraint, parameters))
            }) || function_parameters
                .iter()
                .any(|parameter| contains_generic_parameter(parameter, parameters))
                || contains_generic_parameter(result, parameters)
                || throws
                    .iter()
                    .any(|error| contains_generic_parameter(error, parameters))
        }
        _ => false,
    }
}

/// Подставляет аргументы типа в тип рекурсивно: голые параметры типа заменяются соответствующими аргументами.
fn resolve_generics(ty: &Type, arguments: &HashMap<String, Type>) -> Type {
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
                .map(|argument| resolve_generics(argument, arguments))
                .collect(),
        },
        Type::Array(inner) => Type::Array(Box::new(resolve_generics(inner, arguments))),
        Type::Nullable(inner) => Type::Nullable(Box::new(resolve_generics(inner, arguments))),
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
                        .map(|constraint| resolve_generics(constraint, arguments))
                        .collect(),
                    ..parameter.clone()
                })
                .collect(),
            parameters: parameters
                .iter()
                .map(|parameter| resolve_generics(parameter, arguments))
                .collect(),
            result: Box::new(resolve_generics(result, arguments)),
            throws: throws
                .iter()
                .map(|error| resolve_generics(error, arguments))
                .collect(),
        },
        _ => ty.clone(),
    }
}

/// Выводит аргументы типа по сопоставлению шаблона с фактическим типом (первое найденное значение сохраняется).
fn infer_generics(
    template: &Type,
    actual: &Type,
    parameters: &[TypeParameter],
    arguments: &mut HashMap<String, Type>,
) {
    match template {
        Type::Named {
            name,
            arguments: args,
        } if args.is_empty() && parameters.iter().any(|parameter| parameter.name == *name) => {
            arguments
                .entry(name.clone())
                .or_insert_with(|| actual.clone());
        }
        Type::Array(template) => {
            if let Type::Array(actual) = actual {
                infer_generics(template, actual, parameters, arguments);
            }
        }
        Type::Nullable(template) => {
            if let Type::Nullable(actual) = actual {
                infer_generics(template, actual, parameters, arguments);
            }
        }
        Type::Named {
            arguments: template_arguments,
            ..
        } => {
            if let Type::Named {
                arguments: actual_arguments,
                ..
            } = actual
            {
                for (template, actual) in template_arguments.iter().zip(actual_arguments) {
                    infer_generics(template, actual, parameters, arguments);
                }
            }
        }
        Type::Function {
            parameters: template_parameters,
            result: template_result,
            ..
        } => {
            if let Type::Function {
                parameters: actual_parameters,
                result: actual_result,
                ..
            } = actual
            {
                for (template, actual) in template_parameters.iter().zip(actual_parameters) {
                    infer_generics(template, actual, parameters, arguments);
                }
                infer_generics(template_result, actual_result, parameters, arguments);
            }
        }
        _ => {}
    }
}

/// Определяет, гарантирует ли последовательность операторов возврат значения.
fn guarantees_return(statements: &[Statement]) -> bool {
    statements.iter().any(statement_guarantees_return)
}

/// Определяет, завершает ли оператор выполнение функции: возврат, выброс, гарантированные блок и ветви, бесконечный цикл без `break`, `try` со всеми завершающими ветвями.
fn statement_guarantees_return(statement: &Statement) -> bool {
    match statement {
        Statement::Return { .. } | Statement::Raise { .. } => true,
        Statement::Block(statements) => guarantees_return(statements),
        Statement::If {
            then_branch,
            else_branch: Some(else_branch),
            ..
        } => guarantees_return(then_branch) && statement_guarantees_return(else_branch),
        Statement::For {
            condition: None,
            body,
            ..
        } => !loop_contains_break(body),
        Statement::Try { body, catches, .. } => {
            guarantees_return(body) && catches.iter().all(|catch| guarantees_return(&catch.body))
        }
        _ => false,
    }
}

/// Определяет, содержит ли тело цикла `break` (тогда цикл может завершиться и не гарантирует возврат).
fn loop_contains_break(statements: &[Statement]) -> bool {
    statements.iter().any(|statement| match statement {
        Statement::Break { .. } => true,
        Statement::Block(statements) => loop_contains_break(statements),
        Statement::If {
            then_branch,
            else_branch,
            ..
        } => {
            loop_contains_break(then_branch)
                || else_branch.as_deref().is_some_and(|branch| match branch {
                    Statement::For { .. } => false,
                    _ => loop_contains_break(std::slice::from_ref(branch)),
                })
        }
        Statement::For { .. } | Statement::Function { .. } => false,
        _ => false,
    })
}

/// Строит TypeInfo дескриптора отражения (TypeInfo, ContractInfo и т.д.) с его полями и методами.
fn reflection_descriptor(name: &str) -> TypeInfo {
    fn named(name: &str) -> Type {
        Type::Named {
            name: name.to_string(),
            arguments: Vec::new(),
        }
    }

    fn field(name: &str, ty: Type) -> TypeField {
        TypeField {
            name: name.to_string(),
            ty,
            mutable: false,
            default: None,
            metadata: Vec::new(),
            line: 0,
            column: 0,
        }
    }

    fn member_method(name: &str, result: Type) -> TypeMethod {
        TypeMethod {
            name: name.to_string(),
            type_parameters: Vec::new(),
            parameters: vec![Parameter {
                name: "name".to_string(),
                ty: Type::String,
                default: None,
                variadic: false,
                metadata: Vec::new(),
                line: 0,
                column: 0,
            }],
            return_type: result,
            throws: Vec::new(),
            body: FunctionBody::Abstract,
            is_static: false,
            metadata: Vec::new(),
            line: 0,
            column: 0,
        }
    }

    let array = |element| Type::Array(Box::new(element));
    let nullable = |inner| Type::Nullable(Box::new(inner));
    let (fields, methods) = match name {
        reflection::TYPE_INFO => (
            vec![
                field("fields", array(named(reflection::FIELD_INFO))),
                field("extensions", array(named(reflection::EXTENSION_INFO))),
            ],
            vec![member_method(
                "field",
                nullable(named(reflection::FIELD_INFO)),
            )],
        ),
        reflection::CONTRACT_INFO | reflection::EXTENSION_INFO => (
            vec![field("methods", array(named(reflection::METHOD_INFO)))],
            vec![member_method(
                "method",
                nullable(named(reflection::METHOD_INFO)),
            )],
        ),
        reflection::FIELD_INFO | reflection::METHOD_INFO => {
            (vec![field("name", Type::String)], Vec::new())
        }
        _ => unreachable!(),
    };
    TypeInfo {
        type_parameters: Vec::new(),
        fields,
        initializer: None,
        has_extension: false,
        methods: methods
            .into_iter()
            .map(|method| (method.name.clone(), method))
            .collect(),
        default_methods: HashMap::new(),
        implemented_contracts: Vec::new(),
    }
}

/// Проверяет тип параметра объявления метаданных: допустимы только примитивы, массивы и опциональные типы.
fn validate_metadata_parameter_type(parameter: &Parameter) -> Result<(), CompileError> {
    fn supported(ty: &Type) -> bool {
        match ty {
            Type::Number
            | Type::String
            | Type::Boolean
            | Type::Any
            | Type::Unknown
            | Type::Null => true,
            Type::Array(element) | Type::Nullable(element) => supported(element),
            Type::Function { .. } | Type::Named { .. } | Type::Void => false,
        }
    }

    if supported(&parameter.ty) {
        Ok(())
    } else {
        Err(CompileError::new(
            format!(
                "metadata parameter `{}` has unsupported type `{}`; expected a constant primitive, array, or nullable type",
                parameter.name, parameter.ty
            ),
            parameter.line,
            parameter.column,
        ))
    }
}

/// Преобразует константное выражение AST в значение метаданных.
fn normalize_metadata_value(expression: &Expr) -> MetadataValue {
    match &expression.kind {
        ExprKind::Number(value) => MetadataValue::Number(value.clone()),
        ExprKind::String(value) => MetadataValue::String(value[1..value.len() - 1].to_string()),
        ExprKind::Boolean(value) => MetadataValue::Boolean(*value),
        ExprKind::Null => MetadataValue::Null,
        ExprKind::Unary { operator, value } => {
            let ExprKind::Number(number) = &value.kind else {
                unreachable!();
            };
            MetadataValue::Number(format!("{operator}{number}"))
        }
        ExprKind::Array(elements) => {
            MetadataValue::Array(elements.iter().map(normalize_metadata_value).collect())
        }
        _ => unreachable!(),
    }
}

/// Проверяет, что выражение — константа, присваиваемая ожидаемому типу (числа, строки, булевы, `null`, массивы).
fn validate_metadata_constant(expression: &Expr, expected: &Type) -> Result<(), CompileError> {
    let actual = match &expression.kind {
        ExprKind::Number(_) => Type::Number,
        ExprKind::String(_) => Type::String,
        ExprKind::Boolean(_) => Type::Boolean,
        ExprKind::Null => Type::Null,
        ExprKind::Unary { operator, value }
            if matches!(operator.as_str(), "+" | "-")
                && matches!(value.kind, ExprKind::Number(_)) =>
        {
            Type::Number
        }
        ExprKind::Array(elements) => {
            let array_element = match expected {
                Type::Array(element) => Some(element.as_ref()),
                Type::Nullable(inner) => match inner.as_ref() {
                    Type::Array(element) => Some(element.as_ref()),
                    _ => None,
                },
                Type::Any | Type::Unknown => Some(expected),
                _ => None,
            };
            for element in elements {
                validate_metadata_constant(element, array_element.unwrap_or(&Type::Any))?;
            }
            Type::Array(Box::new(array_element.cloned().unwrap_or(Type::Any)))
        }
        _ => {
            return Err(CompileError::new(
                "metadata values must be compile-time constants",
                expression.line,
                expression.column,
            ));
        }
    };
    if is_assignable(expected, &actual) {
        Ok(())
    } else {
        Err(type_mismatch(expected, &actual, expression))
    }
}

/// Формирует ошибку несоответствия типов в позиции выражения.
fn type_mismatch(expected: &Type, actual: &Type, expression: &Expr) -> CompileError {
    CompileError::new(
        format!("cannot assign a value of type {actual} to a location of type {expected}"),
        expression.line,
        expression.column,
    )
}

/// Формирует ошибку применения оператора к операнду неожидаемого типа.
fn operator_type_error(operator: &str, expected: &str, actual: &Type, expr: &Expr) -> CompileError {
    CompileError::new(
        format!("operator `{operator}` expects {expected}, found {actual}"),
        expr.line,
        expr.column,
    )
}

/// Простая структурная присваиваемость без учёта контрактов: `Any`/`Unknown`, `Null` в опциональные, ковариантность массивов.
fn is_assignable(target: &Type, source: &Type) -> bool {
    if target == source {
        return true;
    }
    match (target, source) {
        (Type::Any, _) => true,
        (_, Type::Any) => matches!(target, Type::Unknown),
        (Type::Unknown, _) => true,
        (_, Type::Unknown) => matches!(target, Type::Any),
        (Type::Nullable(_), Type::Null) => true,
        (Type::Nullable(target_inner), Type::Nullable(source_inner)) => {
            is_assignable(target_inner, source_inner)
        }
        (Type::Nullable(inner), _) => is_assignable(inner, source),
        (Type::Array(target_inner), Type::Array(source_inner)) => {
            is_assignable(target_inner, source_inner)
        }
        _ => false,
    }
}

/// Убирает `Null` из опционального типа.
fn without_null(ty: &Type) -> Type {
    match ty {
        Type::Nullable(inner) => inner.as_ref().clone(),
        other => other.clone(),
    }
}

/// Вычисляет общий тип двух типов: для `Null` — опциональный тип, для массивов — по элементам, иначе `Unknown`.
fn common_type(left: &Type, right: &Type) -> Type {
    if left == right {
        return left.clone();
    }
    if *left == Type::Any || *right == Type::Any {
        return Type::Any;
    }
    if *left == Type::Null {
        return match right {
            Type::Nullable(_) => right.clone(),
            _ => Type::Nullable(Box::new(right.clone())),
        };
    }
    if *right == Type::Null {
        return match left {
            Type::Nullable(_) => left.clone(),
            _ => Type::Nullable(Box::new(left.clone())),
        };
    }
    match (left, right) {
        (Type::Nullable(left), Type::Nullable(right)) => {
            Type::Nullable(Box::new(common_type(left, right)))
        }
        (Type::Nullable(inner), other) | (other, Type::Nullable(inner)) => {
            Type::Nullable(Box::new(common_type(inner, other)))
        }
        (Type::Array(left), Type::Array(right)) => Type::Array(Box::new(common_type(left, right))),
        _ => Type::Unknown,
    }
}

/// Проверяет бинарную операцию и возвращает тип результата: сравнения, конкатенация строк, арифметика, логические операции.
fn check_binary(
    operator: &str,
    left: &Type,
    right: &Type,
    expression: &Expr,
) -> Result<Type, CompileError> {
    if matches!(operator, "==" | "!=" | "===" | "!==") {
        if is_assignable(left, right)
            || is_assignable(right, left)
            || *left == Type::Unknown
            || *right == Type::Unknown
        {
            return Ok(Type::Boolean);
        }
        return Err(CompileError::new(
            format!("cannot compare incompatible types {left} and {right}"),
            expression.line,
            expression.column,
        ));
    }

    if *left == Type::Any || *right == Type::Any {
        return Ok(match operator {
            "&&" | "||" | "<" | "<=" | ">" | ">=" => Type::Boolean,
            _ => Type::Any,
        });
    }

    match operator {
        "+" if *left == Type::String && is_string_operand(right) => Ok(Type::String),
        "+" if *right == Type::String && is_string_operand(left) => Ok(Type::String),
        "+" | "-" | "*" | "/" | "%" if *left == Type::Number && *right == Type::Number => {
            Ok(Type::Number)
        }
        "<" | "<=" | ">" | ">=" if *left == Type::Number && *right == Type::Number => {
            Ok(Type::Boolean)
        }
        "&&" | "||" if *left == Type::Boolean && *right == Type::Boolean => Ok(Type::Boolean),
        "+" | "-" | "*" | "/" | "%" => Err(CompileError::new(
            format!("operator `{operator}` does not support operands {left} and {right}"),
            expression.line,
            expression.column,
        )),
        "<" | "<=" | ">" | ">=" => Err(CompileError::new(
            format!("comparison requires Number operands, found {left} and {right}"),
            expression.line,
            expression.column,
        )),
        "&&" | "||" => Err(CompileError::new(
            format!("operator `{operator}` requires Boolean operands, found {left} and {right}"),
            expression.line,
            expression.column,
        )),
        _ => unreachable!(),
    }
}

/// Определяет, допустим ли тип как операнд конкатенации строк.
fn is_string_operand(ty: &Type) -> bool {
    matches!(ty, Type::String | Type::Number | Type::Boolean | Type::Null)
}
