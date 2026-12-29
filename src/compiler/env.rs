use super::ast::{EnumVariant, EnumVariantFields, Parameter, Type};

/// Имя схемы переменных окружения в std (core.Env).
pub(crate) const ENV_SCHEMA: &str = "core.Env";
/// Имя типа ошибки доступа к переменным окружения.
pub(crate) const ENV_ERROR: &str = "EnvError";
/// Имя встроенной функции чтения переменной окружения.
pub(crate) const FROM_ENV: &str = "fromEnv";

/// Возвращает параметры встроенной функции `fromEnv`: `name` и `required` (по умолчанию `true`).
pub(crate) fn parameters() -> Vec<Parameter> {
    vec![
        Parameter {
            name: "name".to_string(),
            ty: Type::String,
            default: None,
            variadic: false,
            metadata: Vec::new(),
            line: 0,
            column: 0,
        },
        Parameter {
            name: "required".to_string(),
            ty: Type::Boolean,
            default: Some(super::ast::Expr {
                kind: super::ast::ExprKind::Boolean(true),
                module: 0,
                line: 0,
                column: 0,
            }),
            variadic: false,
            metadata: Vec::new(),
            line: 0,
            column: 0,
        },
    ]
}

/// Возвращает именованный тип ошибки `EnvError`.
pub(crate) fn error_type() -> Type {
    Type::Named {
        name: ENV_ERROR.to_string(),
        arguments: Vec::new(),
    }
}

/// Возвращает варианты перечисления `EnvError`: `Missing` (2 поля), `InvalidNumber` и `InvalidBoolean` (по 3 поля).
pub(crate) fn error_variants() -> Vec<EnumVariant> {
    ["Missing", "InvalidNumber", "InvalidBoolean"]
        .into_iter()
        .enumerate()
        .map(|(index, name)| {
            let fields = if index == 0 { 2 } else { 3 };
            EnumVariant {
                name: name.to_string(),
                fields: EnumVariantFields::Tuple(vec![Type::String; fields]),
                line: 0,
                column: 0,
            }
        })
        .collect()
}

/// Возвращает тег (индекс) варианта `EnvError` по имени; `None` для неизвестного имени.
pub(crate) fn error_variant_tag(name: &str) -> Option<usize> {
    match name {
        "Missing" => Some(0),
        "InvalidNumber" => Some(1),
        "InvalidBoolean" => Some(2),
        _ => None,
    }
}
