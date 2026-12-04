use std::fmt;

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
            Type::Void => write!(f, "Void"),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Expr {
    pub(crate) kind: ExprKind,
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
    Call {
        callee: Box<Expr>,
        arguments: Vec<Expr>,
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
pub(crate) enum Statement {
    Declaration {
        name: String,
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
