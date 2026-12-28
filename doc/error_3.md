# Новый механизм обработки ошибок Lynx

> **Статус:** принятая целевая модель. Основная спецификация находится в `README.md`;
> этот документ подробно описывает мотивацию и правила двух каналов.

Используется модель **«два канала отказов и явные границы восстановления»**. Она объединяет пользовательские и системные ошибки в одном runtime-механизме, но применяет к ним разные правила типизации.

Главный компромисс: системные ошибки можно перехватить где угодно, но они не перечисляются в `throws`. Иначе почти каждая функция должна была бы объявлять `TypeError`, `ReferenceError`, `RangeError` и ошибки всех используемых JS-библиотек.

## 1. Два вида завершения с ошибкой

### Ожидаемые ошибки — `Error`

Это предусмотренные результаты операции:

- неверный формат ввода;
- файл не найден;
- доступ запрещён;
- сеть недоступна;
- библиотека не поддерживает переданный формат.

Они входят в сигнатуру через `throws` и обязаны быть обработаны или распространены.

### Системные отказы — `Fault`

Это отказы среды или нарушения предположений программы:

- `ReferenceError`;
- `TypeError`;
- `RangeError`;
- `SyntaxError` из внешнего parser;
- `DOMException`;
- произвольное значение, выброшенное JS-библиотекой;
- нарушение внутреннего инварианта Lynx.

Они автоматически распространяются вверх по стеку. Их можно перехватить, но компилятор не требует этого.

Таким образом:

```text
fun parse(): Number throws { ParseError }
```

означает:

> Функция может вернуть `Number`, завершиться ожидаемой `ParseError` или системным `Fault`.

Отсутствие `throws` означает отсутствие ожидаемых ошибок, но не гарантирует отсутствие системных отказов.

## 2. Пользовательские ошибки

Для пользовательских ошибок предлагается отдельная номинальная конструкция:

```lynx
error ParseError {
  EmptyInput,
  InvalidNumber(String),
}

fun parse(text: String): Number throws { ParseError } {
  if text.length == 0 {
    raise ParseError.EmptyInput
  }

  return parseDigits(text)
}
```

Распространение выполняется через префиксный `try`:

```lynx
fun load(text: String): Number throws { ParseError } {
  val value = try parse(text)
  return value
}
```

`try` распространяет только ожидаемые ошибки. Системный `Fault` проходит через любую функцию автоматически и не требует дополнительного синтаксиса.

### `throws` является множеством

Порядок ошибок не имеет значения:

```lynx
fun first(): Number throws { IoError, ParseError }
fun second(): Number throws { ParseError, IoError }
```

Такие сигнатуры эквивалентны.

Функция с меньшим множеством ошибок может использоваться там, где допускается большее:

```text
() -> Number throws {}             ⊆ () -> Number throws { ParseError }
() -> Number throws { ParseError } ⊆ () -> Number throws { ParseError, IoError }
```

Для высокоуровневых функций поддерживается полиморфизм эффектов:

```lynx
fun <T, E> invoke(action: () -> T throws { E }): T throws { E } {
  return try action()
}
```

## 3. Обработка через `do`, `catch fault` и `finally`

Предлагается разделить обработку двух каналов синтаксически:

```lynx
fun render(text: String): String {
  do {
    val number = parse(text)
    return toString(number)
  } catch (error: ParseError.EmptyInput) {
    return "empty"
  } catch (error: ParseError.InvalidNumber(value)) {
    return "invalid: " + value
  } catch fault (error: TypeError) {
    return "runtime type failure"
  } catch fault (error: ReferenceError) {
    return "missing runtime binding"
  } finally {
    cleanup()
  }
}
```

Правила:

- обычный `catch` обрабатывает только пользовательские ошибки;
- `catch fault` обрабатывает только системные отказы;
- необработанные пользовательские ошибки должны входить в `throws` текущей функции;
- необработанный `Fault` автоматически продолжает распространяться;
- `finally` выполняется при успехе, `raise`, `Fault`, `return`, `break` и `continue`;
- `rethrow` повторно выбрасывает текущую ошибку с сохранением исходного канала и стека.

Перехват всех системных ошибок возможен:

```lynx
do {
  execute()
} catch fault (error: Fault) {
  reportFatal(error)
}
```

Такой перехват предназначен для границ приложения: HTTP request, worker, event handler, входная точка программы. Для обычной бизнес-логики он не нужен.

## 4. Единая иерархия системных ошибок

Все системные ошибки имеют общий базовый тип:

```text
Fault
├── ReferenceError
├── TypeError
├── RangeError
├── SyntaxError
├── EvalError
├── URIError
├── AggregateError
├── DomError
├── LynxInvariantError
├── ExternalError
└── UnknownThrownValue
```

Общая информация об ошибке:

```lynx
record FaultInfo {
  name: String
  message: String
  stack: String | Undefined
  cause: Unknown
  context: Array<String>
}
```

`cause` содержит исходное JS-значение без клонирования. Для `throw null`, `throw undefined`, строки или объекта создаётся `UnknownThrownValue`, но исходное значение остаётся доступным.

Специализированные типы позволяют писать:

```lynx
catch fault (error: RangeError) {
  ...
}
```

При этом `UnknownThrownValue` гарантирует, что система работает даже с библиотеками, которые выбрасывают значения, не являющиеся `Error`.

## 5. Граница с JavaScript

Каждый external-вызов имеет неявную возможность завершиться `Fault`. Никаких дополнительных аннотаций для этого не требуется:

```lynx
@JsImport(module = "library", name = "decode")
external fun decode(text: String): Value
```

Если библиотека выбросила `TypeError`, Lynx получает системный `TypeError`. Если выброшена строка или `null` — `UnknownThrownValue`.

### Преобразование ошибок библиотеки в пользовательские

Если конкретное JS-исключение является ожидаемой частью API, подключается преобразователь:

```lynx
error DecodeError {
  InvalidInput(String),
  UnsupportedFormat(String),
  Unknown(FaultInfo),
}

@JsImport(module = "library", name = "decode")
@MapErrors(DecodeError.fromJs)
external fun decode(text: String): Value throws { DecodeError }
```

Преобразователь получает исходное значение и возвращает:

- пользовательскую ошибку — она попадает в канал `throws`;
- `Fault` — ошибка остаётся системной.

Неизвестные ошибки не должны автоматически превращаться в `DecodeError.InvalidInput`. Для них используется `DecodeError.Unknown` либо сохраняется исходный `Fault`.

Если сам преобразователь завершился сбоем, создаётся `ExternalError`, сохраняющий:

- исходную ошибку библиотеки;
- ошибку преобразователя;
- имя адаптера.

## 6. Async и Promise

Оба канала сохраняются и для асинхронных функций. `Promise<T, E = Nothing>` хранит
тип проверяемой ошибки, поэтому она не теряется при передаче Promise как значения:

```lynx
async fun load(): Config throws { ConfigError } {
  val response = try await fetchConfig()
  return try parseConfig(response)
}

val loader: () -> Promise<Config, ConfigError> = load
```

Семантика:

- вызов `async fun` возвращает `Promise<T, E>`;
- `await Promise<T, E>` возвращает `T` и добавляет `E` к ошибкам текущего контекста;
- пользовательская ошибка становится rejection с помеченной Lynx-ошибкой;
- системный отказ становится rejection с исходным `Fault` независимо от `E`;
- `try await` распространяет пользовательскую ошибку;
- системный rejection распространяется автоматически;
- внешний Promise rejection нормализуется через правила соответствующего external-объявления;
- `@Checked external` проверяет результат после разрешения Promise;
- при генерации `.d.ts` параметр `E` стирается;
- повторная обёртка уже нормализованной ошибки запрещена.

Отмена операции должна быть отдельной пользовательской ошибкой, если она ожидается:

```lynx
error RequestError {
  Cancelled,
  Timeout,
  Network(FaultInfo),
}
```

## 7. Callback имеет собственную область ошибок

Ошибки лямбды относятся к её сигнатуре, а не к окружающему `do`:

```lynx
val callback = { ->
  try parse("wrong")
}
```

Такая лямбда получает тип:

```text
() -> Number throws { ParseError }
```

Внешний `do` не может перехватить ошибку callback, вызванного позже. Для асинхронного callback потребуется собственный `do` с обработчиками либо обработка на границе планировщика.

Это правило одинаково действует для:

- обработчиков событий;
- Promise callbacks;
- `map` и `forEach`;
- таймеров;
- JS-библиотек, вызывающих переданную функцию.

## 8. Runtime-представление

Для пользовательских ошибок используется внутренний маркер:

```text
LynxFailure {
  channel: Domain,
  error,
  context,
  stack?
}
```

Для системных ошибок:

```text
LynxFailure {
  channel: Fault,
  fault,
  cause,
  context,
  stack
}
```

Нативный JS `Error` может распространяться без обёртки до первого `catch fault` или внешней границы. Нормализация выполняется только там, где информация действительно нужна.

Контекст добавляется отдельной операцией:

```lynx
context "loading configuration" {
  try loadConfig()
}
```

Она дополняет ошибку новым элементом контекста, не меняя её тип, канал, исходный `cause` и stack trace.

## 9. Пример совместной обработки

```lynx
error ConfigError {
  NotFound(String),
  Invalid(String),
  Unsupported(FaultInfo),
}

fun readConfig(path: String): Config throws { ConfigError } {
  do {
    val text = readFile(path)
    return parseConfig(text)
  } catch (error: FsError.NotFound) {
    raise ConfigError.NotFound(path)
  } catch (error: ParseError.InvalidNumber(value)) {
    raise ConfigError.Invalid(value)
  } catch (error: ParseError.EmptyInput) {
    raise ConfigError.Invalid("empty configuration")
  } catch fault (error: TypeError) {
    raise ConfigError.Unsupported(error.info())
  } finally {
    releaseResources()
  }
}
```

Здесь:

- `FsError` и `ParseError` являются проверяемыми пользовательскими ошибками;
- `TypeError` явно преобразуется в ошибку предметной области;
- остальные системные ошибки продолжают распространяться;
- ресурсы освобождаются при любом завершении.

## 10. Основные инварианты модели

1. Каждая ошибка принадлежит ровно одному каналу: `Error` или `Fault`.
2. Пользовательские ошибки всегда видны в `throws`.
3. Системные ошибки доступны для перехвата, но не загрязняют сигнатуры.
4. Любое JS-значение может стать `Fault`, включая `null` и `undefined`.
5. Исходное значение и stack trace сохраняются.
6. Ошибка не оборачивается повторно при прохождении границ.
7. `finally` работает для обоих каналов.
8. Callback не наследует обработчики места своего создания.
9. Преобразование системной ошибки в пользовательскую всегда явное.
10. `catch fault (Fault)` позволяет построить единую границу восстановления приложения.

Эта модель даёт строгую проверку ожидаемых ошибок через `throws`, одновременно позволяя обрабатывать `ReferenceError`, `TypeError` и произвольные JS-исключения без объявления всего возможного набора системных ошибок в каждой функции.

## 11. Распространение ошибок через префиксный `try`

Поскольку `?` используется в сокращении `T? = T | Null` и в optional-объявлениях, распространение пользовательских ошибок выполняется через **префиксный `try`**.

```lynx
fun load(text: String): Number throws { ParseError } {
  val value = try parse(text)
  return value
}
```

Семантика `try expression`:

- при успехе возвращает обычное значение;
- при пользовательской ошибке досрочно выбрасывает её из текущей функции;
- требует, чтобы тип ошибки входил в `throws` текущей функции;
- системные `Fault` распространяются автоматически и не требуют дополнительного синтаксиса.

Для распространения и обработки ошибок используются разные ключевые слова.

**Распространение ошибки:**

```lynx
val value = try parse(text)
```

**Обработка ошибки:**

```lynx
do {
  val value = parse(text)
  println(toString(value))
} catch (error: ParseError.InvalidNumber(value)) {
  println(value)
} catch fault (error: TypeError) {
  report(error)
}
```

Внутри блока `do` дополнительный префикс не нужен: ошибки уже находятся в области обработчиков.

Для нескольких вызовов можно группировать выражение:

```lynx
val sum = try (parse(first) + parse(second))
```

Без скобок `try` действует только на непосредственно следующее выражение:

```lynx
val sum = (try parse(first)) + (try parse(second))
```

Для асинхронного кода используется сочетание `try await`:

```lynx
val config = try await loadConfig()
```

Таким образом, `?` остаётся частью синтаксиса nullable- и optional-типов, `try` распространяет пользовательские ошибки, а `do` задаёт блок с их явной обработкой через `catch`, `catch fault` и `finally`.
