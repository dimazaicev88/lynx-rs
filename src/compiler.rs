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

    #[test]
    fn generates_if_statement() {
        assert_transpiles(
            "val enabled = true\nif enabled {\n    println(\"enabled\")\n}",
            "const enabled = true;\nif (enabled) {\n    console.log(\"enabled\");\n}\n",
        );
    }

    #[test]
    fn generates_else_if_and_else() {
        assert_transpiles(
            "val value = 2\nif value < 0 {\n    println(\"negative\")\n} else if value > 0 {\n    println(\"positive\")\n} else {\n    println(\"zero\")\n}",
            "const value = 2;\nif (value < 0) {\n    console.log(\"negative\");\n} else if (value > 0) {\n    console.log(\"positive\");\n} else {\n    console.log(\"zero\");\n}\n",
        );
    }

    #[test]
    fn accepts_any_as_if_condition() {
        assert_transpiles(
            "val condition: Any = true\nif condition {}",
            "const condition = true;\nif (condition) {\n}\n",
        );
    }

    #[test]
    fn rejects_non_boolean_if_condition() {
        assert_compile_error("if 1 {}", "if condition must be Boolean, found Number");
    }

    #[test]
    fn requires_braces_around_if_body() {
        assert_compile_error("if true println(true)", "expected `{`");
    }

    #[test]
    fn if_branches_have_separate_scopes() {
        assert_compile_error(
            "if true {\n    val inside = 1\n}\nprintln(inside)",
            "unknown variable `inside`",
        );
    }

    #[test]
    fn initializes_var_when_all_if_branches_assign_it() {
        assert_transpiles(
            "var value: Number\nif true {\n    value = 1\n} else {\n    value = 2\n}\nval copy = value",
            "let value;\nif (true) {\n    value = 1;\n} else {\n    value = 2;\n}\nconst copy = value;\n",
        );
    }

    #[test]
    fn does_not_initialize_var_after_if_without_else() {
        assert_compile_error(
            "var value: Number\nif true {\n    value = 1\n}\nval copy = value",
            "variable `value` is used before initialization",
        );
    }

    #[test]
    fn initializes_var_after_exhaustive_else_if_chain() {
        assert_transpiles(
            "var value: Number\nif false {\n    value = 1\n} else if true {\n    value = 2\n} else {\n    value = 3\n}\nval copy = value",
            "let value;\nif (false) {\n    value = 1;\n} else if (true) {\n    value = 2;\n} else {\n    value = 3;\n}\nconst copy = value;\n",
        );
    }

    #[test]
    fn generates_condition_for_loop() {
        assert_transpiles(
            "var i = 0\nfor i < 3 {\n    i = i + 1\n}",
            "let i = 0;\nwhile (i < 3) {\n    i = i + 1;\n}\n",
        );
    }

    #[test]
    fn generates_infinite_for_loop() {
        assert_transpiles(
            "for {\n    break\n}",
            "while (true) {\n    break;\n}\n",
        );
    }

    #[test]
    fn generates_three_part_for_loop() {
        assert_transpiles(
            "for var i = 0; i < 3; i = i + 1 {\n    println(toString(i))\n}",
            "for (let i = 0; i < 3; i = i + 1) {\n    console.log(String(i));\n}\n",
        );
    }

    #[test]
    fn supports_empty_for_condition_and_post_call() {
        assert_transpiles(
            "for var i = 0;; println(toString(i)) {\n    if i >= 2 {\n        break\n    }\n    i = i + 1\n}",
            "for (let i = 0; ; console.log(String(i))) {\n    if (i >= 2) {\n        break;\n    }\n    i = i + 1;\n}\n",
        );
    }

    #[test]
    fn generates_break_and_continue_inside_nested_if() {
        assert_transpiles(
            "for true {\n    if true {\n        continue\n    }\n    if false {\n        break\n    }\n}",
            "while (true) {\n    if (true) {\n        continue;\n    }\n    if (false) {\n        break;\n    }\n}\n",
        );
    }

    #[test]
    fn rejects_non_boolean_for_condition() {
        assert_compile_error(
            "for 1 {}",
            "for condition must be Boolean, found Number",
        );
    }

    #[test]
    fn rejects_break_outside_loop() {
        assert_compile_error("break", "break can only be used inside a loop");
    }

    #[test]
    fn rejects_continue_outside_loop() {
        assert_compile_error(
            "continue",
            "continue can only be used inside a loop",
        );
    }

    #[test]
    fn for_initializer_variable_is_scoped_to_loop() {
        assert_compile_error(
            "for var i = 0; i < 3; i = i + 1 {}\nprintln(i)",
            "unknown variable `i`",
        );
    }

    #[test]
    fn for_body_has_separate_scope() {
        assert_compile_error(
            "for {\n    val inside = 1\n    break\n}\nprintln(inside)",
            "unknown variable `inside`",
        );
    }

    #[test]
    fn for_body_assignment_does_not_guarantee_initialization() {
        assert_compile_error(
            "var value: Number\nfor false {\n    value = 1\n}\nval copy = value",
            "variable `value` is used before initialization",
        );
    }

    #[test]
    fn for_initializer_assignment_initializes_var() {
        assert_transpiles(
            "var i: Number\nfor i = 0; i < 1; i = i + 1 {}\nval copy = i",
            "let i;\nfor (i = 0; i < 1; i = i + 1) {\n}\nconst copy = i;\n",
        );
    }

    #[test]
    fn rejects_expression_as_for_post_statement() {
        assert_compile_error(
            "for var i = 0; i < 3; i + 1 {}",
            "for post-statement must be an assignment or function call",
        );
    }
}
