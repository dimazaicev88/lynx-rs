# Сопоставление `match`

> **Статус в компиляторе:** частично реализовано. Сопоставление choice (пока под ключевым словом `enum`), образцов-значений и `_`, связывание полей и проверка исчерпываемости choice поддерживаются. Типовые образцы `is T`, литералы `undefined`, guards и исчерпываемость закрытых union не реализованы.

## Описание

Полный набор форм:

1. единичный вариант `choice`: `.Quit`;
2. кортежный вариант с привязками и `_`: `.Write(text)`, `.Color(_, _, blue)`;
3. структурный вариант с сокращением `{ x, y }`, переименованием `{ x = left }` и игнорированием `{ x = _ }`;
4. универсальный образец `_`;
5. `match` как выражение и как инструкция;
6. сопоставление generic `choice`;
7. типовые образцы `is T` и литералы `null`/`undefined` для union;
8. guard `pattern if condition -> result`;
9. числовые, строковые и булевы литералы;
10. переменная или выражение как образец-значение.

`choice` и закрытый union требуют исчерпываемости. Для произвольных значений обязателен `_`. Структурный образец перечисляет все поля. Ветви не проваливаются. В выражении разные типы образуют union, `Nothing` исключается, `Any` даёт `Any`; в инструкции результаты игнорируются.

## Примеры

Формы 1–4:

```lynx
choice Message {
  Quit,
  Write(String),
  Color(Number, Number, Number),
  Move { x: Number, y: Number },
}
const text = match message {
  .Quit -> "quit",
  .Write(value) -> value,
  .Color(_, _, blue) -> toString(blue),
  .Move { x = horizontal, y } -> toString(horizontal) + toString(y),
}
const other = match message {
  .Write(value) -> value,
  _ -> "other",
}
```

Формы 5–6:

```lynx
match message {
  .Quit -> println("quit"),
  _ -> println("other"),
}
choice Either<L, R> { Left(L), Right(R) }
fun render(value: Either<Number, String>): String = match value {
  .Left(number) -> toString(number),
  .Right(text) -> text,
}
```

Формы 7–8:

```lynx
fun describe(value: String | Number | Null | Undefined): String = match value {
  is String -> value,
  is Number if value > 0 -> "positive",
  is Number -> toString(value),
  null -> "null",
  undefined -> "undefined",
}
```

Формы 9–10:

```lynx
const expected = 1
const name = match code {
  0 -> "zero",
  expected -> "expected",
  1 + 1 -> "two",
  _ -> "other",
}
const boolName = match ready {
  true -> "yes",
  false -> "no",
}
```

## Транспиляция в JavaScript

Формы 1–3 используют `$tag` и связывание полей:

```lynx
match message {
  .Quit -> "quit",
  .Write(value) -> value,
  .Color(_, _, blue) -> toString(blue),
  .Move { x = horizontal, y } -> toString(horizontal) + toString(y),
}
```

```js
let $result;
switch (message.$tag) {
  case 0:
    $result = "quit";
    break;
  case 1: {
    const value = message._0;
    $result = value;
    break;
  }
  case 2: {
    const blue = message._2;
    $result = String(blue);
    break;
  }
  case 3: {
    const horizontal = message.x;
    const y = message.y;
    $result = String(horizontal) + String(y);
    break;
  }
}
```

Форма 4 становится `default`:

```lynx
match message {
  .Write(value) -> value,
  _ -> "other",
}
```

```js
switch (message.$tag) {
  case 1:
    $result = message._0;
    break;
  default:
    $result = "other";
}
```

Форма 5 как выражение присваивает `$result`; как инструкция вызывает выражения ветвей без сохранения общего результата:

```lynx
match message {
  .Quit -> println("quit"),
  _ -> println("other"),
}
```

```js
switch (message.$tag) {
  case 0:
    console.log("quit");
    break;
  default:
    console.log("other");
}
```

Форма 6 использует тот же `$tag`; generic-аргументы стираются:

```lynx
match value {
  .Left(number) -> toString(number),
  .Right(text) -> text,
}
```

```js
switch (value.$tag) {
  case 0:
    $result = String(value._0);
    break;
  case 1:
    $result = value._0;
    break;
}
```

Формы 7–8 преобразуются в цепочку типовых и литеральных проверок с дополнительным guard:

```lynx
match value {
  is String -> value,
  is Number if value > 0 -> "positive",
  is Number -> toString(value),
  null -> "null",
  undefined -> "undefined",
}
```

```js
let $result;
if (typeof value === "string") {
  $result = value;
} else if (typeof value === "number" && value > 0) {
  $result = "positive";
} else if (typeof value === "number") {
  $result = String(value);
} else if (value === null) {
  $result = "null";
} else {
  $result = "undefined";
}
```

Формы 9–10 используют строгое равенство; образец-выражение вычисляется при достижении соответствующей проверки:

```lynx
match code {
  0 -> "zero",
  expected -> "expected",
  1 + 1 -> "two",
  _ -> "other",
}
```

```js
let $result;
if (code === 0) {
  $result = "zero";
} else if (code === expected) {
  $result = "expected";
} else if (code === (1 + 1)) {
  $result = "two";
} else {
  $result = "other";
}
```

Сопоставляемое выражение вычисляется один раз до выбора ветви.

## Плюсы и минусы дизайна

### Плюсы

- Исчерпываемость выявляет необработанные варианты.
- Деструктуризация убирает отдельные обращения к полям.
- Выражение и отсутствие проваливания делают выбор компактным.

### Минусы

- Разные образцы и guards усложняют checker и генератор.
- Tagged-тип `choice` добавляет служебные поля и классы.
- Обязательный `_` может скрывать частные случаи, а стирание ограничивает типовые образцы.
