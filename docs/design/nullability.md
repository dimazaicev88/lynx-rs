# `null`, `undefined`, `T?` и optional

> **Статус в компиляторе:** частично реализовано. `null`, `Null` и прежний nullable-тип `T?` поддерживаются. `Undefined`, optional-параметры и поля, `??`, `?.`, `delete` и `in` не реализованы.

## Описание

Полный набор форм:

1. литералы `null` и `undefined` и типы `Null`/`Undefined`;
2. `T?` как сокращение `T | Null`;
3. явный `T | Undefined` и комбинированный `T | Null | Undefined`;
4. optional-параметр `param?: T`;
5. optional-поле `const field?: T` или `let field?: T`;
6. обязательное поле `const field: T | Undefined` или `let field: T | Undefined`, которое нужно указать явно;
7. проверка наличия ключа или индекса через `in`;
8. `delete object.field` для изменяемого optional-поля;
9. `??` для значения по умолчанию;
10. `?.` для безопасной цепочки;
11. сужение через `==`, `!=`, `is`, `!is` и ранний выход.

Optional-параметр или поле имеет тип `T | Undefined` при чтении. Пропущенное поле не создаёт ключ; явный `undefined` сохраняет его. Сочетание `name?: T = default` запрещено. `??` и `?.` реагируют на оба пустых значения, а не на truthiness.

## Примеры

Формы 1–3:

```lynx
const empty: Null = null
const missing: Undefined = undefined
const nickname: String? = null
const port: Number | Undefined = undefined
const input: String | Null | Undefined = null
```

Форма 4:

```lynx
fun configure(name?: String | Null) {
  // name: String | Null | Undefined
}
configure()
configure(undefined)
configure(null)
```

Формы 5–8:

```lynx
record Options {
  let timeout?: Number
  const required: String | Undefined
}
const options = Options { required: undefined }
options.timeout = undefined
if "timeout" in options {
  println("key exists")
}
delete options.timeout
```

Формы 9–11:

```lynx
const timeout = options.timeout ?? 1000
const city = user.address?.city
fun length(value: String | Null | Undefined): Number {
  if value == null || value == undefined {
    return 0
  }
  return value.length
}
```

## Транспиляция в JavaScript

Формы 1–3 сохраняют непосредственные JS-значения:

```lynx
const empty: Null = null
const missing: Undefined = undefined
const nickname: String? = null
```

```js
const empty = null;
const missing = undefined;
const nickname = null;
```

Форма 4 опускает аргумент либо передаёт `undefined`:

```lynx
configure()
configure(undefined)
configure(null)
```

```js
configure();
configure(undefined);
configure(null);
```

Формы 5–6 формируют объект с пропущенным или явным ключом:

```lynx
const empty = Options { required: undefined }
const explicit = Options { required: undefined, timeout: undefined }
```

```js
const empty = {required: undefined};
const explicit = {required: undefined, timeout: undefined};
```

Формы 7–8 используют JS `in` и `delete`:

```lynx
if "timeout" in options {
  delete options.timeout
}
```

```js
if ("timeout" in options) {
  delete options.timeout;
}
```

Формы 9–10 используют одноимённые JS-операторы:

```lynx
const timeout = options.timeout ?? 1000
const city = user.address?.city
```

```js
const timeout = options.timeout ?? 1000;
const city = user.address?.city;
```

Форма 11 преобразует `==`/`!=` в строгое равенство; сужение стирается:

```lynx
if value == null || value == undefined {
  return 0
}
return value.length
```

```js
if (value === null || value === undefined) {
  return 0;
}
return value.length;
```

## Плюсы и минусы дизайна

### Плюсы

- Сохраняются различия `null`, `undefined` и отсутствия ключа.
- Допустимость пустых значений видима в сигнатуре.
- Операторы отображаются в прямые JS-операции.

### Минусы

- `T?`, `T | Undefined` и `name?: T` выражают разные состояния похожим синтаксисом.
- Optional и обязательный `undefined` усложняют генерацию объектов.
- Сужение изменяемых значений консервативно и иногда требует локальной `const`.
