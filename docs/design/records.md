# Record и object-литералы

> **Статус в компиляторе:** не реализовано. Ключевое слово `record` отсутствует в парсере. Прежний `type` создаёт классоподобное runtime-представление и не является стираемым record; `external record` также отсутствует.

## Описание

Полный набор форм:

1. обязательное неизменяемое поле `field: T`;
2. изменяемое поле `let field: T`;
3. поле с закрытым константным default `field: T = value`;
4. optional-поле `field?: T`;
5. generic `record Name<T>`;
6. литерал `Name { field: value }`;
7. вычисление явных полей в порядке записи и defaults в порядке объявления;
8. structural `external record`;
9. функции и вычисляемые свойства расширения record.

Вызов `Name(...)` запрещён. `init`, методы, static-методы и реализации контрактов запрещены. Обычный record номинален, external structural. Оба не имеют runtime-метки и используют ссылочное равенство.

## Примеры

Формы 1–6:

```lynx
record DbConfig {
  login: String
  let retries: Number
  password: String = ""
  token?: String
}
record Box<T> { value: T }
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
  method: String = "GET"
  token: String | Null
  timeout?: Number
}
const options = RequestOptions { token: null }
```

Форма 9:

```lynx
fun DbConfig.display(): String = self.login
const DbConfig.hasToken: Boolean get() = self.token != undefined
```

## Транспиляция в JavaScript

Формы 1–4 полностью стирают объявление; литерал создаёт plain object:

```lynx
record DbConfig {
  login: String
  let retries: Number
  password: String = ""
  token?: String
}
const config = DbConfig { login: "admin", retries: 3 }
```

```js
const config = {login: "admin", retries: 3, password: ""};
```

Форма 5 стирает generic-аргументы:

```lynx
record Box<T> { value: T }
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
  method: String = "GET"
  token: String | Null
  timeout?: Number
}
const options = RequestOptions { token: null }
```

```js
const options = {method: "GET", token: null};
```

Форма 9 преобразует расширения в отдельные функции, не меняя object:

```lynx
fun DbConfig.display(): String = self.login
const text = config.display()
```

```js
function DbConfig$display(self) {
  return self.login;
}
const text = DbConfig$display(config);
```

## Плюсы и минусы дизайна

### Плюсы

- Стирание и plain object обеспечивают компактный interop.
- Defaults и optional выражают options-объекты.
- Номинальные и structural record разделяют локальные и внешние данные.

### Минусы

- Методы, `init` и контракты недоступны внутри record.
- Нет `is Record`, равенство только ссылочное.
- Порядок вычислений может требовать временных переменных.
