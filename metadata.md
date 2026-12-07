# Предложение по метаданным в Lynx

> **Статус:** базовые объявления `metadata`, оператор `@`, нормализация,
> `MetadataTable` и compile-time обработчик `@Env` реализованы. Сохранение
> `runtime metadata`, `metadataOf` и описанные ниже reflection-типы пока не
> реализованы в компиляторе.

## Основной подход

Метаданные предлагается сделать типизированными декларациями времени компиляции.
Они описывают другие объявления, но сами по себе ничего не выполняют. Конкретные
compiler-pass'ы, например Env или DI, читают метаданные и генерируют код.

Это не runtime-декораторы TypeScript. По умолчанию метаданные полностью стираются
и не увеличивают размер или время выполнения сгенерированного JavaScript. Если
значения нужны пользовательскому коду во время выполнения, соответствующая схема
явно объявляется как `runtime metadata`.

Цели проектирования:

- единый синтаксис для всех поддерживаемых объявлений;
- проверка имён, аргументов, типов и места использования во время компиляции;
- канонические имена и обычные правила модулей и видимости;
- отсутствие runtime-затрат для compile-time метаданных;
- типизированный доступ без чтения аргументов через непроверяемые строки;
- отсутствие неявного поведения: метаданные что-то делают только при наличии
  соответствующего обработчика.

## Объявление метаданных

Возможный синтаксис:

```lynx
metadata Env targets[TypeField] {
    name: String
    required: Boolean = true
}

metadata Route targets[Contract, ContractMethod, ExtendTypeMethod] {
    path: String
}

metadata Scope targets[ExtendType] {
    value: String
}
```

Схема определяет:

- имя метаданных;
- допустимые места использования (`targets`);
- обязательные и необязательные аргументы;
- типы аргументов;
- значения по умолчанию.

`@Env` и другие встроенные метаданные должны использовать тот же механизм, что и
пользовательские. Встроенность означает только наличие обработчика в компиляторе
и автоматическую доступность схемы из core.

### Поддерживаемые места использования

Первая версия должна поддерживать:

```text
Method
Type
ExtendType
Contract
ContractMethod
ExtendTypeMethod
TypeField
Initializer
Parameter
```

`Method` относится к обычным функциям, если их поддержка будет включена в первую
реализацию. Методы контрактов и методы `extend type` сейчас представлены общим
AST-узлом `TypeMethod`; конкретный target может определять checker по контексту
объявления. `Initializer` относится к объявлению `init`, а `Parameter` — к каждому
параметру функции, метода или инициализатора независимо от его позиции.

В дальнейшем тот же механизм можно распространить на поля контрактов и свойства
расширения.

### Примеры использования

Метаданные на полях типа:

```lynx
type Config {
    @Env(name = "DB_HOST", required = true)
    dbHost: String

    @Env(name = "DB_PASSWORD", required = true)
    dbPassword: String
}
```

Метаданные на контракте и его методах:

```lynx
@Route(path = "/users")
contract UserController {
    @Route(path = "/current")
    fun current(): User
}
```

Метаданные на блоке `extend type` и его методах:

```lynx
@Scope(value = "request")
extend type UserService {
    @Route(path = "/load")
    fun load(): User {
        // ...
    }
}
```

Метаданные на инициализаторе и каждом его параметре:

```lynx
metadata Inject targets[Initializer, Parameter] {}

extend type UserService {
    @Inject
    init(
        @Inject userRepository: UserRepository,
        @Inject config: Config
    ) {
        // ...
    }
}
```

Метаданные размещаются перед объявлением. Если у объявления есть модификатор
видимости, рекомендуемый порядок — метаданные, затем `public` или `private`, затем
само объявление.

## Значения аргументов

Аргументы метаданных должны быть compile-time константами, а не произвольными
выражениями с побочными эффектами:

```lynx
@Route(path = "/users")       // допустимо
@Env(name = "DB_" + "HOST")   // допустимо при поддержке const-eval
@Route(path = readConfig())   // недопустимо
```

Для первой реализации достаточно:

- `String`, `Number`, `Boolean` и `null`;
- массивов констант;
- позиционных и именованных аргументов;
- значений по умолчанию.

Позже можно добавить ссылки на варианты `enum`, вложенные метаданные и более
широкий набор константных выражений.

После семантической проверки аргументы должны нормализоваться: именованные
аргументы ставятся в порядок параметров схемы, а пропущенные необязательные
аргументы получают значения по умолчанию. Обработчики Env и DI не должны повторно
реализовывать разбор аргументов.

Повторное применение одной схемы к одному объявлению по умолчанию запрещено.
Поддержку повторяющихся метаданных можно добавить через отдельное объявление
`repeatable metadata` после стабилизации базовой модели.

## Доступ к метаданным

Необходимо разделить доступ во время компиляции и во время выполнения.

### Доступ из compiler-pass

Env, DI и другие встроенные обработчики получают уже проверенные значения через
внутреннюю таблицу метаданных:

```rust
let env = metadata_table
    .get(field_id, "core.Env")
    .expect("checked metadata");

let variable_name = env.string("name");
let required = env.boolean("required");
```

Обработчик получает каноническое имя схемы и нормализованные типизированные
значения. Он не работает с исходным текстом аргументов и не повторяет вывод типов.

### Доступ из Lynx во время выполнения

Runtime-доступ разрешён только для схем, объявленных как `runtime metadata`:

```lynx
runtime metadata Env targets[TypeField] {
    name: String
    required: Boolean = true
}
```

Предлагается встроенная функция `metadataOf(...)` и типизированные операции:

```text
get<M>()  -> M?        // одни метаданные или null
all<M>()  -> Array<M>  // все значения, включая repeatable
has<M>()  -> Boolean
```

`get<M>()` и `all<M>()` являются compiler-intrinsic операциями: компилятор знает
`M`, проверяет runtime-сохранение схемы и формирует правильный статический тип
результата.

Пример доступа к метаданным поля:

```lynx
val field = metadataOf(Config).field("dbHost")

if field != null {
    val env = field.get<Env>()

    if env != null {
        println(env.name)
        println(toString(env.required))
    }
}
```

Пример доступа к метаданным метода `extend type`:

```lynx
val extension = metadataOf(UserService).extensions[0]

if extension != null {
    val method = extension.method("load")

    if method != null {
        val route = method.get<Route>()

        if route != null {
            println(route.path)
        }
    }
}
```

Пример доступа к метаданным самого блока расширения:

```lynx
val extension = metadataOf(UserService).extensions[0]

if extension != null {
    val scope = extension.get<Scope>()

    if scope != null {
        println(scope.value)
    }
}
```

Пример доступа к контракту и его методу:

```lynx
val contractInfo = metadataOf(UserController)
val contractRoute = contractInfo.get<Route>()

val method = contractInfo.method("current")
if method != null {
    val route = method.get<Route>()

    if route != null {
        println(route.path)
    }
}
```

Хотя контракт стирается и не имеет JavaScript-класса, `metadataOf(UserController)`
разрешается компилятором в ссылку на его таблицу метаданных. Создавать runtime-класс
контракта для этого не требуется.

### Reflection-дескрипторы

Условная модель стандартной библиотеки:

```text
TypeInfo
  fields: Array<FieldInfo>
  extensions: Array<ExtensionInfo>
  field(name): FieldInfo?

ContractInfo
  methods: Array<MethodInfo>
  method(name): MethodInfo?

ExtensionInfo
  methods: Array<MethodInfo>
  method(name): MethodInfo?

FieldInfo
  name: String
  get<M>(): M?
  all<M>(): Array<M>
  has<M>(): Boolean

MethodInfo
  name: String
  get<M>(): M?
  all<M>(): Array<M>
  has<M>(): Boolean
```

`ContractInfo` и `ExtensionInfo` также поддерживают `get`, `all` и `has` для
метаданных соответствующего объявления.

Поиск поля или метода по динамическому имени возвращает nullable-дескриптор.
В дальнейшем можно добавить перегрузки с литеральными именами, для которых
компилятор проверяет существование члена и возвращает non-nullable дескриптор.

### Проверка runtime-сохранения

Обращение к обычной compile-time схеме через reflection должно быть ошибкой
компиляции, а не молча возвращать `null`:

```text
metadata `Env` is not retained at runtime; declare it as `runtime metadata Env`
```

Это не относится к внутреннему доступу из compiler-pass: compile-time обработчик
может читать обычные метаданные независимо от runtime-сохранения.

### Наследование

Предлагаются следующие правила:

- метаданные контракта не копируются автоматически в реализующий тип;
- метаданные метода контракта не копируются в реализацию метода;
- метаданные `extend type` относятся только к конкретному блоку расширения;
- метаданные метода относятся только к конкретному объявлению;
- `get` и `all` возвращают непосредственно объявленные значения.

Если наследование понадобится, его следует добавить отдельно, например через
`inherited metadata` и `getInherited<M>()`. Неявное наследование создало бы
конфликты при реализации нескольких контрактов.

## Env как обработчик метаданных

`@Env` является примером compile-time потребителя общей системы:

```lynx
type Config {
    @Env(name = "DB_HOST")
    dbHost: String

    @Env(name = "DB_PASSWORD")
    dbPassword: String

    @Env(name = "DB_PORT")
    dbPort: Number = 5432

    @Env(name = "DB_PROXY")
    proxy: String?
}
```

Env-pass находит поля с соответствующими метаданными и генерирует статический
`Config.fromEnv()` с проверяемыми ошибками. Для обязательных строковых полей
результат упрощённо выглядит так:

```js
static fromEnv() {
    const dbHost = process.env.DB_HOST;
    if (dbHost === undefined) {
        throw new EnvError$Missing("DB_HOST", "Config.dbHost");
    }

    const dbPassword = process.env.DB_PASSWORD;
    if (dbPassword === undefined) {
        throw new EnvError$Missing("DB_PASSWORD", "Config.dbPassword");
    }

    return new Config(dbHost, dbPassword);
}
```

Метод имеет результат `Config` и декларирует `throws { EnvError }`. Поддерживаются
поля `String`, `Number`, `Boolean` и их nullable-варианты. Nullable-поле по умолчанию
optional и получает `null` при отсутствии переменной. Default поля используется вместо
ошибки отсутствия. Для non-nullable поля `required = false` допускается только при
наличии default; отсутствие обязательного значения приводит к `EnvError.Missing`.

Значения `Number` преобразуются через JavaScript `Number` и должны быть непустыми и
конечными, иначе возникает `EnvError.InvalidNumber`. Boolean принимает только строки
`"true"` и `"false"`, иначе возникает `EnvError.InvalidBoolean`.

Runtime-таблица метаданных для этого не нужна. Обращения к `process.env`
генерируются напрямую, каждая переменная читается один раз, reflection в итоговом
JavaScript отсутствует.

## Представление в AST

Предлагается добавить общий узел использования метаданных:

```rust
pub(crate) struct MetadataUsage {
    pub(crate) name: String,
    pub(crate) arguments: Vec<Argument>,
    pub(crate) line: usize,
    pub(crate) column: usize,
}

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
```

Поле `metadata: Vec<MetadataUsage>` добавляется в:

- `TypeMethod`;
- `TypeField`;
- `TypeInitializer`;
- `Parameter`;
- `Statement::Type`;
- `Statement::Contract`;
- `Statement::ExtendType`;
- `Statement::Function`, если обычные функции входят в первую реализацию.

Для схемы добавляется отдельный узел:

```rust
Statement::Metadata {
    name: String,
    visibility: Visibility,
    module: usize,
    targets: Vec<MetadataTarget>,
    parameters: Vec<Parameter>,
    retained_at_runtime: bool,
    line: usize,
    column: usize,
}
```

Сырые `MetadataUsage` остаются в AST. Проверенные значения лучше хранить отдельно,
не заменяя исходные выражения и не теряя диагностические позиции.

## Парсинг

В лексер необходимо добавить символ `@`. В парсере появляется общий метод:

```rust
fn parse_metadata(&mut self) -> Result<Vec<MetadataUsage>, CompileError>
```

Он читает последовательность конструкций:

```text
@ Identifier ( "(" MetadataArguments? ")" )?
```

Общий метод вызывается перед поддерживаемыми объявлениями, полями, методами,
инициализаторами и каждым параметром. Не требуется отдельная реализация синтаксиса
для каждого target.

Необходимо сохранять позиции использования схемы и каждого аргумента, чтобы ошибки
указывали на конкретный неверный фрагмент. Разбор должен корректно обрабатывать
переводы строк, `;`, `}` и незавершённый ввод.

## Проверка и разрешение имён

В `Checker` добавляются описания схем и проверенные значения:

```rust
struct MetadataInfo {
    targets: Vec<MetadataTarget>,
    parameters: Vec<Parameter>,
    retained_at_runtime: bool,
}

struct CheckedMetadata {
    canonical_name: String,
    values: Vec<MetadataValue>,
}
```

Проверяются:

- существование и видимость схемы;
- допустимость target;
- наличие обязательных аргументов;
- отсутствие неизвестных и повторных аргументов;
- соответствие типов значений схеме;
- константность значений;
- допустимость повторного применения схемы;
- допустимость runtime-доступа к схеме.

В модульной системе добавляется `DeclarationKind::Metadata`. Схемы используют
обычные `package`, `import`, `public` и `private`. Resolver заменяет локальное имя
использования на каноническое, например `app.config.Env`.

Compile-time метаданные не добавляются в `runtime_references`. JavaScript-импорт
нужен только тогда, когда сохранённые метаданные или сгенерированный обработчиком
код действительно ссылаются на runtime-объявления другого модуля.

## Хранение проверенных значений

После проверки формируется `MetadataTable`, доступная обработчикам и генератору.
На первом этапе ключом может быть идентификатор AST-узла с `ModuleId`, строкой и
столбцом. Использовать только `(line, column)` нельзя, поскольку позиции из разных
файлов совпадают.

Для стабильного runtime API предпочтительнее ввести отдельные
`DeclarationId`/`MemberId`. Строка и столбец меняются после форматирования и не
должны становиться публичной стабильной идентичностью объявления.

## Генерация runtime-метаданных

По умолчанию генератор ничего не выводит. Для `runtime metadata` он создаёт
компактные таблицы только для сохранённых схем и фактически используемых
reflection-запросов.

Таблицы должны поддерживать не только классы типов, но и стираемые контракты и
отдельные блоки `extend type`. Поэтому нельзя ограничиться добавлением статического
свойства к JavaScript-классу.

Генерация должна избегать единого глобального реестра всех объявлений проекта.
Предпочтительны таблицы модулей и прямые ссылки на нужные значения, чтобы
неиспользуемые метаданные не удерживались в итоговом JavaScript.

## Место в конвейере компиляции

Предлагаемый конвейер:

```text
Lexer/Parser
  → AST с MetadataUsage
  → Resolver пакетов и импортов
  → Checker схем, targets и аргументов
  → MetadataTable
  → Env/DI и другие compiler-pass'ы
  → Generator
```

Первую реализацию можно выполнить без отдельного IR, передав `MetadataTable`
обработчикам и генератору по аналогии с таблицами разрешённых расширений. Если
количество обработчиков вырастет, имеет смысл объединить проверенный AST и
сопутствующие таблицы в `CheckedProgram`.

## Этапы реализации

1. Добавить `@`, объявления `metadata`, разбор использования и хранение в AST.
2. Добавить модули, видимость, канонические имена и проверку targets/аргументов.
3. Нормализовать значения и сформировать `MetadataTable`; обычные метаданные
   полностью стирать.
4. Реализовать `@Env` как первого встроенного потребителя и проверить его работу
   в Node.js.
5. Добавить `runtime metadata`, `metadataOf` и типизированные reflection-дескрипторы.
6. При появлении нескольких независимых потребителей рассмотреть стабильный API
   compiler-pass'ов, `DeclarationId` и отдельный `CheckedProgram`.

Не рекомендуется начинать с произвольных runtime-декораторов, автоматического
наследования или динамически загружаемых плагинов компилятора.

## Тестирование

Необходимы как минимум следующие группы тестов:

- разбор и генерация для каждого поддерживаемого target;
- позиционные и именованные аргументы, defaults и массивы;
- неизвестная схема, неверный target, отсутствующий или повторный аргумент;
- несовместимый тип и неконстантное значение;
- повторное применение не-repeatable схемы;
- импорт, видимость и одинаковые имена схем в разных пакетах;
- отсутствие JavaScript-импортов и runtime-кода для compile-time метаданных;
- ошибка reflection-доступа к не сохранённой схеме;
- runtime `get`, `all`, `has`, отсутствующие значения и неизвестные имена членов;
- независимость метаданных контракта, реализации и разных блоков `extend type`;
- сквозной Env-сценарий: обязательные, optional и default-значения, ошибки
  преобразования и запуск сгенерированного JavaScript в Node.js.
