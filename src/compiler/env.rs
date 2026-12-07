use super::ast::{EnumVariant, EnumVariantFields, Parameter, Type};

pub(crate) const ENV_SCHEMA: &str = "core.Env";
pub(crate) const ENV_ERROR: &str = "EnvError";
pub(crate) const FROM_ENV: &str = "fromEnv";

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

pub(crate) fn error_type() -> Type {
    Type::Named {
        name: ENV_ERROR.to_string(),
        arguments: Vec::new(),
    }
}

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

pub(crate) fn error_variant_tag(name: &str) -> Option<usize> {
    match name {
        "Missing" => Some(0),
        "InvalidNumber" => Some(1),
        "InvalidBoolean" => Some(2),
        _ => None,
    }
}
