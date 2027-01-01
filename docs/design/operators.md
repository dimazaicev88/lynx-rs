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
val call = f(x)
val item = a[i]
val property = a.b
val safe = a?.b
val plus = +a
val minus = -a
val not = !ready
val product = a * b
val quotient = a / b
val remainder = a % b
val sum = a + b
val difference = a - b
val text = "a" + "b"
val less = a < b
val lessEqual = a <= b
val greater = a > b
val greaterEqual = a >= b
val stringCheck = value is String
val numberCheck = value is Number
val booleanCheck = value is Boolean
val arrayCheck = value is Array
val classCheck = value is User
val excluded = value !is String
val present = "timeout" in options
val equal = left == right
val different = left != right
val both = left && right
val either = left || right
val fallback = input ?? default
val grouped = -(a + b) * c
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
val equal = left == right
val different = left != right
val fallback = input ?? default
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
