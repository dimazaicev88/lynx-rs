# Record и object-литералы

> **Статус в компиляторе:** не реализовано. Ключевое слово `record` отсутствует в парсере. Прежний `type` создаёт классоподобное runtime-представление и не является стираемым record; `external record` также отсутствует.

## Описание

Полный набор форм:

1. обязательное неизменяемое поле `const field: T`;
2. изменяемое поле `let field: T`;
3. поле с закрытым константным default `const field: T = value` или `let field: T = value`;
4. optional-поле `const field?: T` или `let field?: T`;
5. generic `record Name<T>`;
6. литерал `Name { field: value }`;
7. вычисление явных полей в порядке записи и defaults в порядке объявления;
8. structural `external record`.

Каждое поле `record`, включая поля `external record`, обязано начинаться с `const` или `let`. Форма `field: T` без одного из этих модификаторов запрещена.

Вызов `Name(...)` запрещён. `init`, методы, static-методы и реализации контрактов запрещены. Обычный record номинален, external structural. Оба не имеют runtime-метки и используют ссылочное равенство.

## Примеры

Формы 1–6:

```lynx
record DbConfig {
  const login: String
  let retries: Number
  const password: String = ""
  const token?: String
}
record Box<T> { const value: T }
const config = DbConfig { login: "admin", retries: 3 }
config.retries = 4
const box: Box<Number> = Box { value: 42 }
```

Форма 7:

```lynx
const config = DbConfig {
  password: readPassword(),
  login: readLogin(),
  retries: readRetries(),
}
```

Форма 8:

```lynx
external record RequestOptions {
  const method: String = "GET"
  const token: String | Null
  const timeout?: Number
}
const options = RequestOptions { token: null }
```

## Транспиляция в JavaScript

Формы 1–4 полностью стирают объявление; литерал создаёт plain object:

```lynx
record DbConfig {
  const login: String
  let retries: Number
  const password: String = ""
  const token?: String
}
const config = DbConfig { login: "admin", retries: 3 }
```

```js
const config = {login: "admin", retries: 3, password: ""};
```

Форма 5 стирает generic-аргументы:

```lynx
record Box<T> { const value: T }
const box: Box<Number> = Box { value: 42 }
```

```js
const box = {value: 42};
```

Форма 6 отличается от класса только синтаксисом Lynx; в JS остаётся object-литерал:

```lynx
const box = Box { value: 42 }
```

```js
const box = {value: 42};
```

Форма 7 сохраняет порядок побочных эффектов через временные переменные, а свойства формирует в порядке объявления:

```lynx
const config = DbConfig {
  password: readPassword(),
  login: readLogin(),
  retries: readRetries(),
}
```

```js
const $password = readPassword();
const $login = readLogin();
const $retries = readRetries();
const config = {
  login: $login,
  retries: $retries,
  password: $password,
};
```

Форма 8 также создаёт plain object и пропускает optional-ключ:

```lynx
external record RequestOptions {
  const method: String = "GET"
  const token: String | Null
  const timeout?: Number
}
const options = RequestOptions { token: null }
```

```js
const options = {method: "GET", token: null};
```

## Плюсы и минусы дизайна

### Плюсы

- Стирание и plain object обеспечивают компактный interop.
- Defaults и optional выражают options-объекты.
- Номинальные и structural record разделяют локальные и внешние данные.

### Минусы

- Методы, `init`, контракты и `impl` недоступны для record (функции над record пишутся как обычные функции верхнего уровня).
- Нет `is Record`, равенство только ссылочное.
- Порядок вычислений может требовать временных переменных.
