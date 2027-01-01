# Работа с `null` и `undefined` в Lynx

> **Статус:** модель принята в целевой дизайн языка и включена в `README.md`.
> Enum-обёртки `NullOr`, `UndefOr` и `Nullish` упоминаются только в контексте миграции
> прежней реализации.

В Lynx используются **непосредственные значения `null` и `undefined` с типами-объединениями**. Это даёт естественное представление JavaScript без преобразований и объектов-обёрток. Основная цена — более сложный вывод и сужение типов.

## 1. Модель до редизайна

В `README.md` описаны три generic enum (`README.md:298`):

| Тип | Возможные значения |
|---|---|
| `NullOr<T>` | `Null`, `Value(T)` |
| `UndefOr<T>` | `Undef`, `Value(T)` |
| `Nullish<T>` | `Undef`, `Null`, `Value(T)` |

`T?` является сокращением только для `NullOr<T>`, а `name?: T` — для optional-параметра типа `UndefOr<T>`.

Для получения значения требуется `match`:

```lynx
fun length(value: NullOr<String>): Number {
  return match value {
    .Null -> 0,
    .Value(text) -> text.length,
  }
}
```

На external-границе компилятор преобразует варианты в обычные JavaScript-значения (`README.md:869`):

```text
Nullish.Value("hello") → "hello"
Nullish.Null           → null
Nullish.Undef          → undefined
```

Optional-поле `field?: T` может отсутствовать, а при чтении возвращает `UndefOr<T>` (`README.md:1306`). Индексация массивов и строк также возвращает `UndefOr<T>` (`README.md:555`).

## 2. Основные недостатки

### Обёртки усложняют обычный код

Даже простое отсутствие значения требует конструкторов `Value`, `Null`, `Undef` и разбора через `match`. Это также создаёт дополнительные требования к выводу generic-аргументов:

```lynx
val value: NullOr<String> = Value("Lynx")
```

В JavaScript это просто `"Lynx"`, но внутри Lynx представляется другой структурой.

### External-преобразования описаны частными правилами

В README отдельно описаны прямые вызовы и external-функции как значения. При этом нет общего правила для:

- `Array<Nullish<T>>`;
- record с nullable-полями;
- callbacks, возвращающих nullable-значения;
- Promise с nullable-результатом;
- generic-функций JS-библиотек;
- вложенных комбинаций этих типов.

Для каждого случая компилятору приходится определять, где создать обёртку, а где её снять.

### Optional-параметры устроены иначе для Lynx и JavaScript

У обычных функций поддерживается `name?: T`, но у external-функций все параметры обязательны (`README.md:392`, `README.md:871`).

Поэтому естественное JavaScript-объявление:

```js
connect(url);
connect(url, undefined);
connect(url, 1000);
```

не выражается через тот же синтаксис Lynx.

### Отсутствие свойства недостаточно отделено от `undefined`

README правильно различает:

```js
{}                   // свойства нет
{timeout: undefined} // свойство есть
```

Но присваивание optional-полю всегда устанавливает свойство и никогда не выполняет `delete`. В языке не описаны собственные операции для проверки наличия ключа и удаления свойства. Различать эти состояния предлагается через JavaScript `in`, `Object.keys` и `JSON.stringify`.

### Неудобное сужение типов

До редизайна `?.` и `??` отсутствовали. В целевой модели они предусмотрены для:

- выбора значения по умолчанию;
- безопасной цепочки обращений;
- последовательного исключения `null` и `undefined` из типа.

Оператор `!!` в целевой дизайн не входит: используются сужение, `match` или явная
проверка с системным `Fault`.

## 3. Принятая модель

### Базовые принципы

1. `null` и `undefined` — обычные значения Lynx.
2. `Null` и `Undefined` — одноэлементные типы этих значений.
3. Обычный `T` не включает ни `null`, ни `undefined`.
4. Допустимые отсутствующие значения явно указываются в типе.
5. Runtime-представление совпадает с JavaScript.
6. Отсутствие аргумента или свойства — отдельное свойство вызова или контейнера, а не третье специальное значение.
7. `Unit` — обычный тип результата без полезного значения.
8. `Nothing` — нижний тип завершающегося вычисления; `Nothing | T = T`.

Объединения уплощаются, дубликаты удаляются, порядок не имеет значения. Разные типы
ветвей `if`, `match` и элементов массива образуют union. Для повторяющихся типов
используются псевдонимы `type Nullable<T> = T | Null`.

Основные типы:

```lynx
String                        // только строка
String | Null                 // строка или null
String | Undefined            // строка или undefined
String | Null | Undefined     // строка, null или undefined
```

Можно сохранить сокращение:

```text
T? = T | Null
```

Для `undefined` сокращение не нужно: явная запись лучше показывает отличие от nullable-значения.

Литералы записываются непосредственно:

```lynx
val name: String | Null = null
val port: Number | Undefined = undefined
val host: String = "localhost"
```

Допускается автоматическое расширение типа значения:

```lynx
val name: String | Null = "Lynx"
val port: Number | Undefined = 8080
```

Обратное преобразование требует проверки.

### Сужение через обычные условия

Сравнения должны быть строгими: `null` не равно `undefined`.

```lynx
fun length(value: String | Null | Undefined): Number {
  if value == null {
    return 0
  }

  if value == undefined {
    return -1
  }

  return value.length // value: String
}
```

Аналогично работают проверки типов:

```lynx
if value !is Null && value !is Undefined {
  println(value.length)
}
```

Сужение должно учитывать ранние `return`, `raise`, `&&`, `||` и ветви `if`. Для изменяемых полей и элементов массивов потребуется ограничение: проверка действует до возможного изменения значения или вызова внешнего кода.

### Операторы `??` и `?.`

Их семантика должна совпадать с JavaScript:

```lynx
val port = config.port ?? 8080
val city = user.address?.city
```

- `??` использует правый операнд при `null` и `undefined`;
- `?.` прекращает вычисление при `null` и `undefined`;
- оба оператора учитывают только эти значения, а не truthiness: `0`, `false` и `""` сохраняются;
- `?.` возвращает `Undefined`, если цепочка прервана.

Если необходимо различать `null` и `undefined`, используются явные условия, а не эти операторы.

## 4. Optional-параметры

Синтаксис `param?: T` следует сделать единым для обычных и external-функций:

```lynx
fun connect(url: String, timeout?: Number) {
  // timeout: Number | Undefined
}

connect("localhost")
connect("localhost", undefined)
connect("localhost", 1000)
```

`param?: T` означает:

- аргумент можно опустить;
- можно явно передать `undefined`;
- `null` запрещён, если он отдельно не указан в типе;
- внутри функции параметр имеет тип `T | Undefined`.

Для nullable optional-параметра:

```lynx
fun configure(name?: String | Null) {
  // name: String | Null | Undefined
}
```

External-объявление выглядит так же:

```lynx
@JsImport(module = "net", name = "connect")
external fun connect(url: String, timeout?: Number): Connection
```

При пропуске последнего external-аргумента компилятор должен действительно сокращать список аргументов вызова. Это важно для библиотек, проверяющих `arguments.length`.

Значение по умолчанию остаётся отдельным механизмом:

```lynx
fun connect(url: String, timeout: Number = 1000): Connection
```

Здесь `timeout` внутри функции имеет тип `Number`, а не `Number | Undefined`.

## 5. Optional-поля и наличие свойства

Для record:

```lynx
record RequestOptions {
  host: String
  token: String | Null
  timeout?: Number
  comment: String | Undefined
}
```

Правила:

- `host` обязателен и не может быть `null` или `undefined`;
- `token` обязателен, но может быть `null`;
- `timeout` можно не указывать;
- `comment` обязателен, хотя допустимое значение — `undefined`.

Чтение `timeout` возвращает `Number | Undefined`.

Три разных состояния выражаются явно:

```lynx
val first = RequestOptions {
  host: "localhost",
  token: null,
  comment: undefined
} // timeout отсутствует

options.timeout = 1000      // свойство присутствует
options.timeout = undefined // свойство присутствует со значением undefined
delete options.timeout      // свойство отсутствует
```

Для проверки наличия ключа предлагается оператор `in`:

```lynx
if "timeout" in options {
  // Свойство существует, даже если options.timeout == undefined.
}
```

Таким образом:

| Состояние | Значение чтения | `"timeout" in options` |
|---|---:|---:|
| Свойства нет | `undefined` | `false` |
| Свойство есть, значение `undefined` | `undefined` | `true` |
| Свойство содержит число | `Number` | `true` |

Это особенно важно для JS-библиотек, где `undefined`, `null` и отсутствие ключа могут иметь разное поведение.

## 6. Массивы и строки

Индексация возвращает непосредственное объединение:

```lynx
val numbers = [10, 20]

val first: Number | Undefined = numbers[0]
val missing: Number | Undefined = numbers[100]
```

Никакого `UndefOr.Value` не создаётся:

```lynx
val firstOrZero = numbers[0] ?? 0
```

Если массив допускает `undefined` как элемент:

```lynx
val values: Array<Number | Undefined> = [1, undefined]
```

то обычная индексация не различает отсутствующий индекс и присутствующий `undefined`. Для различения нужны операции контейнера:

```lynx
0 in values
values.hasIndex(0)
```

Это соответствует поведению разреженных JavaScript-массивов.

## 7. Граница с JavaScript

Соответствие становится прямым и действует на любой глубине типа:

| Тип Lynx | Допустимые JavaScript-значения |
|---|---|
| `String` | строка |
| `String \| Null` | строка, `null` |
| `String \| Undefined` | строка, `undefined` |
| `String \| Null \| Undefined` | строка, `null`, `undefined` |
| `Array<String \| Null>` | массив строк и `null` |
| `Promise<User \| Null, Nothing>` | Promise с `User` или `null`; системный `Fault` отделён |

Пример внешнего API:

```lynx
external record RequestOptions {
  headers: Headers | Null
  signal?: AbortSignal
  callback?: (Number) -> Unit
}

@JsImport(module = "client", name = "request")
external fun request(
  url: String,
  options?: RequestOptions
): Promise<Response | Null, Nothing>
```

Аргументы, результаты, поля record, элементы массивов и callbacks используют одинаковые правила. Объекты `Value(...)`, `Null` и `Undef` на границе не создаются.

### Проверка внешних данных

External-объявление описывает контракт, который JS-библиотека может нарушить. Поэтому полезны два режима:

- обычный `external` — доверенное объявление без дополнительных проверок;
- `@Checked external` — runtime-проверка результата, аргументов callback и nullable-ограничений.

Например:

```lynx
@Checked
@JsImport(module = "client", name = "findUser")
external fun findUser(id: String): User | Null
```

Если библиотека вернула `undefined`, возникает `ExternalError` с указанием:

- внешней функции;
- пути к значению;
- ожидаемого типа;
- фактического значения.

Для данных неизвестной структуры по-прежнему используется `Unknown` с последующей проверкой.

Возврат `null` остаётся обычным значением. Отдельно `throw null` в JavaScript по-прежнему становится системным `UnknownThrownValue` в модели ошибок.

## 8. Миграция от прежней модели

Соответствие получается простым:

| Текущая запись | Новая запись |
|---|---|
| `NullOr<T>` | `T \| Null` |
| `UndefOr<T>` | `T \| Undefined` |
| `Nullish<T>` | `T \| Null \| Undefined` |
| `Value(value)` | `value` |
| `Null` | `null` |
| `Undef` | `undefined` |
| `T?` | сохранить как `T | Null` |
| `field?: T` | сохранить как optional-поле |
| `param?: T` | разрешить также для external-функций |

Если предметной области нужны вложенные состояния вроде «внешний `Null`» и «внутренний `Null`», их следует выражать собственным `enum`: непосредственные JavaScript-значения такого различия не сохраняют.

Итоговая модель убирает обёртки, объединяет правила для обычного и external-кода и сохраняет три важных различия JavaScript: `null`, `undefined` и отсутствие свойства.
