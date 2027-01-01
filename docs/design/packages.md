# Пакеты `package`

> **Статус в компиляторе:** реализовано. Пакеты привязаны к файловой структуре, каждый модуль компилируется отдельно, зависимости и инструкции верхнего уровня обрабатываются генератором ES modules.

## Описание

Полный набор форм:

1. `package name` для односегментного пакета;
2. `package app.main` для вложенного пакета;
3. файл как отдельный модуль с объявлениями;
4. инструкции верхнего уровня без `main`;
5. зависимости между модулями без циклов;
6. генерация отдельного JS-файла с сохранением структуры.

Объявление `package` идёт первым. Путь соответствует расположению файла в корне исходников. Объявления одного пакета доступны без импорта с учётом `private`. ES module выполняется средой не более одного раза после зависимостей.

## Примеры

Форма 1:

```lynx
package core
```

Формы 2–4:

```lynx
package app.main

import app.user.User
const user = User(name = "Lynx")
println(user.name)
```

Формы 5–6:

```text
src/app/main/Main.lynx  -> package app.main -> app/main/Main.js
src/app/user/User.lynx  -> package app.user -> app/user/User.js
// Цикл Main -> User -> Main запрещён.
```

## Транспиляция в JavaScript

Форма 1 стирается:

```lynx
package core
const answer = 42
```

```js
const answer = 42;
```

Форма 2 участвует в манглинге и относительных путях:

```lynx
package app.main
import app.user.User
const user = User(name = "Lynx")
```

```js
// app/main/Main.js
import {app$user$User} from "../user/User.js";
const user = new app$user$User({name: "Lynx"});
```

Форма 3 добавляет `export` публичным runtime-объявлениям модуля:

```lynx
package app.user
public class User { const name: String }
```

```js
// app/user/User.js
export class app$user$User {
  constructor(fields) {
    this.name = fields.name;
  }
}
```

Форма 4 сохраняет инструкции верхнего уровня в порядке записи:

```lynx
println("first")
println("second")
```

```js
console.log("first");
console.log("second");
```

Форма 5 преобразуется в ES imports, загружаемые средой до зависимого модуля:

```js
import {app$user$User} from "../user/User.js";
```

Форма 6 сохраняет пути выходных файлов:

```text
app/main/Main.lynx -> app/main/Main.js
app/user/User.lynx -> app/user/User.js
```

## Плюсы и минусы дизайна

### Плюсы

- Файловый путь делает расположение объявления предсказуемым.
- ES modules предоставляют загрузку и кэширование без своего runtime.
- `main` не требуется для небольших программ.

### Минусы

- Перемещение файла меняет пакет и импорты.
- Запрет циклов может требовать выделения общего модуля.
- Манглинг усложняет чтение JS без source maps.
