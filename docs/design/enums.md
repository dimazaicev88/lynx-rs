# Enum и варианты

> **Статус в компиляторе:** частично реализовано. Обычные и generic enum, три формы вариантов, сокращённые имена и tagged-представление поддерживаются. `external enum` и `@JsValue` не реализованы.

## Описание

Полный набор форм:

1. единичный вариант `Quit`;
2. кортежный вариант `Write(String)`;
3. структурный вариант `Move { x: Number, y: Number }`;
4. полное создание `Message.Write(...)` и `Message.Quit`;
5. сокращённое создание `Write(...)` при известном ожидаемом типе;
6. generic `enum Either<L, R>`;
7. вывод generic-аргументов из полей и ожидаемого типа;
8. образец `.Variant(...)` в `match`;
9. `external enum` со строковыми `@JsValue`.

Все варианты имеют тип содержащего enum и сравниваются по ссылке. Недостающий generic-аргумент не заменяется `Unknown`.

## Примеры

Формы 1–5:

```lynx
enum Message {
  Quit,
  Write(String),
  Move { x: Number, y: Number },
}
const quit = Message.Quit
const write = Message.Write("hello")
const move: Message = Move(x = 1, y = 2)
```

Формы 6–7:

```lynx
enum Either<L, R> {
  Left(L),
  Right(R),
}
const left: Either<Number, String> = Left(42)
const right: Either<Number, String> = Either.Right("ok")
```

Форма 8:

```lynx
const text = match write {
  .Write(value) -> value,
  _ -> "other",
}
```

Форма 9:

```lynx
external enum EventType {
  @JsValue("click") Click,
  @JsValue("mouseover") MouseOver,
}
const event = EventType.Click
```

## Транспиляция в JavaScript

Форма 1 создаёт общий immutable singleton:

```lynx
enum Message { Quit }
const quit = Message.Quit
```

```js
const Message$Quit = Object.freeze({$tag: 0});
const quit = Message$Quit;
```

Форма 2 создаёт класс с позиционными полями:

```lynx
enum Message { Write(String) }
const write = Message.Write("hello")
```

```js
class Message$Write {
  constructor(_0) {
    this.$tag = 0;
    this._0 = _0;
  }
}
const write = new Message$Write("hello");
```

Форма 3 создаёт класс с именованными полями:

```lynx
enum Message { Move { x: Number, y: Number } }
const move = Message.Move(x = 1, y = 2)
```

```js
class Message$Move {
  constructor(fields) {
    this.$tag = 0;
    this.x = fields.x;
    this.y = fields.y;
  }
}
const move = new Message$Move({x: 1, y: 2});
```

Формы 4–5 одинаково создают singleton или `new`; ожидаемый тип стирается:

```lynx
const first: Message = Message.Write("a")
const second: Message = Write("b")
```

```js
const first = new Message$Write("a");
const second = new Message$Write("b");
```

Формы 6–7 используют те же классы без generic-аргументов:

```lynx
const left: Either<Number, String> = Left(42)
```

```js
const left = new Either$Left(42);
```

Форма 8 преобразуется в проверку `$tag` и чтение поля:

```lynx
match write {
  .Write(value) -> value,
  _ -> "other",
}
```

```js
let $result;
if (write.$tag === 0) {
  const value = write._0;
  $result = value;
} else {
  $result = "other";
}
```

Форма 9 полностью стирает enum и создаёт строки:

```lynx
external enum EventType {
  @JsValue("click") Click,
  @JsValue("mouseover") MouseOver,
}
const event = EventType.Click
```

```js
const event = "click";
```

## Плюсы и минусы дизайна

### Плюсы

- Закрытая предметная область поддерживает исчерпывающий `match`.
- Варианты хранят разные данные без пользовательской иерархии.
- Singleton единичных вариантов экономит аллокации.

### Минусы

- Классы и `$tag` увеличивают представление.
- Полный разбор структурных полей может быть многословным.
- Обычный и external enum имеют разные runtime-представления.
