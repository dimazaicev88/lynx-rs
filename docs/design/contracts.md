# Контракты

> **Статус в компиляторе:** частично реализовано. Контракты, наследование, default-методы, generic-параметры и реализация через `extend type` поддерживаются. Объявление реализации в заголовке целевого `class` пока недоступно.

## Описание

Полный набор форм:

1. обязательное свойство `name: T`;
2. абстрактный метод без тела;
3. default-метод с блочным телом или телом-выражением;
4. наследование `contract Child : Parent`;
5. реализация одного или нескольких контрактов `class Name : A, B`;
6. обязательная собственная реализация при конфликте defaults;
7. generic `contract Name<T>`;
8. вариантность `contract Producer<out T>` и `contract Consumer<in T>`;
9. использование конкретного типа как контракта или его родителя.

Контракт не хранит состояние и не имеет runtime-представления. `override` не используется. `is Contract` не поддерживается.

## Примеры

Формы 1–5:

```lynx
contract Named {
  name: String
  fun describe(): String
}
contract Serializable : Named {
  fun serialize(): String = self.describe()
}
contract Printable {
  fun print(): Unit { println(self.describe()) }
}
class User : Serializable, Printable {
  val name: String
  fun describe(): String = self.name
}
```

Форма 6:

```lynx
contract A { fun render(): String = "A" }
contract B { fun render(): String = "B" }
class Both : A, B {
  fun render(): String = "both"
}
```

Формы 7–9:

```lynx
contract Producer<out T> { fun get(): T }
contract Consumer<in T> { fun accept(value: T): Unit }
contract Boxed<T> { value: T }
class Box<T> : Boxed<T> { val value: T }
fun render(value: Named): String = value.describe()
```

## Транспиляция в JavaScript

Формы 1–2 стирают свойства и абстрактные сигнатуры:

```lynx
contract Named {
  name: String
  fun describe(): String
}
```

```js
// JS-объявление отсутствует.
```

Форма 3 копирует default-метод в реализующий класс:

```lynx
contract Serializable : Named {
  fun serialize(): String = self.describe()
}
```

```js
// Внутри каждого подходящего класса:
serialize() {
  return this.describe();
}
```

Форма 4 стирает наследование контрактов, но учитывает унаследованные требования при проверке:

```lynx
contract Serializable : Named { ... }
```

```js
// Отдельного JS-наследования не создаётся.
```

Форма 5 стирает список реализаций и сохраняет методы класса:

```lynx
class User : Serializable, Printable {
  val name: String
  fun describe(): String = self.name
}
```

```js
class User {
  constructor(fields) {
    this.name = fields.name;
  }
  describe() {
    return this.name;
  }
  serialize() {
    return this.describe();
  }
  print() {
    console.log(this.describe());
  }
}
```

Форма 6 оставляет только явно выбранную реализацию:

```lynx
class Both : A, B {
  fun render(): String = "both"
}
```

```js
class Both {
  render() {
    return "both";
  }
}
```

Формы 7–8 стирают generic-аргументы и вариантность:

```lynx
contract Producer<out T> { fun get(): T }
contract Boxed<T> { value: T }
```

```js
// Объявления отсутствуют в JS.
```

Форма 9 сохраняет обычный вызов метода:

```lynx
fun render(value: Named): String = value.describe()
```

```js
function render(value) {
  return value.describe();
}
```

## Плюсы и минусы дизайна

### Плюсы

- Абстракция не требует runtime-объекта контракта.
- Defaults переиспользуют поведение без базового класса.
- Generics и вариантность поддерживают безопасные API.

### Минусы

- Копирование defaults может дублировать JS.
- Конфликты defaults требуют явной реализации.
- Контракт нельзя проверить через `is`.
