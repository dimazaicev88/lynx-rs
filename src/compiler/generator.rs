use super::ast::{Expr, ExprKind, Statement};
use super::parser::binary_precedence;

pub(crate) struct Generator {
    output: String,
    indent: usize,
}

impl Generator {
    pub(crate) fn new() -> Self {
        Self {
            output: String::new(),
            indent: 0,
        }
    }

    pub(crate) fn generate(mut self, statements: &[Statement]) -> String {
        self.statements(statements);
        self.output
    }

    fn statements(&mut self, statements: &[Statement]) {
        for statement in statements {
            self.statement(statement);
        }
    }

    fn statement(&mut self, statement: &Statement) {
        let padding = "    ".repeat(self.indent);
        match statement {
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
                    self.output.push_str(&expression(initializer, 0));
                }
                self.output.push_str(";\n");
            }
            Statement::Assignment { name, value, .. } => {
                self.output
                    .push_str(&format!("{padding}{name} = {};\n", expression(value, 0)));
            }
            Statement::Expression(expr) => {
                self.output
                    .push_str(&format!("{padding}{};\n", expression(expr, 0)));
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
                .map(|condition| expression(condition, 0))
                .unwrap_or_else(|| "true".to_string());
            self.output.push_str(&format!("while ({condition}) {{\n"));
        } else {
            let initializer = initializer.map(for_component).unwrap_or_default();
            let condition = condition
                .map(|condition| expression(condition, 0))
                .unwrap_or_default();
            let post = post.map(for_component).unwrap_or_default();
            self.output
                .push_str(&format!("for ({initializer}; {condition}; {post}) {{\n"));
        }
        self.indent += 1;
        self.statements(body);
        self.indent -= 1;
        self.output.push_str(&format!("{padding}}}\n"));
    }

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
        self.output
            .push_str(&format!("if ({}) {{\n", expression(condition, 0)));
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
                    self.if_statement(
                        condition,
                        then_branch,
                        else_branch.as_deref(),
                        true,
                    );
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

fn for_component(statement: &Statement) -> String {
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
                .map(|initializer| format!(" = {}", expression(initializer, 0)))
                .unwrap_or_default();
            format!("{keyword} {name}{initializer}")
        }
        Statement::Assignment { name, value, .. } => {
            format!("{name} = {}", expression(value, 0))
        }
        Statement::Expression(expr) => expression(expr, 0),
        _ => unreachable!(),
    }
}

fn expression(expr: &Expr, parent_precedence: u8) -> String {
    match &expr.kind {
        ExprKind::Number(value) | ExprKind::String(value) => value.clone(),
        ExprKind::Boolean(value) => value.to_string(),
        ExprKind::Null => "null".to_string(),
        ExprKind::Variable(name) => name.clone(),
        ExprKind::Array(elements) => format!(
            "[{}]",
            elements
                .iter()
                .map(|element| expression(element, 0))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        ExprKind::Unary { operator, value } => {
            format!("{operator}{}", expression(value, 7))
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
                expression(left, precedence),
                expression(right, precedence + 1)
            );
            if precedence < parent_precedence {
                format!("({result})")
            } else {
                result
            }
        }
        ExprKind::Call { callee, arguments } => {
            let callee = match &callee.kind {
                ExprKind::Variable(name) if name == "println" => "console.log".to_string(),
                ExprKind::Variable(name) if name == "toString" => "String".to_string(),
                _ => expression(callee, 8),
            };
            format!(
                "{callee}({})",
                arguments
                    .iter()
                    .map(|argument| expression(argument, 0))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
        ExprKind::Index { target, index } => {
            format!(
                "({}[{}] ?? null)",
                expression(target, 8),
                expression(index, 0)
            )
        }
        ExprKind::Property { target, name } => {
            format!("{}.{}", expression(target, 8), name)
        }
    }
}
