mod ast;
mod checker;
mod error;
mod generator;
mod lexer;
mod parser;

pub use error::CompileError;

use checker::Checker;
use generator::Generator;
use lexer::Lexer;
use parser::Parser;

pub fn transpile(source: &str) -> Result<String, CompileError> {
    let tokens = Lexer::new(source).tokenize()?;
    let mut parser = Parser::new(tokens);
    let program = parser.parse_program()?;
    Checker::new().check_program(&program)?;
    Ok(Generator::new().generate(&program))
}

#[cfg(test)]
mod tests {
    use super::transpile;

    fn assert_transpiles(source: &str, expected: &str) {
        assert_eq!(transpile(source).unwrap(), expected);
    }

    fn assert_compile_error(source: &str, expected_message: &str) {
        let error = transpile(source).unwrap_err();
        let rendered = error.render("<test>", source);
        assert!(
            rendered.contains(expected_message),
            "expected error containing `{expected_message}`, got:\n{rendered}"
        );
    }

    #[test]
    fn generates_const_for_val_and_let_for_var() {
        assert_transpiles(
            "val answer = 42\nval language: String = \"Lynx\";\nvar count = 0\nvar total: Number = 10;",
            "const answer = 42;\nconst language = \"Lynx\";\nlet count = 0;\nlet total = 10;\n",
        );
    }

    #[test]
    fn allows_var_declaration_without_initializer_when_type_is_annotated() {
        assert_transpiles(
            "var pending: Number\npending = 5",
            "let pending;\npending = 5;\n",
        );
    }

    #[test]
    fn allows_reassigning_var() {
        assert_transpiles(
            "var count = 0\ncount = count + 1",
            "let count = 0;\ncount = count + 1;\n",
        );
    }

    #[test]
    fn requires_initializer_for_val() {
        assert_compile_error("val answer", "val `answer` must have an initializer");
    }

    #[test]
    fn requires_type_for_var_without_initializer() {
        assert_compile_error(
            "var pending",
            "var `pending` without an initializer must have a type annotation",
        );
    }

    #[test]
    fn rejects_assignment_to_val() {
        assert_compile_error(
            "val answer = 42\nanswer = 43",
            "cannot assign to immutable val `answer`",
        );
    }

    #[test]
    fn checks_val_initializer_against_annotation() {
        assert_compile_error(
            "val answer: Number = \"42\"",
            "cannot assign a value of type String to a location of type Number",
        );
    }

    #[test]
    fn checks_var_assignment_against_declared_type() {
        assert_compile_error(
            "var count: Number = 0\ncount = \"one\"",
            "cannot assign a value of type String to a location of type Number",
        );
    }

    #[test]
    fn rejects_reading_var_before_initialization() {
        assert_compile_error(
            "var pending: Number\nval value = pending",
            "variable `pending` is used before initialization",
        );
    }

    #[test]
    fn rejects_duplicate_declarations_in_same_scope() {
        for source in [
            "val value = 1\nval value = 2",
            "var value = 1\nvar value = 2",
            "val value = 1\nvar value = 2",
        ] {
            assert_compile_error(source, "name `value` is already declared in this scope");
        }
    }

    #[test]
    fn supports_nested_scopes_and_shadowing() {
        assert_transpiles(
            "var value = 1\n{\n    val value = 2\n    println(value)\n}\nvalue = 3",
            "let value = 1;\n{\n    const value = 2;\n    console.log(value);\n}\nvalue = 3;\n",
        );
    }
}
