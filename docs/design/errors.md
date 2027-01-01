# Ошибки `error`, `raise` и `throws`

> **Статус в компиляторе:** частично реализовано. `raise` и `throws` работают с прежней моделью ошибок на основе `enum` (целевой аналог вариантов — `choice`). Объявление `error`, разделение на `Error`/`Fault`, `LynxFailure` и полиморфизм эффектов целевой модели не реализованы.

## Описание

Полный набор форм:

1. `error Name { ... }` с единичным, кортежным и структурным вариантами;
2. `raise Error.Variant` и `raise Error.Variant(...)`;
3. `throws { E }` для одной пользовательской ошибки;
4. `throws { E1, E2 }` как неупорядоченное множество;
5. функциональный тип `() -> T throws { E }`;
6. ковариантное расширение допустимого множества ошибок;
7. полиморфизм эффекта через generic `E`;
8. системный `Fault` и его специализированные типы вне `throws`.

`raise` имеет тип `Nothing`. Пользовательская ошибка должна входить в `throws` или обрабатываться `do`/`catch`. Отсутствие `throws` не исключает `Fault`. Произвольные JS-значения нормализуются с сохранением причины и стека.

## Примеры

Формы 1–2:

```lynx
error ParseError {
  EmptyInput,
  InvalidNumber(String),
  Unexpected { position: Number },
}
raise ParseError.EmptyInput
raise ParseError.InvalidNumber("x")
raise ParseError.Unexpected(position = 1)
```

Формы 3–5:

```lynx
fun parse(): Number throws { ParseError } = ...
fun load(): Number throws { IoError, ParseError } = ...
const parser: () -> Number throws { ParseError } = parse
```

Формы 6–7:

```lynx
const safe: () -> Number = parseWithoutErrors
const wider: () -> Number throws { ParseError, IoError } = safe
fun <T, E> invoke(action: () -> T throws { E }): T throws { E } {
  return try action()
}
```

Форма 8:

```lynx
fun report(error: Fault) {
  println(error.info().message)
}
fun reportType(error: TypeError) {
  report(error)
}
```

## Транспиляция в JavaScript

Форма 1 создаёт tagged-варианты, аналогичные `choice`:

```lynx
error ParseError {
  EmptyInput,
  InvalidNumber(String),
  Unexpected { position: Number },
}
```

```js
const ParseError$EmptyInput = Object.freeze({$tag: 0});
class ParseError$InvalidNumber {
  constructor(_0) {
    this.$tag = 1;
    this._0 = _0;
  }
}
class ParseError$Unexpected {
  constructor(fields) {
    this.$tag = 2;
    this.position = fields.position;
  }
}
```

Форма 2 выбрасывает `LynxFailure` канала `Domain`:

```lynx
raise ParseError.InvalidNumber("x")
raise ParseError.Unexpected(position = 1)
```

```js
throw new LynxFailure({
  channel: "Domain",
  error: new ParseError$InvalidNumber("x"),
  context: [],
});
throw new LynxFailure({
  channel: "Domain",
  error: new ParseError$Unexpected({position: 1}),
  context: [],
});
```

Формы 3–5 полностью стирают `throws` и не меняют успешный результат:

```lynx
fun parse(): Number throws { ParseError } = 42
const parser: () -> Number throws { ParseError } = parse
```

```js
function parse() {
  return 42;
}
const parser = parse;
```

Формы 6–7 не создают обёрток для функциональных значений и generic-эффектов:

```lynx
const wider: () -> Number throws { ParseError, IoError } = safe
fun <T, E> invoke(action: () -> T throws { E }): T throws { E} = try action()
```

```js
const wider = safe;
function invoke(action) {
  return action();
}
```

Форма 8 сохраняет нативный `Error` до обработки либо нормализует произвольное значение:

```lynx
catch fault (error: Fault) {
  report(error)
}
```

```js
} catch ($thrown) {
  const error = $normalizeFault($thrown);
  report(error);
}
```

`$normalizeFault` сохраняет `cause` и stack и не оборачивает уже нормализованную ошибку повторно.

## Плюсы и минусы дизайна

### Плюсы

- Ожидаемые ошибки видны в сигнатуре и требуют явного решения.
- `Fault` не загромождает каждую сигнатуру.
- Варианты передают структурированные данные ошибки.

### Минусы

- Два канала требуют маркеров и нормализации JS-исключений.
- `throws` распространяется через высокоуровневые API и требует полиморфизма эффектов.
- Обёртки добавляют аллокации и усложняют границу с обычными JS `Error`.
