# Функции `fun`

> **Статус в компиляторе:** частично реализовано. Блочные функции, тела-выражения, `return`, рекурсия и `throws` поддерживаются. `Unit` и целевая двухканальная модель ошибок не реализованы; используется `Void` и прежняя модель ошибок на основе `enum`. Собственные generic-параметры обычных функций также относятся к целевой модели.

## Описание

Полный набор форм:

1. `fun name(parameters): Result { ... }` с блочным телом;
2. `fun name(parameters): Result = expression` с телом-выражением;
3. опущенный тип результата и явный `Unit`;
4. пустой `return` и `return unitExpression` в функции `Unit`;
5. `throws { E }` в сигнатуре;
6. generic-функция `fun <T> name(...)`;
7. рекурсия и взаимная рекурсия;
8. `async fun`, описанная в `async.md`;
9. параметры с defaults, optional и variadic, описанные в `calls.md`.

Все параметры типизированы. Последнее выражение блока не возвращается неявно. Функция с результатом, отличным от `Unit`, должна вернуть значение на каждом достижимом пути. Именованные функции объявляются на верхнем уровне.

## Примеры

Формы 1–2:

```lynx
fun add(a: Number, b: Number): Number {
  return a + b
}
fun square(value: Number): Number = value * value
```

Формы 3–4:

```lynx
fun log(value: String) {
  println(value)
  return
}
fun logExplicit(value: String): Unit = println(value)
fun logAgain(value: String): Unit {
  return log(value)
}
```

Формы 5–6:

```lynx
fun parse(text: String): Number throws { ParseError } = ...
fun <T> identity(value: T): T = value
```

Форма 7:

```lynx
fun factorial(n: Number): Number {
  if n <= 1 { return 1 }
  return n * factorial(n - 1)
}
fun isEven(n: Number): Boolean = if n == 0 { true } else { isOdd(n - 1) }
fun isOdd(n: Number): Boolean = if n == 0 { false } else { isEven(n - 1) }
```

## Транспиляция в JavaScript

Форма 1 становится `function` с явным `return`:

```lynx
fun add(a: Number, b: Number): Number { return a + b }
```

```js
function add(a, b) {
  return a + b;
}
```

Форма 2 получает `return` выражения:

```lynx
fun square(value: Number): Number = value * value
```

```js
function square(value) {
  return value * value;
}
```

Формы 3–4 используют обычный JS `undefined` для `Unit`:

```lynx
fun log(value: String) {
  println(value)
  return
}
fun logExplicit(value: String): Unit = println(value)
```

```js
function log(value) {
  console.log(value);
  return;
}
function logExplicit(value) {
  return console.log(value);
}
```

Форма 5 стирает `throws`, а `raise` использует общий канал ошибки:

```lynx
fun parse(text: String): Number throws { ParseError } = raise ParseError.Invalid(text)
```

```js
function parse(text) {
  throw new LynxFailure({
    channel: "Domain",
    error: new ParseError$Invalid(text),
    context: [],
  });
}
```

Форма 6 стирает generic-параметры:

```lynx
fun <T> identity(value: T): T = value
```

```js
function identity(value) {
  return value;
}
```

Форма 7 сохраняет прямые рекурсивные вызовы:

```lynx
return n * factorial(n - 1)
```

```js
return n * factorial(n - 1);
```

Форма 8 преобразуется в `async function`, форма 9 — в JS defaults, отсутствующие аргументы и rest-параметры:

```lynx
async fun load(): Config = fetch()
fun first(values: Number...): Number | Undefined = values[0]
```

```js
async function load() {
  return fetch();
}
function first(...values) {
  return values[0];
}
```

## Плюсы и минусы дизайна

### Плюсы

- Явные сигнатуры самодокументируемы и проверяемы.
- Тело-выражение сокращает небольшие функции.
- Предварительная регистрация поддерживает взаимную рекурсию.

### Минусы

- Блочный результат требует явных `return`.
- Локальные именованные функции недоступны.
- Проверка путей возврата, эффектов и generics усложняет анализ.
