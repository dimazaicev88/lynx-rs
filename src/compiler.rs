use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

mod ast;
mod checker;
mod env;
mod error;
mod generator;
mod lexer;
mod metadata;
mod parser;
mod project;
mod reflection;

pub use error::CompileError;

use ast::{Statement, extension_setter_symbol, extension_symbol};
use checker::Checker;
use generator::{Generator, js_symbol};
use lexer::Lexer;
use parser::Parser;
use project::{DeclarationKind, load_project};

/// Транспилирует однофайловую программу Lynx в JavaScript; `package`/`import` запрещены (нужна компиляция проекта).
pub fn transpile(source: &str) -> Result<String, CompileError> {
    let tokens = Lexer::new(source).tokenize()?;
    let mut parser = Parser::new(tokens);
    let program = parser.parse_program()?;
    if let Some(statement) = program.iter().find(|statement| {
        matches!(
            statement,
            Statement::Package { .. } | Statement::Import { .. }
        )
    }) {
        let (line, column) = match statement {
            Statement::Package { line, column, .. } | Statement::Import { line, column, .. } => {
                (*line, *column)
            }
            _ => unreachable!(),
        };
        return Err(CompileError::new(
            "packages and imports require file-based project compilation",
            line,
            column,
        ));
    }
    let mut checker = Checker::new();
    checker.check_program(&program)?;
    Ok(Generator::new(
        checker.extension_calls,
        checker.extension_getters,
        checker.extension_setters,
        checker.metadata_table,
        checker.runtime_metadata_queries,
    )
    .generate(&program))
}

/// Сгенерированный JS-модуль проекта.
#[derive(Debug)]
pub struct ProjectModuleOutput {
    /// Путь выходного JS-файла.
    pub path: PathBuf,
    /// Содержимое модуля: импорты и сгенерированный код.
    pub javascript: String,
}

/// Результат транспиляции проекта.
#[derive(Debug)]
pub struct ProjectOutput {
    /// Модули проекта в порядке загрузки.
    pub modules: Vec<ProjectModuleOutput>,
}

/// Транспилирует проект, начиная с входного файла: загружает модули, проверяет типы и генерирует JS для каждого модуля с импортами.
pub fn transpile_project(entry: &Path) -> Result<ProjectOutput, String> {
    let mut project = load_project(entry)?;
    let mut checker = Checker::new();
    checker.set_extension_visibility(project.visible_extensions.clone());
    if let Err(error) = checker.check_program(&project.statements) {
        let module = &project.modules[error.module()];
        return Err(error.render(&module.source_name, &module.source));
    }

    let mut extension_origins = HashMap::new();
    for statement in &project.statements {
        match statement {
            Statement::Function {
                name,
                receiver: Some(_),
                module,
                line,
                column,
                ..
            } => {
                extension_origins.insert(extension_symbol(name, *module, *line, *column), *module);
            }
            Statement::ExtensionProperty {
                name,
                module,
                line,
                column,
                ..
            } => {
                extension_origins.insert(extension_symbol(name, *module, *line, *column), *module);
                extension_origins.insert(
                    extension_setter_symbol(name, *module, *line, *column),
                    *module,
                );
            }
            _ => {}
        }
    }
    for ((module, _, _), symbol) in checker
        .extension_calls
        .iter()
        .chain(checker.extension_getters.iter())
        .chain(checker.extension_setters.iter())
    {
        if extension_origins.contains_key(symbol) {
            project.runtime_references.insert((*module, symbol.clone()));
        }
    }

    let mut output = Vec::new();
    for module in &project.modules {
        let imports = module_imports(&project, module.id, &extension_origins);
        let javascript = Generator::new(
            checker.extension_calls.clone(),
            checker.extension_getters.clone(),
            checker.extension_setters.clone(),
            checker.metadata_table.clone(),
            checker.runtime_metadata_queries.clone(),
        )
        .generate_module(&project.statements, &module.statements);
        output.push(ProjectModuleOutput {
            path: module.output.clone(),
            javascript: format!("{imports}{javascript}"),
        });
    }
    Ok(ProjectOutput { modules: output })
}

/// Формирует строки импортов ES-модулей для модуля: публичные объявления из других модулей и функции расширений из других файлов.
fn module_imports(
    project: &project::ResolvedProject,
    module: usize,
    extension_origins: &HashMap<String, usize>,
) -> String {
    let mut imports: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    for (consumer, name) in &project.runtime_references {
        if *consumer != module {
            continue;
        }
        if let Some(origin) = project
            .declarations
            .iter()
            .find(|declaration| declaration.canonical == *name)
            .map(|declaration| declaration.module)
        {
            if origin == module {
                continue;
            }
            let declaration = project
                .declarations
                .iter()
                .find(|declaration| declaration.canonical == *name)
                .unwrap();
            if declaration.kind == DeclarationKind::Enum {
                for statement in &project.statements {
                    if let Statement::Enum {
                        name: enum_name,
                        variants,
                        ..
                    } = statement
                        && enum_name == name
                    {
                        for variant in variants {
                            imports.entry(origin).or_default().insert(format!(
                                "{}${}",
                                js_symbol(name),
                                variant.name
                            ));
                        }
                    }
                }
            } else {
                imports.entry(origin).or_default().insert(js_symbol(name));
            }
        } else if let Some(origin) = extension_origins.get(name)
            && *origin != module
        {
            imports.entry(*origin).or_default().insert(name.clone());
        }
    }
    imports
        .into_iter()
        .map(|(origin, names)| {
            let target = &project.modules[origin].output;
            let path = relative_module_path(&project.modules[module].output, target);
            format!(
                "import {{ {} }} from \"{}\";\n",
                names.into_iter().collect::<Vec<_>>().join(", "),
                path
            )
        })
        .collect()
}

/// Вычисляет относительный путь от выходного файла одного модуля к выходному файлу другого.
fn relative_module_path(from: &Path, to: &Path) -> String {
    let from = from.parent().unwrap_or_else(|| Path::new(""));
    let from = from.components().collect::<Vec<_>>();
    let to = to.components().collect::<Vec<_>>();
    let common = from
        .iter()
        .zip(&to)
        .take_while(|(left, right)| left == right)
        .count();
    let mut parts = vec!["..".to_string(); from.len() - common];
    parts.extend(
        to[common..]
            .iter()
            .map(|component| component.as_os_str().to_string_lossy().to_string()),
    );
    let path = parts.join("/");
    if path.starts_with('.') {
        path
    } else {
        format!("./{path}")
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::{ProjectOutput, transpile, transpile_project};

    static PROJECT_ID: AtomicUsize = AtomicUsize::new(0);

    fn compile_project(files: &[(&str, &str)]) -> Result<ProjectOutput, String> {
        let id = PROJECT_ID.fetch_add(1, Ordering::Relaxed);
        let root = PathBuf::from("target")
            .join("project-tests")
            .join(id.to_string());
        for (path, source) in files {
            let path = root.join("src").join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, source).unwrap();
        }
        let entry = root.join("src/app/main/Main.lynx");
        let result = transpile_project(&entry);
        std::fs::remove_dir_all(root).unwrap();
        result
    }

    fn project_module<'a>(project: &'a ProjectOutput, path: &str) -> &'a str {
        &project
            .modules
            .iter()
            .find(|module| module.path == Path::new(path))
            .unwrap()
            .javascript
    }

    fn assert_transpiles(source: &str, expected: &str) {
        assert_eq!(transpile(source).unwrap(), expected);
    }

    fn assert_generated_contains(source: &str, expected: &str) {
        let javascript = transpile(source).unwrap();
        assert!(
            javascript.contains(expected),
            "expected generated JavaScript to contain `{expected}`, got:\n{javascript}"
        );
    }

    fn assert_compile_error(source: &str, expected_message: &str) {
        let error = transpile(source).unwrap_err();
        let rendered = error.render("<test>", source);
        assert!(
            rendered.contains(expected_message),
            "expected error containing `{expected_message}`, got:\n{rendered}"
        );
    }

    fn assert_node_output(source: &str, variables: &[(&str, &str)], expected_stdout: &str) {
        let javascript = transpile(source).unwrap();
        assert_javascript_node_output(&javascript, variables, expected_stdout);
    }

    fn assert_javascript_node_output(
        javascript: &str,
        variables: &[(&str, &str)],
        expected_stdout: &str,
    ) {
        let mut command = Command::new("node");
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for name in ["DB_HOST", "DB_PORT", "DB_PROXY", "DB_DEBUG"] {
            command.env_remove(name);
        }
        for (name, value) in variables {
            command.env(name, value);
        }
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                eprintln!("Node.js not found; skipping runtime test");
                return;
            }
            Err(error) => panic!("failed to start Node.js: {error}"),
        };
        child
            .stdin
            .take()
            .unwrap()
            .write_all(javascript.as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "Node.js failed:\n{}\nGenerated JavaScript:\n{javascript}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(String::from_utf8(output.stdout).unwrap(), expected_stdout);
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
        assert_transpiles("for {\n    break\n}", "while (true) {\n    break;\n}\n");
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
        assert_compile_error("for 1 {}", "for condition must be Boolean, found Number");
    }

    #[test]
    fn rejects_break_outside_loop() {
        assert_compile_error("break", "break can only be used inside a loop");
    }

    #[test]
    fn rejects_continue_outside_loop() {
        assert_compile_error("continue", "continue can only be used inside a loop");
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

    #[test]
    fn generates_function_and_recursive_call() {
        assert_transpiles(
            "fun factorial(n: Number): Number {\n    if n <= 1 {\n        return 1\n    }\n    return n * factorial(n - 1)\n}\nval result = factorial(5)",
            "function factorial(n) {\n    if (n <= 1) {\n        return 1;\n    }\n    return n * factorial(n - 1);\n}\nconst result = factorial(5);\n",
        );
    }

    #[test]
    fn generates_default_parameters_and_named_arguments() {
        assert_transpiles(
            "fun f(a: Number = 1, b: Number = 2): Number {\n    return b\n}\nval result = f(b = 5)",
            "function f(a = 1, b = 2) {\n    return b;\n}\nconst result = f(undefined, 5);\n",
        );
    }

    #[test]
    fn function_default_can_reference_previous_parameter() {
        assert_transpiles(
            "fun wrap(prefix: String, value: String = prefix): String {\n    return value\n}",
            "function wrap(prefix, value = prefix) {\n    return value;\n}\n",
        );
    }

    #[test]
    fn generates_variadic_parameter() {
        assert_transpiles(
            "fun first(numbers: Number...): Number? {\n    return numbers[0]\n}\nval value = first(1, 2, 3)",
            "function first(...numbers) {\n    return (numbers[0] ?? null);\n}\nconst value = first(1, 2, 3);\n",
        );
    }

    #[test]
    fn generates_expression_bodied_function() {
        assert_transpiles(
            "fun square(value: Number): Number = value * value",
            "function square(value) {\n    return value * value;\n}\n",
        );
    }

    #[test]
    fn supports_mutual_recursion() {
        assert_transpiles(
            "fun isEven(n: Number): Boolean {\n    if n == 0 {\n        return true\n    }\n    return isOdd(n - 1)\n}\nfun isOdd(n: Number): Boolean {\n    if n == 0 {\n        return false\n    }\n    return isEven(n - 1)\n}",
            "function isEven(n) {\n    if (n === 0) {\n        return true;\n    }\n    return isOdd(n - 1);\n}\nfunction isOdd(n) {\n    if (n === 0) {\n        return false;\n    }\n    return isEven(n - 1);\n}\n",
        );
    }

    #[test]
    fn infinite_loop_satisfies_function_return_analysis() {
        assert_transpiles(
            "fun forever(): Number {\n    for {}\n}",
            "function forever() {\n    while (true) {\n    }\n}\n",
        );
    }

    #[test]
    fn rejects_missing_return_path() {
        assert_compile_error(
            "fun f(value: Boolean): Number {\n    if value {\n        return 1\n    }\n}",
            "function `f` must return a value on all paths",
        );
    }

    #[test]
    fn rejects_wrong_function_return_type() {
        assert_compile_error(
            "fun f(): Number {\n    return \"wrong\"\n}",
            "cannot assign a value of type String to a location of type Number",
        );
    }

    #[test]
    fn rejects_return_outside_function() {
        assert_compile_error("return 1", "return can only be used inside a function");
    }

    #[test]
    fn rejects_invalid_function_arguments() {
        for (source, message) in [
            (
                "fun f(a: Number): Number = a\nval value = f()",
                "missing argument for parameter `a`",
            ),
            (
                "fun f(a: Number): Number = a\nval value = f(b = 1)",
                "unknown parameter `b`",
            ),
            (
                "fun f(a: Number): Number = a\nval value = f(1, a = 2)",
                "parameter `a` is passed more than once",
            ),
            (
                "fun f(a: Number, b: Number): Number = a\nval value = f(a = 1, 2)",
                "positional arguments cannot follow named arguments",
            ),
        ] {
            assert_compile_error(source, message);
        }
    }

    #[test]
    fn rejects_duplicate_function_parameters() {
        assert_compile_error(
            "fun f(value: Number, value: Number): Number = value",
            "parameter `value` is already declared",
        );
    }

    #[test]
    fn rejects_variadic_parameter_passed_by_name() {
        assert_compile_error(
            "fun f(values: Number...): Number = 0\nval result = f(values = 1)",
            "a variadic parameter cannot be passed by name",
        );
    }

    #[test]
    fn generates_lambda() {
        assert_transpiles(
            "val sum = { x: Number, y: Number -> x + y }\nval total = sum(1, 5)",
            "const sum = (x, y) => x + y;\nconst total = sum(1, 5);\n",
        );
    }

    #[test]
    fn generates_nested_lambda_closure() {
        assert_transpiles(
            "val outer = { x: Number -> { y: Number -> x + y } }\nval addOne = outer(1)\nval result = addOne(41)",
            "const outer = (x) => (y) => x + y;\nconst addOne = outer(1);\nconst result = addOne(41);\n",
        );
    }

    #[test]
    fn supports_functional_types_and_lambda_arguments() {
        assert_transpiles(
            "fun apply(f: (Number) -> Number, value: Number): Number {\n    return f(value)\n}\nval result = apply({ n: Number -> n + 1 }, 10)",
            "function apply(f, value) {\n    return f(value);\n}\nconst result = apply((n) => n + 1, 10);\n",
        );
    }

    #[test]
    fn generates_extension_function() {
        assert_transpiles(
            "type UserDto { name: String }\ntype UserModel { name: String }\nfun UserDto.toModel(): UserModel = UserModel { name: self.name }\nval model = UserDto { name: \"Lynx\" }.toModel()\nval name = model.name",
            "class UserDto {\n    constructor(name) {\n        this.name = name;\n    }\n}\nclass UserModel {\n    constructor(name) {\n        this.name = name;\n    }\n}\nfunction toModel$3_1(self) {\n    return new UserModel(self.name);\n}\nconst model = toModel$3_1(new UserDto(\"Lynx\"));\nconst name = model.name;\n",
        );
    }

    #[test]
    fn supports_extension_function_parameters_and_receiver_overloads() {
        assert_generated_contains(
            "fun Number.plus(value: Number = 1): Number = self + value\nval result = 2.plus(value = 3)",
            "const result = plus$1_1(2, 3);",
        );
        assert_transpiles(
            "fun String.describe(): String = \"string\"\nfun Number.describe(): String = \"number\"\nval text = \"Lynx\".describe()\nval number = 1.describe()",
            "function describe$1_1(self) {\n    return \"string\";\n}\nfunction describe$2_1(self) {\n    return \"number\";\n}\nconst text = describe$1_1(\"Lynx\");\nconst number = describe$2_1(1);\n",
        );
    }

    #[test]
    fn supports_generic_and_nullable_extension_receivers() {
        assert_generated_contains(
            "type Box<T> { value: T }\nfun Box<Number>.get(): Number = self.value\nval result = Box { value: 42 }.get()",
            "const result = get$2_1(new Box(42));",
        );
        assert_generated_contains(
            "fun String?.orDefault(): String {\n    if self == null {\n        return \"default\"\n    }\n    return self\n}\nval value: String? = null\nval result = value.orDefault()",
            "const result = orDefault$1_1(value);",
        );
    }

    #[test]
    fn selects_the_most_specific_extension_receiver() {
        assert_generated_contains(
            "contract Named {}\ntype User\nextend type User : Named {}\nfun Named.describe(): String = \"contract\"\nfun User.describe(): String = \"type\"\nval result = User {}.describe()",
            "const result = describe$5_1(new User());",
        );
        assert_compile_error(
            "contract First {}\ncontract Second {}\ntype Both\nextend type Both : First, Second {}\nfun First.visit() {}\nfun Second.visit() {}\nBoth {}.visit()",
            "ambiguous extension function `visit` for receiver `Both`",
        );
    }

    #[test]
    fn members_take_priority_over_extensions() {
        assert_generated_contains(
            "contract Named { fun label(): String = \"contract\" }\ntype User { name: String }\nextend type User : Named {\n    fun label(): String = \"member\"\n}\nfun Named.label(): String = \"extension\"\nval user = User { name: \"Lynx\" }\nval result = user.label()",
            "const result = user.label();",
        );
        assert_generated_contains(
            "type User { name: String }\nval User.name: String get() = \"extension\"\nval user = User { name: \"member\" }\nval result = user.name",
            "const result = user.name;",
        );
    }

    #[test]
    fn validates_extension_function_declarations_and_calls() {
        for (source, message) in [
            (
                "type User {}\nfun User.visit() {}\nfun User.visit() {}",
                "extension function `visit` is already declared for receiver `User`",
            ),
            (
                "fun Missing.visit() {}",
                "unknown extension receiver type `Missing`",
            ),
            (
                "fun Void.visit() {}",
                "Void cannot be used as an extension receiver",
            ),
            (
                "type Box<T> { value: T }\nfun Box<T>.visit() {}",
                "unknown extension receiver type `T`",
            ),
            (
                "fun Number.text(): String = \"number\"\nval result = \"text\".text()",
                "type `String` has no method `text`",
            ),
            (
                "fun Number.text(): String = \"number\"\nval result = text(1)",
                "unknown function `text`",
            ),
        ] {
            assert_compile_error(source, message);
        }
    }

    #[test]
    fn rejects_lambda_with_void_body() {
        assert_compile_error(
            "val invalid = { value: Number -> println(value) }",
            "a lambda body must produce a value",
        );
    }

    #[test]
    fn rejects_named_arguments_for_function_values() {
        assert_compile_error(
            "val f = { value: Number -> value }\nval result = f(value = 1)",
            "named arguments are not supported for function values",
        );
    }

    #[test]
    fn function_body_does_not_initialize_global_var() {
        assert_compile_error(
            "var value: Number\nfun initialize() {\n    value = 1\n}\nval copy = value",
            "variable `value` is used before initialization",
        );
    }

    #[test]
    fn rejects_parameter_that_shadows_function() {
        assert_compile_error(
            "fun f(value: Number): Number = value\nfun call(f: (Number) -> Number): Number = f(1)",
            "parameter `f` conflicts with a function",
        );
    }

    #[test]
    fn generates_type_class_literal_and_field_assignment() {
        assert_transpiles(
            "type User {\n    name: String\n    var age: Number = 0\n}\nval user = User { age: 3, name: \"Lynx\" }\nuser.age = 4\nval name = user.name",
            "class User {\n    constructor(name, age = 0) {\n        this.name = name;\n        this.age = age;\n    }\n}\nconst user = new User(\"Lynx\", 3);\nuser.age = 4;\nconst name = user.name;\n",
        );
    }

    #[test]
    fn generates_fieldless_type_without_body() {
        assert_transpiles(
            "type File\nval file = File {}",
            "class File {\n    constructor() {\n    }\n}\nconst file = new File();\n",
        );
    }

    #[test]
    fn omits_trailing_default_fields_from_type_literal() {
        assert_generated_contains(
            "type User {\n    name: String\n    var age: Number = 0\n}\nval user = User { name: \"Lynx\" }",
            "const user = new User(\"Lynx\");",
        );
    }

    #[test]
    fn supports_generic_type_literals_and_field_access() {
        assert_transpiles(
            "type Box<T> {\n    value: T\n}\nval box = Box { value: 42 }\nval value: Number = box.value",
            "class Box {\n    constructor(value) {\n        this.value = value;\n    }\n}\nconst box = new Box(42);\nconst value = box.value;\n",
        );
    }

    #[test]
    fn uses_expected_type_for_generic_type_literal() {
        assert_transpiles(
            "type Box<T> {\n    value: T\n}\nval box: Box<String> = Box { value: \"text\" }\nval value: String = box.value",
            "class Box {\n    constructor(value) {\n        this.value = value;\n    }\n}\nconst box = new Box(\"text\");\nconst value = box.value;\n",
        );
    }

    #[test]
    fn supports_generic_type_constraints() {
        assert_transpiles(
            "contract Contract1 {}\ncontract Contract2 {}\ntype Implementation\nextend type Implementation : Contract1, Contract2 {}\ntype SomeType<T: Contract1 + Contract2> {\n    buffer: Any = null\n    length: Number = 0\n    someValue: T\n}\nval value = SomeType { someValue: Implementation {} }\nval length: Number = value.length",
            "class Implementation {\n    constructor() {\n    }\n}\nclass SomeType {\n    constructor(buffer = null, length = 0, someValue) {\n        this.buffer = buffer;\n        this.length = length;\n        this.someValue = someValue;\n    }\n}\nconst value = new SomeType(undefined, undefined, new Implementation());\nconst length = value.length;\n",
        );
    }

    #[test]
    fn rejects_generic_arguments_that_do_not_satisfy_constraints() {
        for (source, constraint) in [
            (
                "contract Contract1 {}\ntype SomeType<T: Contract1> { someValue: T }\nval value = SomeType { someValue: 42 }",
                "Contract1",
            ),
            (
                "contract Contract1 {}\ntype SomeType<T: Contract1> { someValue: T }\nfun invalid(value: SomeType<Number>) {}",
                "Contract1",
            ),
            (
                "contract Contract1 {}\ntype SomeType<T: Contract1> { someValue: T }\nextend type SomeType<T: Contract1> {\n    init(someValue: T) { self.someValue = someValue }\n}\nval value = SomeType(42)",
                "Contract1",
            ),
            (
                "contract Contract1 {}\ncontract Contract2 {}\ntype Implementation\nextend type Implementation : Contract1 {}\ntype SomeType<T: Contract1 + Contract2> { someValue: T }\nval value = SomeType { someValue: Implementation {} }",
                "Contract2",
            ),
        ] {
            assert_compile_error(
                source,
                &format!("does not satisfy constraint `{constraint}` for type parameter `T`"),
            );
        }
    }

    #[test]
    fn validates_generic_constraint_declarations() {
        for (source, message) in [
            (
                "type SomeType<T: Missing> { value: T }",
                "unknown contract `Missing`",
            ),
            (
                "type SomeType<T: Number> { value: T }",
                "constraint for type parameter `T` must be a contract, found Number",
            ),
            (
                "type Other {}\ntype SomeType<T: Other> { value: T }",
                "unknown contract `Other`",
            ),
            (
                "contract Contract1 {}\ntype SomeType<T: Contract1 + Contract1> { value: T }",
                "constraint `Contract1` is listed more than once for type parameter `T`",
            ),
        ] {
            assert_compile_error(source, message);
        }
    }

    #[test]
    fn generates_read_only_extension_property() {
        assert_transpiles(
            "type User { name: String }\nval User.displayName: String get() = \"User: \" + self.name\nval user = User { name: \"Lynx\" }\nval displayName = user.displayName",
            "class User {\n    constructor(name) {\n        this.name = name;\n    }\n}\nfunction displayName$2_1(self) {\n    return \"User: \" + self.name;\n}\nconst user = new User(\"Lynx\");\nconst displayName = displayName$2_1(user);\n",
        );
    }

    #[test]
    fn generates_mutable_extension_property_accessor_calls() {
        assert_transpiles(
            "type Counter { var value: Number }\nvar Counter.double: Number\n    get() = self.value * 2\n    set(value) {\n        self.value = value / 2\n    }\nval counter = Counter { value: 3 }\nval initial = counter.double\ncounter.double = 10",
            "class Counter {\n    constructor(value) {\n        this.value = value;\n    }\n}\nfunction double$2_1(self) {\n    return self.value * 2;\n}\nfunction double$set_2_1(self, value) {\n    self.value = value / 2;\n}\nconst counter = new Counter(3);\nconst initial = double$2_1(counter);\ndouble$set_2_1(counter, 10);\n",
        );
    }

    #[test]
    fn validates_extension_properties() {
        for (source, message) in [
            (
                "type Counter { value: Number }\nval Counter.value: Number get() = 0\nval counter = Counter { value: 1 }\ncounter.value = 2",
                "cannot assign to immutable field `Counter.value`",
            ),
            (
                "type User { name: String }\nval User.displayName: String get() = self.name\nval user = User { name: \"Lynx\" }\nuser.displayName = \"Other\"",
                "extension property `displayName` is read-only",
            ),
            (
                "type User { name: String }\nval User.displayName: String get() = 42",
                "cannot assign a value of type Number to a location of type String",
            ),
            (
                "type Counter { var value: Number }\nvar Counter.double: Number\n    get() = self.value * 2\n    set(value) { self.value = \"wrong\" }",
                "cannot assign a value of type String to a location of type Number",
            ),
            (
                "type User {}\nval User.name: String get() = \"one\"\nval User.name: String get() = \"two\"",
                "extension property `name` is already declared for receiver `User`",
            ),
            (
                "type User {}\nvar User.name: String get() = \"name\"",
                "a var extension property requires a setter",
            ),
            (
                "type User {}\nval User.name: String\n    get() = \"name\"\n    set(value) {}",
                "a val extension property cannot have a setter",
            ),
        ] {
            assert_compile_error(source, message);
        }
    }

    #[test]
    fn rejects_immutable_type_field_assignment() {
        assert_compile_error(
            "type User { name: String }\nval user = User { name: \"Lynx\" }\nuser.name = \"Other\"",
            "cannot assign to immutable field `User.name`",
        );
    }

    #[test]
    fn rejects_invalid_type_literal_fields() {
        for (source, message) in [
            (
                "type User { name: String }\nval user = User {}",
                "missing field `name`",
            ),
            (
                "type User { name: String }\nval user = User { name: \"Lynx\", age: 3 }",
                "type `User` has no field `age`",
            ),
            (
                "type User { name: String }\nval user = User { name: \"Lynx\", name: \"Other\" }",
                "field `name` is passed more than once",
            ),
            (
                "type User { name: String }\nval user = User { name: 42 }",
                "cannot assign a value of type Number to a location of type String",
            ),
        ] {
            assert_compile_error(source, message);
        }
    }

    #[test]
    fn rejects_invalid_generic_type_literal() {
        assert_compile_error(
            "type Box<T> { value: T }\nval box: Box<String> = Box { value: 42 }",
            "cannot assign a value of type Number to a location of type String",
        );
    }

    #[test]
    fn validates_type_declarations() {
        for (source, message) in [
            (
                "type User { name: String, name: String }",
                "field `name` is already declared",
            ),
            (
                "type Box<T, T> { value: T }",
                "type parameter `T` is already declared",
            ),
            (
                "type User { age: Number = \"wrong\" }",
                "cannot assign a value of type String to a location of type Number",
            ),
            (
                "if true { type User { name: String } }",
                "types can only be declared at the top level",
            ),
        ] {
            assert_compile_error(source, message);
        }
    }

    #[test]
    fn generates_extend_type_initializer_and_methods() {
        assert_transpiles(
            "type User {\n    name: String\n    var age: Number = 0\n}\nextend type User {\n    init(name: String, age: Number) {\n        self.name = name\n        self.age = age\n    }\n    fun describe(): String = self.name + \": \" + toString(self.age)\n    static fun someMethod(): String = \"static\"\n}\nval user = User(name = \"Lynx\", age = 3)\nuser.age = 4\nprintln(user.describe())\nprintln(User.someMethod())",
            "class User {\n    constructor(name, age) {\n        this.age = 0;\n        this.name = name;\n        this.age = age;\n    }\n    describe() {\n        return this.name + \": \" + String(this.age);\n    }\n    static someMethod() {\n        return \"static\";\n    }\n}\nconst user = new User(\"Lynx\", 3);\nuser.age = 4;\nconsole.log(user.describe());\nconsole.log(User.someMethod());\n",
        );
    }

    #[test]
    fn supports_generic_extend_type_and_static_constructor() {
        assert_transpiles(
            "type Box<T> {\n    value: T\n}\nextend type Box<T> {\n    init(value: T) {\n        self.value = value\n    }\n    fun get(): T = self.value\n    static fun of(value: T): Box<T> = Box(value = value)\n}\nval box = Box.of(value = 42)\nval value: Number = box.get()",
            "class Box {\n    constructor(value) {\n        this.value = value;\n    }\n    get() {\n        return this.value;\n    }\n    static of(value) {\n        return new Box(value);\n    }\n}\nconst box = Box.of(42);\nconst value = box.get();\n",
        );
    }

    #[test]
    fn supports_bounded_generic_extend_type() {
        assert_generated_contains(
            "contract Contract1 {}\ntype Implementation\nextend type Implementation : Contract1 {}\ntype SomeType<T: Contract1> { someValue: T }\nextend type SomeType<T: Contract1> {\n    fun get(): T = self.someValue\n    static fun of(value: T): SomeType<T> = SomeType { someValue: value }\n}\nval value = SomeType.of(Implementation {})",
            "const value = SomeType.of(new Implementation());",
        );
        assert_compile_error(
            "contract Contract1 {}\ntype SomeType<T: Contract1> { value: T }\nextend type SomeType<T> {}",
            "type parameters must match the declaration of `SomeType`",
        );
    }

    #[test]
    fn allows_constructor_calls_for_fieldless_extended_types_without_init() {
        assert_transpiles(
            "type Db\nextend type Db {\n    fun exec() {}\n}\nval db = Db()",
            "class Db {\n    constructor() {\n    }\n    exec() {\n    }\n}\nconst db = new Db();\n",
        );
        assert_generated_contains(
            "type Marker<T>\nextend type Marker<T> {}\nval marker: Marker<Number> = Marker()",
            "const marker = new Marker();",
        );
    }

    #[test]
    fn rejects_invalid_constructor_calls_without_init() {
        assert_compile_error(
            "type Db\nval db = Db()",
            "type `Db` has no initializer; use a type literal",
        );
        assert_compile_error(
            "type User { name: String }\nextend type User {}\nval user = User()",
            "type `User` has no initializer; use a type literal",
        );
        assert_compile_error(
            "type Db\nextend type Db {}\nval db = Db(1)",
            "too many arguments in call to `Db`",
        );
    }

    #[test]
    fn rejects_type_literal_when_initializer_is_declared() {
        assert_compile_error(
            "type User { name: String }\nextend type User {\n    init(name: String) { self.name = name }\n}\nval user = User { name: \"Lynx\" }",
            "type `User` with an initializer must be constructed with `User(...)`",
        );
    }

    #[test]
    fn validates_extend_type_declarations_and_calls() {
        for (source, message) in [
            ("extend type Missing {}", "unknown type `Missing`"),
            (
                "type User { name: String }\nextend type User {\n    fun name(): String = self.name\n    fun name(): String = self.name\n}",
                "method `name` is already declared for type `User`",
            ),
            (
                "type User { name: String }\nextend type User {\n    static fun invalid(): String = self\n}",
                "unknown variable `self`",
            ),
            (
                "type User { name: String }\nval user = User { name: \"Lynx\" }\nuser.missing()",
                "type `User` has no method `missing`",
            ),
        ] {
            assert_compile_error(source, message);
        }
    }

    #[test]
    fn generates_contract_default_methods_with_inheritance() {
        assert_transpiles(
            "contract Named {\n    name: String\n    fun describe(): String = \"named \" + self.name\n}\ncontract Serializable : Named {\n    fun serialize(): String = self.describe()\n}\ntype User {\n    name: String\n}\nextend type User : Serializable {}\nval user = User { name: \"Lynx\" }\nfun render(value: Named): String = value.describe()\nprintln(render(user))\nprintln(user.serialize())",
            "class User {\n    constructor(name) {\n        this.name = name;\n    }\n    describe() {\n        return \"named \" + this.name;\n    }\n    serialize() {\n        return this.describe();\n    }\n}\nconst user = new User(\"Lynx\");\nfunction render(value) {\n    return value.describe();\n}\nconsole.log(render(user));\nconsole.log(user.serialize());\n",
        );
    }

    #[test]
    fn supports_generic_contracts() {
        assert_transpiles(
            "contract Boxed<T> {\n    value: T\n    fun get(): T = self.value\n}\ntype Box<T> {\n    value: T\n}\nextend type Box<T> : Boxed<T> {}\nval box = Box { value: 42 }\nfun read(value: Boxed<Number>): Number = value.get()\nprintln(toString(read(box)))",
            "class Box {\n    constructor(value) {\n        this.value = value;\n    }\n    get() {\n        return this.value;\n    }\n}\nconst box = new Box(42);\nfunction read(value) {\n    return value.get();\n}\nconsole.log(String(read(box)));\n",
        );
    }

    #[test]
    fn supports_inherited_and_generic_contract_constraints() {
        assert_generated_contains(
            "contract Base {}\ncontract Derived : Base {}\ntype Implementation\nextend type Implementation : Derived {}\ntype SomeType<T: Base> { value: T }\nval value = SomeType { value: Implementation {} }",
            "const value = new SomeType(new Implementation());",
        );
        assert_generated_contains(
            "contract Contract1 {}\ncontract Container<T: Contract1> { value: T }\ntype Implementation\nextend type Implementation : Contract1 {}\ntype SomeType<T: Contract1> { value: T }\nextend type SomeType<T: Contract1> : Container<T> {}\nfun read(value: Container<Implementation>): Implementation = value.value\nval result = read(SomeType { value: Implementation {} })",
            "const result = read(new SomeType(new Implementation()));",
        );
        assert_compile_error(
            "contract Contract1 {}\ncontract Container<T: Contract1> { value: T }\nfun invalid(value: Container<Number>) {}",
            "generic argument `Number` does not satisfy constraint `Contract1` for type parameter `T` of contract `Container`",
        );
    }

    #[test]
    fn supports_constraints_referencing_type_parameters() {
        assert_generated_contains(
            "contract Comparable<T> {}\ntype Implementation\nextend type Implementation : Comparable<Implementation> {}\ntype SomeType<T: Comparable<T>> { value: T }\nval value = SomeType { value: Implementation {} }",
            "const value = new SomeType(new Implementation());",
        );
        assert_generated_contains(
            "contract Container<T> { value: T }\ntype NumberContainer { value: Number }\nextend type NumberContainer : Container<Number> {}\ntype Pair<T: Container<U>, U> { container: T }\nval value: Pair<NumberContainer, Number> = Pair { container: NumberContainer { value: 1 } }",
            "const value = new Pair(new NumberContainer(1));",
        );
    }

    #[test]
    fn concrete_method_overrides_contract_default() {
        assert_generated_contains(
            "contract Named {\n    fun describe(): String = \"default\"\n}\ntype User {}\nextend type User : Named {\n    fun describe(): String = \"custom\"\n}\nval user = User {}\nprintln(user.describe())",
            "describe() {\n        return \"custom\";",
        );
    }

    #[test]
    fn rejects_missing_contract_members() {
        for (source, message) in [
            (
                "contract Named { fun describe(): String }\ntype User {}\nextend type User : Named {}",
                "type `User` does not implement method `describe` required by contract `Named`",
            ),
            (
                "contract Named { name: String }\ntype User {}\nextend type User : Named {}",
                "type `User` does not provide property `name` required by contract `Named`",
            ),
            (
                "contract Named { fun describe(): String }\ntype User {}\nextend type User : Named {\n    fun describe(): Number = 42\n}",
                "method `describe` of type `User` has an incompatible contract signature",
            ),
        ] {
            assert_compile_error(source, message);
        }
    }

    #[test]
    fn rejects_conflicting_contract_default_methods() {
        assert_compile_error(
            "contract First { fun value(): Number = 1 }\ncontract Second { fun value(): Number = 2 }\ntype Empty\nextend type Empty : First, Second {}",
            "conflicting default implementations of method `value` for type `Empty`",
        );
    }

    #[test]
    fn rejects_cyclic_contract_inheritance() {
        assert_compile_error(
            "contract First : Second {}\ncontract Second : First {}",
            "cyclic contract inheritance involving",
        );
    }

    #[test]
    fn generates_enum_variant_classes_and_unit_singleton() {
        assert_transpiles(
            "enum Result {\n    Ok(Number),\n    Err(String),\n    Empty,\n}",
            "class Result$Ok {\n    constructor(_0) {\n        this.$tag = 0;\n        this._0 = _0;\n    }\n}\n\nclass Result$Err {\n    constructor(_0) {\n        this.$tag = 1;\n        this._0 = _0;\n    }\n}\n\nconst Result$Empty = Object.freeze({ $tag: 2 });\n\n",
        );
    }

    #[test]
    fn generates_struct_enum_variant() {
        assert_transpiles(
            "enum Message {\n    Move { x: Number, y: Number },\n}\nval move = Message.Move(y = 20, x = 10)",
            "class Message$Move {\n    constructor(x, y) {\n        this.$tag = 0;\n        this.x = x;\n        this.y = y;\n    }\n}\n\nconst move = new Message$Move(10, 20);\n",
        );
    }

    #[test]
    fn generates_match_with_variant_bindings() {
        assert_generated_contains(
            "enum Message {\n    Quit,\n    Write(String),\n}\nfun render(message: Message): String {\n    return match message {\n        Message.Quit -> \"quit\",\n        Message.Write(text) -> text,\n    }\n}",
            "switch ($match_6_12.$tag) {\n        case 0: {\n            return \"quit\";\n        }\n        case 1: {\n            const text = $match_6_12._0;\n            return text;",
        );
    }

    #[test]
    fn supports_generic_enum_construction_and_match() {
        assert_transpiles(
            "enum Either<L, R> {\n    Left(L),\n    Right(R),\n}\nfun describe(value: Either<Number, String>): String {\n    return match value {\n        Either.Left(number) -> toString(number),\n        Either.Right(text) -> text,\n    }\n}\nval value: Either<Number, String> = Either.Left(42)\nval text = describe(value)",
            "class Either$Left {\n    constructor(_0) {\n        this.$tag = 0;\n        this._0 = _0;\n    }\n}\n\nclass Either$Right {\n    constructor(_0) {\n        this.$tag = 1;\n        this._0 = _0;\n    }\n}\n\nfunction describe(value) {\n    return (() => {\n    const $match_6_12 = value;\n    switch ($match_6_12.$tag) {\n        case 0: {\n            const number = $match_6_12._0;\n            return String(number);\n        }\n        case 1: {\n            const text = $match_6_12._0;\n            return text;\n        }\n    }\n})();\n}\nconst value = new Either$Left(42);\nconst text = describe(value);\n",
        );
    }

    #[test]
    fn supports_bounded_generic_enums() {
        assert_generated_contains(
            "contract Contract1 {}\ntype Implementation\nextend type Implementation : Contract1 {}\nenum Container<T: Contract1> { Value(T) }\nval value: Container<Implementation> = Container.Value(Implementation {})",
            "const value = new Container$Value(new Implementation());",
        );
        assert_compile_error(
            "contract Contract1 {}\nenum Container<T: Contract1> { Value(T) }\nval value = Container.Value(42)",
            "generic argument `Number` does not satisfy constraint `Contract1` for type parameter `T` of enum `Container`",
        );
    }

    #[test]
    fn supports_wildcard_match() {
        assert_generated_contains(
            "enum Message {\n    Quit,\n    Write(String),\n}\nval message = Message.Quit\nval text = match message {\n    Message.Write(text) -> text,\n    _ -> \"other\",\n}",
            "default: {\n            return \"other\";",
        );
    }

    #[test]
    fn rejects_non_exhaustive_match() {
        assert_compile_error(
            "enum Message {\n    Quit,\n    Write(String),\n}\nval message = Message.Quit\nval text = match message {\n    Message.Quit -> \"quit\",\n}",
            "match on `Message` is not exhaustive",
        );
    }

    #[test]
    fn rejects_pattern_from_another_enum() {
        assert_compile_error(
            "enum First { One }\nenum Second { Two }\nval value = First.One\nval result = match value {\n    Second.Two -> 1,\n    _ -> 0,\n}",
            "pattern belongs to enum `Second`, expected `First`",
        );
    }

    #[test]
    fn rejects_unknown_enum_variant() {
        assert_compile_error(
            "enum Message { Quit }\nval message = Message.Missing",
            "enum `Message` has no variant `Missing`",
        );
    }

    #[test]
    fn rejects_missing_struct_variant_field() {
        assert_compile_error(
            "enum Message {\n    Move { x: Number, y: Number },\n}\nval move = Message.Move(x = 1)",
            "missing field `y`",
        );
    }

    #[test]
    fn rejects_incomplete_struct_pattern() {
        assert_compile_error(
            "enum Message {\n    Move { x: Number, y: Number },\n}\nval move = Message.Move(x = 1, y = 2)\nval result = match move {\n    Message.Move { x } -> x,\n}",
            "field `y` is missing from pattern",
        );
    }

    #[test]
    fn rejects_wrong_enum_payload_type() {
        assert_compile_error(
            "enum Message {\n    Write(String),\n}\nval message = Message.Write(42)",
            "cannot assign a value of type Number to a location of type String",
        );
    }

    #[test]
    fn rejects_duplicate_enum_variants() {
        assert_compile_error(
            "enum Message {\n    Quit,\n    Quit,\n}",
            "variant `Quit` is already declared",
        );
    }

    #[test]
    fn requires_wildcard_for_value_match() {
        assert_compile_error(
            "val value = 1\nval result = match value {\n    1 -> 0,\n}",
            "match with value patterns requires a wildcard arm",
        );
    }

    #[test]
    fn supports_number_and_string_value_patterns() {
        assert_transpiles(
            "fun describe(value: Number): String {\n    return match value {\n        0 -> \"zero\",\n        -260 -> \"negative\",\n        _ -> \"other\",\n    }\n}\nfun word(value: String): String {\n    return match value {\n        \"one\" -> \"1\",\n        _ -> \"other\",\n    }\n}\nval number = describe(-260)\nval text = word(\"one\")",
            "function describe(value) {\n    return (() => {\n    const $match_2_12 = value;\n    if ($match_2_12 === 0) {\n        return \"zero\";\n    }\n    else if ($match_2_12 === -260) {\n        return \"negative\";\n    }\n    else {\n        return \"other\";\n    }\n})();\n}\nfunction word(value) {\n    return (() => {\n    const $match_9_12 = value;\n    if ($match_9_12 === \"one\") {\n        return \"1\";\n    }\n    else {\n        return \"other\";\n    }\n})();\n}\nconst number = describe(-260);\nconst text = word(\"one\");\n",
        );
    }

    #[test]
    fn supports_expression_value_patterns() {
        assert_generated_contains(
            "type Encodings { raw: Number = 0 }\nval encodings = Encodings {}\nfun isRaw(value: Number): Boolean {\n    return match value {\n        encodings.raw -> true,\n        _ -> false,\n    }\n}",
            "if ($match_4_12 === encodings.raw)",
        );
    }

    #[test]
    fn supports_boolean_and_null_value_patterns() {
        assert_generated_contains(
            "fun describe(value: Boolean?): String {\n    return match value {\n        true -> \"yes\",\n        false -> \"no\",\n        null -> \"missing\",\n        _ -> \"other\",\n    }\n}",
            "else if ($match_2_12 === null)",
        );
    }

    #[test]
    fn rejects_incompatible_value_pattern() {
        assert_compile_error(
            "val value = 1\nval result = match value {\n    \"one\" -> 1,\n    _ -> 0,\n}",
            "cannot assign a value of type String to a location of type Number",
        );
    }

    #[test]
    fn match_bindings_are_scoped_to_their_arm() {
        assert_compile_error(
            "enum Message {\n    Write(String),\n}\nval message = Message.Write(\"hello\")\nval result = match message {\n    Message.Write(text) -> text,\n}\nprintln(text)",
            "unknown variable `text`",
        );
    }

    #[test]
    fn generates_raise_and_erases_checked_propagation_operator() {
        assert_transpiles(
            "enum IoError { NotFound }\nfun fail(): String throws { IoError } {\n    raise IoError.NotFound\n}\nfun load(): String throws { IoError } {\n    return fail()?\n}",
            "const IoError$NotFound = Object.freeze({ $tag: 0 });\n\nfunction fail() {\n    throw IoError$NotFound;\n}\nfunction load() {\n    return fail();\n}\n",
        );
    }

    #[test]
    fn generates_try_catch_for_enum_variant() {
        assert_generated_contains(
            "enum ParseError { InvalidNumber(String) }\nfun parse(): Number throws { ParseError } {\n    raise ParseError.InvalidNumber(\"x\")\n}\ntry {\n    val value = parse()\n    println(toString(value))\n} catch (error: ParseError.InvalidNumber(text)) {\n    println(text)\n}",
            "if ($error instanceof ParseError$InvalidNumber) {\n        const error = $error;\n        const text = $error._0;\n        console.log(text);",
        );
    }

    #[test]
    fn generates_error_context_wrapper() {
        let source = "enum ParseError { InvalidNumber(String) }\nfun parse(): Number throws { ParseError } {\n    raise ParseError.InvalidNumber(\"x\")\n}\nfun load(): Number throws { ParseError } {\n    return parse().error(\"loading\")?\n}";
        assert_generated_contains(source, "function $withError(action, message)");
        assert_generated_contains(source, "$withError(() => parse(), \"loading\")");
    }

    #[test]
    fn infers_throws_for_lambda_and_functional_type() {
        assert_transpiles(
            "enum ParseError { InvalidNumber(String) }\nfun parse(text: String): Number throws { ParseError } {\n    raise ParseError.InvalidNumber(text)\n}\nval parser: (String) -> Number throws { ParseError } = { text: String -> parse(text)? }",
            "class ParseError$InvalidNumber {\n    constructor(_0) {\n        this.$tag = 0;\n        this._0 = _0;\n    }\n}\n\nfunction parse(text) {\n    throw new ParseError$InvalidNumber(text);\n}\nconst parser = (text) => parse(text);\n",
        );
    }

    #[test]
    fn rejects_invalid_error_declarations_and_propagation() {
        for (source, message) in [
            (
                "fun fail(): Number throws { Number } = 1",
                "throws requires an enum type, found Number",
            ),
            (
                "enum IoError { NotFound }\nfun fail(): String {\n    raise IoError.NotFound\n}",
                "error type `IoError` is not declared in throws",
            ),
            (
                "fun fail(): String {\n    raise 42\n}",
                "raise requires an enum error, found Number",
            ),
            (
                "enum IoError { NotFound }\nfun fail(): String throws { IoError } {\n    raise IoError.NotFound\n}\nfun load(): String {\n    return fail()\n}",
                "errors from this call must be propagated with `?` or handled with try/catch",
            ),
            (
                "enum IoError { NotFound }\nfun fail(): String throws { IoError } {\n    raise IoError.NotFound\n}\nfun load(): String {\n    return fail()?\n}",
                "error type `IoError` is not declared in throws",
            ),
        ] {
            assert_compile_error(source, message);
        }
    }

    #[test]
    fn requires_exhaustive_error_catches() {
        assert_compile_error(
            "enum IoError { NotFound, PermissionDenied }\nfun fail(): String throws { IoError } {\n    raise IoError.NotFound\n}\ntry {\n    val text = fail()\n} catch (error: IoError.NotFound) {\n    println(\"missing\")\n}",
            "error type `IoError` is not declared in throws",
        );
    }

    #[test]
    fn accepts_exhaustive_variant_catches() {
        assert_generated_contains(
            "enum IoError { NotFound, PermissionDenied }\nfun fail(): String throws { IoError } {\n    raise IoError.NotFound\n}\ntry {\n    val text = fail()\n} catch (error: IoError.NotFound) {\n    println(\"missing\")\n} catch (error: IoError.PermissionDenied) {\n    println(\"denied\")\n}",
            "else if ($error === IoError$PermissionDenied || $error.rootCause === IoError$PermissionDenied)",
        );
    }

    #[test]
    fn narrows_nullable_val_inside_if() {
        assert_generated_contains(
            "fun first(numbers: Array<Number>): Number {\n    val value = numbers[0]\n    if value != null {\n        return value\n    }\n    return 0\n}",
            "if (value !== null) {\n        return value;",
        );
    }

    #[test]
    fn narrows_nullable_parameter_after_early_return() {
        assert_generated_contains(
            "fun length(value: String?): Number {\n    if value == null {\n        return 0\n    }\n    return value.length\n}",
            "return value.length;",
        );
    }

    #[test]
    fn narrows_nullable_value_in_logical_operands() {
        assert_generated_contains(
            "fun notEmpty(value: String?): Boolean {\n    return value != null && value.length > 0\n}\nfun length(value: String?): Number {\n    if value == null || value.length == 0 {\n        return 0\n    }\n    return value.length\n}",
            "value !== null && value.length > 0",
        );
    }

    #[test]
    fn narrows_nullable_value_in_loop_body() {
        assert_generated_contains(
            "fun length(value: String?): Number {\n    for value != null {\n        return value.length\n    }\n    return 0\n}",
            "return value.length;",
        );
    }

    #[test]
    fn does_not_narrow_nullable_value_after_if() {
        assert_compile_error(
            "fun length(value: String?): Number {\n    if value != null {\n    }\n    return value.length\n}",
            "type `String?` has no property `length`",
        );
    }

    #[test]
    fn does_not_narrow_mutable_var() {
        assert_compile_error(
            "fun length(value: String?): Number {\n    var copy = value\n    if copy != null {\n        return copy.length\n    }\n    return 0\n}",
            "type `String?` has no property `length`",
        );
    }

    #[test]
    fn narrows_unknown_with_is() {
        assert_generated_contains(
            "fun describe(value: Unknown): String {\n    if value is String {\n        return value\n    }\n    return \"not a string\"\n}",
            "if (typeof (value) === \"string\") {\n        return value;",
        );
    }

    #[test]
    fn narrows_any_with_is() {
        assert_generated_contains(
            "fun number(value: Any): Number {\n    if value is Number {\n        return value\n    }\n    return 0\n}",
            "typeof (value) === \"number\"",
        );
    }

    #[test]
    fn narrows_with_negated_is() {
        assert_generated_contains(
            "fun describe(value: Unknown): String {\n    if value !is String {\n        return \"not a string\"\n    }\n    return value\n}",
            "if (!(typeof (value) === \"string\"))",
        );
    }

    #[test]
    fn narrows_unknown_to_array_and_named_type() {
        assert_generated_contains(
            "type User { name: String }\nfun length(value: Unknown): Number {\n    if value is Array {\n        return value.length\n    }\n    return 0\n}\nfun name(value: Unknown): String {\n    if value is User {\n        return value.name\n    }\n    return \"unknown\"\n}",
            "Array.isArray(value)",
        );
        assert_generated_contains(
            "type User { name: String }\nfun name(value: Unknown): String {\n    if value is User {\n        return value.name\n    }\n    return \"unknown\"\n}",
            "value instanceof User",
        );
    }

    #[test]
    fn does_not_narrow_negative_is_branch_without_flow_proof() {
        assert_compile_error(
            "fun describe(value: Unknown): String {\n    if value is String {\n    }\n    return value\n}",
            "cannot assign a value of type Unknown to a location of type String",
        );
    }

    #[test]
    fn compiles_linked_es_modules() {
        let project = compile_project(&[
            (
                "app/main/Main.lynx",
                "package app.main\nimport app.user as user\nimport app.user.{toModel, displayName}\nval dto = user.UserDto(uid = \"1\", login = \"Lynx\")\nprintln(dto.toModel().login)\nprintln(dto.displayName)",
            ),
            (
                "app/user/Model.lynx",
                "package app.user\npublic type UserModel { uid: String, login: String }",
            ),
            (
                "app/user/Dto.lynx",
                "package app.user\npublic type UserDto { uid: String, login: String }\nextend type UserDto {\n    init(uid: String, login: String) {\n        self.uid = uid\n        self.login = login\n    }\n}\npublic fun UserDto.toModel(): UserModel = UserModel { uid: self.uid, login: self.login }\npublic val UserDto.displayName: String get() = \"User: \" + self.login",
            ),
        ])
        .unwrap();
        let main = project_module(&project, "app/main/Main.js");
        assert!(main.contains("from \"../user/Dto.js\""));
        assert!(main.contains("new app$user$UserDto(\"1\", \"Lynx\")"));
        let dto = project_module(&project, "app/user/Dto.js");
        assert!(dto.contains("import { app$user$UserModel } from \"./Model.js\";"));
        assert!(dto.contains("export class app$user$UserDto"));
        assert!(dto.contains("export function toModel$"));
        assert!(dto.contains("export function displayName$"));
    }

    #[test]
    fn rejects_import_of_private_declaration() {
        let error = compile_project(&[
            (
                "app/main/Main.lynx",
                "package app.main\nimport app.user.UserDto\nval user = UserDto {}",
            ),
            (
                "app/user/Dto.lynx",
                "package app.user\nprivate type UserDto",
            ),
        ])
        .unwrap_err();
        assert!(error.contains("no public declaration `UserDto` in package `app.user`"));
    }

    #[test]
    fn reports_errors_in_their_source_module() {
        let error = compile_project(&[
            (
                "app/main/Main.lynx",
                "package app.main\nimport app.user.User\nval user = User {}",
            ),
            (
                "app/user/User.lynx",
                "package app.user\npublic type User { value: Number = \"wrong\" }",
            ),
        ])
        .unwrap_err();
        assert!(error.contains("app/user/User.lynx:"));
    }

    #[test]
    fn rejects_cyclic_imports() {
        let error = compile_project(&[
            (
                "app/main/Main.lynx",
                "package app.main\nimport app.user.User\npublic fun start() {}\nval user = User {}",
            ),
            (
                "app/user/User.lynx",
                "package app.user\nimport app.main.start\npublic type User\nfun run() { start() }",
            ),
        ])
        .unwrap_err();
        assert!(error.contains("cyclic imports"));
    }

    #[test]
    fn erases_generic_method_type_parameters_in_javascript() {
        assert_transpiles(
            "type Box<T> { value: T }\nextend type Box<T> {\n    static fun <R> of(value: R): Box<R> = Box { value: value }\n    fun <R> map(value: R): Box<R> = Box { value: value }\n}\nval mapped = Box.of(1).map(\"text\")",
            "class Box {\n    constructor(value) {\n        this.value = value;\n    }\n    static of(value) {\n        return new Box(value);\n    }\n    map(value) {\n        return new Box(value);\n    }\n}\nconst mapped = Box.of(1).map(\"text\");\n",
        );
    }

    #[test]
    fn erases_generic_extension_type_parameters_in_javascript() {
        assert_transpiles(
            "type Box<T> { value: T }\nfun <T> Box<T>.get(): T = self.value\nval value = Box { value: 42 }.get()",
            "class Box {\n    constructor(value) {\n        this.value = value;\n    }\n}\nfunction get$2_1(self) {\n    return self.value;\n}\nconst value = get$2_1(new Box(42));\n",
        );
    }

    #[test]
    fn generates_nested_generic_extension_and_static_calls() {
        assert_transpiles(
            "type Box<T> { value: T }\nextend type Box<T> {\n    static fun <R> of(value: R): Box<R> = Box { value: value }\n}\nfun <T> Box<T>.get(): T = self.value\nval result = Box.of(42).get()",
            "class Box {\n    constructor(value) {\n        this.value = value;\n    }\n    static of(value) {\n        return new Box(value);\n    }\n}\nfunction get$5_1(self) {\n    return self.value;\n}\nconst result = get$5_1(Box.of(42));\n",
        );
    }

    #[test]
    fn erases_generic_lambda_type_parameters_in_javascript() {
        assert_transpiles(
            "val identity: <T>(T) -> T = { <T> value: T -> value }\nval number = identity(42)\nval text = identity(\"text\")",
            "const identity = (value) => value;\nconst number = identity(42);\nconst text = identity(\"text\");\n",
        );
    }

    #[test]
    fn supports_generic_lambda_with_multiple_call_types() {
        let source = "val identity = { <T> value: T -> value }\nval number: Number = identity(42)\nval text: String = identity(\"Lynx\")";
        assert_generated_contains(source, "const number = identity(42);");
        assert_generated_contains(source, "const text = identity(\"Lynx\");");
    }

    #[test]
    fn supports_generic_lambda_with_two_type_parameters() {
        let source = "val apply = { <T, R> value: T, transform: (T) -> R -> transform(value) }\nval number: Number = apply(41, { value: Number -> value + 1 })\nval text: String = apply(\"Lynx\", { value: String -> value + \"!\" })\nprintln(toString(apply(41, { value: Number -> value + 1 })))";
        assert_generated_contains(source, "const number = apply(41, (value) => value + 1);");
        assert_generated_contains(
            source,
            "console.log(String(apply(41, (value) => value + 1)));",
        );
        assert_generated_contains(
            source,
            "const text = apply(\"Lynx\", (value) => value + \"!\");",
        );
    }

    #[test]
    fn supports_generic_function_types_and_monomorphic_instantiation() {
        let source = "fun applyGeneric(action: <T>(T) -> T, value: Number): Number = action(value)\nfun applyNumber(action: (Number) -> Number, value: Number): Number = action(value)\nval identity = { <T> value: T -> value }\nval first: Number = applyGeneric(identity, 42)\nval second: Number = applyNumber(identity, 41)\nval aliased: <R>(R) -> R = identity\nval third: Number = aliased(1)";
        assert_generated_contains(source, "const first = applyGeneric(identity, 42);");
        assert_generated_contains(source, "const second = applyNumber(identity, 41);");
        assert_generated_contains(source, "const third = aliased(1);");
    }

    #[test]
    fn supports_nested_generic_lambdas_and_expected_result() {
        let source = "val factory = { <T> -> { value: T -> value } }\nval identity: (Number) -> Number = factory()\nval result: Number = identity(42)\nval outer = { <T> value: T -> { <R> other: R -> value } }\nval numberFactory = outer(42)\nval textFactory = outer(\"text\")\nval number: Number = numberFactory(0)\nval text: String = textFactory(\"\")";
        assert_generated_contains(source, "const identity = factory();");
        assert_generated_contains(source, "const number = numberFactory(0);");
        assert_generated_contains(source, "const text = textFactory(\"\");");
    }

    #[test]
    fn supports_generic_lambda_inside_generic_method() {
        let source = "type Box<T> { value: T }\nextend type Box<T> {\n    fun <R> map(transform: (T) -> R): Box<R> {\n        val apply = { <X> value: X, action: (X) -> R -> action(value) }\n        return Box { value: apply(self.value, transform) }\n    }\n}\nval mapped: Box<String> = Box { value: 42 }.map({ value: Number -> toString(value) })";
        assert_generated_contains(source, "const apply = (value, action) => action(value);");
        assert_generated_contains(source, "return new Box(apply(this.value, transform));");
    }

    #[test]
    fn validates_generic_lambda_constraints_and_signatures() {
        assert_generated_contains(
            "contract Named {}\ntype Implementation\nextend type Implementation : Named {}\nval identity = { <T: Named> value: T -> value }\nval result: Implementation = identity(Implementation {})",
            "const result = identity(new Implementation());",
        );
        assert_compile_error(
            "contract Named {}\nval identity = { <T: Named> value: T -> value }\nval result = identity(1)",
            "generic argument `Number` does not satisfy constraint `Named` for type parameter `T` of function value `identity`",
        );
        assert_compile_error(
            "val identity: <T>(T) -> T = { <T> value: T -> value }\nval invalid: <R>(R) -> Number = identity",
            "cannot assign a value of type <T>(T) -> T to a location of type <R>(R) -> Number",
        );
        assert_compile_error(
            "val numberIdentity: (Number) -> Number = { value: Number -> value }\nval invalid: <T>(T) -> T = numberIdentity",
            "cannot assign a value of type (Number) -> Number to a location of type <T>(T) -> T",
        );
    }

    #[test]
    fn rejects_invalid_generic_lambda_calls() {
        assert_compile_error(
            "val identity = { <T> value: T -> value }\nval result = identity(value = 1)",
            "named arguments are not supported for function values",
        );
        assert_compile_error(
            "val factory = { <T> -> { value: T -> value } }\nval identity = factory()",
            "cannot infer generic argument `T`",
        );
    }

    #[test]
    fn supports_generic_extension_function_inference() {
        let source = "type Box<T> { value: T }\nfun <T, R> Box<T>.map(transform: (T) -> R): Box<R> = Box { value: transform(self.value) }\nfun <T, R> Box<T>.empty(): R? = null\nval box = Box { value: 42 }\nval mapped: Box<String> = box.map({ value: Number -> toString(value) })\nval empty: String? = box.empty()";
        assert_generated_contains(
            source,
            "const mapped = map$2_1(box, (value) => String(value));",
        );
        assert_generated_contains(source, "const empty = empty$3_1(box);");
    }

    #[test]
    fn supports_generic_extension_on_builtin_and_nullable_receivers() {
        let source = "fun <T> Array<T>.first(): T? = self[0]\nfun <T> T?.orDefault(fallback: T): T {\n    if self == null {\n        return fallback\n    }\n    return self\n}\nval first: Number? = [1, 2].first()\nval present: String = \"present\".orDefault(\"default\")\nval missing: String? = null\nval fallback: String = missing.orDefault(\"default\")";
        assert_generated_contains(source, "const first = first$1_1([1, 2]);");
        assert_generated_contains(
            source,
            "const present = orDefault$2_1(\"present\", \"default\");",
        );
        assert_generated_contains(
            source,
            "const fallback = orDefault$2_1(missing, \"default\");",
        );
    }

    #[test]
    fn rejects_inconsistent_generic_extension_receiver() {
        assert_generated_contains(
            "type Pair<A, B> { first: A, second: B }\nfun <T> Pair<T, T>.same(): Boolean = self.first == self.second\nval result = Pair { first: 1, second: 1 }.same()",
            "const result = same$2_1(new Pair(1, 1));",
        );
        assert_compile_error(
            "type Pair<A, B> { first: A, second: B }\nfun <T> Pair<T, T>.same(): Boolean = self.first == self.second\nval result = Pair { first: 1, second: \"wrong\" }.same()",
            "has no method `same`",
        );
    }

    #[test]
    fn validates_generic_extension_constraints() {
        let source = "contract Named {}\ntype Implementation\nextend type Implementation : Named {}\nfun <T: Named> T.identity(): T = self\nval result: Implementation = Implementation {}.identity()";
        assert_generated_contains(source, "const result = identity$4_1(new Implementation());");
        assert_compile_error(
            "contract Named {}\nfun <T: Named> T.identity(): T = self\nval result = 1.identity()",
            "generic argument `Number` does not satisfy constraint `Named` for type parameter `T` of extension function `identity`",
        );
    }

    #[test]
    fn prefers_concrete_and_more_specific_generic_receivers() {
        let source = "type Box<T> { value: T }\nfun <T> Box<T>.describe(): String = \"generic\"\nfun Box<Number>.describe(): String = \"concrete\"\nval number = Box { value: 1 }.describe()\nval text = Box { value: \"text\" }.describe()";
        assert_generated_contains(source, "const number = describe$3_1(new Box(1));");
        assert_generated_contains(source, "const text = describe$2_1(new Box(\"text\"));");
        assert_generated_contains(
            "type Box<T> { value: T }\nfun <T> T.kind(): String = \"any\"\nfun <T> Box<T>.kind(): String = \"box\"\nval result = Box { value: 1 }.kind()",
            "const result = kind$3_1(new Box(1));",
        );
        assert_generated_contains(
            "contract Named {}\ntype User\nextend type User : Named {}\nfun Named.describe(): String = \"named\"\nfun <T> T.describe(): String = \"generic\"\nval result = User {}.describe()",
            "const result = describe$4_1(new User());",
        );
    }

    #[test]
    fn rejects_alpha_equivalent_generic_extensions() {
        assert_compile_error(
            "type Box<T> { value: T }\nfun <T> Box<T>.visit() {}\nfun <U> Box<U>.visit() {}",
            "extension function `visit` is already declared for receiver `Box<U>`",
        );
    }

    #[test]
    fn supports_generic_extension_across_modules() {
        let project = compile_project(&[
            (
                "app/main/Main.lynx",
                "package app.main\nimport app.model.Box\nimport app.model.map\nval mapped: Box<String> = Box { value: 42 }.map({ value: Number -> toString(value) })",
            ),
            (
                "app/model/Model.lynx",
                "package app.model\npublic type Box<T> { value: T }\npublic fun <T, R> Box<T>.map(transform: (T) -> R): Box<R> = Box { value: transform(self.value) }",
            ),
        ])
        .unwrap();
        let main = project_module(&project, "app/main/Main.js");
        assert!(main.contains("map$m"), "{main}");
        assert!(main.contains("../model/Model.js"), "{main}");
        assert!(main.contains("String(value)"));
    }

    #[test]
    fn supports_generic_instance_method_inference() {
        let source = "type Box<T> { value: T }\nextend type Box<T> {\n    fun <R> map(transform: (T) -> R): Box<R> = Box { value: transform(self.value) }\n    fun <R> empty(): R? = null\n}\nval box = Box { value: 42 }\nval mapped: Box<String> = box.map({ value: Number -> toString(value) })\nval empty: String? = box.empty()";
        assert_generated_contains(source, "box.map((value) => String(value))");
        assert_generated_contains(source, "const empty = box.empty();");
    }

    #[test]
    fn supports_generic_static_method_inference() {
        let source = "type Box<T> { value: T }\nextend type Box<T> {\n    static fun <R> of(value: R): Box<R> = Box { value: value }\n    static fun <R> empty(): R? = null\n}\nval box: Box<Number> = Box.of(42)\nval empty: String? = Box.empty()";
        assert_generated_contains(source, "const box = Box.of(42);");
        assert_generated_contains(source, "const empty = Box.empty();");
    }

    #[test]
    fn supports_generic_method_named_default_and_variadic_arguments() {
        let source = "type Box<T> { value: T }\nextend type Box<T> {\n    fun <R> withDefault(value: R, other: R = value): R = other\n    fun <R> named(first: R, second: R): R = second\n    fun <R> first(values: R...): R? = values[0]\n}\nval box = Box { value: 0 }\nval first: String = box.withDefault(\"first\")\nval second: String = box.named(second = \"second\", first = \"first\")\nval number: Number? = box.first(1, 2, 3)";
        assert_generated_contains(source, "withDefault(value, other = value)");
        assert_generated_contains(source, "box.named(\"first\", \"second\")");
        assert_generated_contains(source, "box.first(1, 2, 3)");
    }

    #[test]
    fn validates_generic_method_constraints_and_throws() {
        let source = "contract Named {}\ntype Implementation\nextend type Implementation : Named {}\nenum ContainerError<T> { Value(T) }\ntype Box<T> { value: T }\nextend type Box<T> {\n    fun <R: Named> identify(value: R): R = value\n    fun <R> fail(value: R): R throws { ContainerError<R> } {\n        raise ContainerError.Value(value)\n    }\n}\nval implementation: Implementation = Box { value: 1 }.identify(Implementation {})\nfun fail(): Number throws { ContainerError<Number> } {\n    return Box { value: 1 }.fail(1)?\n}";
        assert_generated_contains(source, ".identify(new Implementation())");
        assert_generated_contains(
            "contract Container<T> {}\ntype Implementation<T>\nextend type Implementation<T> : Container<T> {}\ntype Box<T> { value: T }\nextend type Box<T> { fun <R: Container<T>> identify(value: R): R = value }\nval result: Implementation<Number> = Box { value: 1 }.identify(Implementation {})",
            ".identify(new Implementation())",
        );
        assert_compile_error(
            "contract Named {}\ntype Box<T> { value: T }\nextend type Box<T> { fun <R: Named> identify(value: R): R = value }\nval result = Box { value: 1 }.identify(1)",
            "generic argument `Number` does not satisfy constraint `Named` for type parameter `R` of method `identify`",
        );
    }

    #[test]
    fn rejects_invalid_generic_method_inference() {
        for (source, message) in [
            (
                "type Box<T> { value: T }\nextend type Box<T> { fun <R> unknown(): Number = 1 }\nval result = Box { value: 1 }.unknown()",
                "cannot infer generic argument `R`",
            ),
            (
                "type Box<T> { value: T }\nextend type Box<T> { fun <R> same(left: R, right: R): R = left }\nval result = Box { value: 1 }.same(1, \"wrong\")",
                "cannot assign a value of type String to a location of type Number",
            ),
        ] {
            assert_compile_error(source, message);
        }
    }

    #[test]
    fn checks_generic_declaration_scopes() {
        let source = "contract Named {}\n\ntype Box<T> { value: T }\n\nextend type Box<T> {\n    fun <R> map(transform: (T) -> R): Box<R> = Box { value: transform(self.value) }\n    static fun <R: Named> identity(value: R): R = value\n}\n\nfun <T: Named, R> Box<T>.transform(transform: (T) -> R): Box<R> = Box { value: transform(self.value) }\n\nval identity: <T: Named>(T) -> T = { <T: Named> value: T -> value }";
        assert_generated_contains(source, "static identity(value)");
        assert_generated_contains(source, "function transform$");
        assert_generated_contains(source, "const identity = (value) => value;");
    }

    #[test]
    fn rejects_invalid_generic_declaration_scopes() {
        for (source, message) in [
            (
                "type Box<T> { value: T }\nextend type Box<T> { fun <R, R> identity(value: R): R = value }",
                "type parameter `R` is already declared",
            ),
            (
                "type Box<T> { value: T }\nextend type Box<T> { fun <T> identity(value: T): T = value }",
                "type parameter `T` is already declared",
            ),
            (
                "type Box<T> { value: T }\nfun <T, T> Box<T>.identity(value: T): T = value",
                "type parameter `T` is already declared",
            ),
            (
                "val identity = { <T, T> value: T -> value }",
                "type parameter `T` is already declared",
            ),
            (
                "type Box<T> { value: T }\nextend type Box<T> { fun <R> identity(value: R): R = { <R> inner: R -> inner } }",
                "type parameter `R` is already declared",
            ),
            (
                "type Box<T> { value: T }\nextend type Box<T> { fun <R: Missing> identity(value: R): R = value }",
                "unknown contract `Missing`",
            ),
            (
                "type Box<T> { value: T }\nfun <T: Missing> Box<T>.identity(value: T): T = value",
                "unknown contract `Missing`",
            ),
            (
                "val identity = { <T: Missing> value: T -> value }",
                "unknown contract `Missing`",
            ),
            (
                "val identity: <T: Missing>(T) -> T = { <T: Missing> value: T -> value }",
                "unknown contract `Missing`",
            ),
            (
                "type Box<T> { value: T }\nextend type Box<T> { fun <R: Number> identity(value: R): R = value }",
                "constraint for type parameter `R` must be a contract",
            ),
            (
                "type Box<T> { value: T }\nextend type Box<T> { fun <R> invalid(value: R): Box<Number, String> = Box { value: value } }",
                "wrong number of generic arguments for type `Box`",
            ),
        ] {
            assert_compile_error(source, message);
        }
    }

    #[test]
    fn rejects_unsupported_generic_functions_and_contract_methods() {
        assert_compile_error(
            "fun <T> identity(value: T): T = value",
            "generic functions are not supported yet",
        );
        assert_compile_error(
            "contract Factory { fun <T> create(value: T): T }",
            "generic contract methods are not supported yet",
        );
    }

    #[test]
    fn erases_all_compile_time_metadata_targets_without_changing_signatures() {
        let source = "metadata Marker targets[Type, TypeField, Contract, ContractMethod, ExtendType, ExtendTypeMethod, Initializer, Parameter, Method] { name: String = \"default\" }\n\
                      @Marker type User { @Marker value: String }\n\
                      @Marker contract Named { @Marker fun name(): String }\n\
                      @Marker extend type User {\n\
                          @Marker init(@Marker value: String, @Marker other: String) { self.value = value }\n\
                          @Marker fun name(@Marker prefix: String): String = prefix + self.value\n\
                      }\n\
                      @Marker fun run(@Marker value: String): String = value\n\
                      val user = User(\"Lynx\", \"unused\")\n\
                      println(user.name(\"user: \"))\n\
                      println(run(\"test\"))";
        assert_transpiles(
            source,
            concat!(
                "class User {\n",
                "    constructor(value, other) {\n",
                "        this.value = value;\n",
                "    }\n",
                "    name(prefix) {\n",
                "        return prefix + this.value;\n",
                "    }\n",
                "}\n",
                "function run(value) {\n",
                "    return value;\n",
                "}\n",
                "const user = new User(\"Lynx\", \"unused\");\n",
                "console.log(user.name(\"user: \"));\n",
                "console.log(run(\"test\"));\n",
            ),
        );
    }

    #[test]
    fn supports_multiple_metadata_schemas_on_one_declaration() {
        assert_transpiles(
            "metadata Route targets[Type] { path: String }\n\
             metadata Scope targets[Type] { value: String = \"singleton\" }\n\
             @Route(path = \"/users\") @Scope type User\n\
             val user = User {}",
            "class User {\n    constructor() {\n    }\n}\nconst user = new User();\n",
        );
    }

    #[test]
    fn does_not_emit_imports_for_compile_time_metadata() {
        let project = compile_project(&[
            (
                "app/main/Main.lynx",
                "package app.main\n\
                 import app.meta.Route\n\
                 import app.user.User\n\
                 @Route(path = \"/main\") type Main\n\
                 val user = User { name: \"Lynx\" }\n\
                 println(user.name)",
            ),
            (
                "app/user/User.lynx",
                "package app.user\n\
                 import app.meta.Route\n\
                 @Route(path = \"/type\") public type User {\n\
                     @Route(path = \"/field\") name: String\n\
                 }",
            ),
            (
                "app/meta/Metadata.lynx",
                "package app.meta\n\
                 public metadata Route targets[Type, TypeField] { path: String }",
            ),
        ])
        .unwrap();

        assert_eq!(
            project_module(&project, "app/main/Main.js"),
            concat!(
                "import { app$user$User } from \"../user/User.js\";\n",
                "export class app$main$Main {\n",
                "    constructor() {\n",
                "    }\n",
                "}\n",
                "const user = new app$user$User(\"Lynx\");\n",
                "console.log(user.name);\n",
            )
        );
        assert_eq!(
            project_module(&project, "app/user/User.js"),
            concat!(
                "export class app$user$User {\n",
                "    constructor(name) {\n",
                "        this.name = name;\n",
                "    }\n",
                "}\n",
            )
        );
        assert_eq!(project_module(&project, "app/meta/Metadata.js"), "");
    }

    #[test]
    fn supports_metadata_constant_arrays_defaults_and_late_schema_declaration() {
        let source = "@Config(names = [\"first\", \"second\"]) type User\n\
                      val user = User {}\n\
                      runtime metadata Config targets[Type] {\n\
                          names: [String]\n\
                          count: Number = -1\n\
                          note: String? = null\n\
                      }";
        assert_transpiles(
            source,
            "class User {\n    constructor() {\n    }\n}\nconst user = new User();\n",
        );
    }

    #[test]
    fn runs_runtime_reflection_for_types_fields_and_extensions_in_node() {
        let source = "runtime metadata Route targets[Type, TypeField, ExtendType, ExtendTypeMethod] { path: String }\n\
                      runtime metadata Flag targets[Type, TypeField, ExtendType, ExtendTypeMethod] {}\n\
                      @Route(\"/type\") type Config { @Route(\"/field\") host: String }\n\
                      @Route(\"/extension\") extend type Config { @Route(\"/method\") fun load(): String = self.host }\n\
                      val info: TypeInfo = metadataOf(Config)\n\
                      val route: Route? = info.get<Route>()\n\
                      if route != null { println(route.path) }\n\
                      val routes: Array<Route> = info.all<Route>()\n\
                      println(routes.length)\n\
                      println(info.has<Route>())\n\
                      println(info.get<Flag>() == null)\n\
                      println(info.all<Flag>().length)\n\
                      println(info.has<Flag>())\n\
                      val field: FieldInfo? = info.field(\"host\")\n\
                      if field != null {\n\
                          println(field.name)\n\
                          val fieldRoute = field.get<Route>()\n\
                          if fieldRoute != null { println(fieldRoute.path) }\n\
                      }\n\
                      println(info.field(\"missing\") == null)\n\
                      val extension: ExtensionInfo? = info.extensions[0]\n\
                      if extension != null {\n\
                          val extensionRoute = extension.get<Route>()\n\
                          if extensionRoute != null { println(extensionRoute.path) }\n\
                          val method: MethodInfo? = extension.method(\"load\")\n\
                          if method != null {\n\
                              println(method.name)\n\
                              val methodRoute = method.get<Route>()\n\
                              if methodRoute != null { println(methodRoute.path) }\n\
                          }\n\
                          println(extension.method(\"missing\") == null)\n\
                      }";
        assert_node_output(
            source,
            &[],
            "/type\n1\ntrue\ntrue\n0\nfalse\nhost\n/field\ntrue\n/extension\nload\n/method\ntrue\n",
        );
    }

    #[test]
    fn keeps_contract_implementation_and_extension_metadata_independent() {
        let source = "runtime metadata Route targets[Type, Contract, ContractMethod, ExtendType, ExtendTypeMethod] { path: String }\n\
                      @Route(\"/contract\") contract Named { @Route(\"/contract-method\") fun name(): String }\n\
                      type User { name: String }\n\
                      extend type User : Named { @Route(\"/implementation\") fun name(): String = self.name }\n\
                      @Route(\"/request\") extend type User { @Route(\"/load\") fun load(): String = self.name }\n\
                      val typeInfo = metadataOf(User)\n\
                      println(typeInfo.has<Route>())\n\
                      val implementation = typeInfo.extensions[0]\n\
                      if implementation != null {\n\
                          println(implementation.has<Route>())\n\
                          val method = implementation.method(\"name\")\n\
                          if method != null {\n\
                              val route = method.get<Route>()\n\
                              if route != null { println(route.path) }\n\
                          }\n\
                      }\n\
                      val request = typeInfo.extensions[1]\n\
                      if request != null {\n\
                          val route = request.get<Route>()\n\
                          if route != null { println(route.path) }\n\
                      }\n\
                      val contractInfo: ContractInfo = metadataOf(Named)\n\
                      val contractRoute = contractInfo.get<Route>()\n\
                      if contractRoute != null { println(contractRoute.path) }\n\
                      val contractMethod = contractInfo.method(\"name\")\n\
                      if contractMethod != null {\n\
                          val route = contractMethod.get<Route>()\n\
                          if route != null { println(route.path) }\n\
                      }";
        let javascript = transpile(source).unwrap();
        assert!(!javascript.contains("class Named"));
        assert_javascript_node_output(
            &javascript,
            &[],
            "false\nfalse\n/implementation\n/request\n/contract\n/contract-method\n",
        );
    }

    #[test]
    fn emits_only_runtime_metadata_used_by_reflection_queries() {
        let source = "runtime metadata Route targets[Type] { path: String }\n\
                      runtime metadata Scope targets[Type] { value: String }\n\
                      runtime metadata Unused targets[Type] { value: String }\n\
                      @Route(\"/public\") @Scope(\"request\") type Config\n\
                      println(metadataOf(Config).has<Route>())";
        let javascript = transpile(source).unwrap();
        assert!(javascript.contains("\"Route\""));
        assert!(javascript.contains("/public"));
        assert!(!javascript.contains("Scope"));
        assert!(!javascript.contains("request"));
        assert!(!javascript.contains("Unused"));
    }

    #[test]
    fn validates_runtime_reflection_intrinsics() {
        for (source, message) in [
            (
                "metadata Route targets[Type] {}\n@Route type Config\nval route = metadataOf(Config).get<Route>()",
                "metadata `Route` is not retained at runtime; declare it as `runtime metadata Route`",
            ),
            (
                "type Config\nval route = metadataOf(Config).get<Missing>()",
                "unknown metadata `Missing`",
            ),
            (
                "runtime metadata Route targets[Type] {}\nval route = 1.get<Route>()",
                "type `Number` does not support metadata reflection",
            ),
            (
                "type Config\nval info = metadataOf()",
                "metadataOf expects one positional type or contract argument",
            ),
            (
                "type Config\nval info = metadataOf(Config {})",
                "metadataOf expects a type or contract name",
            ),
            (
                "val info = metadataOf(Missing)",
                "metadataOf target `Missing` is not a type or contract",
            ),
        ] {
            assert_compile_error(source, message);
        }
    }

    #[test]
    fn supports_typed_runtime_reflection_across_modules_without_metadata_imports() {
        let project = compile_project(&[
            (
                "app/main/Main.lynx",
                "package app.main\n\
                 import app.user.User\n\
                 import app.meta.Route\n\
                 fun path(route: Route): String = route.path\n\
                 val info: TypeInfo = metadataOf(User)\n\
                 val route: Route? = info.get<Route>()\n\
                 if route != null { println(path(route)) }\n\
                 val field = info.field(\"name\")\n\
                 if field != null {\n\
                     val fieldRoute = field.get<Route>()\n\
                     if fieldRoute != null { println(path(fieldRoute)) }\n\
                 }",
            ),
            (
                "app/user/User.lynx",
                "package app.user\n\
                 import app.meta.Route\n\
                 @Route(\"/users\") public type User { @Route(\"/name\") name: String }",
            ),
            (
                "app/meta/Metadata.lynx",
                "package app.meta\n\
                 public runtime metadata Route targets[Type, TypeField] { path: String }",
            ),
        ])
        .unwrap();
        let main = project_module(&project, "app/main/Main.js");
        assert!(!main.contains("import {"));
        assert!(main.contains("\"app.meta.Route\""));
        assert_eq!(project_module(&project, "app/meta/Metadata.js"), "");
        assert_javascript_node_output(main, &[], "/users\n/name\n");
    }

    const ENV_CONFIG_SOURCE: &str = "type Config {\n\
         @Env(name = \"DB_HOST\") dbHost: String\n\
         @Env(name = \"DB_PORT\") dbPort: Number = 5432\n\
         @Env(name = \"DB_PROXY\") proxy: String?\n\
         @Env(name = \"DB_DEBUG\") debug: Boolean = false\n\
     }\n\
     fun describe(): String {\n\
         try {\n\
             val config = Config.fromEnv()\n\
             return config.dbHost + \"|\" + toString(config.dbPort) + \"|\" + toString(config.proxy) + \"|\" + toString(config.debug)\n\
         } catch (error: EnvError.Missing(variable, field)) {\n\
             return \"missing:\" + variable + \":\" + field\n\
         } catch (error: EnvError.InvalidNumber(variable, field, value)) {\n\
             return \"number:\" + variable + \":\" + field + \":\" + value\n\
         } catch (error: EnvError.InvalidBoolean(variable, field, value)) {\n\
             return \"boolean:\" + variable + \":\" + field + \":\" + value\n\
         }\n\
     }\n\
     println(describe())";

    #[test]
    fn generates_from_env_without_runtime_metadata() {
        let javascript = transpile(ENV_CONFIG_SOURCE).unwrap();
        assert!(javascript.contains("static fromEnv()"));
        assert!(javascript.contains("class EnvError$Missing"));
        assert!(javascript.contains("class EnvError$InvalidNumber"));
        assert!(javascript.contains("class EnvError$InvalidBoolean"));
        for name in ["DB_HOST", "DB_PORT", "DB_PROXY", "DB_DEBUG"] {
            assert_eq!(
                javascript
                    .matches(&format!("process.env[\"{name}\"]"))
                    .count(),
                1
            );
        }
        assert!(javascript.contains("proxy = null"));
        assert!(!javascript.contains("@Env"));
        assert!(!javascript.contains("core.Env"));
        assert!(!javascript.contains("metadataOf"));
    }

    #[test]
    fn runs_env_success_defaults_and_conversion_errors_in_node() {
        assert_node_output(
            ENV_CONFIG_SOURCE,
            &[
                ("DB_HOST", "localhost"),
                ("DB_PORT", "4000"),
                ("DB_PROXY", "proxy.local"),
                ("DB_DEBUG", "true"),
            ],
            "localhost|4000|proxy.local|true\n",
        );
        assert_node_output(
            ENV_CONFIG_SOURCE,
            &[("DB_HOST", "localhost")],
            "localhost|5432|null|false\n",
        );
        assert_node_output(ENV_CONFIG_SOURCE, &[], "missing:DB_HOST:Config.dbHost\n");
        assert_node_output(
            ENV_CONFIG_SOURCE,
            &[("DB_HOST", "localhost"), ("DB_PORT", "wrong")],
            "number:DB_PORT:Config.dbPort:wrong\n",
        );
        assert_node_output(
            ENV_CONFIG_SOURCE,
            &[("DB_HOST", "localhost"), ("DB_DEBUG", "yes")],
            "boolean:DB_DEBUG:Config.debug:yes\n",
        );
    }

    #[test]
    fn validates_env_fields_and_generated_method_conflicts() {
        for (source, message) in [
            (
                "type Config { @Env(name = \"VALUES\") values: [String] }",
                "has unsupported @Env type",
            ),
            (
                "type Config { @Env(name = \"HOST\", required = false) host: String }",
                "optional @Env field `Config.host` must be nullable or have a default value",
            ),
            (
                "type Config { @Env(name = \"HOST\") host: String, required: String }",
                "field `Config.required` must have @Env or a default value",
            ),
            (
                "type Config { @Env(name = \"HOST\") host: String }\nextend type Config { static fun fromEnv(): Config = Config { host: \"\" } }",
                "method `fromEnv` is already declared for type `Config`",
            ),
            (
                "@Env(name = \"HOST\") type Config",
                "metadata `Env` cannot be applied to target `Type`",
            ),
        ] {
            assert_compile_error(source, message);
        }
    }

    #[test]
    fn handles_env_errors_across_modules_without_error_imports() {
        let project = compile_project(&[
            (
                "app/main/Main.lynx",
                "package app.main\n\
                 import app.config.Config\n\
                 fun load(): String {\n\
                     try { return Config.fromEnv().host }\n\
                     catch (error: EnvError) { return \"error\" }\n\
                 }\n\
                 println(load())",
            ),
            (
                "app/config/Config.lynx",
                "package app.config\n\
                 public type Config { @Env(name = \"DB_HOST\") host: String }",
            ),
        ])
        .unwrap();
        let main = project_module(&project, "app/main/Main.js");
        let config = project_module(&project, "app/config/Config.js");
        assert!(main.contains("$error?.$envError !== undefined"));
        assert!(main.contains("app$config$Config.fromEnv()"));
        assert!(!main.contains("EnvError$"));
        assert!(!main.contains("EnvError.js"));
        assert!(config.contains("static fromEnv()"));
        assert!(config.contains("class EnvError$Missing"));
    }

    const REFLECTION_SOURCE: &str = "runtime metadata Route targets[Type, TypeField, Contract, ContractMethod, ExtendType, ExtendTypeMethod] {\n\
         path: String\n\
         flags: [Boolean] = [true, false]\n\
     }\n\
     runtime metadata Missing targets[Type] {}\n\
     @Route(path = \"/type\") type Config {\n\
         @Route(path = \"/field\") host: String\n\
     }\n\
     @Route(path = \"/extension\") extend type Config {\n\
         @Route(path = \"/method\") fun load(): String = self.host\n\
     }\n\
     @Route(path = \"/contract\") contract Api {\n\
         @Route(path = \"/contract-method\") fun current(): String\n\
     }\n\
     val typeInfo = metadataOf(Config)\n\
     val typeRoute = typeInfo.get<Route>()\n\
     if typeRoute != null {\n\
         println(typeRoute.path)\n\
         println(toString(typeRoute.flags))\n\
     }\n\
     val field = typeInfo.field(\"host\")\n\
     if field != null {\n\
         println(toString(field.has<Route>()))\n\
         val route = field.get<Route>()\n\
         if route != null { println(route.path) }\n\
     }\n\
     val extension = typeInfo.extensions[0]\n\
     if extension != null {\n\
         val route = extension.get<Route>()\n\
         if route != null { println(route.path) }\n\
         val method = extension.method(\"load\")\n\
         if method != null {\n\
             println(toString(method.all<Route>().length))\n\
             val route = method.get<Route>()\n\
             if route != null { println(route.path) }\n\
         }\n\
     }\n\
     val contractInfo = metadataOf(Api)\n\
     val contractRoute = contractInfo.get<Route>()\n\
     if contractRoute != null { println(contractRoute.path) }\n\
     val method = contractInfo.method(\"current\")\n\
     if method != null {\n\
         val route = method.get<Route>()\n\
         if route != null { println(route.path) }\n\
     }\n\
     println(toString(typeInfo.field(\"missing\")))\n\
     println(toString(contractInfo.method(\"missing\")))\n\
     println(toString(typeInfo.get<Missing>()))\n\
     println(toString(typeInfo.all<Missing>().length))\n\
     println(toString(typeInfo.has<Missing>()))";

    #[test]
    fn runs_runtime_metadata_reflection_in_node() {
        assert_node_output(
            REFLECTION_SOURCE,
            &[],
            concat!(
                "/type\n",
                "true,false\n",
                "true\n",
                "/field\n",
                "/extension\n",
                "1\n",
                "/method\n",
                "/contract\n",
                "/contract-method\n",
                "null\n",
                "null\n",
                "null\n",
                "0\n",
                "false\n",
            ),
        );
    }

    #[test]
    fn keeps_extensions_independent_and_does_not_inherit_contract_metadata() {
        let source = "runtime metadata Route targets[Type, Contract, ContractMethod, ExtendType, ExtendTypeMethod] { path: String }\n\
                      @Route(path = \"/contract\") contract Api {\n\
                          @Route(path = \"/contract-method\") fun current(): String\n\
                      }\n\
                      type Impl\n\
                      @Route(path = \"/first\") extend type Impl { fun first(): Number = 1 }\n\
                      @Route(path = \"/second\") extend type Impl { fun second(): Number = 2 }\n\
                      extend type Impl : Api { fun current(): String = \"ok\" }\n\
                      val info = metadataOf(Impl)\n\
                      println(toString(info.get<Route>()))\n\
                      val first = info.extensions[0]\n\
                      if first != null {\n\
                          val route = first.get<Route>()\n\
                          if route != null { println(route.path) }\n\
                      }\n\
                      val second = info.extensions[1]\n\
                      if second != null {\n\
                          val route = second.get<Route>()\n\
                          if route != null { println(route.path) }\n\
                      }\n\
                      val implementation = info.extensions[2]\n\
                      if implementation != null {\n\
                          println(toString(implementation.get<Route>()))\n\
                          val method = implementation.method(\"current\")\n\
                          if method != null { println(toString(method.get<Route>())) }\n\
                      }";
        assert_node_output(source, &[], "null\n/first\n/second\nnull\nnull\n");
    }

    #[test]
    fn emits_only_queried_runtime_metadata_schemas() {
        let javascript = transpile(
            "runtime metadata Used targets[Type] { value: String }\n\
             runtime metadata Unused targets[Type] { value: String }\n\
             @Used(value = \"yes\") @Unused(value = \"no\") type Config\n\
             val value = metadataOf(Config).get<Used>()",
        )
        .unwrap();
        assert!(javascript.contains("Used"));
        assert!(javascript.contains("yes"));
        assert!(!javascript.contains("Unused"));
        assert!(!javascript.contains("\"no\""));
    }

    #[test]
    fn reflection_does_not_add_runtime_imports() {
        let project = compile_project(&[
            (
                "app/main/Main.lynx",
                "package app.main\n\
                 import app.config.Config\n\
                 import app.meta.Route\n\
                 val route = metadataOf(Config).get<Route>()\n\
                 if route != null { println(route.path) }",
            ),
            (
                "app/config/Config.lynx",
                "package app.config\n\
                 import app.meta.Route\n\
                 @Route(path = \"/config\") public type Config",
            ),
            (
                "app/meta/Metadata.lynx",
                "package app.meta\n\
                 public runtime metadata Route targets[Type] { path: String }",
            ),
        ])
        .unwrap();
        let main = project_module(&project, "app/main/Main.js");
        assert!(!main.contains("import "));
        assert!(main.contains("app.meta.Route"));
        assert!(main.contains("/config"));
        assert_eq!(project_module(&project, "app/meta/Metadata.js"), "");
    }

    #[test]
    fn validates_runtime_reflection_queries() {
        for (source, message) in [
            (
                "metadata Route targets[Type] {}\n@Route type Config\nval route = metadataOf(Config).get<Route>()",
                "metadata `Route` is not retained at runtime; declare it as `runtime metadata Route`",
            ),
            (
                "type Config\nval route = metadataOf(Config).get<Missing>()",
                "unknown metadata `Missing`",
            ),
            (
                "val info = metadataOf(42)",
                "metadataOf expects a type or contract name",
            ),
            (
                "val info = metadataOf()",
                "metadataOf expects one positional type or contract argument",
            ),
            (
                "val info = metadataOf(TypeInfo)",
                "metadataOf target `TypeInfo` is not a type or contract",
            ),
            (
                "runtime metadata Route targets[] {}\nval value = 42\nval route = value.get<Route>()",
                "type `Number` does not support metadata reflection",
            ),
            (
                "runtime metadata Route targets[Type] {}\ntype Config\nval route = metadataOf(Config).get<Route>(1)",
                "expected `)`",
            ),
            (
                "val info = TypeInfo { fields: [], extensions: [] }",
                "reflection descriptor `TypeInfo` cannot be constructed",
            ),
        ] {
            assert_compile_error(source, message);
        }
    }

    #[test]
    fn validates_metadata_declarations() {
        for (source, message) in [
            (
                "metadata Env targets[] {}\nmetadata Env targets[] {}",
                "name `Env` is already declared",
            ),
            (
                "metadata User targets[] {}\ntype User",
                "name `User` is already declared",
            ),
            (
                "metadata Env targets[Type, Type] {}",
                "metadata target `Type` is listed more than once",
            ),
            (
                "metadata Env targets[] { name: String, name: String }",
                "parameter `name` is already declared",
            ),
            (
                "metadata Env targets[] { values: Number... }",
                "metadata parameters cannot be variadic",
            ),
            (
                "metadata Env targets[] { value: Void }",
                "metadata parameter `value` has unsupported type `Void`",
            ),
            (
                "metadata Env targets[] { value: Number = \"wrong\" }",
                "cannot assign a value of type String to a location of type Number",
            ),
            (
                "metadata Env targets[] { value: String = read() }",
                "metadata values must be compile-time constants",
            ),
            (
                "if true { metadata Local targets[] {} }",
                "metadata declarations can only be declared at the top level",
            ),
        ] {
            assert_compile_error(source, message);
        }
    }

    #[test]
    fn validates_metadata_targets_and_repeated_usage() {
        for (source, message) in [
            ("@Missing type User", "unknown metadata `Missing`"),
            (
                "metadata Route targets[Contract] {}\n@Route type User",
                "metadata `Route` cannot be applied to target `Type`",
            ),
            (
                "metadata Route targets[ContractMethod] {}\ntype User\nextend type User { @Route fun load() {} }",
                "cannot be applied to target `ExtendTypeMethod`",
            ),
            (
                "metadata Inject targets[Initializer] {}\ntype User { value: String }\nextend type User { @Inject init(@Inject value: String) { self.value = value } }",
                "cannot be applied to target `Parameter`",
            ),
            (
                "metadata Route targets[Type] {}\n@Route @Route type User",
                "metadata `Route` is applied more than once",
            ),
            (
                "metadata Env targets[TypeField] {}\ncontract Config { @Env name: String }",
                "metadata cannot be applied to contract properties yet",
            ),
            (
                "metadata Route targets[Method] {}\n@Route fun String.describe(): String = self",
                "metadata cannot be applied to extension functions yet",
            ),
        ] {
            assert_compile_error(source, message);
        }
    }

    #[test]
    fn validates_metadata_arguments() {
        let schema = "metadata Env targets[TypeField] { name: String, required: Boolean = true }\n";
        for (usage, message) in [
            ("@Env", "missing argument for parameter `name`"),
            (
                "@Env(name = \"HOST\", other = 1)",
                "unknown parameter `other`",
            ),
            (
                "@Env(name = \"FIRST\", name = \"SECOND\")",
                "parameter `name` is passed more than once",
            ),
            (
                "@Env(\"HOST\", name = \"OTHER\")",
                "parameter `name` is passed more than once",
            ),
            (
                "@Env(name = \"HOST\", true)",
                "positional arguments cannot follow named arguments",
            ),
            (
                "@Env(\"HOST\", true, 1)",
                "too many arguments for metadata `Env`",
            ),
            (
                "@Env(name = 1)",
                "cannot assign a value of type Number to a location of type String",
            ),
        ] {
            assert_compile_error(
                &format!("{schema}type Config {{ {usage} host: String }}"),
                message,
            );
        }
        assert_compile_error(
            "metadata Tags targets[Type] { values: [String] }\n@Tags(values = [\"ok\", 1]) type User",
            "cannot assign a value of type Number to a location of type String",
        );
    }

    #[test]
    fn rejects_nonconstant_metadata_arguments() {
        for source in [
            "metadata Env targets[Type] { name: String }\nval name = \"HOST\"\n@Env(name = name) type User",
            "metadata Env targets[Type] { name: String }\n@Env(name = read()) type User",
            "metadata Env targets[Type] { name: String }\n@Env(name = \"DB_\" + \"HOST\") type User",
        ] {
            assert_compile_error(source, "metadata values must be compile-time constants");
        }
    }

    #[test]
    fn rejects_private_metadata_from_another_file_in_same_package() {
        let error = compile_project(&[
            ("app/main/Main.lynx", "package app.main\n@Secret type Main"),
            (
                "app/main/Schema.lynx",
                "package app.main\nprivate metadata Secret targets[Type] {}",
            ),
        ])
        .unwrap_err();
        assert!(error.contains("unknown metadata `Secret`"));
    }

    #[test]
    fn rejects_runtime_checks_with_erased_types() {
        for (source, message) in [
            (
                "fun check(value: Unknown): Boolean {\n    return value is Array<Number>\n}",
                "type `Array<Number>` cannot be checked at runtime",
            ),
            (
                "type Box<T> { value: T }\nfun check(value: Unknown): Boolean {\n    return value is Box\n}",
                "type `Box` cannot be checked at runtime",
            ),
            (
                "contract Named { name: String }\nfun check(value: Unknown): Boolean {\n    return value is Named\n}",
                "type `Named` cannot be checked at runtime",
            ),
        ] {
            assert_compile_error(source, message);
        }
    }
}
