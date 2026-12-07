use std::fmt;

pub(crate) fn extension_symbol(name: &str, module: usize, line: usize, column: usize) -> String {
    if module == 0 {
        format!("{name}${line}_{column}")
    } else {
        format!("{name}$m{module}_{line}_{column}")
    }
}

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

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Visibility {
    Public,
    Private,
}

#[derive(Clone, Debug)]
pub(crate) struct TypeParameter {
    pub(crate) name: String,
    pub(crate) constraints: Vec<Type>,
    pub(crate) line: usize,
    pub(crate) column: usize,
}

impl PartialEq for TypeParameter {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name && self.constraints == other.constraints
    }
}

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

#[derive(Clone, Debug)]
pub(crate) struct MetadataUsage {
    pub(crate) name: String,
    pub(crate) arguments: Vec<Argument>,
    pub(crate) line: usize,
    pub(crate) column: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct Parameter {
    pub(crate) name: String,
    pub(crate) ty: Type,
    pub(crate) default: Option<Expr>,
    pub(crate) variadic: bool,
    pub(crate) metadata: Vec<MetadataUsage>,
    pub(crate) line: usize,
    pub(crate) column: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct Argument {
    pub(crate) name: Option<String>,
    pub(crate) value: Expr,
    pub(crate) line: usize,
    pub(crate) column: usize,
}

#[derive(Clone, Debug)]
pub(crate) enum FunctionBody {
    Block(Vec<Statement>),
    Expression(Expr),
    Abstract,
}

#[derive(Clone, Debug)]
pub(crate) struct TypeInitializer {
    pub(crate) parameters: Vec<Parameter>,
    pub(crate) body: Vec<Statement>,
    pub(crate) metadata: Vec<MetadataUsage>,
    pub(crate) line: usize,
    pub(crate) column: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct TypeMethod {
    pub(crate) name: String,
    pub(crate) type_parameters: Vec<TypeParameter>,
    pub(crate) parameters: Vec<Parameter>,
    pub(crate) return_type: Type,
    pub(crate) throws: Vec<Type>,
    pub(crate) body: FunctionBody,
    pub(crate) is_static: bool,
    pub(crate) metadata: Vec<MetadataUsage>,
    pub(crate) line: usize,
    pub(crate) column: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct TypeField {
    pub(crate) name: String,
    pub(crate) ty: Type,
    pub(crate) mutable: bool,
    pub(crate) default: Option<Expr>,
    pub(crate) metadata: Vec<MetadataUsage>,
    pub(crate) line: usize,
    pub(crate) column: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct EnumField {
    pub(crate) name: String,
    pub(crate) ty: Type,
}

#[derive(Clone, Debug)]
pub(crate) enum EnumVariantFields {
    Unit,
    Tuple(Vec<Type>),
    Struct(Vec<EnumField>),
}

#[derive(Clone, Debug)]
pub(crate) struct EnumVariant {
    pub(crate) name: String,
    pub(crate) fields: EnumVariantFields,
    pub(crate) line: usize,
    pub(crate) column: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct PatternBinding {
    pub(crate) field: Option<String>,
    pub(crate) name: Option<String>,
    pub(crate) line: usize,
    pub(crate) column: usize,
}

#[derive(Clone, Debug)]
pub(crate) enum Pattern {
    Wildcard,
    Value(Expr),
    Variant {
        enum_name: String,
        variant_name: String,
        bindings: Vec<PatternBinding>,
        line: usize,
        column: usize,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct MatchArm {
    pub(crate) pattern: Pattern,
    pub(crate) body: Expr,
}

#[derive(Clone, Debug)]
pub(crate) struct CatchClause {
    pub(crate) error_name: String,
    pub(crate) error_type: String,
    pub(crate) variant: Option<String>,
    pub(crate) bindings: Vec<PatternBinding>,
    pub(crate) body: Vec<Statement>,
    pub(crate) line: usize,
    pub(crate) column: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReflectionOperation {
    Get,
    All,
    Has,
}

#[derive(Clone, Debug)]
pub(crate) struct Expr {
    pub(crate) kind: ExprKind,
    pub(crate) module: usize,
    pub(crate) line: usize,
    pub(crate) column: usize,
}

#[derive(Clone, Debug)]
pub(crate) enum ExprKind {
    Number(String),
    String(String),
    Boolean(bool),
    Null,
    Variable(String),
    Array(Vec<Expr>),
    Unary {
        operator: String,
        value: Box<Expr>,
    },
    Binary {
        left: Box<Expr>,
        operator: String,
        right: Box<Expr>,
    },
    TypeCheck {
        value: Box<Expr>,
        checked_type: Type,
        negated: bool,
    },
    Call {
        callee: Box<Expr>,
        arguments: Vec<Argument>,
    },
    MetadataOf {
        arguments: Vec<Argument>,
    },
    ReflectionQuery {
        target: Box<Expr>,
        schema: Type,
        operation: ReflectionOperation,
    },
    Lambda {
        type_parameters: Vec<TypeParameter>,
        parameters: Vec<Parameter>,
        body: Box<Expr>,
    },
    Match {
        target: Box<Expr>,
        arms: Vec<MatchArm>,
    },
    Propagate {
        value: Box<Expr>,
    },
    StructLiteral {
        name: String,
        arguments: Vec<Argument>,
    },
    Index {
        target: Box<Expr>,
        index: Box<Expr>,
    },
    Property {
        target: Box<Expr>,
        name: String,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct ExtensionSetter {
    pub(crate) parameter: String,
    pub(crate) body: FunctionBody,
    pub(crate) line: usize,
    pub(crate) column: usize,
}

#[derive(Clone, Debug)]
pub(crate) enum Statement {
    Package {
        path: Vec<String>,
        line: usize,
        column: usize,
    },
    Import {
        module: Vec<String>,
        names: Vec<String>,
        alias: Option<String>,
        line: usize,
        column: usize,
    },
    Metadata {
        name: String,
        visibility: Visibility,
        module: usize,
        targets: Vec<MetadataTarget>,
        parameters: Vec<Parameter>,
        retained_at_runtime: bool,
        line: usize,
        column: usize,
    },
    Contract {
        name: String,
        visibility: Visibility,
        module: usize,
        type_parameters: Vec<TypeParameter>,
        parents: Vec<Type>,
        properties: Vec<TypeField>,
        methods: Vec<TypeMethod>,
        metadata: Vec<MetadataUsage>,
        line: usize,
        column: usize,
    },
    ExtendType {
        name: String,
        module: usize,
        type_parameters: Vec<TypeParameter>,
        contracts: Vec<Type>,
        initializer: Option<TypeInitializer>,
        methods: Vec<TypeMethod>,
        metadata: Vec<MetadataUsage>,
        line: usize,
        column: usize,
    },
    Type {
        name: String,
        visibility: Visibility,
        module: usize,
        type_parameters: Vec<TypeParameter>,
        fields: Vec<TypeField>,
        metadata: Vec<MetadataUsage>,
        line: usize,
        column: usize,
    },
    Enum {
        name: String,
        visibility: Visibility,
        module: usize,
        type_parameters: Vec<TypeParameter>,
        variants: Vec<EnumVariant>,
        line: usize,
        column: usize,
    },
    Function {
        name: String,
        visibility: Visibility,
        module: usize,
        receiver: Option<Type>,
        type_parameters: Vec<TypeParameter>,
        parameters: Vec<Parameter>,
        return_type: Type,
        throws: Vec<Type>,
        body: FunctionBody,
        metadata: Vec<MetadataUsage>,
        line: usize,
        column: usize,
    },
    ExtensionProperty {
        receiver: Type,
        name: String,
        visibility: Visibility,
        module: usize,
        ty: Type,
        mutable: bool,
        getter: FunctionBody,
        setter: Option<ExtensionSetter>,
        line: usize,
        column: usize,
    },
    Declaration {
        name: String,
        module: usize,
        mutable: bool,
        annotation: Option<Type>,
        initializer: Option<Expr>,
        line: usize,
        column: usize,
    },
    Assignment {
        name: String,
        value: Expr,
        line: usize,
        column: usize,
    },
    FieldAssignment {
        target: Expr,
        name: String,
        value: Expr,
        line: usize,
        column: usize,
    },
    Return {
        value: Option<Expr>,
        line: usize,
        column: usize,
    },
    Raise {
        value: Expr,
        line: usize,
        column: usize,
    },
    Try {
        body: Vec<Statement>,
        catches: Vec<CatchClause>,
        line: usize,
        column: usize,
    },
    Expression(Expr),
    Block(Vec<Statement>),
    If {
        condition: Expr,
        then_branch: Vec<Statement>,
        else_branch: Option<Box<Statement>>,
    },
    For {
        initializer: Option<Box<Statement>>,
        condition: Option<Expr>,
        post: Option<Box<Statement>>,
        body: Vec<Statement>,
    },
    Break {
        line: usize,
        column: usize,
    },
    Continue {
        line: usize,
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
