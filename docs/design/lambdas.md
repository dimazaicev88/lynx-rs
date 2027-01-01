# Лямбды и функциональные типы

> **Статус в компиляторе:** частично реализовано. Лямбды, замыкания, функциональные типы и generic-лямбды поддерживаются. Целевые правила вариантности функциональных типов и `Unit` как результат не реализованы.

## Описание

Полный набор форм:

1. `{ x: T, y: U -> expression }` — лямбда с параметрами;
2. `{ -> expression }` — лямбда без параметров;
3. вложенная лямбда и замыкание;
4. `{ <T> value: T -> expression }` — generic-лямбда;
5. `(A, B) -> R` и `<T>(T) -> T` — функциональные типы;
6. `() -> T throws { E }` — тип с ошибками;
7. `(T...) -> R` — variadic функциональный тип;
8. именованная функция как значение;
9. присваивание функции с defaults типу меньшей арности;
10. контравариантность параметров, ковариантность результата и запрет отбрасывания не-`Unit` результата.

Все параметры лямбды типизированы, тело состоит из одного выражения. Именованные аргументы через функциональное значение не поддерживаются.

## Примеры

Формы 1–4:

```lynx
const sum = { x: Number, y: Number -> x + y }
const answer = { -> 42 }
const outer = { x: Number -> { y: Number -> x + y } }
const identity = { <T> value: T -> value }
```

Формы 5–7:

```lynx
const typed: (Number, Number) -> Number = sum
const generic: <T>(T) -> T = identity
const parser: () -> Number throws { ParseError } = parse
const counter: (Number...) -> Number = count
```

Формы 8–10:

```lynx
fun increment(value: Number): Number = value + 1
const reference: (Number) -> Number = increment
fun add(a: Number, b: Number = 1): Number = a + b
const unary: (Number) -> Number = add
const createAnimal: () -> Animal = createCat
const printCatValue: (Cat) -> Unit = printAnimal
// const invalid: () -> Unit = createCat // Нельзя отбросить результат Cat.
```

## Транспиляция в JavaScript

Формы 1–2 становятся стрелочными функциями:

```lynx
const sum = { x: Number, y: Number -> x + y }
const answer = { -> 42 }
```

```js
const sum = (x, y) => x + y;
const answer = () => 42;
```

Форма 3 использует вложенные стрелки и лексический захват:

```lynx
const outer = { x: Number -> { y: Number -> x + y } }
```

```js
const outer = (x) => (y) => x + y;
```

Форма 4 стирает generic-параметры:

```lynx
const identity = { <T> value: T -> value }
```

```js
const identity = (value) => value;
```

Формы 5–7 стирают функциональные типы, `throws` и variadic-аннотации:

```lynx
const typed: (Number, Number) -> Number = sum
const parser: () -> Number throws { ParseError } = parse
const counter: (Number...) -> Number = count
```

```js
const typed = sum;
const parser = parse;
const counter = count;
```

Форма 8 сохраняет ссылку на функцию:

```lynx
const reference: (Number) -> Number = increment
```

```js
const reference = increment;
```

Форма 9 также сохраняет ссылку: JS default сам обрабатывает пропущенный аргумент.

```lynx
const unary: (Number) -> Number = add
```

```js
const unary = add;
```

Форма 10 не создаёт адаптеров или проверок вариантности:

```lynx
const createAnimal: () -> Animal = createCat
const printCatValue: (Cat) -> Unit = printAnimal
```

```js
const createAnimal = createCat;
const printCatValue = printAnimal;
```

## Плюсы и минусы дизайна

### Плюсы

- Одно выражение компактно для callbacks и прямо отображается в стрелки.
- Замыкания используют нативную лексическую область JS.
- Generic- и функциональные типы поддерживают безопасные высокоуровневые API.

### Минусы

- Одно выражение ограничивает сложные обработчики.
- Обязательные типы параметров добавляют многословность.
- Вариантность и generic-вывод сложнее для диагностики.
