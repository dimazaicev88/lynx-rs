# Контракты

> **Статус в компиляторе:** частично реализовано. Контракты, наследование, generic-параметры и реализация через `extend type` поддерживаются. Объявление реализации в заголовке целевого `class` пока недоступно. Компилятор пока поддерживает default-методы прежней модели, но в целевом дизайне они убраны.

## Описание

Полный набор форм:

1. обязательное свойство `name: T`;
2. абстрактный метод без тела;
3. наследование `contract Child : Parent`;
4. реализация одного или нескольких контрактов `class Name : A, B`;
5. generic `contract Name<T>`;
6. вариантность `contract Producer<out T>` и `contract Consumer<in T>`;
7. использование конкретного типа как контракта или его родителя.

Методы в контракте объявляются только без тела: default-реализации не поддерживаются. Реализующий класс обязан явно реализовать все требования контракта и его родителей. Если несколько контрактов требуют метод с одинаковой сигнатурой, их удовлетворяет одна реализация в классе.

Контракт не хранит состояние и не имеет runtime-представления. `override` не используется. `is Contract` не поддерживается.

## Примеры

Формы 1–4:

```lynx
contract Named {
  name: String
  fun describe(): String
}
contract Serializable : Named {
  fun serialize(): String
}
contract Printable {
  fun print(): Unit
}
class User : Serializable, Printable {
  const name: String
  fun describe(): String = self.name
  fun serialize(): String = self.name
  fun print(): Unit { println(self.describe()) }
}
```

Формы 5–6:

```lynx
contract Producer<out T> { fun get(): T }
contract Consumer<in T> { fun accept(value: T): Unit }
contract Boxed<T> { value: T }
class Box<T> : Boxed<T> { const value: T }
```

Форма 7:

```lynx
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

Форма 3 стирает наследование контрактов, но учитывает унаследованные требования при проверке:

```lynx
contract Serializable : Named { ... }
```

```js
// Отдельного JS-наследования не создаётся.
```

Форма 4 стирает список реализаций и сохраняет только явно написанные методы класса:

```lynx
class User : Serializable, Printable {
  const name: String
  fun describe(): String = self.name
  fun serialize(): String = self.name
  fun print(): Unit { println(self.describe()) }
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
    return this.name;
  }
  print() {
    console.log(this.describe());
  }
}
```

Формы 5–6 стирают generic-аргументы и вариантность:

```lynx
contract Producer<out T> { fun get(): T }
contract Boxed<T> { value: T }
```

```js
// Объявления отсутствуют в JS.
```

Форма 7 сохраняет обычный вызов метода:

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

- Абстракция не требует runtime-объекта контракта и не создаёт кода вообще.
- Нет копирования методов из контрактов и конфликтов реализаций по умолчанию.
- Generics и вариантность поддерживают безопасные API.

### Минусы

- Общую реализацию методов приходится выносить в функции или базовый класс и явно вызывать из каждого класса.
- Контракт нельзя проверить через `is`.
