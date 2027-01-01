# Встроенные функции

> **Статус в компиляторе:** реализовано. `println` преобразуется в `console.log`, `toString` — в `String`. Тип `Unit` из целевых сигнатур пока не реализован; текущий компилятор использует `Void`.

## Описание

Полный набор встроенных функций:

1. `println(value: Any): Unit` — вывод значения с переводом строки;
2. `toString(value: Any): String` — преобразование значения в строку;
3. использование результата `println` как `Unit`;
4. использование `toString` в явной строковой конкатенации.

Функции доступны без импорта и не могут быть переобъявлены. Остальные intrinsics описываются в файлах соответствующих конструкций.

## Примеры

Форма 1:

```lynx
println("done")
println(42)
```

Форма 2:

```lynx
const text = toString(42)
```

Форма 3:

```lynx
fun log(value: String): Unit = println(value)
```

Форма 4:

```lynx
const message = "Answer: " + toString(42)
```

## Транспиляция в JavaScript

Форма 1 преобразуется в `console.log`:

```lynx
println("done")
println(42)
```

```js
console.log("done");
console.log(42);
```

Форма 2 преобразуется в `String`:

```lynx
const text = toString(42)
```

```js
const text = String(42);
```

Форма 3 использует `undefined` от `console.log` как `Unit`:

```lynx
fun log(value: String): Unit = println(value)
```

```js
function log(value) {
  return console.log(value);
}
```

Форма 4 сохраняет конкатенацию с явным `String`:

```lynx
const message = "Answer: " + toString(42)
```

```js
const message = "Answer: " + String(42);
```

## Плюсы и минусы дизайна

### Плюсы

- Функции доступны без импорта и собственного runtime.
- Явное преобразование исключает неявную JS-коэрцию при `+`.
- Сигнатуры просты для базового вывода.

### Минусы

- `console.log` не предоставляет уровни и backend логирования.
- `String` сохраняет JS-правила преобразования объектов.
- `Any` не выражает строгих требований к форматируемым данным.

---

# Глобальный объект `Object`

> **Статус в компиляторе:** не реализовано. В текущей реализации `std/builtin/types.lynx` контракта `Object` ещё нет; `@JsBuiltin` и `@JsName` используются в `types.lynx` для других глобальных объектов (`Math`, `JSON`, `String`), но целевая модель `external` и аннотаций JS interop в компилятор ещё не перенесена.

## Описание

Методы статического объекта `Object` в JavaScript описываются по тому же паттерну, что `Math` и `JSON` в `std/builtin/types.lynx`: через глобальный контракт с аннотацией `@JsBuiltin("Object")`. Все методы вызываются как `Object.name(...)`.

Основные правила interop:

- Значения при передаче в методы `Object` и обратно **не оборачиваются и не копируются специально под Lynx**: типы стираются, вызов идёт напрямую в нативный `Object.*`. Методы, которые в JS возвращают тот же самый объект (`freeze`, `seal`, `preventExtensions`, `assign`, `defineProperty`, `defineProperties`, `setPrototypeOf`), имеют возвращаемый тип `T` параметра-цели, а не нового типа и не `Any`.
- Перегрузки одного JS-метода с разными типами аргументов (например, строковый ключ и `Symbol` в `defineProperty`) оформляются разными именами в Lynx с аннотацией `@JsName("<jsName>")` — так же, как перегрузки `JSON.stringify` в `types.lynx`.
- Имя `is` входит в список зарезервированных слов (`is_reserved_word`). Поэтому `Object.is` объявляется под именем `isSameValue` с `@JsName("is")`, чтобы не зависеть от того, разрешены ли ключевые слова в именах членов после точки.

Полный набор форм:

1. списки ключей `Object.keys(obj): [String]` и `Object.getOwnPropertyNames(obj): [String]`, а также `Object.getOwnPropertySymbols(obj): [Symbol]`;
2. проверки состояния объекта `isFrozen`, `isSealed` и `isExtensible`, возвращающие `Boolean`;
3. сравнение SameValue через `isSameValue(a, b)` (`@JsName("is")`), возвращающее `Boolean`;
4. блокировки объекта `freeze`, `seal` и `preventExtensions` — generic `fun <T> ...(obj: T): T`, возвращающие ту же ссылку;
5. поверхностное слияние `assign(target, sources...)` — `fun <T> assign(target: T, sources: T...): T`;
6. определение свойств `defineProperty` (ключ `String` или `Symbol`) и `defineProperties(obj, descriptors)`;
7. чтение дескриптора `getOwnPropertyDescriptor` (ключ `String` или `Symbol`), возвращающее `PropertyDescriptor | Undefined`;
8. низкоуровневые прототипные формы `getPrototypeOf`, `setPrototypeOf` и `create`.

Вспомогательный тип дескриптора свойства:

```lynx
external record PropertyDescriptor {
  const value?: Any
  const writable?: Boolean
  const enumerable?: Boolean
  const configurable?: Boolean
  const get?: () -> Any
  const set?: (value: Any) -> Unit
}
```

Правила дескриптора:

- Все поля опциональны: при значении `undefined` ключ в JS-объекте отсутствует. Это соответствует JS-дескрипторам, где отсутствие флага отличается от явного `false`.
- Дескриптор данных использует `value`/`writable`, а дескриптор доступа — `get`/`set`. Одновременное задание обеих групп полей запрещено самим JS (бросает `TypeError`), на уровне типа Lynx это остаётся соглашением и проверяется в рантайме.
- Параметр `descriptors` в `defineProperties` (и `properties` в `create` с дескрипторами) по умолчанию имеет тип `Any`. Целевая более узкая форма параметра — `Dict<PropertyDescriptor>` (словарь с произвольными строковыми ключами и значениями `PropertyDescriptor`), которую стоит принять вместе с введением типа словаря `Dict<V>` в язык.

Метод `Object.observe` **не включается** в дизайн и `std`: предложение Object.observe было заброшено ещё до стандартизации, а реализации удалены из браузеров. Для недоверенного кода с собственным полифиллом остаётся обычное `external`-объявление.

Дополнительно к исходному списку полезны соседние методы `Object.values(obj: Any): [Any]` и `Object.entries(obj: Any): [[Any]]` — они используют ту же стиранную модель и являются естественной парой к `Object.keys`.

Ограничения и особенности поведения, важные для статической модели:

- **Заморозка поверхностная.** `freeze`/`seal`/`preventExtensions` не делают неизменяемыми вложенные объекты и массивы.
- **`freeze` не меняет статический тип `T`.** Если у объекта типа `T` есть поле `let x: Number`, проверка типов Lynx после `Object.freeze(obj)` по-прежнему разрешит `obj.x = 5`, но в JS (в strict mode) это приведёт к `TypeError`. `Object.freeze` — runtime-блокировка объекта, а не аналог `const` или readonly-типа.
- **Ограничения `assign` для `class`, `choice` и `variant`.** `Object.assign` копирует только собственные перечислимые свойства (строковые и символьные ключи):
  - методы `class` лежат на прототипе и в результат не копируются — значение типа `T`, созданное через `assign` от класса, может не иметь методов;
  - копирование `choice` переносит служебные поля (`$tag`, `_0` и т. д.) в plain object без прототипа варианта;
  - значение `variant` является строкой-примитивом: передача его в `assign` или `keys` рассматривается JS как индексированный набор символов (`Object.keys("abc")` даёт `["0", "1", "2"]`), а не как набор членов перечисления.
  Поэтому сигнатура `<T> assign(target: T, sources: T...): T` безопасна прежде всего для `external record` и `Dict`. Форма с разными типами источников (`T` и `U`) без типов-пересечений (`&`) в Lynx не выражается точно и в базовый контракт не входит.
- **Строковые и символьные ключи различаются.** `keys` и `getOwnPropertyNames` видят только строковые ключи (символы — только через `getOwnPropertySymbols`), а `assign` копирует и те, и другие. `external record` описывает только строковые ключи, поэтому symbol-свойства для его типа невидимы.
- **Различие `Object.is` и `==`.** `==` в Lynx — строгое равенство (`===`), а `isSameValue` реализует SameValue: `Object.is(NaN, NaN)` даёт `true`, а `Object.is(0, -0)` — `false`. Для `variant` и других строк `isSameValue` сравнивает строки по содержимому.
- **`getOwnPropertyDescriptor` возвращает `undefined`.** При отсутствии свойства JS возвращает `undefined`, а не `null`, поэтому результат — `PropertyDescriptor | Undefined`, а не `PropertyDescriptor?`.
- **Низкоуровневые прототипные методы небезопасны для инвариантов Lynx.** `setPrototypeOf` и `create` вмешиваются в `[[Prototype]]`, на котором построены методы `class` и `instanceof`. Их сигнатуры используют `Any` и не дают статических гарантий сохранения методов; `getPrototypeOf` возвращает `Any | Null`, так как прототипом самого `Object.prototype` является `null`. В библиотечном слое рекомендуется держать их как низкоуровневые объявления для системного/интероп-кода, а не как повседневный способ работы с объектами.

## Примеры

Формы 1–3:

```lynx
variant EventType {
  click,
  move,
}

const externalRecord = RequestOptions { token: null }

const names: [String] = Object.keys(externalRecord)
const frozenCheck: Boolean = Object.isFrozen(externalRecord)

const nan: Number = 0 / 0
const sameNan: Boolean = Object.isSameValue(nan, nan) // true, в отличие от nan == nan
const sameVariant: Boolean = Object.isSameValue(EventType.click, EventType.click)
```

Формы 4–5:

```lynx
const base = RequestOptions {}
const frozen = Object.freeze(base) // возвращает тот же объект с типом RequestOptions

const updated = Object.assign(base, RequestOptions { token: null })
```

Формы 6–7:

```lynx
const withGetter = Object.defineProperty(
  RequestOptions {},
  "computed",
  PropertyDescriptor {
    get: { -> "value" },
    enumerable: true,
    configurable: true,
  }
)

const descriptor: PropertyDescriptor | Undefined = Object.getOwnPropertyDescriptor(
  withGetter,
  "computed"
)
```

Форма 8:

```lynx
const proto = Object.getPrototypeOf(base) // Any | Null
const plain = Object.create(null)         // Any
Object.setPrototypeOf(base, proto)
```

Полное объявление контракта для `std/builtin/types.lynx` (до введения `Dict<V>` параметры словарей дескрипторов принимают `Any`; при появлении `Dict` типы `descriptors` и `properties` в `defineProperties` и `createWithProperties` сужаются до `Dict<PropertyDescriptor>`):

```lynx
@JsBuiltin("Object")
contract Object {
  // Форма 1
  fun keys(obj: Any): [String];
  fun getOwnPropertyNames(obj: Any): [String];
  fun getOwnPropertySymbols(obj: Any): [Symbol];

  // Форма 2
  fun isFrozen(obj: Any): Boolean;
  fun isSealed(obj: Any): Boolean;
  fun isExtensible(obj: Any): Boolean;

  // Форма 3
  @JsName("is")
  fun isSameValue(a: Any, b: Any): Boolean;

  // Форма 4
  fun <T> freeze(obj: T): T;
  fun <T> seal(obj: T): T;
  fun <T> preventExtensions(obj: T): T;

  // Форма 5
  fun <T> assign(target: T, sources: T...): T;

  // Форма 6
  fun <T> defineProperty(obj: T, key: String, descriptor: PropertyDescriptor): T;
  @JsName("defineProperty")
  fun <T> definePropertyBySymbol(obj: T, key: Symbol, descriptor: PropertyDescriptor): T;
  fun <T> defineProperties(obj: T, descriptors: Any): T;

  // Форма 7
  fun getOwnPropertyDescriptor(obj: Any, key: String): PropertyDescriptor | Undefined;
  @JsName("getOwnPropertyDescriptor")
  fun getOwnPropertyDescriptorBySymbol(obj: Any, key: Symbol): PropertyDescriptor | Undefined;

  // Форма 8
  fun getPrototypeOf(obj: Any): Any | Null;
  fun <T> setPrototypeOf(obj: T, proto: Any | Null): T;
  fun create(proto: Any | Null): Any;
  @JsName("create")
  fun createWithProperties(proto: Any | Null, properties: Any): Any;
}
```

## Транспиляция в JavaScript

Все вызовы стирают generic-параметры и идут напрямую к нативному `Object`, без обёрток и конвертеров:

```lynx
const base = RequestOptions {}
const frozen = Object.freeze(base)
const names = Object.keys(frozen)
const nan: Number = 0 / 0
const same = Object.isSameValue(nan, nan)
```

```js
const base = {};
const frozen = Object.freeze(base);
const names = Object.keys(frozen);
const nan = 0 / 0;
const same = Object.is(nan, nan);
```

Методы с `@JsName` вызывают указанное JS-свойство, а не имя метода в Lynx:

```lynx
const desc = Object.getOwnPropertyDescriptor(withGetter, "computed")
Object.defineProperty(obj, sym, PropertyDescriptor { value: 1 })
```

```js
const desc = Object.getOwnPropertyDescriptor(withGetter, "computed");
Object.defineProperty(obj, sym, { value: 1 });
```

Generic-объявления `fun <T> freeze(obj: T): T` стираются до `(obj) => Object.freeze(obj)` или прямого вызова при транспиляции члена контракта `@JsBuiltin`.

## Плюсы и минусы дизайна

### Плюсы

- Полное соответствие JS runtime: ноль обёрток, ноль аллокаций при вызовах, ссылки на объекты сохраняются (`assign` и `freeze` возвращают исходный `target`).
- Перегрузки через `@JsName` не требуют от языка системы перегрузок функций, но дают точные типы для строковых и symbol-ключей.
- `PropertyDescriptor | Undefined` честно отражает возврат `undefined` в JS.
- Отделение `isSameValue` от ключевого слова `is` и исключение несуществующего `Object.observe` избавляют стандартную библиотеку от мёртвых или ломающих парсер имён.

### Минусы

- Статический тип `T` после `freeze` или `assign` не отражает ни заморозку `let`-полей, ни возможное изменение набора полей — доверие рантайму и дисциплина пользователя.
- Методы принимают `Any` в параметрах ключей/словарей и возвращают `Any` в прототипных формах, что ослабляет проверку типов именно там, где JS наиболее динамичен.
- `Object.assign` и интроспекция ключей легко ошибочно применяются к `class`, `choice` или `variant`, чьё runtime-представление отличается от plain record.
- Точная типизация `defineProperties` и `create` с дескрипторами отложена до появления словаря `Dict<V>` с произвольными строковыми ключами.
