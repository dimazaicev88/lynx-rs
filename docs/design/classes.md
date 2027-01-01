# Классы и `init`

> **Статус в компиляторе:** не реализовано. Синтаксис `class` зарезервирован, но не разбирается. Текущий компилятор использует прежнее объявление `type` с полями, методами, `init` и `extend type`; целевая модель классов ещё не перенесена в компилятор.

## Описание

Полный набор форм:

1. пустой `class Name`;
2. обязательные `const`- и `let`-поля;
3. поле `const field: T = default` или `let field: T = default`;
4. optional-поле `const field?: T` или `let field?: T`;
5. автоматический конструктор и вызов `Name(...)` без `init`;
6. один явный `init(parameters) { ... }`;
7. метод экземпляра и `self`;
8. `static fun`;
9. generic `class Name<T>`.

Каждое поле `class` обязано начинаться с `const` или `let`. Форма `field: T` без одного из этих модификаторов запрещена.

Класс создаётся только через `Name(...)`, литерал `Name { ... }` запрещён. `init` заменяет автоматический конструктор и инициализирует обязательные поля на всех путях. Defaults вычисляются перед `init` и не ссылаются на `self` или другие поля. `const`-поле можно присвоить в `init` один раз. Класс не перечисляет реализуемые контракты в заголовке (`class Name : A` отсутствует): реализация контрактов выносится в блоки `impl` (см. `contracts.md`). Функций и свойств расширения в языке нет — дополнительные вспомогательные операции оформляются методами тела класса, функциями верхнего уровня или методами `impl` контрактов.

## Примеры

Формы 1–5:

```lynx
class Empty
class User {
  const name: String
  let age: Number = 0
  const nickname?: String
}
const empty = Empty()
const user = User(name = "Lynx")
const custom = User(name = "Lynx", age = 4, nickname = "cat")
```

Форма 6:

```lynx
class Point {
  const x: Number
  const y: Number
  const label: String = "point"
  init(x: Number, y: Number) {
    self.x = x
    self.y = y
  }
}
const point = Point(x = 10, y = 20)
```

Формы 7–9:

```lynx
class Box<T> {
  const value: T
  fun get(): T = self.value
  static fun of(value: T): Box<T> = Box(value = value)
}
const box = Box.of(42)
const value = box.get()
```

## Транспиляция в JavaScript

Форма 1 создаёт пустой класс и `new` без аргументов:

```lynx
class Empty
const empty = Empty()
```

```js
class Empty {}
const empty = new Empty();
```

Формы 2–5 создают конструктор по полям:

```lynx
class User {
  const name: String
  let age: Number = 0
  const nickname?: String
}
const user = User(name = "Lynx")
```

```js
class User {
  constructor(fields) {
    this.name = fields.name;
    this.age = fields.age === undefined ? 0 : fields.age;
    if ("nickname" in fields) {
      this.nickname = fields.nickname;
    }
  }
}
const user = new User({name: "Lynx"});
```

Форма 6 преобразует `init` в обычный `constructor`:

```lynx
init(x: Number, y: Number) {
  self.x = x
  self.y = y
}
```

```js
constructor(x, y) {
  this.label = "point";
  this.x = x;
  this.y = y;
}
const point = new Point(10, 20);
```

Форма 7 преобразует метод и `self`:

```lynx
fun get(): T = self.value
```

```js
get() {
  return this.value;
}
```

Форма 8 создаёт `static` и вызов через класс:

```lynx
static fun of(value: T): Box<T> = Box(value = value)
const box = Box.of(42)
```

```js
static of(value) {
  return new Box({value});
}
const box = Box.of(42);
```

Форма 9 стирает generic-параметры:

```lynx
class Box<T> { const value: T }
```

```js
class Box {
  constructor(fields) {
    this.value = fields.value;
  }
}
```

## Плюсы и минусы дизайна

### Плюсы

- Нативный класс даёт номинальную runtime-метку и `instanceof`.
- `init` гарантирует инициализацию обязательных полей.
- Defaults, optional, static и generics покрывают основные формы API.

### Минусы

- Автоматический конструктор требует объекта аргументов и генерации инициализации.
- Defaults не могут зависеть от других полей.
- Класс тяжелее record по представлению и числу сгенерированных конструкций.
