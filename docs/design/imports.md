# Импорты `import` и видимость

> **Статус в компиляторе:** реализовано. Поддерживаются одиночные и групповые импорты, псевдонимы пакетов, `public`/`private`, манглинг имён и генерация ES module imports.

## Описание

Полный набор форм:

1. `import app.user.User` — одиночный импорт;
2. `import app.user.{UserDto, UserModel}` — групповой импорт;
3. `import app.user as user` и `user.User` — псевдоним пакета;
4. импорт свободных функций и значений верхнего уровня;
5. импорт только для типов, который стирается;
6. `public` — видимость по умолчанию;
7. `private` — видимость только в текущем файле;
8. `@JsExport` — отдельный стабильный внешний API.

Импортировать можно типы, контракты, choice, свободные функции и значения верхнего уровня. Блоки `impl` отдельно не импортируются: компилятор учитывает все `impl` модулей в графе сборки программы и вшивает их методы в классы (`contracts.md`). Функций и свойств расширения в языке нет, поэтому вызов функции всегда записывается как `fn(arg)`, а не `arg.fn()`. Core-доступно без импорта. Циклы запрещены.

## Примеры

Формы 1–4:

```lynx
import app.user.User
import app.user.{UserDto, UserModel}
import app.user as user
import app.text.display
const model = UserModel(name = "Lynx")
const other = user.User(name = "Lynx")
const text = display(model)
```

Форма 5:

```lynx
import app.user.User
fun accept(value: User): Unit = println(value.name)
```

Формы 6–8:

```lynx
public class UserModel { const name: String }
class InternalModel { const name: String }
private fun validate(value: String): Boolean = value.length > 0
@JsExport(name = "parse")
public fun parse(text: String): Number | Null = ...
```

## Транспиляция в JavaScript

Форма 1 создаёт named import:

```lynx
import app.user.User
const user = User(name = "Lynx")
```

```js
import {app$user$User} from "../user/User.js";
const user = new app$user$User({name: "Lynx"});
```

Форма 2 объединяет элементы:

```lynx
import app.user.{UserDto, UserModel}
const model = UserModel(name = "Lynx")
```

```js
import {app$user$UserModel} from "../user/UserModel.js";
const model = new app$user$UserModel({name: "Lynx"});
```

Форма 3 разрешается в конкретные импорты без обязательного namespace-объекта:

```lynx
import app.user as user
const other = user.User(name = "Lynx")
```

```js
import {app$user$User} from "../user/User.js";
const other = new app$user$User({name: "Lynx"});
```

Форма 4 импортирует обычную функцию верхнего уровня:

```lynx
import app.text.display
const text = display(model)
```

```js
import {display} from "../text/display.js";
const text = display(model);
```

Форма 5 полностью стирается, если runtime-значение не используется:

```lynx
import app.user.User
fun accept(value: User): Unit = println(value.name)
```

```js
function accept(value) {
  console.log(value.name);
}
```

Формы 6–7 управляют внутренним ES export:

```lynx
public class UserModel { const name: String }
private fun validate(value: String): Boolean = value.length > 0
```

```js
export class app$user$UserModel {
  constructor(fields) {
    this.name = fields.name;
  }
}
function validate(value) {
  return value.length > 0;
}
```

Форма 8 создаёт стабильный внешний экспорт независимо от манглинга:

```lynx
@JsExport(name = "parse")
public fun parse(text: String): Number | Null = ...
```

```js
function app$main$parse(text) { /* ... */ }
export {app$main$parse as parse};
```

## Плюсы и минусы дизайна

### Плюсы

- Явные зависимости не заполняют глобальную область.
- Группы и псевдонимы уменьшают конфликты имён.
- Type-only связи стираются, `private` ограничивает детали.

### Минусы

- Явные импорты добавляют шаблонный код.
- `public` по умолчанию требует явно скрывать внутренние объявления.
- Внутренний export и `@JsExport` образуют два уровня API.
