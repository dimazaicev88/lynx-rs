# Расширения

> **Статус в компиляторе:** реализовано. Поддерживаются функции и вычисляемые свойства расширения, generic-параметры, defaults, variadic-параметры, статический выбор и генерация отдельных JS-функций.

## Описание

Полный набор форм:

1. функция `fun Type.name(...)` с телом-выражением или блоком;
2. `self` как получатель;
3. defaults, optional, variadic и `throws` в функции расширения;
4. generic `fun <T, R> Type<T>.name(...)`;
5. `const Type.property: T get() = expression`;
6. `const <T> Type<T>.property: T { ... }` с блочным геттером;
7. `let Type.property: T` с `get` и `set(value)`;
8. статический выбор приоритетного расширения и приоритет обычного члена;
9. импорт расширения из другого пакета.

Backing field и инициализатор свойства запрещены. Расширение не меняет prototype и не переопределяет виртуальные методы.

## Примеры

Формы 1–4:

```lynx
fun User.display(prefix: String = "User"): String = prefix + self.name
fun Number.count(values: Number...): Number = self + values.length
fun User.load(): Data throws { LoadError } = ...
fun <T, R> Box<T>.map(transform: (T) -> R): Box<R> =
  Box(value = transform(self.value))
```

Формы 5–7:

```lynx
const User.isActive: Boolean get() = self.score > 0
const <T> Box<T>.description: String {
  return toString(self.value)
}
let User.doubleScore: Number
  get() = self.score * 2
  set(value) {
    self.score = value / 2
  }
```

Формы 8–9:

```lynx
import app.text.display
const text = user.display()
// Если у User есть метод display, вызывается он, а не расширение.
```

## Транспиляция в JavaScript

Формы 1–2 создают функцию с получателем первым аргументом и `self` вместо имени параметра:

```lynx
fun User.display(prefix: String = "User"): String = prefix + self.name
const text = user.display()
```

```js
function User$display(self, prefix = "User") {
  return prefix + self.name;
}
const text = User$display(user);
```

Форма 3 использует JS defaults/rest, а `throws` стирается:

```lynx
fun Number.count(values: Number...): Number = self + values.length
```

```js
function Number$count(self, ...values) {
  return self + values.length;
}
```

Форма 4 стирает generics:

```lynx
fun <T, R> Box<T>.map(transform: (T) -> R): Box<R> =
  Box(value = transform(self.value))
```

```js
function Box$map(self, transform) {
  return new Box({value: transform(self.value)});
}
```

Формы 5–6 создают функцию геттера:

```lynx
const User.isActive: Boolean get() = self.score > 0
const active = user.isActive
```

```js
function User$isActive$get(self) {
  return self.score > 0;
}
const active = User$isActive$get(user);
```

Форма 7 создаёт геттер и сеттер:

```lynx
let User.doubleScore: Number
  get() = self.score * 2
  set(value) { self.score = value / 2 }
user.doubleScore = 10
```

```js
function User$doubleScore$get(self) {
  return self.score * 2;
}
function User$doubleScore$set(self, value) {
  self.score = value / 2;
}
User$doubleScore$set(user, 10);
```

Форма 8 выбирает функцию при компиляции:

```lynx
const text = user.display()
```

```js
const text = User$display(user);
```

Форма 9 создаёт ES import только при использовании:

```lynx
import app.text.display
const text = user.display()
```

```js
import {display as User$display} from "../text/display.js";
const text = User$display(user);
```

## Плюсы и минусы дизайна

### Плюсы

- Тип расширяется без изменения класса и prototype.
- Статический выбор даёт предсказуемый прямой вызов.
- Свойства не хранят дополнительное состояние.

### Минусы

- Статическая диспетчеризация отличается от виртуальных методов.
- Импорт снижает обнаруживаемость расширений.
- Манглинг и отдельные функции делают JS менее идиоматичным.
