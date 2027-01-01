# Операторы

> **Статус в компиляторе:** частично реализовано. Арифметические, логические операторы, сравнения, равенство и `is`/`!is` поддерживаются. `??`, `?.` и `in` не реализованы; прежние `===`/`!==` ещё принимаются парсером.

## Описание

Полный набор форм по убыванию приоритета:

1. вызов `f(x)`, индексация `a[i]`, свойство `a.b`, безопасная цепочка `a?.b`;
2. унарные `+a`, `-a`, `!a`;
3. `*`, `/`, `%`;
4. числовые `+`, `-` и строковая конкатенация `+`;
5. `<`, `<=`, `>`, `>=`, `is`, `!is`, `in`;
6. `==`, `!=`;
7. `&&`;
8. `||`;
9. `??`;
10. скобки `(expression)` для изменения приоритета.

`is` поддерживает `Number`, `String`, `Boolean`, `Array` и не-generic `class`. `==` и `!=` строгие; отдельных `===`, `!==` и `!!` в целевом языке нет. `&&`, `||`, `??` и `?.` вычисляют правую часть только при необходимости. Смешивать `String` и `Number` через `+` запрещено.

## Примеры

```lynx
const call = f(x)
const item = a[i]
const property = a.b
const safe = a?.b
const plus = +a
const minus = -a
const not = !ready
const product = a * b
const quotient = a / b
const remainder = a % b
const sum = a + b
const difference = a - b
const text = "a" + "b"
const less = a < b
const lessEqual = a <= b
const greater = a > b
const greaterEqual = a >= b
const stringCheck = value is String
const numberCheck = value is Number
const booleanCheck = value is Boolean
const arrayCheck = value is Array
const classCheck = value is User
const excluded = value !is String
const present = "timeout" in options
const equal = left == right
const different = left != right
const both = left && right
const either = left || right
const fallback = input ?? default
const grouped = -(a + b) * c
```

## Транспиляция в JavaScript

Каждая форма отображается следующим образом; правая сторона является JS:

```text
f(x)                    -> f(x)
a[i]                    -> a[i]
a.b                     -> a.b
a?.b                    -> a?.b
+a                      -> +a
-a                      -> -a
!ready                  -> !ready
a * b                   -> a * b
a / b                   -> a / b
a % b                   -> a % b
a + b                   -> a + b
a - b                   -> a - b
"a" + "b"              -> "a" + "b"
a < b                   -> a < b
a <= b                  -> a <= b
a > b                   -> a > b
a >= b                  -> a >= b
value is String         -> typeof value === "string"
value is Number         -> typeof value === "number"
value is Boolean        -> typeof value === "boolean"
value is Array          -> Array.isArray(value)
value is User           -> value instanceof User
value !is String        -> typeof value !== "string"
"timeout" in options   -> "timeout" in options
left == right           -> left === right
left != right           -> left !== right
left && right           -> left && right
left || right           -> left || right
input ?? default        -> input ?? default
-(a + b) * c            -> -(a + b) * c
```

Например, объявления с равенством и nullish-оператором:

```lynx
const equal = left == right
const different = left != right
const fallback = input ?? default
```

```js
const equal = left === right;
const different = left !== right;
const fallback = input ?? default;
```

Статические проверки операндов и сужение типов дополнительного JS не создают.

## Плюсы и минусы дизайна

### Плюсы

- JS-подобный набор упрощает изучение и генерацию.
- Строгое равенство и явные преобразования исключают неявную JS-коэрцию.
- Краткое вычисление сохраняет порядок побочных эффектов.

### Минусы

- Явный `toString` делает конкатенацию более многословной.
- `??` и `?.` объединяют обработку `null` и `undefined`.
- `is` ограничен runtime-представлением и не поддерживает стёртые типы.
