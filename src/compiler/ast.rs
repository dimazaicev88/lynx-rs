use std::fmt;

/// Формирует уникальное имя символа расширения по имени и позиции объявления в исходном коде.
pub(crate) fn extension_symbol(name: &str, module: usize, line: usize, column: usize) -> String {
    if module == 0 {
        format!("{name}${line}_{column}")
    } else {
        format!("{name}$m{module}_{line}_{column}")
    }
}

/// Формирует уникальное имя символа сеттера расширения по имени и позиции объявления.
pub(crate) fn extension_setter_symbol(
    name: &str,
    module: usize,
    line: usize,
    column: usize,
) -> String {
    if module == 0 {
        format!("{name}$set_{line}_{column}")
    } else {
        format!("{name}$set_m{module}_{line}_{column}")
    }
}

/// Тип Lynx в AST: примитивы, именованные типы, массивы, опциональные и функциональные типы.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Type {
    Number,
    String,
    Boolean,
    Any,
    Unknown,
    Null,
    Array(Box<Type>),
    Nullable(Box<Type>),
    Function {
        type_parameters: Vec<TypeParameter>,
        parameters: Vec<Type>,
        result: Box<Type>,
        throws: Vec<Type>,
    },
    Named {
        name: String,
        arguments: Vec<Type>,
    },
    Void,
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Type::Number => write!(f, "Number"),
            Type::String => write!(f, "String"),
            Type::Boolean => write!(f, "Boolean"),
            Type::Any => write!(f, "Any"),
            Type::Unknown => write!(f, "Unknown"),
            Type::Null => write!(f, "Null"),
            Type::Array(element) => write!(f, "Array<{element}>"),
            Type::Nullable(inner) => write!(f, "{inner}?"),
            Type::Function {
                type_parameters,
                parameters,
                result,
                throws,
            } => {
                if !type_parameters.is_empty() {
                    let type_parameters = type_parameters
                        .iter()
                        .map(|parameter| {
                            if parameter.constraints.is_empty() {
                                parameter.name.clone()
                            } else {
                                let constraints = parameter
                                    .constraints
                                    .iter()
                                    .map(ToString::to_string)
                                    .collect::<Vec<_>>()
                                    .join(" + ");
                                format!("{}: {constraints}", parameter.name)
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    write!(f, "<{type_parameters}>")?;
                }
                let parameters = parameters
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ");
                write!(f, "({parameters}) -> {result}")?;
                if !throws.is_empty() {
                    let throws = throws
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(", ");
                    write!(f, " throws {{ {throws} }}")?;
                }
                Ok(())
            }
            Type::Named { name, arguments } if arguments.is_empty() => write!(f, "{name}"),
            Type::Named { name, arguments } => {
                let arguments = arguments
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ");
                write!(f, "{name}<{arguments}>")
            }
            Type::Void => write!(f, "Void"),
        }
    }
}

/// Видимость объявления: публичное или приватное (по умолчанию).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Visibility {
    Public,
    Private,
}

/// Параметр типа обобщённого объявления с ограничениями.
#[derive(Clone, Debug)]
pub(crate) struct TypeParameter {
    /// Имя параметра типа.
    pub(crate) name: String,
    /// Ограничения типа (контракты, которые должен реализовать аргумент).
    pub(crate) constraints: Vec<Type>,
    /// Номер строки в исходном коде.
    pub(crate) line: usize,
    /// Номер столбца в исходном коде.
    pub(crate) column: usize,
}

impl PartialEq for TypeParameter {
    /// Сравнение игнорирует позицию в исходном коде: равны имя и ограничения.
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name && self.constraints == other.constraints
    }
}

/// Вид узла AST, к которому может применяться объявление метаданных.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MetadataTarget {
    Method,
    Type,
    ExtendType,
    Contract,
    ContractMethod,
    ExtendTypeMethod,
    TypeField,
    Initializer,
    Parameter,
}

impl fmt::Display for MetadataTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Method => "Method",
            Self::Type => "Type",
            Self::ExtendType => "ExtendType",
            Self::Contract => "Contract",
            Self::ContractMethod => "ContractMethod",
            Self::ExtendTypeMethod => "ExtendTypeMethod",
            Self::TypeField => "TypeField",
            Self::Initializer => "Initializer",
            Self::Parameter => "Parameter",
        };
        write!(f, "{name}")
    }
}

/// Использование метаданных (`@Имя(...)`) в коде с аргументами.
#[derive(Clone, Debug)]
pub(crate) struct MetadataUsage {
    /// Имя используемого объявления метаданных.
    pub(crate) name: String,
    /// Аргументы вызова (позиционные и именованные).
    pub(crate) arguments: Vec<Argument>,
    /// Номер строки в исходном коде.
    pub(crate) line: usize,
    /// Номер столбца в исходном коде.
    pub(crate) column: usize,
}

/// Параметр функции, метода или объявления метаданных.
#[derive(Clone, Debug)]
pub(crate) struct Parameter {
    /// Имя параметра.
    pub(crate) name: String,
    /// Аннотация типа параметра.
    pub(crate) ty: Type,
    /// Значение по умолчанию; `None`, если параметр обязателен.
    pub(crate) default: Option<Expr>,
    /// `true` для вариативного параметра (`...`).
    pub(crate) variadic: bool,
    /// Применённые метаданные параметра.
    pub(crate) metadata: Vec<MetadataUsage>,
    /// Номер строки в исходном коде.
    pub(crate) line: usize,
    /// Номер столбца в исходном коде.
    pub(crate) column: usize,
}

/// Аргумент вызова функции или конструктора.
#[derive(Clone, Debug)]
pub(crate) struct Argument {
    /// Имя именованного аргумента; `None` для позиционного.
    pub(crate) name: Option<String>,
    /// Значение аргумента.
    pub(crate) value: Expr,
    /// Номер строки в исходном коде.
    pub(crate) line: usize,
    /// Номер столбца в исходном коде.
    pub(crate) column: usize,
}

/// Тело функции: блок операторов, одиночное выражение или абстрактное (без тела).
#[derive(Clone, Debug)]
pub(crate) enum FunctionBody {
    Block(Vec<Statement>),
    Expression(Expr),
    Abstract,
}

/// Инициализатор типа (`init(...)`) в объявлении расширения.
#[derive(Clone, Debug)]
pub(crate) struct TypeInitializer {
    /// Параметры инициализатора.
    pub(crate) parameters: Vec<Parameter>,
    /// Тело инициализатора.
    pub(crate) body: Vec<Statement>,
    /// Применённые метаданные инициализатора.
    pub(crate) metadata: Vec<MetadataUsage>,
    /// Номер строки в исходном коде.
    pub(crate) line: usize,
    /// Номер столбца в исходном коде.
    pub(crate) column: usize,
}

/// Метод типа или расширения.
#[derive(Clone, Debug)]
pub(crate) struct TypeMethod {
    /// Имя метода.
    pub(crate) name: String,
    /// Параметры типа метода.
    pub(crate) type_parameters: Vec<TypeParameter>,
    /// Параметры метода.
    pub(crate) parameters: Vec<Parameter>,
    /// Аннотация возвращаемого типа.
    pub(crate) return_type: Type,
    /// Типы ошибок, которые может выбросить метод.
    pub(crate) throws: Vec<Type>,
    /// Тело метода.
    pub(crate) body: FunctionBody,
    /// `true` для статического метода.
    pub(crate) is_static: bool,
    /// Применённые метаданные метода.
    pub(crate) metadata: Vec<MetadataUsage>,
    /// Номер строки в исходном коде.
    pub(crate) line: usize,
    /// Номер столбца в исходном коде.
    pub(crate) column: usize,
}

/// Поле типа или свойство контракта.
#[derive(Clone, Debug)]
pub(crate) struct TypeField {
    /// Имя поля.
    pub(crate) name: String,
    /// Аннотация типа поля.
    pub(crate) ty: Type,
    /// `true`, если поле изменяемо (`var`).
    pub(crate) mutable: bool,
    /// Значение по умолчанию; `None`, если его нет.
    pub(crate) default: Option<Expr>,
    /// Применённые метаданные поля.
    pub(crate) metadata: Vec<MetadataUsage>,
    /// Номер строки в исходном коде.
    pub(crate) line: usize,
    /// Номер столбца в исходном коде.
    pub(crate) column: usize,
}

/// Именованное поле в варианте перечисления со структурными полями.
#[derive(Clone, Debug)]
pub(crate) struct EnumField {
    /// Имя поля.
    pub(crate) name: String,
    /// Тип поля.
    pub(crate) ty: Type,
}

/// Вид полей варианта перечисления: без полей, кортежные или именованные.
#[derive(Clone, Debug)]
pub(crate) enum EnumVariantFields {
    Unit,
    Tuple(Vec<Type>),
    Struct(Vec<EnumField>),
}

/// Вариант перечисления.
#[derive(Clone, Debug)]
pub(crate) struct EnumVariant {
    /// Имя варианта.
    pub(crate) name: String,
    /// Поля варианта.
    pub(crate) fields: EnumVariantFields,
    /// Номер строки в исходном коде.
    pub(crate) line: usize,
    /// Номер столбца в исходном коде.
    pub(crate) column: usize,
}

/// Привязка значения варианта перечисления к имени в образце `match`.
#[derive(Clone, Debug)]
pub(crate) struct PatternBinding {
    /// Имя привязываемого поля; `None` для кортежного варианта.
    pub(crate) field: Option<String>,
    /// Имя, к которому привязывается значение.
    pub(crate) name: Option<String>,
    /// Номер строки в исходном коде.
    pub(crate) line: usize,
    /// Номер столбца в исходном коде.
    pub(crate) column: usize,
}

/// Образец ветви `match`.
#[derive(Clone, Debug)]
pub(crate) enum Pattern {
    Wildcard,
    Value(Expr),
    /// Образец варианта перечисления с привязками полей.
    Variant {
        /// Имя типа перечисления.
        enum_name: String,
        /// Имя варианта.
        variant_name: String,
        /// Привязки полей варианта.
        bindings: Vec<PatternBinding>,
        /// Номер строки в исходном коде.
        line: usize,
        /// Номер столбца в исходном коде.
        column: usize,
    },
}

/// Ветвь `match`: образец и результат.
#[derive(Clone, Debug)]
pub(crate) struct MatchArm {
    /// Образец ветви.
    pub(crate) pattern: Pattern,
    /// Выражение-результат ветви.
    pub(crate) body: Expr,
}

/// Ветвь `catch` в блоке `try`: фильтр по типу ошибки и тело.
#[derive(Clone, Debug)]
pub(crate) struct CatchClause {
    /// Имя, к которому привязывается пойманная ошибка.
    pub(crate) error_name: String,
    /// Имя типа ошибки, который ловит ветвь.
    pub(crate) error_type: String,
    /// Имя конкретного варианта; `None`, чтобы ловить все варианты типа.
    pub(crate) variant: Option<String>,
    /// Привязки полей варианта ошибки.
    pub(crate) bindings: Vec<PatternBinding>,
    /// Тело ветви.
    pub(crate) body: Vec<Statement>,
    /// Номер строки в исходном коде.
    pub(crate) line: usize,
    /// Номер столбца в исходном коде.
    pub(crate) column: usize,
}

/// Операция запроса отражения: получить дескриптор, все дескрипторы или проверить наличие.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReflectionOperation {
    Get,
    All,
    Has,
}

/// Выражение с привязкой к модулю и позиции в исходном коде.
#[derive(Clone, Debug)]
pub(crate) struct Expr {
    /// Вид выражения.
    pub(crate) kind: ExprKind,
    /// Индекс модуля в проекте, в котором выражение записано.
    pub(crate) module: usize,
    /// Номер строки в исходном коде.
    pub(crate) line: usize,
    /// Номер столбца в исходном коде.
    pub(crate) column: usize,
}

/// Вид выражения Lynx.
#[derive(Clone, Debug)]
pub(crate) enum ExprKind {
    Number(String),
    String(String),
    Boolean(bool),
    Null,
    Variable(String),
    Array(Vec<Expr>),
    /// Унарная операция.
    Unary {
        /// Текст оператора (`-`, `!`, ...).
        operator: String,
        /// Операнд.
        value: Box<Expr>,
    },
    /// Бинарная операция.
    Binary {
        /// Левый операнд.
        left: Box<Expr>,
        /// Текст оператора.
        operator: String,
        /// Правый операнд.
        right: Box<Expr>,
    },
    /// Проверка типа значения (`is` / `!is`).
    TypeCheck {
        /// Проверяемое значение.
        value: Box<Expr>,
        /// Тип, на который проверяется значение.
        checked_type: Type,
        /// `true` для отрицания (`!is`).
        negated: bool,
    },
    /// Вызов функции или метода.
    Call {
        /// Вызываемое выражение.
        callee: Box<Expr>,
        /// Аргументы вызова.
        arguments: Vec<Argument>,
    },
    /// Выражение `metadataof(...)` — доступ к метаданным узла.
    MetadataOf {
        /// Аргументы запроса.
        arguments: Vec<Argument>,
    },
    /// Запрос отражения к значению.
    ReflectionQuery {
        /// Целевое выражение.
        target: Box<Expr>,
        /// Схема отражения (TypeInfo, ContractInfo и т.д.).
        schema: Type,
        /// Операция запроса.
        operation: ReflectionOperation,
    },
    /// Лямбда-выражение.
    Lambda {
        /// Параметры типа.
        type_parameters: Vec<TypeParameter>,
        /// Параметры лямбды.
        parameters: Vec<Parameter>,
        /// Тело — единственное выражение.
        body: Box<Expr>,
    },
    /// Выражение `match` по образцам.
    Match {
        /// Значение, по которому выполняется сопоставление.
        target: Box<Expr>,
        /// Ветви сопоставления.
        arms: Vec<MatchArm>,
    },
    /// Проброс результата (`?` после выражения).
    Propagate {
        /// Выражение, результат которого пробрасывается.
        value: Box<Expr>,
    },
    /// Литерал структуры: имя типа и аргументы полей.
    StructLiteral {
        /// Имя типа.
        name: String,
        /// Аргументы конструктора.
        arguments: Vec<Argument>,
    },
    /// Индексация массива.
    Index {
        /// Индексируемое значение.
        target: Box<Expr>,
        /// Индекс.
        index: Box<Expr>,
    },
    /// Доступ к свойству.
    Property {
        /// Объект, у которого читается свойство.
        target: Box<Expr>,
        /// Имя свойства.
        name: String,
    },
}

/// Сеттер расширяемого свойства (`extension property`).
#[derive(Clone, Debug)]
pub(crate) struct ExtensionSetter {
    /// Имя параметра со значением.
    pub(crate) parameter: String,
    /// Тело сеттера.
    pub(crate) body: FunctionBody,
    /// Номер строки в исходном коде.
    pub(crate) line: usize,
    /// Номер столбца в исходном коде.
    pub(crate) column: usize,
}

/// Оператор верхнего уровня программы Lynx.
#[derive(Clone, Debug)]
pub(crate) enum Statement {
    /// Объявление пакета модуля.
    Package {
        /// Сегменты пути пакета.
        path: Vec<String>,
        /// Номер строки в исходном коде.
        line: usize,
        /// Номер столбца в исходном коде.
        column: usize,
    },
    /// Импорт пакета или конкретных имён из пакета.
    Import {
        /// Сегменты пути пакета.
        module: Vec<String>,
        /// Импортируемые имена; пустой список — весь пакет.
        names: Vec<String>,
        /// Псевдоним, под которым импортируется пакет.
        alias: Option<String>,
        /// Номер строки в исходном коде.
        line: usize,
        /// Номер столбца в исходном коде.
        column: usize,
    },
    /// Объявление метаданных (`metadata ...`).
    Metadata {
        /// Имя объявления.
        name: String,
        /// Видимость объявления.
        visibility: Visibility,
        /// Индекс модуля в проекте.
        module: usize,
        /// Виды узлов, к которым применима метаданная.
        targets: Vec<MetadataTarget>,
        /// Параметры объявления.
        parameters: Vec<Parameter>,
        /// `true`, если метаданные сохраняются во время выполнения.
        retained_at_runtime: bool,
        /// Номер строки в исходном коде.
        line: usize,
        /// Номер столбца в исходном коде.
        column: usize,
    },
    /// Объявление контракта.
    Contract {
        /// Имя контракта.
        name: String,
        /// Видимость контракта.
        visibility: Visibility,
        /// Индекс модуля в проекте.
        module: usize,
        /// Параметры типа контракта.
        type_parameters: Vec<TypeParameter>,
        /// Родительские контракты.
        parents: Vec<Type>,
        /// Свойства контракта.
        properties: Vec<TypeField>,
        /// Методы контракта.
        methods: Vec<TypeMethod>,
        /// Применённые метаданные контракта.
        metadata: Vec<MetadataUsage>,
        /// Номер строки в исходном коде.
        line: usize,
        /// Номер столбца в исходном коде.
        column: usize,
    },
    /// Расширение существующего типа.
    ExtendType {
        /// Имя расширяемого типа.
        name: String,
        /// Индекс модуля в проекте.
        module: usize,
        /// Параметры типа расширения.
        type_parameters: Vec<TypeParameter>,
        /// Контракты, реализуемые расширением.
        contracts: Vec<Type>,
        /// Инициализатор расширения.
        initializer: Option<TypeInitializer>,
        /// Методы расширения.
        methods: Vec<TypeMethod>,
        /// Применённые метаданные расширения.
        metadata: Vec<MetadataUsage>,
        /// Номер строки в исходном коде.
        line: usize,
        /// Номер столбца в исходном коде.
        column: usize,
    },
    /// Объявление типа.
    Type {
        /// Имя типа.
        name: String,
        /// Видимость типа.
        visibility: Visibility,
        /// Индекс модуля в проекте.
        module: usize,
        /// Параметры типа.
        type_parameters: Vec<TypeParameter>,
        /// Поля типа.
        fields: Vec<TypeField>,
        /// Применённые метаданные типа.
        metadata: Vec<MetadataUsage>,
        /// Номер строки в исходном коде.
        line: usize,
        /// Номер столбца в исходном коде.
        column: usize,
    },
    /// Объявление перечисления.
    Enum {
        /// Имя перечисления.
        name: String,
        /// Видимость перечисления.
        visibility: Visibility,
        /// Индекс модуля в проекте.
        module: usize,
        /// Параметры типа перечисления.
        type_parameters: Vec<TypeParameter>,
        /// Варианты перечисления.
        variants: Vec<EnumVariant>,
        /// Номер строки в исходном коде.
        line: usize,
        /// Номер столбца в исходном коде.
        column: usize,
    },
    /// Объявление функции.
    Function {
        /// Имя функции.
        name: String,
        /// Видимость функции.
        visibility: Visibility,
        /// Индекс модуля в проекте.
        module: usize,
        /// Тип получателя для функций-расширений; `None` для обычных.
        receiver: Option<Type>,
        /// Параметры типа функции.
        type_parameters: Vec<TypeParameter>,
        /// Параметры функции.
        parameters: Vec<Parameter>,
        /// Аннотация возвращаемого типа.
        return_type: Type,
        /// Типы ошибок, которые может выбросить функция.
        throws: Vec<Type>,
        /// Тело функции.
        body: FunctionBody,
        /// Применённые метаданные функции.
        metadata: Vec<MetadataUsage>,
        /// Номер строки в исходном коде.
        line: usize,
        /// Номер столбца в исходном коде.
        column: usize,
    },
    /// Расширяемое свойство (`extension property`).
    ExtensionProperty {
        /// Тип получателя.
        receiver: Type,
        /// Имя свойства.
        name: String,
        /// Видимость свойства.
        visibility: Visibility,
        /// Индекс модуля в проекте.
        module: usize,
        /// Тип значения свойства.
        ty: Type,
        /// `true`, если свойство изменяемо (есть сеттер).
        mutable: bool,
        /// Тело геттера.
        getter: FunctionBody,
        /// Сеттер; `None` для свойства только для чтения.
        setter: Option<ExtensionSetter>,
        /// Номер строки в исходном коде.
        line: usize,
        /// Номер столбца в исходном коде.
        column: usize,
    },
    /// Объявление переменной или константы.
    Declaration {
        /// Имя объявляемой сущности.
        name: String,
        /// Индекс модуля в проекте.
        module: usize,
        /// `true` для изменяемой переменной (`var`).
        mutable: bool,
        /// Аннотация типа; `None`, если тип выводится.
        annotation: Option<Type>,
        /// Начальное значение; `None`, если объявление без инициализации.
        initializer: Option<Expr>,
        /// Номер строки в исходном коде.
        line: usize,
        /// Номер столбца в исходном коде.
        column: usize,
    },
    /// Присваивание переменной.
    Assignment {
        /// Имя переменной.
        name: String,
        /// Присваиваемое значение.
        value: Expr,
        /// Номер строки в исходном коде.
        line: usize,
        /// Номер столбца в исходном коде.
        column: usize,
    },
    /// Присваивание полю объекта.
    FieldAssignment {
        /// Объект, полю которого присваивается значение.
        target: Expr,
        /// Имя поля.
        name: String,
        /// Присваиваемое значение.
        value: Expr,
        /// Номер строки в исходном коде.
        line: usize,
        /// Номер столбца в исходном коде.
        column: usize,
    },
    /// Возврат из функции.
    Return {
        /// Возвращаемое значение; `None` для пустого возврата.
        value: Option<Expr>,
        /// Номер строки в исходном коде.
        line: usize,
        /// Номер столбца в исходном коде.
        column: usize,
    },
    /// Выброс ошибки (`raise`).
    Raise {
        /// Выбрасываемое значение.
        value: Expr,
        /// Номер строки в исходном коде.
        line: usize,
        /// Номер столбца в исходном коде.
        column: usize,
    },
    /// Блок `try` с ветвями `catch`.
    Try {
        /// Защищаемое тело.
        body: Vec<Statement>,
        /// Ветви обработки ошибок.
        catches: Vec<CatchClause>,
        /// Номер строки в исходном коде.
        line: usize,
        /// Номер столбца в исходном коде.
        column: usize,
    },
    /// Выражение как оператор.
    Expression(Expr),
    /// Блок операторов.
    Block(Vec<Statement>),
    /// Условный оператор `if`.
    If {
        /// Условие.
        condition: Expr,
        /// Ветвь при истинном условии.
        then_branch: Vec<Statement>,
        /// Ветвь `else`; `None`, если её нет.
        else_branch: Option<Box<Statement>>,
    },
    /// Цикл `for` с инициализацией, условием и пост-итерацией.
    For {
        /// Инициализирующий оператор; `None`, если его нет.
        initializer: Option<Box<Statement>>,
        /// Условие продолжения; `None` — бесконечный цикл.
        condition: Option<Expr>,
        /// Оператор после каждой итерации; `None`, если его нет.
        post: Option<Box<Statement>>,
        /// Тело цикла.
        body: Vec<Statement>,
    },
    /// Прерывание цикла (`break`).
    Break {
        /// Номер строки в исходном коде.
        line: usize,
        /// Номер столбца в исходном коде.
        column: usize,
    },
    /// Переход к следующей итерации (`continue`).
    Continue {
        /// Номер строки в исходном коде.
        line: usize,
        /// Номер столбца в исходном коде.
        column: usize,
    },
}

#[cfg(test)]
mod tests {
    use super::{Type, TypeParameter};

    fn named(name: &str) -> Type {
        Type::Named {
            name: name.to_string(),
            arguments: Vec::new(),
        }
    }

    #[test]
    fn type_parameter_equality_ignores_source_position() {
        let left = TypeParameter {
            name: "T".to_string(),
            constraints: Vec::new(),
            line: 1,
            column: 1,
        };
        let right = TypeParameter {
            line: 10,
            column: 20,
            ..left.clone()
        };

        assert_eq!(left, right);
    }

    #[test]
    fn displays_generic_function_type() {
        let ty = Type::Function {
            type_parameters: vec![
                TypeParameter {
                    name: "T".to_string(),
                    constraints: Vec::new(),
                    line: 1,
                    column: 1,
                },
                TypeParameter {
                    name: "R".to_string(),
                    constraints: vec![named("Contract")],
                    line: 1,
                    column: 4,
                },
            ],
            parameters: vec![named("T")],
            result: Box::new(named("R")),
            throws: Vec::new(),
        };

        assert_eq!(ty.to_string(), "<T, R: Contract>(T) -> R");
    }
}
