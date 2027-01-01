# External-объявления и JS interop

> **Статус в компиляторе:** не реализовано. `external`, `@JsImport`, `@JsExport`, `@Checked`, `@MapErrors`, typed dynamic import и связанная генерация `.d.ts` отсутствуют в текущем компиляторе.

## Описание

Полный набор определённых форм:

1. `external fun` — внешняя функция;
2. `external class` — внешний класс;
3. `external contract` — внешний контракт;
4. `external const name: T` — внешнее значение;
5. `external record` — structural plain object;
6. `external choice` с `@JsValue` — строковые константы;
7. `@JsImport` — named import;
8. `@JsDefaultImport` — default import;
9. `@JsNamespaceImport` — namespace import;
10. `@JsCommonJS` — CommonJS `module.exports`;
11. `@JsGlobal` — глобальный script;
12. `jsImport<M>(path)` — typed dynamic import;
13. `@JsExport` и генерация `.d.ts`;
14. `@Checked` для результата, полей, callback-аргументов и Promise;
15. `@MapErrors` для преобразования JS-исключений;
16. optional-аргументы с сокращением хвостовой арности и `undefined` в середине;
17. один или несколько `init(...)` в `external contract` — конструкторы внешнего JS-типа;
18. `static const`, `static let` и `static fun` в `external contract` — свойства и методы самого внешнего типа.

External без `@Checked` доверяет сигнатуре. Значения не получают универсальных обёрток. JS `this`, callable-объекты и symbol keys не привязываются неявно; их низкоуровневые аннотации не входят в перечисленный здесь уже определённый набор форм.

## Примеры

Формы 1–6:

```lynx
external fun connect(url: String): Connection
external class Client
external contract ClientModule { fun request(url: String): Response }
external const version: String
external record RequestOptions { const timeout?: Number }
external choice EventType {
  @JsValue("click") Click,
  @JsValue("mouseover") MouseOver,
}
```

Формы 7–11:

```lynx
@JsImport(module = "net", name = "connect")
external fun connect(url: String): Connection
@JsDefaultImport(module = "client")
external class Client
@JsNamespaceImport(module = "client")
external const client: ClientModule
@JsCommonJS
@JsImport(module = "legacy", name = "run")
external fun run(): Unit
@JsGlobal
external class GlobalClient
```

Формы 12–13:

```lynx
const module = try await jsImport<ClientModule>("client")
@JsExport(name = "parse")
public fun parse(text: String): Number | Null = ...
```

Форма 14:

```lynx
@Checked
@JsImport(module = "client", name = "findUser")
external fun findUser(id: String): User | Null
@Checked
@JsImport(module = "client", name = "onUser")
external fun onUser(callback: (User) -> Unit): Unit
@Checked
@JsImport(module = "client", name = "loadUser")
external fun loadUser(): Promise<User, Nothing>
```

Формы 15–16:

```lynx
@JsImport(module = "library", name = "decode")
@MapErrors(DecodeError.fromJs)
external fun decode(text: String): Value throws { DecodeError }
external fun request(url: String, options?: RequestOptions, callback?: Callback): Unit
request("url")
request("url", undefined, callback)
```

Форма 17:

```lynx
@JsBuiltin("Date")
external contract Date {
  init()
  init(value: Number)
  init(value: String)
  init(
    year: Number,
    monthIndex: Number,
    date?: Number,
    hours?: Number,
    minutes?: Number,
    seconds?: Number,
    ms?: Number
  )

  fun getTime(): Number
}

const current = Date()
const timestamp = Date(1767225600000)
const parsed = Date("2027-01-01")
const local = Date(2027, 0, 1)
```

`init(...)` описывает конструктор непосредственно рядом с типом результата и использует JS-привязку контракта. Правила формы:

- допускается только в `external contract` с JS-привязкой (`@JsBuiltin` либо применимой import/global-аннотацией); обычный `contract` не содержит конструкторов;
- блоков `init` может быть несколько; их сигнатуры должны различаться;
- перегрузка выбирается при компиляции по количеству, именам и типам аргументов, а также по ожидаемому типу результата для вывода generic-аргументов; неоднозначный вызов является ошибкой;
- тип результата не указывается: он неявно равен текущему контракту с его generic-параметрами; тела у `init` нет;
- optional-, default- и variadic-параметры, именованные аргументы и `throws` действуют по общим правилам вызовов;
- конструкторы не наследуются через родительский контракт: конструктор `Error` не создаёт `TypeError`;
- вызов всегда генерирует непосредственный `new` без runtime-диспетчеризации перегрузок.

Для `std/builtin/types.lynx` эта форма является основной. `@JsConstructor` на `external fun` сохраняется как низкоуровневый вариант для специальных именованных фабрик, но больше не требуется для обычного конструктора контракта.

### Особые случаи перегрузок

Конструкторы `Array<T>` по длине и по элементам нельзя переносить механически:

```lynx
init(arrayLength: Number)
init(items: T...)
```

При `T = Number` вызов `Array(10)` подходит обеим сигнатурам. Основная форма `init` описывает длину; элементы задаются литералом `[1, 2, 3]`, а специальная вариадическая форма при необходимости остаётся именованной фабрикой.

Два конструктора `Promise` объединяются в один: `resolve` принимает `T | PromiseLike<T>`, что соответствует JS и устраняет перегрузку структурно похожих callback-типов.

Форма 18:

```lynx
@JsBuiltin("Math")
external contract Math {
  static const PI: Number
  static fun abs(x: Number): Number
}

@JsBuiltin("Event")
external contract Event {
  static const NONE: Number
  const NONE: Number
  const type: String
  fun preventDefault(): Unit
}

const pi = Math.PI
const magnitude = Math.abs(-3)
const none = Event.NONE
const eventNone = event.NONE
```

Без `static` свойства и методы `external contract` принадлежат экземпляру. Статические члены принадлежат самому внешнему типу и генерируют обращение через привязанное JS-имя. Правила формы:

- `static` разрешён в `class` и `external contract`; обычный `contract` содержит только требования к экземпляру;
- в статическом члене нет `self` и generic-параметров типа; `static fun` может объявлять собственные generic-параметры;
- статические члены не входят в наследуемые требования контракта: родительский `external contract` не добавляет статические члены потомку;
- static- и instance-члены имеют раздельные пространства имён, поэтому `static const NONE` и `const NONE` допускаются одновременно;
- `static let` разрешает запись через `Type.member = value`, а `static const` — только чтение.

## Транспиляция в JavaScript

Формы 1–4 не создают Lynx-реализаций, только ссылку на внешнее значение:

```lynx
@JsImport(module = "net", name = "connect")
external fun connect(url: String): Connection
const connection = connect("localhost")
```

```js
import {connect} from "net";
const connection = connect("localhost");
```

`external class` используется через `new Client(...)`, `external contract` стирается, `external const` остаётся прямой ссылкой:

```lynx
const client = Client()
const currentVersion = version
```

```js
const client = new Client();
const currentVersion = version;
```

Форма 5 стирает record и создаёт plain object:

```lynx
external record RequestOptions { const timeout?: Number }
const options = RequestOptions {}
```

```js
const options = {};
```

Форма 6 стирает `external choice` в строки:

```lynx
const event = EventType.Click
```

```js
const event = "click";
```

Форма 7 создаёт named import:

```js
import {connect} from "net";
```

Форма 8 создаёт default import:

```lynx
@JsDefaultImport(module = "client")
external class Client
```

```js
import Client from "client";
```

Форма 9 создаёт namespace import:

```lynx
@JsNamespaceImport(module = "client")
external const client: ClientModule
```

```js
import * as client from "client";
```

Форма 10 использует CommonJS-совместимое получение экспорта:

```lynx
@JsCommonJS
@JsImport(module = "legacy", name = "run")
external fun run(): Unit
```

```js
import legacy from "legacy";
const run = legacy.run;
```

Форма 11 не создаёт import и обращается к глобальному имени:

```lynx
@JsGlobal
external class GlobalClient
const client = GlobalClient()
```

```js
const client = new GlobalClient();
```

Форма 12 использует нативный `import()`:

```lynx
const module = try await jsImport<ClientModule>("client")
```

```js
const module = await import("client");
```

Форма 13 создаёт стабильный export и TypeScript-декларацию:

```lynx
@JsExport(name = "parse")
public fun parse(text: String): Number | Null = ...
```

```js
function app$parse(text) { /* ... */ }
export {app$parse as parse};
```

```ts
export declare function parse(text: string): number | null;
```

Форма 14 для результата добавляет декодер:

```lynx
@Checked
@JsImport(module = "client", name = "findUser")
external fun findUser(id: String): User | Null
const user = findUser("1")
```

```js
import {findUser as $findUser} from "client";
const user = $decodeNullableUser($findUser("1"));
```

Для callback проверяются входящие аргументы:

```lynx
@Checked
external fun onUser(callback: (User) -> Unit): Unit
onUser({ user: User -> println(user.name) })
```

```js
onUser(($value) => {
  const user = $decodeUser($value);
  console.log(user.name);
});
```

Для Promise декодер применяется после разрешения:

```lynx
@Checked
external fun loadUser(): Promise<User, Nothing>
const pending = loadUser()
```

```js
const pending = loadUser().then($decodeUser);
```

Форма 15 оборачивает вызов адаптером ошибок:

```lynx
@MapErrors(DecodeError.fromJs)
external fun decode(text: String): Value throws { DecodeError }
const value = decode(text)
```

```js
let value;
try {
  value = decode(text);
} catch ($thrown) {
  throw $mapThrown($thrown, DecodeError.fromJs);
}
```

Форма 16 сокращает хвостовую арность и вставляет `undefined` в середину:

```lynx
request("url")
request("url", undefined, callback)
```

```js
request("url");
request("url", undefined, callback);
```

Форма 17 выбирает сигнатуру при компиляции и создаёт объект напрямую:

```lynx
const current = Date()
const timestamp = Date(1767225600000)
const parsed = Date("2027-01-01")
const local = Date(2027, 0, 1)
```

```js
const current = new Date();
const timestamp = new Date(1767225600000);
const parsed = new Date("2027-01-01");
const local = new Date(2027, 0, 1);
```

Для составного builtin-имени сохраняется полный JS-путь: конструктор контракта с `@JsBuiltin("Intl.Locale")` генерирует `new Intl.Locale(...)`.

Форма 18 обращается непосредственно к внешнему объекту или конструктору:

```lynx
const pi = Math.PI
const magnitude = Math.abs(-3)
const none = Event.NONE
const eventNone = event.NONE
```

```js
const pi = Math.PI;
const magnitude = Math.abs(-3);
const none = Event.NONE;
const eventNone = event.NONE;
```

## Плюсы и минусы дизайна

### Плюсы

- Прямые вызовы и значения минимизируют runtime-стоимость.
- Явные формы imports/exports сохраняют особенности JS-модулей.
- Доверенный и checked-режимы разделяют цену проверки границы.
- `init` в `external contract` устраняет дублирование JS-привязки и искусственные имена конструкторов.
- Compile-time перегрузки конструкторов не добавляют runtime-код.
- `static` явно различает члены внешнего типа и экземпляра, сохраняя прямые JS-обращения.

### Минусы

- Ошибочная доверенная сигнатура нарушает типовые предположения.
- Декодеры добавляют код и не покрывают все стёртые типы автоматически.
- Большой набор аннотаций усложняет описание JS API и реализацию.
- Перегрузки `init` усложняют выбор сигнатуры; отдельные JS API всё ещё требуют именованных фабрик для устранения неоднозначности.
