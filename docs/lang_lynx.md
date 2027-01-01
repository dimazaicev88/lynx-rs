# Языки, транспилируемые в JavaScript: идеи для Lynx

> **Статус:** рекомендации учтены в целевой модели `README.md`; документ сохраняет
> сравнительный анализ исходных языков.

Наиболее полезны для Lynx **TypeScript, Scala.js, ReScript, Fable, Dart и Elm**. Они решают разные задачи, поэтому лучше собрать согласованный набор идей, а не копировать модель одного языка целиком.

## Краткое сравнение

| Язык | Что позаимствовать | Что не повторять |
|---|---|---|
| **TypeScript** | Union-типы, различие `null`/`undefined`, `unknown`, сужение типов, structural typing, `.d.ts` | Распространение `any`, unchecked assertions, необязательный strict mode |
| **Scala.js** | Zero-cost facades, полный набор import-форм, typed dynamic import, моделирование JS `this` | Стёртые приведения типов, сложную runtime-диспетчеризацию перегрузок |
| **ReScript** | Небольшие атрибуты привязок, читаемый JS, zero-cost variants и records | Скрытые преобразования `option`, nullable и JS-значений |
| **Fable (F#)** | Erased unions, StringEnum, POJO, side-effect imports, проверку различимости вариантов | Автоматический uncurrying, обильные `Emit`-вставки |
| **Dart** | Отдельные JS-типы, явные `toJS`/`toDart`, ограничения external-сигнатур | Объединение JS `null` и `undefined` в Dart `null` |
| **Elm** | Декодеры внешних данных и явные границы ports | Использование ports для каждого вызова библиотеки |
| **PureScript** | Явные эффекты, row types, строгий FFI | Слишком тяжёлую функциональную инфраструктуру для Lynx |
| **ClojureScript** | Runtime-валидацию на границе, правила externs для стабильных имён | Динамическую типизацию как основную модель |

## 1. TypeScript — основа системы типов для JS

TypeScript наиболее близок к предложенной модели Lynx:

```ts
string | null
string | undefined
string | null | undefined
```

Полезные решения:

- отдельные типы `null` и `undefined`;
- union-типы;
- `unknown` для непроверенных данных;
- `any` только как явный выход из типизации;
- сужение через `typeof`, `instanceof`, равенство и проверки полей;
- structural typing для options-объектов;
- optional-параметры и свойства;
- декларации `.d.ts` для описания внешних библиотек;
- генерация деклараций для экспортируемого кода.

При этом `strictNullChecks` в TypeScript является режимом, а `any` и `as` позволяют обойти проверки без runtime-контроля ([TypeScript Handbook](https://www.typescriptlang.org/docs/handbook/2/everyday-types.html)).

**Для Lynx:** взять типы и сужение, но сделать non-null по умолчанию неотключаемым правилом. Неизвестный external-результат должен получать `Unknown`, а не автоматически превращаться в заявленный тип.

## 2. Scala.js — наиболее полная модель facades и импортов

Scala.js предоставляет zero-overhead facade-типы, аналогичные TypeScript-декларациям ([Facade types](https://www.scala-js.org/doc/interoperability/facade-types.html)).

Особенно полезны три формы `@JSImport`:

```text
named import
default import
namespace import
```

Они прямо соответствуют JavaScript:

```js
import { Foo } from "module";
import Foo from "module";
import * as Foo from "module";
```

Dynamic import также типизируется:

```scala
js.`import`[FooAPI]("foo.js") // js.Promise[FooAPI]
```

Ещё два сильных решения:

- `js.ThisFunction` представляет JavaScript `this` как явный первый параметр;
- `@JSName` поддерживает не только строковые имена, но и Symbol, например `Symbol.iterator`.

Scala.js также различает `js.UndefOr[T]`, обычный `null` и предоставляет pseudo-union `A | B` ([JavaScript types](https://www.scala-js.org/doc/interoperability/types.html)).

**Для Lynx:**

- взять полный набор import-форм;
- сделать typed dynamic import;
- моделировать JS `this` явно;
- поддерживать symbol-keyed свойства;
- сохранить прямые union-типы вместо отдельной обёртки `UndefOr`.

Не стоит переносить стёртое `asInstanceOf`, которое всегда успешно, и сложную runtime-диспетчеризацию экспортируемых перегрузок.

## 3. ReScript — компактные zero-cost привязки

ReScript показывает удобный набор небольших атрибутов:

```text
@val
@module
@scope
@send
@this
@new
@variadic
@get
@set
@return
@unboxed
```

Например, метод JS-объекта описывается через `@send`, а обращение к глобальной области — через `@val` и `@scope` ([Interop Cheatsheet](https://rescript-lang.org/docs/manual/interop-cheatsheet/)).

ReScript также стремится к читаемому JavaScript без универсального interop-runtime:

```res
let a = Some(5) // JavaScript: 5
let b = None    // JavaScript: undefined
```

Для непосредственных `null` и `undefined` предусмотрен отдельный `Nullable.t`.

**Для Lynx:** взять идею небольших композируемых атрибутов:

```lynx
@JsImport(module = "path", name = "join")
@JsVariadic
external fun join(parts: Array<String>): String
```

Но преобразования `Option` → `undefined` следует заменить явными типами `T | Undefined`, чтобы не скрывать различия между доменным отсутствием значения и JS-семантикой.

## 4. Fable — StringEnum, erased unions и POJO

Fable предлагает несколько особенно полезных механизмов ([JavaScript features](https://fable.io/docs/javascript/features.html)).

### StringEnum

F#-варианты компилируются непосредственно в строки:

```fsharp
[<StringEnum>]
type EventType =
  | Click
  | MouseOver
```

Это удобно для JS API:

```ts
type EventType = "click" | "mouseover";
```

Для Lynx можно предусмотреть:

```lynx
external enum EventType {
  @JsValue("click") Click,
  @JsValue("mouseover") MouseOver,
}
```

Лучше использовать явные строки, а не автоматическое изменение регистра имени.

### Erased unions

Fable стирает вариант в содержимое:

```text
String("hello") → "hello"
Number(42)      → 42
```

В новых версиях компилятор проверяет, можно ли различить варианты во время выполнения. Например, два разных варианта со строками требуют дополнительного `CaseTest`.

**Для Lynx:** разрешить erased external unions только при наличии надёжного runtime-различия:

- `String | Number` — допустимо;
- `Array<T> | String` — допустимо;
- два одинаковых record без discriminator — запрещено;
- `Int | Float` при общем `Number` — запрещено.

### POJO и imports

Полезны встроенное создание plain objects и отдельный side-effect import:

```js
import "./style.css";
```

Fable также показывает отрицательный пример автоматического uncurrying: компилятор может не отличить функцию двух аргументов от функции, возвращающей другую функцию.

**Для Lynx:** функциональные типы должны однозначно соответствовать JS function, без автоматического изменения арности на границе.

## 5. Dart — разделение собственных и JavaScript-типов

Dart явно разделяет два домена:

```text
Dart String       ↔ JSString
Dart List         ↔ JSArray
Dart Future       ↔ JSPromise
Dart Function     ↔ JSFunction
```

Преобразования выполняются через `toJS` и `toDart` ([Dart JS types](https://dart.dev/interop/js-interop/js-types)).

Особенно полезны:

- ограничение типов, допустимых в external-сигнатурах;
- отдельные `JSArray`, `JSPromise`, `JSFunction`;
- явное преобразование callbacks;
- `toJSCaptureThis` для получения JavaScript `this`;
- разные преобразования fixed-arity и variadic callbacks;
- разделение безопасного и низкоуровневого interop API.

При этом Dart объединяет JavaScript `null` и `undefined` в собственный `null`. Для Lynx это отрицательный пример, поскольку теряется поведение JS API.

**Для Lynx:** большинство типов должно передаваться напрямую, но для несовпадающих представлений нужны явные адаптеры:

```lynx
val jsArray = values.toJsArray()
val localMap = jsMap.toLynxMap()
```

Компилятор должен различать zero-cost view, копирование и создание обёртки.

## 6. Elm — проверка данных и сильные границы

Elm не разрешает произвольно вызывать любую JS-функцию. Основные механизмы interop — flags, ports и custom elements. Через ports передаются ограниченные значения и сообщения ([Elm Ports](https://guide.elm-lang.org/interop/ports.html)).

Главная идея для Lynx — **декодеры**. Внешние данные проверяются до передачи в типизированную программу:

```elm
personDecoder =
  map2 Person
    (field "name" string)
    (field "age" int)
```

Так ошибка обнаруживается на границе, а не несколько вызовов спустя ([Elm JSON](https://guide.elm-lang.org/effects/json.html)).

**Для Lynx:** реализовать `@Checked external` через декодеры, автоматически создаваемые из типов:

```lynx
@Checked
@JsImport(module = "client", name = "getUser")
external fun getUser(id: String): Promise<User | Null, Nothing>
```

Проверка должна сообщать точный путь:

```text
client.getUser(): result.profile.age:
expected Number, received String
```

Ports имеет смысл предложить как отдельный высокоуровневый механизм для plugin/worker/embedding, но обычные библиотеки должны подключаться напрямую.

## 7. PureScript и ClojureScript — отдельные идеи

Из **PureScript** можно рассмотреть:

- явное отделение чистых вычислений и `Effect`;
- row types для структурных JS-объектов;
- строгие FFI-декларации;
- типизированные суммы для domain-ошибок.

Полностью переносить его effect system в Lynx не обязательно: уже предложенный `throws` решает более узкую задачу и проще для JS-разработчиков.

Из **ClojureScript** полезны:

- runtime schema/spec-проверки на границе;
- явные externs для имён, которые нельзя переименовывать;
- понятное разделение данных и поведения;
- аккуратная работа со стабильными JS property names.

Для Lynx это поддерживает идею декодеров и запрета неявного переименования external-полей.

## Рекомендуемый набор для Lynx

Наиболее согласованная комбинация выглядит так:

1. **Из TypeScript:** `T | Null | Undefined`, `Unknown`, flow-сужение и structural external records.
2. **Из Scala.js:** named/default/namespace imports, typed dynamic import, `ThisFunction`, symbol keys.
3. **Из ReScript:** компактные zero-cost атрибуты и читаемый сгенерированный JavaScript.
4. **Из Fable:** StringEnum, POJO и проверка runtime-различимости erased unions.
5. **Из Dart:** ограничения external-сигнатур и явные преобразования несовместимых представлений.
6. **Из Elm:** декодеры и диагностика ошибок на внешней границе.
7. **Из Kotlin/JS:** генерация `.d.ts` для экспортируемого Lynx API.

В результате Lynx может оставаться близким к JavaScript по представлению значений, но иметь более строгие правила, чем TypeScript, и меньше скрытых преобразований, чем Kotlin/JS или Dart.


В принятое ядро дополнительно входят `Unit`, `Nothing`, type-псевдонимы,
`ReadonlyArray<out T>` и `Promise<T, E>`: они связывают перечисленные выше идеи
в единую систему типов.
