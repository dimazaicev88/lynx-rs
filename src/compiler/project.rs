use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use super::ast::{
    Argument, EnumVariantFields, Expr, ExprKind, FunctionBody, MetadataUsage, Parameter, Pattern,
    Statement, Type, TypeField, TypeMethod, TypeParameter, Visibility,
};
use super::error::CompileError;
use super::lexer::Lexer;
use super::parser::Parser;

/// Вид объявления верхнего уровня модуля.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum DeclarationKind {
    Type,
    Metadata,
    Function,
    Contract,
    Enum,
    Extension,
}

/// Объявление верхнего уровня с каноническим именем.
#[derive(Clone, Debug)]
pub(crate) struct Declaration {
    /// Имя в исходном коде.
    pub(crate) name: String,
    /// Каноническое имя с учётом пакета (и модуля для приватных).
    pub(crate) canonical: String,
    /// Вид объявления.
    pub(crate) kind: DeclarationKind,
    /// Индекс модуля, в котором объявлено.
    pub(crate) module: usize,
    /// Видимость объявления.
    pub(crate) visibility: Visibility,
    /// Номер строки в исходном коде.
    line: usize,
    /// Номер столбца в исходном коде.
    column: usize,
}

/// Импорт из другого пакета.
#[derive(Clone, Debug)]
pub(crate) struct ImportDeclaration {
    /// Путь пакета.
    pub(crate) package: String,
    /// Импортируемые имена; пустой список — весь пакет.
    pub(crate) names: Vec<String>,
    /// Псевдоним пакета.
    pub(crate) alias: Option<String>,
    /// Номер строки в исходном коде.
    line: usize,
    /// Номер столбца в исходном коде.
    column: usize,
}

/// Загруженный модуль проекта.
#[derive(Clone, Debug)]
pub(crate) struct Module {
    /// Индекс модуля в проекте.
    pub(crate) id: usize,
    /// Отображаемое имя исходного файла.
    pub(crate) source_name: String,
    /// Исходный код модуля.
    pub(crate) source: String,
    /// Путь выходного JS-файла.
    pub(crate) output: PathBuf,
    /// Имя пакета модуля.
    pub(crate) package: String,
    /// Операторы модуля.
    pub(crate) statements: Vec<Statement>,
    /// Импорты модуля.
    imports: Vec<ImportDeclaration>,
}

/// Проект после загрузки и разрешения имён: модули, плоский список операторов и данные резолвера.
pub(crate) struct ResolvedProject {
    /// Модули проекта в порядке загрузки.
    pub(crate) modules: Vec<Module>,
    /// Операторы всех модулей в порядке загрузки.
    pub(crate) statements: Vec<Statement>,
    /// Все объявления верхнего уровня.
    pub(crate) declarations: Vec<Declaration>,
    /// Видимые расширения: (модуль-потребитель, модуль-владелец, имя расширения).
    pub(crate) visible_extensions: HashSet<(usize, usize, String)>,
    /// Ссылки, нужные во время выполнения: (модуль-потребитель, каноническое имя).
    pub(crate) runtime_references: HashSet<(usize, String)>,
}

/// Ошибка резолвера с привязкой к модулю.
struct Failure {
    /// Индекс модуля, в котором возникла ошибка.
    module: usize,
    /// Ошибка компиляции.
    error: CompileError,
}

/// Загружает проект, начиная с входного файла: разбирает модули, подгружает пакеты импортов, проверяет циклы и разрешает имена.
pub(crate) fn load_project(entry: &Path) -> Result<ResolvedProject, String> {
    let entry = fs::canonicalize(entry).map_err(|error| format!("{}: {error}", entry.display()))?;
    let (entry_source, entry_statements) = parse_file(&entry)?;
    let entry_package = package_name(&entry, &entry_source, &entry_statements)?;
    let source_root = source_root(&entry, &entry_package, &entry_source, &entry_statements)?;
    let mut loader = Loader {
        source_root,
        modules: Vec::new(),
        files: HashMap::new(),
    };
    loader.load_module(&entry, None)?;
    let mut index = 0;
    while index < loader.modules.len() {
        let package = loader.modules[index].package.clone();
        let imports = loader.modules[index].imports.clone();
        if !package.is_empty() {
            loader.load_package(&package)?;
        }
        for import in imports {
            loader.load_package(&import.package).map_err(|message| {
                loader.render_error(
                    index,
                    CompileError::new(message, import.line, import.column),
                )
            })?;
        }
        index += 1;
    }
    loader.check_import_cycles()?;
    Resolver::new(&loader.modules).resolve()
}

/// Читает и разбирает файл: лексический анализ и парсинг с отрисовкой ошибок с указанием позиции.
fn parse_file(path: &Path) -> Result<(String, Vec<Statement>), String> {
    let source =
        fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;

    let tokens = Lexer::new(&source)
        .tokenize()
        .map_err(|error| error.render(&path.display().to_string(), &source))?;

    let statements = Parser::new(tokens)
        .parse_program()
        .map_err(|error| error.render(&path.display().to_string(), &source))?;

    Ok((source, statements))
}

/// Извлекает имя пакета модуля и проверяет порядок объявлений: `package` первым и единственным, импорты — до объявлений.
fn package_name(path: &Path, source: &str, statements: &[Statement]) -> Result<String, String> {
    let mut package = None;
    for (index, statement) in statements.iter().enumerate() {
        match statement {
            Statement::Package {
                path: package_path,
                line,
                column,
            } => {
                if index != 0 || package.is_some() {
                    return Err(CompileError::new(
                        "package must be the first statement and declared only once",
                        *line,
                        *column,
                    )
                    .render(&path.display().to_string(), source));
                }
                package = Some(package_path.join("."));
            }
            Statement::Import { line, column, .. }
                if statements[..index].iter().any(|statement| {
                    !matches!(
                        statement,
                        Statement::Package { .. } | Statement::Import { .. }
                    )
                }) =>
            {
                return Err(
                    CompileError::new("imports must precede declarations", *line, *column)
                        .render(&path.display().to_string(), source),
                );
            }
            _ => {}
        }
    }
    Ok(package.unwrap_or_default())
}

/// Определяет корень исходников по пути входного файла и его пакету; проверяет, что конец пути файла совпадает с пакетом.
fn source_root(
    entry: &Path,
    package: &str,
    source: &str,
    statements: &[Statement],
) -> Result<PathBuf, String> {
    let mut root = entry
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    if package.is_empty() {
        return Ok(root);
    }
    let components = package.split('.').collect::<Vec<_>>();
    let actual = entry
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .components()
        .map(|component| component.as_os_str().to_string_lossy().to_string())
        .collect::<Vec<_>>();
    if actual.len() < components.len() || actual[actual.len() - components.len()..] != components {
        let error = CompileError::new(
            format!("package `{package}` does not match the file path"),
            statements[0].line(),
            statements[0].column(),
        );
        return Err(error.render(&entry.display().to_string(), source));
    }
    for _ in components {
        root.pop();
    }
    Ok(root)
}

/// Загрузчик модулей проекта: читает файлы, дедуплицирует по пути, подгружает пакеты.
struct Loader {
    /// Корень исходников проекта.
    source_root: PathBuf,
    /// Загруженные модули в порядке загрузки.
    modules: Vec<Module>,
    /// Индексы модулей по каноническому пути файла.
    files: HashMap<PathBuf, usize>,
}

impl Loader {

    /// Загружает модуль по пути: разбирает файл, проверяет пакет, регистрирует модуль; при повторном обращении возвращает существующий индекс.
    fn load_module(&mut self, path: &Path, package: Option<&str>) -> Result<usize, String> {
        let path =
            fs::canonicalize(path).map_err(|error| format!("{}: {error}", path.display()))?;
        if let Some(id) = self.files.get(&path) {
            return Ok(*id);
        }
        let (source, statements) = parse_file(&path)?;
        let actual_package = package_name(&path, &source, &statements)?;
        if let Some(expected) = package
            && actual_package != expected
        {
            return Err(CompileError::new(
                format!("expected package `{expected}`, found `{actual_package}`"),
                1,
                1,
            )
            .render(&path.display().to_string(), &source));
        }
        let output = path
            .strip_prefix(&self.source_root)
            .unwrap_or(&path)
            .with_extension("js");
        let id = self.modules.len();
        let imports = statements
            .iter()
            .filter_map(|statement| match statement {
                Statement::Import {
                    module,
                    names,
                    alias,
                    line,
                    column,
                } => Some(ImportDeclaration {
                    package: module.join("."),
                    names: names.clone(),
                    alias: alias.clone(),
                    line: *line,
                    column: *column,
                }),
                _ => None,
            })
            .collect();
        self.files.insert(path.clone(), id);
        self.modules.push(Module {
            id,
            source_name: path.display().to_string(),
            source,
            output,
            package: actual_package,
            statements,
            imports,
        });
        Ok(id)
    }

    /// Загружает все `.lynx`-файлы пакета из соответствующего каталога корня исходников в лексикографическом порядке.
    fn load_package(&mut self, package: &str) -> Result<(), String> {
        if package.is_empty() {
            return Ok(());
        }
        let directory = package
            .split('.')
            .fold(self.source_root.clone(), |path, part| path.join(part));
        let entries = fs::read_dir(&directory)
            .map_err(|error| format!("{}: {error}", directory.display()))?;
        let mut files = Vec::new();
        for entry in entries {
            let path = entry
                .map_err(|error| format!("{}: {error}", directory.display()))?
                .path();
            if path
                .extension()
                .is_some_and(|extension| extension == "lynx")
            {
                files.push(path);
            }
        }
        files.sort();
        for file in files {
            self.load_module(&file, Some(package))?;
        }
        Ok(())
    }

    /// Проверяет отсутствие циклов в графе импортов между пакетами.
    fn check_import_cycles(&self) -> Result<(), String> {
        let mut graph = vec![Vec::new(); self.modules.len()];
        for module in &self.modules {
            for import in &module.imports {
                for target in self
                    .modules
                    .iter()
                    .filter(|target| target.package == import.package && target.id != module.id)
                {
                    graph[module.id].push(target.id);
                }
            }
        }
        fn visit(
            id: usize,
            graph: &[Vec<usize>],
            visiting: &mut HashSet<usize>,
            visited: &mut HashSet<usize>,
        ) -> bool {
            if visited.contains(&id) {
                return false;
            }
            if !visiting.insert(id) {
                return true;
            }
            if graph[id]
                .iter()
                .any(|target| visit(*target, graph, visiting, visited))
            {
                return true;
            }
            visiting.remove(&id);
            visited.insert(id);
            false
        }
        let mut visiting = HashSet::new();
        let mut visited = HashSet::new();
        for module in &self.modules {
            if visit(module.id, &graph, &mut visiting, &mut visited) {
                return Err(format!("{}: cyclic imports", module.source_name));
            }
        }
        Ok(())
    }

    /// Форматирует ошибку с привязкой к исходнику модуля.
    fn render_error(&self, module: usize, error: CompileError) -> String {
        let module = &self.modules[module];
        error.render(&module.source_name, &module.source)
    }
}

/// Доступ к позиции оператора в исходном коде для вариантов без полей `line`/`column` в структурном виде.
trait StatementPosition {
    fn line(&self) -> usize;
    fn column(&self) -> usize;
}

impl StatementPosition for Statement {
    fn line(&self) -> usize {
        match self {
            Statement::Package { line, .. }
            | Statement::Import { line, .. }
            | Statement::Metadata { line, .. }
            | Statement::Contract { line, .. }
            | Statement::ExtendType { line, .. }
            | Statement::Type { line, .. }
            | Statement::Enum { line, .. }
            | Statement::Function { line, .. }
            | Statement::ExtensionProperty { line, .. }
            | Statement::Declaration { line, .. }
            | Statement::Assignment { line, .. }
            | Statement::FieldAssignment { line, .. }
            | Statement::Return { line, .. }
            | Statement::Raise { line, .. }
            | Statement::Try { line, .. }
            | Statement::Break { line, .. }
            | Statement::Continue { line, .. } => *line,
            Statement::Expression(expression) => expression.line,
            Statement::Block(_) | Statement::If { .. } | Statement::For { .. } => 1,
        }
    }

    fn column(&self) -> usize {
        match self {
            Statement::Package { column, .. }
            | Statement::Import { column, .. }
            | Statement::Metadata { column, .. }
            | Statement::Contract { column, .. }
            | Statement::ExtendType { column, .. }
            | Statement::Type { column, .. }
            | Statement::Enum { column, .. }
            | Statement::Function { column, .. }
            | Statement::ExtensionProperty { column, .. }
            | Statement::Declaration { column, .. }
            | Statement::Assignment { column, .. }
            | Statement::FieldAssignment { column, .. }
            | Statement::Return { column, .. }
            | Statement::Raise { column, .. }
            | Statement::Try { column, .. }
            | Statement::Break { column, .. }
            | Statement::Continue { column, .. } => *column,
            Statement::Expression(expression) => expression.column,
            Statement::Block(_) | Statement::If { .. } | Statement::For { .. } => 1,
        }
    }
}

/// Метаинформация модуля для резолвера (пакет и импорты).
#[derive(Clone)]
struct ModuleMeta {
    /// Имя пакета модуля.
    package: String,
    /// Импорты модуля.
    imports: Vec<ImportDeclaration>,
}

/// Резолвер имён проекта: собирает объявления, проверяет импорты и переписывает имена в канонические.
struct Resolver {
    /// Модули проекта.
    modules: Vec<Module>,
    /// Объявления верхнего уровня.
    declarations: Vec<Declaration>,
    /// Метаинформация модулей.
    metas: Vec<ModuleMeta>,
    /// Ссылки, нужные во время выполнения.
    runtime_references: HashSet<(usize, String)>,
    /// Видимые расширения.
    visible_extensions: HashSet<(usize, usize, String)>,
}

impl Resolver {
    /// Создаёт резолвер по загруженным модулям.
    fn new(modules: &[Module]) -> Self {
        Self {
            modules: modules.to_vec(),
            declarations: Vec::new(),
            metas: modules
                .iter()
                .map(|module| ModuleMeta {
                    package: module.package.clone(),
                    imports: module.imports.clone(),
                })
                .collect(),
            runtime_references: HashSet::new(),
            visible_extensions: HashSet::new(),
        }
    }

    /// Выполняет весь резолвинг и возвращает разрешённый проект; ошибки форматируются с привязкой к модулю.
    fn resolve(mut self) -> Result<ResolvedProject, String> {
        if let Err(failure) = self
            .collect_declarations()
            .and_then(|_| self.validate_imports())
            .and_then(|_| self.resolve_statements())
        {
            return Err(self.render_failure(failure));
        }
        let statements = self
            .modules
            .iter()
            .flat_map(|module| module.statements.clone())
            .collect();
        Ok(ResolvedProject {
            modules: self.modules,
            statements,
            declarations: self.declarations,
            visible_extensions: self.visible_extensions,
            runtime_references: self.runtime_references,
        })
    }

    /// Форматирует ошибку резолвера с привязкой к исходнику модуля.
    fn render_failure(&self, failure: Failure) -> String {
        let module = &self.modules[failure.module];
        failure.error.render(&module.source_name, &module.source)
    }

    /// Собирает объявления верхнего уровня всех модулей и формирует канонические имена; проверяет дубли публичных имён в пакете.
    fn collect_declarations(&mut self) -> Result<(), Failure> {
        let mut public = HashMap::new();
        for module in &self.modules {
            for statement in &module.statements {
                let (name, kind, visibility, line, column) = match statement {
                    Statement::Type {
                        name,
                        visibility,
                        line,
                        column,
                        ..
                    } => (
                        name.clone(),
                        DeclarationKind::Type,
                        *visibility,
                        *line,
                        *column,
                    ),
                    Statement::Metadata {
                        name,
                        visibility,
                        line,
                        column,
                        ..
                    } => (
                        name.clone(),
                        DeclarationKind::Metadata,
                        *visibility,
                        *line,
                        *column,
                    ),
                    Statement::Contract {
                        name,
                        visibility,
                        line,
                        column,
                        ..
                    } => (
                        name.clone(),
                        DeclarationKind::Contract,
                        *visibility,
                        *line,
                        *column,
                    ),
                    Statement::Enum {
                        name,
                        visibility,
                        line,
                        column,
                        ..
                    } => (
                        name.clone(),
                        DeclarationKind::Enum,
                        *visibility,
                        *line,
                        *column,
                    ),
                    Statement::Function {
                        name,
                        visibility,
                        receiver,
                        line,
                        column,
                        ..
                    } => (
                        name.clone(),
                        if receiver.is_some() {
                            DeclarationKind::Extension
                        } else {
                            DeclarationKind::Function
                        },
                        *visibility,
                        *line,
                        *column,
                    ),
                    Statement::ExtensionProperty {
                        name,
                        visibility,
                        line,
                        column,
                        ..
                    } => (
                        name.clone(),
                        DeclarationKind::Extension,
                        *visibility,
                        *line,
                        *column,
                    ),
                    _ => continue,
                };
                let canonical = if visibility == Visibility::Private {
                    format!("{}.$private{}.{name}", module.package, module.id)
                } else if module.package.is_empty() {
                    name.clone()
                } else {
                    format!("{}.{name}", module.package)
                };
                let index = self.declarations.len();
                self.declarations.push(Declaration {
                    name: name.clone(),
                    canonical,
                    kind,
                    module: module.id,
                    visibility,
                    line,
                    column,
                });
                if visibility == Visibility::Public {
                    let entries: &mut Vec<usize> = public
                        .entry((module.package.clone(), name.clone()))
                        .or_default();
                    entries.push(index);
                    if kind != DeclarationKind::Extension && entries.len() > 1 {
                        return Err(Failure {
                            module: module.id,
                            error: CompileError::new(
                                format!("name `{name}` is already declared in this package"),
                                line,
                                column,
                            ),
                        });
                    }
                }
            }
        }
        Ok(())
    }

    /// Проверяет, что все импортированные имена существуют и публичны; заполняет видимые расширения для модулей пакета и импортёров.
    fn validate_imports(&mut self) -> Result<(), Failure> {
        for meta in &self.metas {
            for import in &meta.imports {
                for name in &import.names {
                    let declarations = self
                        .declarations
                        .iter()
                        .enumerate()
                        .filter(|(_, declaration)| {
                            declaration.module != meta_id(&self.metas, meta)
                                && self.metas[declaration.module].package == import.package
                                && declaration.name == *name
                                && declaration.visibility == Visibility::Public
                        })
                        .map(|(index, _)| index)
                        .collect::<Vec<_>>();
                    if declarations.is_empty() {
                        return Err(Failure {
                            module: meta_id(&self.metas, meta),
                            error: CompileError::new(
                                format!(
                                    "no public declaration `{name}` in package `{}`",
                                    import.package
                                ),
                                import.line,
                                import.column,
                            ),
                        });
                    }
                }
            }
        }
        for module in &self.modules {
            for declaration in self
                .declarations
                .iter()
                .filter(|declaration| matches!(declaration.kind, DeclarationKind::Extension))
            {
                if declaration.visibility != Visibility::Public {
                    continue;
                }
                if self.metas[module.id].package == self.metas[declaration.module].package {
                    self.visible_extensions.insert((
                        module.id,
                        declaration.module,
                        declaration.name.clone(),
                    ));
                }
                for import in &self.metas[module.id].imports {
                    if import.package == self.metas[declaration.module].package
                        && (import.alias.is_some() || import.names.contains(&declaration.name))
                    {
                        self.visible_extensions.insert((
                            module.id,
                            declaration.module,
                            declaration.name.clone(),
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    /// Разрешает имена во всех операторах всех модулей.
    fn resolve_statements(&mut self) -> Result<(), Failure> {
        for id in 0..self.modules.len() {
            let mut statements = std::mem::take(&mut self.modules[id].statements);
            for statement in &mut statements {
                self.resolve_statement(id, &[], statement)?;
            }
            self.modules[id].statements = statements;
        }
        Ok(())
    }

    /// Ищет объявление по имени в текущем модуле, затем публичные объявления пакета, затем импортированные по имени.
    fn declaration(&self, module: usize, name: &str) -> Option<Declaration> {
        self.declaration_where(module, name, |_| true)
    }

    /// Ищет объявление метаданных по имени (с учётом модуля, пакета и импортов).
    fn metadata_declaration(&self, module: usize, name: &str) -> Option<Declaration> {
        self.declaration_where(module, name, |declaration| {
            declaration.kind == DeclarationKind::Metadata
        })
    }

    /// Общий поиск объявления по имени с фильтром; порядок: текущий модуль → публичные пакета → импортированные.
    fn declaration_where(
        &self,
        module: usize,
        name: &str,
        accepts: impl Fn(&Declaration) -> bool,
    ) -> Option<Declaration> {
        self.declarations
            .iter()
            .find(|declaration| {
                declaration.module == module && declaration.name == name && accepts(declaration)
            })
            .or_else(|| {
                self.declarations.iter().find(|declaration| {
                    declaration.module != module
                        && declaration.visibility == Visibility::Public
                        && self.metas[declaration.module].package == self.metas[module].package
                        && declaration.name == name
                        && accepts(declaration)
                })
            })
            .or_else(|| {
                self.declarations.iter().find(|declaration| {
                    declaration.visibility == Visibility::Public
                        && declaration.name == name
                        && accepts(declaration)
                        && self.metas[module].imports.iter().any(|import| {
                            import.package == self.metas[declaration.module].package
                                && import.names.iter().any(|imported| imported == name)
                        })
                })
            })
            .cloned()
    }

    /// Ищет объявление по псевдониму пакета (`import пакет as Псевдоним`).
    fn imported_alias(&self, module: usize, alias: &str, name: &str) -> Option<Declaration> {
        self.declarations
            .iter()
            .find(|declaration| {
                declaration.visibility == Visibility::Public
                    && declaration.name == name
                    && self.metas[module].imports.iter().any(|import| {
                        import.alias.as_deref() == Some(alias)
                            && import.package == self.metas[declaration.module].package
                    })
            })
            .cloned()
    }

    /// Переписывает имена в типе на канонические; имена из `parameters` (параметры типа) не трогает.
    fn resolve_type(&self, module: usize, ty: &mut Type, parameters: &[String]) {
        match ty {
            Type::Named { name, arguments } => {
                for argument in &mut *arguments {
                    self.resolve_type(module, argument, parameters);
                }
                if arguments.is_empty() && parameters.contains(name) {
                    return;
                }
                if let Some(declaration) = self.declaration(module, name)
                    && matches!(
                        declaration.kind,
                        DeclarationKind::Type
                            | DeclarationKind::Contract
                            | DeclarationKind::Enum
                            | DeclarationKind::Metadata
                    )
                {
                    *name = declaration.canonical;
                }
            }
            Type::Array(inner) | Type::Nullable(inner) => {
                self.resolve_type(module, inner, parameters);
            }
            Type::Function {
                type_parameters,
                parameters: function_parameters,
                result,
                throws,
            } => {
                let mut parameters = parameters.to_vec();
                parameters.extend(Self::parameter_names(type_parameters));
                for parameter in type_parameters {
                    for constraint in &mut parameter.constraints {
                        self.resolve_type(module, constraint, &parameters);
                    }
                }
                for parameter in function_parameters {
                    self.resolve_type(module, parameter, &parameters);
                }
                self.resolve_type(module, result, &parameters);
                for error in throws {
                    self.resolve_type(module, error, &parameters);
                }
            }
            _ => {}
        }
    }

    /// Возвращает имена параметров типа.
    fn parameter_names(parameters: &[TypeParameter]) -> Vec<String> {
        parameters
            .iter()
            .map(|parameter| parameter.name.clone())
            .collect()
    }

    /// Разрешает метаданные, типы и значения по умолчанию параметров.
    fn resolve_parameters(
        &mut self,
        module: usize,
        parameters: &mut [Parameter],
        generics: &[String],
    ) {
        for parameter in parameters {
            self.resolve_metadata(module, &mut parameter.metadata, generics);
            self.resolve_type(module, &mut parameter.ty, generics);
            if let Some(default) = &mut parameter.default {
                self.resolve_expression(module, generics, default);
            }
        }
    }

    /// Разрешает использования метаданных: имя объявления на каноническое (или `Env` на `core.Env`) и аргументы.
    fn resolve_metadata(
        &mut self,
        module: usize,
        metadata: &mut [MetadataUsage],
        generics: &[String],
    ) {
        for usage in metadata {
            if let Some(declaration) = self.metadata_declaration(module, &usage.name) {
                usage.name = declaration.canonical;
            } else if usage.name == "Env" {
                usage.name = super::env::ENV_SCHEMA.to_string();
            }
            Self::resolve_arguments(self, module, generics, &mut usage.arguments);
        }
    }

    /// Разрешает метод: метаданные, ограничения параметров типа, параметры, возвращаемый тип, `throws` и тело.
    fn resolve_method(
        &mut self,
        module: usize,
        method: &mut TypeMethod,
        generics: &[String],
    ) -> Result<(), Failure> {
        let mut generics = generics.to_vec();
        generics.extend(Self::parameter_names(&method.type_parameters));
        self.resolve_metadata(module, &mut method.metadata, &generics);
        for parameter in &mut method.type_parameters {
            for constraint in &mut parameter.constraints {
                self.resolve_type(module, constraint, &generics);
            }
        }
        self.resolve_parameters(module, &mut method.parameters, &generics);
        self.resolve_type(module, &mut method.return_type, &generics);
        for error in &mut method.throws {
            self.resolve_type(module, error, &generics);
        }
        self.resolve_body(module, &mut method.body, &generics)
    }

    /// Разрешает тело функции: операторы блока или выражение.
    fn resolve_body(
        &mut self,
        module: usize,
        body: &mut FunctionBody,
        generics: &[String],
    ) -> Result<(), Failure> {
        match body {
            FunctionBody::Block(statements) => {
                for statement in statements {
                    self.resolve_statement(module, generics, statement)?;
                }
            }
            FunctionBody::Expression(expression) => {
                self.resolve_expression(module, generics, expression)
            }
            FunctionBody::Abstract => {}
        }
        Ok(())
    }

    /// Разрешает оператор: присваивает индекс модуля владельцу объявления и рекурсивно разрешает все имена внутри.
    fn resolve_statement(
        &mut self,
        module: usize,
        generics: &[String],
        statement: &mut Statement,
    ) -> Result<(), Failure> {
        match statement {
            Statement::Type { module: owner, .. }
            | Statement::Metadata { module: owner, .. }
            | Statement::Contract { module: owner, .. }
            | Statement::Enum { module: owner, .. }
            | Statement::ExtendType { module: owner, .. }
            | Statement::Function { module: owner, .. }
            | Statement::ExtensionProperty { module: owner, .. }
            | Statement::Declaration { module: owner, .. } => *owner = module,
            _ => {}
        }
        match statement {
            Statement::Package { .. } | Statement::Import { .. } => {}
            Statement::Metadata {
                name,
                parameters,
                line,
                column,
                ..
            } => {
                self.rename_declaration(module, name, DeclarationKind::Metadata, *line, *column);
                self.resolve_parameters(module, parameters, &[]);
            }
            Statement::Type {
                name,
                type_parameters,
                fields,
                metadata,
                line,
                column,
                ..
            } => {
                self.rename_declaration(module, name, DeclarationKind::Type, *line, *column);
                let generics = Self::parameter_names(type_parameters);
                self.resolve_metadata(module, metadata, &generics);
                for parameter in type_parameters {
                    for constraint in &mut parameter.constraints {
                        self.resolve_type(module, constraint, &generics);
                    }
                }
                self.resolve_fields(module, fields, &generics);
            }
            Statement::Contract {
                name,
                type_parameters,
                parents,
                properties,
                methods,
                metadata,
                line,
                column,
                ..
            } => {
                self.rename_declaration(module, name, DeclarationKind::Contract, *line, *column);
                let generics = Self::parameter_names(type_parameters);
                self.resolve_metadata(module, metadata, &generics);
                for parameter in type_parameters {
                    for constraint in &mut parameter.constraints {
                        self.resolve_type(module, constraint, &generics);
                    }
                }
                for parent in parents {
                    self.resolve_type(module, parent, &generics);
                }
                self.resolve_fields(module, properties, &generics);
                for method in methods {
                    self.resolve_method(module, method, &generics)?;
                }
            }
            Statement::Enum {
                name,
                type_parameters,
                variants,
                line,
                column,
                ..
            } => {
                self.rename_declaration(module, name, DeclarationKind::Enum, *line, *column);
                let generics = Self::parameter_names(type_parameters);
                for parameter in type_parameters {
                    for constraint in &mut parameter.constraints {
                        self.resolve_type(module, constraint, &generics);
                    }
                }
                for variant in variants {
                    match &mut variant.fields {
                        EnumVariantFields::Unit => {}
                        EnumVariantFields::Tuple(fields) => {
                            for ty in fields {
                                self.resolve_type(module, ty, &generics);
                            }
                        }
                        EnumVariantFields::Struct(fields) => {
                            for field in fields {
                                self.resolve_type(module, &mut field.ty, &generics);
                            }
                        }
                    }
                }
            }
            Statement::Function {
                name,
                receiver,
                type_parameters,
                parameters,
                return_type,
                throws,
                body,
                metadata,
                line,
                column,
                module: declaration_module,
                ..
            } => {
                *declaration_module = module;
                let generics = Self::parameter_names(type_parameters);
                self.resolve_metadata(module, metadata, &generics);
                for parameter in type_parameters {
                    for constraint in &mut parameter.constraints {
                        self.resolve_type(module, constraint, &generics);
                    }
                }
                if let Some(receiver) = receiver {
                    self.resolve_type(module, receiver, &generics);
                } else {
                    self.rename_declaration(
                        module,
                        name,
                        DeclarationKind::Function,
                        *line,
                        *column,
                    );
                }
                self.resolve_parameters(module, parameters, &generics);
                self.resolve_type(module, return_type, &generics);
                for error in throws {
                    self.resolve_type(module, error, &generics);
                }
                self.resolve_body(module, body, &generics)?;
            }
            Statement::ExtendType {
                name,
                type_parameters,
                contracts,
                initializer,
                methods,
                metadata,
                line,
                column,
                ..
            } => {
                let Some(declaration) = self.declaration(module, name) else {
                    return Err(Failure {
                        module,
                        error: CompileError::new(format!("unknown type `{name}`"), *line, *column),
                    });
                };
                *name = declaration.canonical;
                let generics = Self::parameter_names(type_parameters);
                self.resolve_metadata(module, metadata, &generics);
                for contract in contracts {
                    self.resolve_type(module, contract, &generics);
                }
                if let Some(initializer) = initializer {
                    self.resolve_metadata(module, &mut initializer.metadata, &generics);
                    self.resolve_parameters(module, &mut initializer.parameters, &generics);
                    for statement in &mut initializer.body {
                        self.resolve_statement(module, &generics, statement)?;
                    }
                }
                for method in methods {
                    self.resolve_method(module, method, &generics)?;
                }
            }
            Statement::ExtensionProperty {
                receiver,
                ty,
                getter,
                setter,
                module: declaration_module,
                ..
            } => {
                *declaration_module = module;
                let generics = Vec::new();
                self.resolve_type(module, receiver, &generics);
                self.resolve_type(module, ty, &generics);
                self.resolve_body(module, getter, &generics)?;
                if let Some(setter) = setter {
                    self.resolve_body(module, &mut setter.body, &generics)?;
                }
            }
            Statement::Declaration {
                annotation,
                initializer,
                ..
            } => {
                if let Some(annotation) = annotation {
                    self.resolve_type(module, annotation, generics);
                }
                if let Some(initializer) = initializer {
                    self.resolve_expression(module, generics, initializer);
                }
            }
            Statement::Assignment { value, .. } => self.resolve_expression(module, generics, value),
            Statement::FieldAssignment { target, value, .. } => {
                self.resolve_expression(module, generics, target);
                self.resolve_expression(module, generics, value);
            }
            Statement::Return { value, .. } => {
                if let Some(value) = value {
                    self.resolve_expression(module, generics, value);
                }
            }
            Statement::Raise { value, .. } => self.resolve_expression(module, generics, value),
            Statement::Try { body, catches, .. } => {
                for statement in body {
                    self.resolve_statement(module, generics, statement)?;
                }
                for catch in catches {
                    if let Some(declaration) = self.declaration(module, &catch.error_type) {
                        catch.error_type = declaration.canonical.clone();
                        self.record_reference(module, &declaration);
                    }
                    for statement in &mut catch.body {
                        self.resolve_statement(module, generics, statement)?;
                    }
                }
            }
            Statement::Expression(expression) => {
                self.resolve_expression(module, generics, expression)
            }
            Statement::Block(statements) => {
                for statement in statements {
                    self.resolve_statement(module, generics, statement)?;
                }
            }
            Statement::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.resolve_expression(module, generics, condition);
                for statement in then_branch {
                    self.resolve_statement(module, generics, statement)?;
                }
                if let Some(else_branch) = else_branch {
                    self.resolve_statement(module, generics, else_branch)?;
                }
            }
            Statement::For {
                initializer,
                condition,
                post,
                body,
            } => {
                if let Some(initializer) = initializer {
                    self.resolve_statement(module, generics, initializer)?;
                }
                if let Some(condition) = condition {
                    self.resolve_expression(module, generics, condition);
                }
                if let Some(post) = post {
                    self.resolve_statement(module, generics, post)?;
                }
                for statement in body {
                    self.resolve_statement(module, generics, statement)?;
                }
            }
            Statement::Break { .. } | Statement::Continue { .. } => {}
        }
        Ok(())
    }

    /// Заменяет имя объявления на каноническое по совпадению модуля, вида и позиции.
    fn rename_declaration(
        &self,
        module: usize,
        name: &mut String,
        kind: DeclarationKind,
        line: usize,
        column: usize,
    ) {
        if let Some(declaration) = self.declarations.iter().find(|declaration| {
            declaration.module == module
                && declaration.name == *name
                && declaration.kind == kind
                && declaration.line == line
                && declaration.column == column
        }) {
            *name = declaration.canonical.clone();
        }
    }

    /// Разрешает поля: метаданные, типы и значения по умолчанию.
    fn resolve_fields(&mut self, module: usize, fields: &mut [TypeField], generics: &[String]) {
        for field in fields {
            self.resolve_metadata(module, &mut field.metadata, generics);
            self.resolve_type(module, &mut field.ty, generics);
            if let Some(default) = &mut field.default {
                self.resolve_expression(module, generics, default);
            }
        }
    }

    /// Разрешает выражение: присваивает индекс модуля и переписывает переменные на канонические имена с записью ссылок.
    fn resolve_expression(&mut self, module: usize, generics: &[String], expression: &mut Expr) {
        expression.module = module;
        match &mut expression.kind {
            ExprKind::Variable(name) => {
                if let Some(declaration) = self.declaration(module, name) {
                    *name = declaration.canonical.clone();
                    self.record_reference(module, &declaration);
                }
            }
            ExprKind::Array(elements) => {
                for element in elements {
                    self.resolve_expression(module, generics, element);
                }
            }
            ExprKind::Unary { value, .. } => self.resolve_expression(module, generics, value),
            ExprKind::Binary { left, right, .. } => {
                self.resolve_expression(module, generics, left);
                self.resolve_expression(module, generics, right);
            }
            ExprKind::TypeCheck {
                value,
                checked_type,
                ..
            } => {
                self.resolve_expression(module, generics, value);
                let original_name = match checked_type {
                    Type::Named { name, .. } => Some(name.clone()),
                    _ => None,
                };
                self.resolve_type(module, checked_type, generics);
                if let Some(original_name) = original_name
                    && let Some(declaration) = self.declaration(module, &original_name)
                {
                    self.record_reference(module, &declaration);
                }
            }
            ExprKind::Call { callee, arguments } => {
                self.resolve_expression(module, generics, callee);
                Self::resolve_arguments(self, module, generics, arguments);
            }
            ExprKind::MetadataOf { arguments } => {
                for argument in arguments {
                    if let ExprKind::Variable(name) = &mut argument.value.kind
                        && let Some(declaration) = self.declaration(module, name)
                        && matches!(
                            declaration.kind,
                            DeclarationKind::Type | DeclarationKind::Contract
                        )
                    {
                        *name = declaration.canonical;
                    } else {
                        self.resolve_expression(module, generics, &mut argument.value);
                    }
                }
            }
            ExprKind::ReflectionQuery { target, schema, .. } => {
                self.resolve_expression(module, generics, target);
                if let Type::Named { name, .. } = schema {
                    if let Some(declaration) = self.metadata_declaration(module, name) {
                        *name = declaration.canonical;
                    } else if name == "Env" {
                        *name = super::env::ENV_SCHEMA.to_string();
                    }
                }
            }
            ExprKind::Lambda {
                type_parameters,
                parameters,
                body,
            } => {
                let mut generics = generics.to_vec();
                generics.extend(Self::parameter_names(type_parameters));
                for parameter in type_parameters {
                    for constraint in &mut parameter.constraints {
                        self.resolve_type(module, constraint, &generics);
                    }
                }
                self.resolve_parameters(module, parameters, &generics);
                self.resolve_expression(module, &generics, body);
            }
            ExprKind::Match { target, arms } => {
                self.resolve_expression(module, generics, target);
                for arm in arms {
                    match &mut arm.pattern {
                        Pattern::Wildcard => {}
                        Pattern::Value(value) => self.resolve_expression(module, generics, value),
                        Pattern::Variant { enum_name, .. } => {
                            if let Some(declaration) = self.declaration(module, enum_name) {
                                *enum_name = declaration.canonical.clone();
                                self.record_reference(module, &declaration);
                            }
                        }
                    }
                    self.resolve_expression(module, generics, &mut arm.body);
                }
            }
            ExprKind::Propagate { value } => self.resolve_expression(module, generics, value),
            ExprKind::StructLiteral { name, arguments } => {
                if let Some(declaration) = self.declaration(module, name) {
                    *name = declaration.canonical.clone();
                    self.record_reference(module, &declaration);
                }
                Self::resolve_arguments(self, module, generics, arguments);
            }
            ExprKind::Index { target, index } => {
                self.resolve_expression(module, generics, target);
                self.resolve_expression(module, generics, index);
            }
            ExprKind::Property { target, name } => {
                if let ExprKind::Variable(alias) = &target.kind
                    && let Some(declaration) = self.imported_alias(module, alias, name)
                {
                    expression.kind = ExprKind::Variable(declaration.canonical.clone());
                    self.record_reference(module, &declaration);
                    return;
                }
                self.resolve_expression(module, generics, target);
            }
            ExprKind::Number(_) | ExprKind::String(_) | ExprKind::Boolean(_) | ExprKind::Null => {}
        }
    }

    /// Разрешает значения аргументов вызова.
    fn resolve_arguments(
        &mut self,
        module: usize,
        generics: &[String],
        arguments: &mut [Argument],
    ) {
        for argument in arguments {
            self.resolve_expression(module, generics, &mut argument.value);
        }
    }

    /// Записывает ссылку на объявление как ссылку времени выполнения (контракты и метаданные не записываются).
    fn record_reference(&mut self, module: usize, declaration: &Declaration) {
        if !matches!(
            declaration.kind,
            DeclarationKind::Contract | DeclarationKind::Metadata
        ) {
            self.runtime_references
                .insert((module, declaration.canonical.clone()));
        }
    }
}

/// Возвращает индекс метаописания модуля в списке по указателю.
fn meta_id(metas: &[ModuleMeta], meta: &ModuleMeta) -> usize {
    metas
        .iter()
        .position(|candidate| std::ptr::eq(candidate, meta))
        .unwrap()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::super::ast::{ExprKind, FunctionBody, Statement, Type};
    use super::{ResolvedProject, load_project};

    static PROJECT_ID: AtomicUsize = AtomicUsize::new(0);

    fn try_resolve_project(files: &[(&str, &str)]) -> Result<ResolvedProject, String> {
        let id = PROJECT_ID.fetch_add(1, Ordering::Relaxed);
        let root = PathBuf::from("target")
            .join("resolver-tests")
            .join(id.to_string());
        for (path, source) in files {
            let path = root.join("src").join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, source).unwrap();
        }
        let entry = root.join("src/app/main/Main.lynx");
        let result = load_project(&entry);
        std::fs::remove_dir_all(root).unwrap();
        result
    }

    fn resolve_project(files: &[(&str, &str)]) -> ResolvedProject {
        try_resolve_project(files).unwrap()
    }

    #[test]
    fn resolves_metadata_declarations_and_all_usages_across_modules() {
        let project = resolve_project(&[
            (
                "app/main/Main.lynx",
                "package app.main\n\
                 import app.meta.{Route, Inject}\n\
                 @Route(path = \"/type\") public type Config {\n\
                     @Route(path = \"/field\") value: String\n\
                 }\n\
                 @Route(path = \"/contract\") contract Api {\n\
                     @Route(path = \"/contract method\") fun current(): String\n\
                 }\n\
                 @Route(path = \"/extend\") extend type Config {\n\
                     @Inject init(@Inject value: String, @Inject other: String) {\n\
                         self.value = value\n\
                     }\n\
                     @Route(path = \"/method\") fun load(): String = self.value\n\
                 }\n\
                 @Route(path = \"/function\") fun run(@Inject value: String): String = value",
            ),
            (
                "app/meta/Metadata.lynx",
                "package app.meta\n\
                 public metadata Route targets[Type, TypeField, Contract, ContractMethod, ExtendType, ExtendTypeMethod, Method] { path: String }\n\
                 public metadata Inject targets[Initializer, Parameter] {}\n\
                 private metadata Hidden targets[Type] {}",
            ),
        ]);

        assert!(project.declarations.iter().any(|declaration| {
            declaration.canonical == "app.meta.Route"
                && declaration.kind == super::DeclarationKind::Metadata
        }));
        assert!(project.declarations.iter().any(|declaration| {
            declaration.canonical == "app.meta.Inject"
                && declaration.kind == super::DeclarationKind::Metadata
        }));
        assert!(project.statements.iter().any(|statement| matches!(
            statement,
            Statement::Metadata { name, .. } if name == "app.meta.Route"
        )));

        let Statement::Type {
            metadata, fields, ..
        } = project
            .statements
            .iter()
            .find(|statement| matches!(statement, Statement::Type { .. }))
            .unwrap()
        else {
            unreachable!();
        };
        assert_eq!(metadata[0].name, "app.meta.Route");
        assert_eq!(fields[0].metadata[0].name, "app.meta.Route");

        let Statement::Contract {
            metadata, methods, ..
        } = project
            .statements
            .iter()
            .find(|statement| matches!(statement, Statement::Contract { .. }))
            .unwrap()
        else {
            unreachable!();
        };
        assert_eq!(metadata[0].name, "app.meta.Route");
        assert_eq!(methods[0].metadata[0].name, "app.meta.Route");

        let Statement::ExtendType {
            metadata,
            initializer: Some(initializer),
            methods,
            ..
        } = project
            .statements
            .iter()
            .find(|statement| matches!(statement, Statement::ExtendType { .. }))
            .unwrap()
        else {
            unreachable!();
        };
        assert_eq!(metadata[0].name, "app.meta.Route");
        assert_eq!(initializer.metadata[0].name, "app.meta.Inject");
        assert!(
            initializer
                .parameters
                .iter()
                .all(|parameter| parameter.metadata[0].name == "app.meta.Inject")
        );
        assert_eq!(methods[0].metadata[0].name, "app.meta.Route");

        let Statement::Function {
            metadata,
            parameters,
            ..
        } = project
            .statements
            .iter()
            .find(|statement| matches!(statement, Statement::Function { .. }))
            .unwrap()
        else {
            unreachable!();
        };
        assert_eq!(metadata[0].name, "app.meta.Route");
        assert_eq!(parameters[0].metadata[0].name, "app.meta.Inject");
        assert!(
            !project
                .runtime_references
                .iter()
                .any(|(_, name)| name.starts_with("app.meta."))
        );
    }

    #[test]
    fn rejects_import_of_private_metadata() {
        let error = match try_resolve_project(&[
            (
                "app/main/Main.lynx",
                "package app.main\nimport app.meta.Secret\n@Secret type Main",
            ),
            (
                "app/meta/Metadata.lynx",
                "package app.meta\nprivate metadata Secret targets[Type] {}",
            ),
        ]) {
            Ok(_) => panic!("private metadata import unexpectedly succeeded"),
            Err(error) => error,
        };
        assert!(error.contains("no public declaration `Secret` in package `app.meta`"));
    }

    #[test]
    fn allows_same_metadata_name_in_different_packages() {
        let project = resolve_project(&[
            (
                "app/main/Main.lynx",
                "package app.main\n\
                 import app.first.Route\n\
                 import app.second.Other\n\
                 @Route type Main",
            ),
            (
                "app/first/Metadata.lynx",
                "package app.first\npublic metadata Route targets[Type] {}",
            ),
            (
                "app/second/Metadata.lynx",
                "package app.second\n\
                 public metadata Route targets[Type] {}\n\
                 public metadata Other targets[] {}",
            ),
        ]);

        let Statement::Type { metadata, .. } = project
            .statements
            .iter()
            .find(|statement| matches!(statement, Statement::Type { .. }))
            .unwrap()
        else {
            unreachable!();
        };
        assert_eq!(metadata[0].name, "app.first.Route");
        for name in ["app.first.Route", "app.second.Route"] {
            assert!(project.statements.iter().any(|statement| matches!(
                statement,
                Statement::Metadata { name: declaration, .. } if declaration == name
            )));
        }
    }

    #[test]
    fn resolves_generic_scopes_across_modules() {
        let project = resolve_project(&[
            (
                "app/main/Main.lynx",
                "package app.main\n\
                 import app.model.Box\n\
                 import app.model.Named\n\
                 import app.model.R\n\
                 fun <T: Named, R> Box<T>.convert(value: R): R {\n\
                     val identity: <R>(R) -> R = { <R> item: R -> item }\n\
                     return identity(value)\n\
                 }",
            ),
            (
                "app/model/Model.lynx",
                "package app.model\n\
                 public type T\n\
                 public type R\n\
                 public type Box<T> { value: T }\n\
                 public contract Named {}\n\
                 public enum Error<T> { Value(T) }\n\
                 public fun make(): R = R {}\n\
                 extend type Box<T> {\n\
                     fun <R: Named> map(\n\
                         transform: (T) -> R,\n\
                         fallback: R = make()\n\
                     ): Box<R> throws { Error<R> } {\n\
                         val identity: <R>(R) -> R = { <R> value: R -> value }\n\
                         return Box { value: identity(transform(self.value)) }\n\
                     }\n\
                 }",
            ),
        ]);

        let main_module = project
            .modules
            .iter()
            .find(|module| module.package == "app.main")
            .unwrap()
            .id;
        assert!(
            !project
                .runtime_references
                .iter()
                .any(|(consumer, _)| *consumer == main_module)
        );

        let extension = project
            .statements
            .iter()
            .find_map(|statement| match statement {
                Statement::Function {
                    receiver: Some(_), ..
                } => Some(statement),
                _ => None,
            })
            .unwrap();
        let Statement::Function {
            type_parameters,
            receiver: Some(Type::Named { name, arguments }),
            parameters,
            return_type,
            body,
            ..
        } = extension
        else {
            unreachable!();
        };
        assert_eq!(
            type_parameters[0].constraints[0].to_string(),
            "app.model.Named"
        );
        assert_eq!(name, "app.model.Box");
        assert_eq!(arguments[0].to_string(), "T");
        assert_eq!(parameters[0].ty.to_string(), "R");
        assert_eq!(return_type.to_string(), "R");
        assert_generic_lambda(body);

        let extend = project
            .statements
            .iter()
            .find_map(|statement| match statement {
                Statement::ExtendType { name, .. } if name == "app.model.Box" => Some(statement),
                _ => None,
            })
            .unwrap();
        let Statement::ExtendType { methods, .. } = extend else {
            unreachable!();
        };
        let method = &methods[0];
        assert_eq!(
            method.type_parameters[0].constraints[0].to_string(),
            "app.model.Named"
        );
        assert_eq!(method.parameters[0].ty.to_string(), "(T) -> R");
        assert_eq!(method.parameters[1].ty.to_string(), "R");
        assert_eq!(method.return_type.to_string(), "app.model.Box<R>");
        assert_eq!(method.throws[0].to_string(), "app.model.Error<R>");
        let default = method.parameters[1].default.as_ref().unwrap();
        let ExprKind::Call { callee, .. } = &default.kind else {
            panic!("expected default function call");
        };
        let ExprKind::Variable(name) = &callee.kind else {
            panic!("expected named default function");
        };
        assert_eq!(name, "app.model.make");
        assert_generic_lambda(&method.body);

        let model_module = project
            .modules
            .iter()
            .find(|module| module.package == "app.model")
            .unwrap()
            .id;
        for name in ["app.model.Box", "app.model.make", "app.model.R"] {
            assert!(
                project
                    .runtime_references
                    .contains(&(model_module, name.to_string())),
                "missing runtime reference to {name}"
            );
        }
    }

    fn assert_generic_lambda(body: &FunctionBody) {
        let FunctionBody::Block(statements) = body else {
            panic!("expected block body");
        };
        let Statement::Declaration {
            annotation: Some(Type::Function {
                type_parameters, ..
            }),
            initializer: Some(initializer),
            ..
        } = &statements[0]
        else {
            panic!("expected generic function annotation");
        };
        assert_eq!(type_parameters[0].name, "R");
        let ExprKind::Lambda {
            type_parameters,
            parameters,
            ..
        } = &initializer.kind
        else {
            panic!("expected generic lambda");
        };
        assert_eq!(type_parameters[0].name, "R");
        assert_eq!(parameters[0].ty.to_string(), "R");
    }
}
