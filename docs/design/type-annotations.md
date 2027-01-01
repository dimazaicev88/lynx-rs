# Аннотации и базовые типы

> **Статус в компиляторе:** частично реализовано. `Number`, `String`, `Boolean`, `Any`, `Unknown`, `Null`, массивы, nullable- и функциональные типы поддерживаются. `Undefined`, `Unit`, `Nothing`, union-типы и `Promise<T, E>` не реализованы; вместо `Unit` используется `Void`.

## Описание

Аннотация `: Type` применяется к переменной, параметру, полю и результату функции. Полный набор базовых форм типов:

1. скалярные `Number`, `String`, `Boolean`;
2. одноэлементные `Null` и `Undefined` со значениями `null` и `undefined`;
3. динамический `Any` и безопасный верхний `Unknown`;
4. `Unit` — результат без полезного значения;
5. `Nothing` — вычисление без нормального результата;
6. `Array<T>`, `[T]`, `Array` и `ReadonlyArray<T>`;
7. `Promise<T, E>` и `Promise<T>` с `E = Nothing`;
8. `(A, B) -> R`, включая `throws` и variadic-параметры;
9. именованный `Name` и параметризованный `Name<T>`;
10. union `A | B`, nullable `T?` и optional `name?: T`, описанные в отдельных файлах.

Обычный `T` не включает `null` или `undefined`. Любое значение можно присвоить в `Any` или `Unknown`; обратное присваивание в конкретный тип требует проверки. `Unit` допустим как generic-аргумент. `Nothing` не имеет значений и совместим с любым типом.

Неявные преобразования типов в языке запрещены: значение никогда не приводится к другому представлению автоматически ни при присваивании, ни при передаче аргумента, ни в операторах (`+` и др.). Преобразование между представлениями (например, `Number` или `variant` в `String`) выполняется только явно через функции вроде `toString`. Расширение типа без изменения значения и его runtime-представления (`T` до `T?` или `A` до `A | B`, присваивание в `Any`/`Unknown`) является подтипизацией, а не преобразованием.

## Примеры

Формы 1–3:

```lynx
const count: Number = 42
const name: String = "Lynx"
const ready: Boolean = true
const empty: Null = null
const missing: Undefined = undefined
const dynamic: Any = 42
const input: Unknown = "external"
```

Формы 4–5:

```lynx
fun log(value: String): Unit = println(value)
fun fail(): Nothing = raise ParseError.Invalid
```

Формы 6–7:

```lynx
const values: Array<Number> = [1]
const short: [String] = []
const open: Array = [1, "two"]
const readonly: ReadonlyArray<Number> = values
const pending: Promise<String> = load()
const checked: Promise<String, LoadError> = loadChecked()
```

Формы 8–10:

```lynx
const callback: (Number, String) -> Boolean = check
const variadic: (Number...) -> Unit = printAll
const user: User = User(name = "Lynx")
const box: Box<Number> = Box(value = 42)
const id: String | Number = 42
const nullable: String? = null
```

## Транспиляция в JavaScript

Все аннотации стираются. Формы 1–3 сохраняют непосредственные значения:

```lynx
const count: Number = 42
const empty: Null = null
const missing: Undefined = undefined
const dynamic: Any = 42
const input: Unknown = "external"
```

```js
const count = 42;
const empty = null;
const missing = undefined;
const dynamic = 42;
const input = "external";
```

Форма 4 использует обычный JS `undefined` как результат:

```lynx
fun log(value: String): Unit = println(value)
```

```js
function log(value) {
  return console.log(value);
}
```

Форма 5 не создаёт значения: путь завершается `throw`, `return`, `break`, `continue` или бесконечным вычислением:

```lynx
fun fail(): Nothing = raise ParseError.Invalid
```

```js
function fail() {
  throw $domainFailure(ParseError$Invalid);
}
```

Формы 6–7 используют тот же Array и Promise без копирования или обёртки:

```lynx
const values: Array<Number> = [1]
const readonly: ReadonlyArray<Number> = values
const pending: Promise<String, LoadError> = loadChecked()
```

```js
const values = [1];
const readonly = values;
const pending = loadChecked();
```

Форма 8 становится обычной функцией:

```lynx
const callback: (Number) -> String = { value: Number -> toString(value) }
```

```js
const callback = (value) => String(value);
```

Форма 9 сохраняет только runtime-создание значения:

```lynx
const box: Box<Number> = Box(value = 42)
```

```js
const box = new Box({value: 42});
```

Форма 10 полностью стирается; union не добавляет `$tag`, nullable и optional не создают обёрток:

```lynx
const id: String | Number = 42
const nullable: String? = null
```

```js
const id = 42;
const nullable = null;
```

В `.d.ts` `Unit` отображается в `void`, `Nothing` — в `never`, параметр ошибки Promise стирается.

## Плюсы и минусы дизайна

### Плюсы

- Непосредственное JS-представление исключает универсальные обёртки.
- `Any` и `Unknown` разделяют динамический режим и безопасную обработку данных.
- `Unit` и `Nothing` точно описывают результат и завершение вычисления.

### Минусы

- Строгое различие пустых значений удлиняет сигнатуры.
- Стирание типов исключает автоматические проверки generic-аргументов.
- `Number` не различает целые, дробные и безопасные целые значения.
