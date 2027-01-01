# Аргументы и вызовы

> **Статус в компиляторе:** частично реализовано. Позиционные и именованные аргументы, defaults и variadic-параметры поддерживаются. Optional-параметры `name?: T` и сокращение арности external-вызовов не реализованы.

## Описание

Полный набор форм:

1. позиционные аргументы `f(a, b)`;
2. именованные аргументы `f(name = value)`;
3. позиционные аргументы перед именованными;
4. пропуск параметра `name: T = default`, включая default от предыдущего параметра;
5. optional-параметр `name?: T`, его пропуск и явный `undefined`;
6. variadic `values: T...` с нулём или несколькими аргументами;
7. перестановка именованных аргументов с сохранением порядка побочных эффектов;
8. вызов функционального значения с позиционными/default/variadic-аргументами;
9. external-вызов с пропуском хвостового или среднего optional-аргумента.

Позиционный аргумент после именованного запрещён. Повторная передача параметра запрещена. Variadic последний, единственный и не передаётся по имени. Через функциональное значение именованные аргументы недоступны.

## Примеры

Формы 1–4:

```lynx
fun wrap(prefix: String, value: String = prefix, suffix: String = "!"): String =
  prefix + value + suffix
const a = wrap("id", "42", ".")
const b = wrap(prefix = "id", value = "42")
const c = wrap("id", suffix = "?")
```

Формы 5–6:

```lynx
fun configure(name?: String) {}
configure()
configure(undefined)
fun count(values: Number...): Number = values.length
const zero = count()
const three = count(1, 2, 3)
```

Форма 7:

```lynx
connect(timeout = readTimeout(), url = readUrl())
```

Форма 8:

```lynx
const unary: (Number) -> Number = addWithDefault
const total = unary(2)
const variadic: (Number...) -> Number = count
const size = variadic(1, 2)
```

Форма 9:

```lynx
external fun request(url: String, options?: RequestOptions, callback?: Callback): Unit
request("url")
request("url", undefined, callback)
```

## Транспиляция в JavaScript

Форма 1 сохраняет порядок:

```lynx
wrap("id", "42", ".")
```

```js
wrap("id", "42", ".");
```

Формы 2–3 переставляют аргументы в порядок параметров:

```lynx
wrap(prefix = "id", value = "42")
wrap("id", suffix = "?")
```

```js
wrap("id", "42", undefined);
wrap("id", undefined, "?");
```

Форма 4 использует JS defaults и `undefined` для пропусков:

```lynx
fun wrap(prefix: String, value: String = prefix, suffix: String = "!"): String =
  prefix + value + suffix
```

```js
function wrap(prefix, value = prefix, suffix = "!") {
  return prefix + value + suffix;
}
wrap("id");
wrap("id", undefined, "?");
```

Форма 5 опускает хвостовой optional или передаёт `undefined`:

```lynx
configure()
configure(undefined)
```

```js
configure();
configure(undefined);
```

Форма 6 использует rest-параметр:

```lynx
fun count(values: Number...): Number = values.length
const zero = count()
const three = count(1, 2, 3)
```

```js
function count(...values) {
  return values.length;
}
const zero = count();
const three = count(1, 2, 3);
```

Форма 7 вычисляет аргументы в исходном порядке через временные переменные:

```lynx
connect(timeout = readTimeout(), url = readUrl())
```

```js
const $arg0 = readTimeout();
const $arg1 = readUrl();
connect($arg1, $arg0);
```

Форма 8 остаётся прямым вызовом функционального значения:

```lynx
const total = unary(2)
const size = variadic(1, 2)
```

```js
const total = unary(2);
const size = variadic(1, 2);
```

Форма 9 сокращает хвостовую арность и вставляет `undefined` в середину:

```lynx
request("url")
request("url", undefined, callback)
```

```js
request("url");
request("url", undefined, callback);
```

## Плюсы и минусы дизайна

### Плюсы

- Именованные аргументы делают сложные вызовы понятнее.
- Defaults, optional и variadic покрывают JS-сигнатуры без перегрузок.
- Порядок побочных эффектов сохраняется при перестановке.

### Минусы

- Перестановка может увеличивать JS временными переменными.
- Optional и default различаются внутренним типом и передачей `undefined`.
- Функциональные значения не поддерживают именованные аргументы.
