use std::collections::HashMap;

use super::ast::{Expr, ExprKind, Statement, Type};
use super::error::CompileError;

#[derive(Clone)]
struct Variable {
    ty: Type,
    mutable: bool,
    initialized: bool,
}

pub(crate) struct Checker {
    scopes: Vec<HashMap<String, Variable>>,
    loop_depth: usize,
}

impl Checker {
    pub(crate) fn new() -> Self {
        Self {
            scopes: vec![HashMap::new()],
            loop_depth: 0,
        }
    }

    pub(crate) fn check_program(&mut self, statements: &[Statement]) -> Result<(), CompileError> {
        self.check_statements(statements)
    }

    fn check_statements(&mut self, statements: &[Statement]) -> Result<(), CompileError> {
        for statement in statements {
            self.check_statement(statement)?;
        }
        Ok(())
    }

    fn check_statement(&mut self, statement: &Statement) -> Result<(), CompileError> {
        match statement {
            Statement::Declaration {
                name,
                mutable,
                annotation,
                initializer,
                line,
                column,
            } => {
                if matches!(name.as_str(), "println" | "toString") {
                    return Err(CompileError::new(
                        format!("cannot redeclare built-in function `{name}`"),
                        *line,
                        *column,
                    ));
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
                        if !is_assignable(annotation, &inferred) {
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
                if !is_assignable(&ty, &value_type) {
                    return Err(type_mismatch(&ty, &value_type, value));
                }
                self.lookup_mut(name).unwrap().initialized = true;
                Ok(())
            }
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

                let initial_scopes = self.scopes.clone();
                self.check_block(then_branch)?;
                let then_scopes = self.scopes.clone();

                self.scopes = initial_scopes.clone();
                if let Some(else_branch) = else_branch {
                    self.check_statement(else_branch)?;
                }
                let else_scopes = self.scopes.clone();

                self.scopes = initial_scopes;
                for (scope_index, scope) in self.scopes.iter_mut().enumerate() {
                    for (name, variable) in scope {
                        variable.initialized = then_scopes[scope_index][name].initialized
                            && else_scopes[scope_index][name].initialized;
                    }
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

            let initial_scopes = self.scopes.clone();
            self.loop_depth += 1;
            let body_result = self.check_block(body);
            self.loop_depth -= 1;
            body_result?;
            self.scopes = initial_scopes.clone();

            if let Some(post) = post {
                match post {
                    Statement::Assignment { .. } => self.check_statement(post)?,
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

    fn check_block(&mut self, statements: &[Statement]) -> Result<(), CompileError> {
        self.scopes.push(HashMap::new());
        let result = self.check_statements(statements);
        self.scopes.pop();
        result
    }

    fn lookup(&self, name: &str) -> Option<&Variable> {
        self.scopes.iter().rev().find_map(|scope| scope.get(name))
    }

    fn lookup_mut(&mut self, name: &str) -> Option<&mut Variable> {
        self.scopes
            .iter_mut()
            .rev()
            .find_map(|scope| scope.get_mut(name))
    }

    fn check_expression(
        &mut self,
        expression: &Expr,
        expected: Option<&Type>,
    ) -> Result<Type, CompileError> {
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
                Ok(variable.ty.clone())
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
                let right_type = self.check_expression(right, None)?;
                check_binary(operator, &left_type, &right_type, expression)
            }
            ExprKind::Call { callee, arguments } => {
                let ExprKind::Variable(name) = &callee.kind else {
                    return Err(CompileError::new(
                        "only named functions can be called",
                        callee.line,
                        callee.column,
                    ));
                };
                if name != "println" && name != "toString" {
                    return Err(CompileError::new(
                        format!("unknown function `{name}`"),
                        callee.line,
                        callee.column,
                    ));
                }
                if arguments.len() != 1 {
                    return Err(CompileError::new(
                        format!("function `{name}` expects 1 argument"),
                        expression.line,
                        expression.column,
                    ));
                }
                let argument_type = self.check_expression(&arguments[0], None)?;
                if argument_type == Type::Void {
                    return Err(CompileError::new(
                        "a Void expression cannot be passed as an argument",
                        arguments[0].line,
                        arguments[0].column,
                    ));
                }
                Ok(if name == "println" {
                    Type::Void
                } else {
                    Type::String
                })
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
                if name != "length" {
                    return Err(CompileError::new(
                        format!("unknown property `{name}`"),
                        expression.line,
                        expression.column,
                    ));
                }
                let target_type = self.check_expression(target, None)?;
                match target_type {
                    Type::Array(_) | Type::String | Type::Any => Ok(Type::Number),
                    ty => Err(CompileError::new(
                        format!("type `{ty}` has no property `length`"),
                        target.line,
                        target.column,
                    )),
                }
            }
        }
    }
}

fn type_mismatch(expected: &Type, actual: &Type, expression: &Expr) -> CompileError {
    CompileError::new(
        format!("cannot assign a value of type {actual} to a location of type {expected}"),
        expression.line,
        expression.column,
    )
}

fn operator_type_error(operator: &str, expected: &str, actual: &Type, expr: &Expr) -> CompileError {
    CompileError::new(
        format!("operator `{operator}` expects {expected}, found {actual}"),
        expr.line,
        expr.column,
    )
}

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

fn is_string_operand(ty: &Type) -> bool {
    matches!(ty, Type::String | Type::Number | Type::Boolean | Type::Null)
}
