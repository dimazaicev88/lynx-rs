# Стандартная библиотека Lynx: Web API

> **Статус:** целевой дизайн стандартной библиотеки, не описание уже реализованной
> функциональности. Используются union-типы, `Unit`, `Promise<T, E>`, structural
> `external record`, optional external-параметры и `@Checked external`.
> Реализация выполняется по этапам из `roadmap.md`.

## 1. Цели

Первая версия стандартной библиотеки должна:

- давать типизированный доступ к браузерным и другим стандартным Web API;
- использовать обычные модули и явные импорты Lynx;
- описывать JavaScript-объекты через контракты, а не создавать для них Lynx-классы;
- сохранять проверку типов, nullable-значений и проверяемых ошибок;
- не требовать сторонних зависимостей;
- загружать только действительно используемые bindings;
- оставлять возможность постепенно расширять API без изменения пользовательского кода.

Не предполагается автоматическое описание всех Web API. Сначала выбирается небольшой
стабильный набор: Fetch, URL, AbortController, события, DOM, таймеры, текст и бинарные
данные.

## 2. Основное решение

```text
Пользовательский код Lynx
  → типизированные external-контракты и функции
  → небольшие JavaScript-адаптеры
  → настоящие Web API
```

### 2.1. External-контракты

Обычный `contract` в Lynx стирается и описывает только поведение Lynx-типов. Поэтому для
JavaScript-объектов нужен отдельный режим:

```lynx
@JsBuiltin("Response")
external contract Response {
    ok: Boolean
    status: Number
    statusText: String
    url: String

    fun text(): Promise<String, JsError>
    fun json(): Promise<Unknown, JsError>
    fun clone(): Response
}
```

`external contract`:

- не генерирует Lynx/JavaScript-класс;
- описывает объект, созданный JavaScript или адаптером;
- разрешает только абстрактные свойства и методы;
- проверяет вызовы обычными правилами Lynx;
- может наследовать другой external-контракт;
- не разрешает произвольное присваивание Lynx-объекта без явной реализации контракта.

Конструкторы не добавляются в контракты. Создание объектов описывается внешними
функциями:

```lynx
@JsBuiltin("Request")
@JsConstructor
external fun newRequest(
    input: String,
    init?: RequestInit
): Request throws { JsError }
```

Это рекомендуемый способ описания конструкторов. Аннотация `@JsConstructor`
указывает компилятору создать объект через `new`, а `@JsBuiltin` задаёт имя
JavaScript-конструктора.

Перегрузки описываются отдельными Lynx-функциями с разными именами:

```lynx
@JsBuiltin("Date")
@JsConstructor
external fun newDate(): Date

@JsBuiltin("Date")
@JsConstructor
external fun newDateFromNumber(value: Number): Date

@JsBuiltin("Date")
@JsConstructor
external fun newDateFromString(value: String): Date
```

Все три функции генерируют вызов `new Date(...)` с соответствующими аргументами.
`@JsName` для этого не требуется. Необязательные аргументы представляются через
`param?: T`. Если JavaScript допускает также `null`, используется `param?: T | Null`.

Вызов конструктора без `new` и его статические свойства и методы описываются
отдельными external-объявлениями. Этот подход одинаково подходит для конструкторов
и фабричных функций и не смешивает тип экземпляра с типом объекта-конструктора.

### 2.2. External-функции и значения

```lynx
@JsBuiltin("fetch")
external fun fetch(
    input: String,
    init?: RequestInit
): Promise<Response, JsError>

@JsBuiltin("document")
external val document: Document
```

`external fun` не имеет тела. Его сигнатура используется Checker, а Generator создаёт
вызов или обращение к адаптеру. `external val` описывает глобальное значение, а не
функцию-фабрику.

### 2.3. Небольшие адаптеры

Адаптер нужен, чтобы:

- развести перегрузки и варианты сигнатур;
- преобразовать JS-исключения в проверяемые ошибки Lynx;
- сохранить различие между `undefined`, `null` и присутствующим значением;
- преобразовать `NodeList`, итераторы и другие коллекции в выбранное представление;
- предоставить типизированные операции вместо динамических свойств;
- обработать различия между окружениями, поддерживающими один и тот же стандарт.

Адаптеры являются реализацией стандартной библиотеки, а не частью пользовательского
кода. Предпочтительный ES-импорт выглядит так:

```js
import { fetch as $std_fetch } from "std/web/fetch.js";
```

Для тривиальных методов допускается прямой вызов без адаптера. Не следует создавать
адаптер только ради ещё одного уровня косвенности.

## 3. Необходимые возможности компилятора

### 3.1. Разрешение external-объявлений

Compiler-pass `JsInterop` должен:

1. зарегистрировать external-объявления и их типы;
2. проверить допустимость сигнатур;
3. связать объявление с глобальным именем или адаптером;
4. добавить runtime-ссылку только при фактическом использовании;
5. сгенерировать вызов и необходимый ES-импорт.

`@JsBuiltin("fetch")`, `@JsConstructor`, `@JsName("delete")` и другие подобные схемы должны
использовать уже существующий механизм compile-time metadata. Сами аннотации в итоговый
JavaScript не попадают.

### 3.2. Plain JavaScript-объекты

Обычный `class` всегда генерирует JavaScript-класс, поэтому для `RequestInit` и
других JS-словарей используется structural `external record`:

```lynx
external record RequestInit {
    method: String = "GET"
    headers?: Headers
    body?: String
    signal?: AbortSignal
}
```

Литерал такого типа создаёт обычный объект:

```lynx
val init = RequestInit { method: "POST", body: "data" }
```

```js
const init = { method: "POST", body: "data" };
```

Пропущенное optional-поле `field?: T` не включает свойство в объект. Явный
JavaScript `null` выражается полем `field: T | Null`; обязательное поле, допускающее
`undefined`, имеет тип `field: T | Undefined`. Присваивание `undefined` сохраняет
ключ, а `delete object.field` удаляет изменяемое optional-поле. Наличие ключа
проверяется через `"field" in object`.

`external record` не может иметь `init`, методы или наследование классов. Компилятор
проверяет тип каждого поля и структурную совместимость. `is ExternalRecord` запрещено;
для runtime-проверки используется `@Checked external` или явный декодер.

### 3.3. Отсутствующие значения в external-объявлениях

`null` и `undefined` являются непосредственными значениями Lynx:

```lynx
String | Null
String | Undefined
String | Null | Undefined
```

Они передаются на любой глубине external-типа без преобразования: в параметрах,
результатах, полях, массивах, callbacks и Promise. Optional-аргумент описывается так же,
как в обычной функции:

```lynx
external fun fetch(input: String, init?: RequestInit): Promise<Response, JsError>

fetch("https://example.com")
fetch("https://example.com", undefined)
fetch("https://example.com", RequestInit { method: "POST" })
```

Пропущенный хвостовой аргумент сокращает арность JS-вызова. Явный `undefined`
передаётся как значение. `undefined` сам по себе не является ошибкой и не требует
`throws`. Проверяемые ошибки объявляются для ожидаемых исключений JavaScript и Promise
rejection, например недопустимого сочетания параметров конструктора `Request`.

### 3.4. Promise и async/await

`Promise<T, E = Nothing>` является встроенным external-контрактом:

```lynx
external contract Promise<T, E = Nothing> {}
```

Параметр `E` описывает ожидаемую ошибку rejection и сохраняется при передаче Promise
как значения. Системный `Fault` возможен независимо от него. Низкоуровневые `then` и
`catch` в первой версии безопасного API не требуются. Используется compiler-intrinsic
`await` и префиксный `try`:

```lynx
async fun load(): String throws { JsError } {
    val response = try await fetch("https://example.com")
    return try await response.text()
}

val loader: () -> Promise<String, JsError> = load
```

Правила:

- `await Promise<T, E>` возвращает `T` и добавляет `E` к проверяемым ошибкам контекста;
- rejected Promise преобразуется в указанную проверяемую ошибку либо сохраняет `Fault`;
- `try await` распространяет пользовательскую ошибку по обычным правилам Lynx;
- `async fun` с результатом `T` и `throws { E }` возвращает `Promise<T, E>`;
- в `.d.ts` параметр `E` стирается;
- `async`/`await` не реализуются как обычные функции стандартной библиотеки.

До появления async/await первый этап библиотеки ограничивается синхронными API.

## 4. Соответствие типов

| JavaScript | Lynx | Правило |
|---|---|---|
| `number` | `Number` | Integer-ограничения указываются в документации функции |
| `string` | `String` | UTF-16, как в JavaScript |
| `boolean` | `Boolean` | Без неявных преобразований |
| `null` | `T \| Null` | Непосредственное значение `null` |
| `undefined` | `T \| Undefined` | Непосредственное значение `undefined` |
| `null` или `undefined` | `T \| Null \| Undefined` | Сохраняются все три состояния |
| optional argument | `param?: T` | Аргумент можно опустить; внутри `T \| Undefined` |
| `Array<T>` | `Array<T>` | Изменяемый JS-массив; копирование указывается отдельно |
| read-only Array | `ReadonlyArray<out T>` | Ковариантное чтение без записи |
| plain object | `external record` | Структурный стираемый тип, не Lynx-класс |
| object with methods | `external contract` | Без генерации класса |
| `ArrayBuffer` | `ArrayBuffer` | Отдельный external-контракт |
| `Uint8Array` | `Uint8Array` | Не `Array<Number>` |
| `Promise<T>` | `Promise<T, E>` | `await` сохраняет тип ошибки `E` |
| функция без результата | `() -> Unit` | JavaScript `undefined`; `.d.ts` использует `void` |
| arbitrary value | `Unknown` | Требует сужения перед использованием |
| dynamic escape hatch | `Any` | Только когда статическое описание невозможно |

### 4.1. Перегрузки Web API

Перегрузки разводятся по именам, сохраняя точные типы параметров:

```text
fetch(string, init)       → fetch(input, init)
fetch(Request)            → fetchRequest(request)
Headers.delete(name)      → headers.remove(name)
URLSearchParams.delete    → searchParams.remove(name)
```

Для действительно динамических значений, например `response.json()`, используется
`Unknown`.

### 4.2. Коллекции и итераторы

`Array<T>` не должен скрывать изменение сложности или live-семантику:

- HTTP headers преобразуются в снимок `Array<HeaderEntry>`;
- `querySelectorAll` возвращает снимок `Array<Element>`, а не живой `NodeList`;
- потоки и асинхронные итераторы не превращаются в массивы автоматически;
- `Uint8Array` не представляется как `Array<Number>`.

## 5. Ошибки

### 5.1. Базовая ошибка JavaScript

```lynx
record JsErrorInfo {
    name: String
    message: String
    stack: String | Undefined
    cause: Unknown
}

error JsError {
    Exception(JsErrorInfo),
}
```

External-функция с `throws` или `Promise<T, E>` обязана иметь зарегистрированный
преобразователь ожидаемых ошибок. Произвольные системные исключения остаются `Fault`
и сохраняют исходное `cause`. Нельзя неявно превращать все исключения в `Unknown`,
`Any` или предметную `JsError`.

`@Checked external` отвечает за проверку значений, а `@MapErrors` — за преобразование
ошибок. Это независимые аннотации.

### 5.2. Ошибки Promise

`await` переводит rejection в `E` из `Promise<T, E>` либо в системный `Fault`.
Преобразование не должно терять исходное значение `cause` и не должно повторно
оборачивать уже нормализованную ошибку.

### 5.3. HTTP-статусы

HTTP 404 и 500 не являются исключениями Fetch. Проверка `response.ok` или
`response.status` остаётся явной задачей пользователя.

## 6. Структура модулей

```text
std/
  core/
    Errors.lynx
    Types.lynx
    Promise.lynx
    Bytes.lynx
    Text.lynx
  web/
    Fetch.lynx
    Url.lynx
    Abort.lynx
    Events.lynx
    Dom.lynx
    Timers.lynx
    Streams.lynx
```

Примеры импортов:

```lynx
import std.web.{fetch, RequestInit}
import std.web.url.{newUrl, URLSearchParams}
import std.web.dom.document
import std.web.timers.{setTimeout, clearTimeout}
```

Пространство `std` резервируется за стандартной библиотекой. Никакие API не добавляются
в глобальную область Lynx автоматически.

## 7. Базовые контракты

### 7.1. Бинарные данные

```lynx
external contract ArrayBuffer {
    byteLength: Number
    fun slice(start: Number, end?: Number): ArrayBuffer
}

external contract Uint8Array {
    buffer: ArrayBuffer
    byteLength: Number
    byteOffset: Number
    length: Number

    fun getAt(index: Number): Number | Undefined
    fun setAt(index: Number, value: Number)
    fun subarray(start: Number, end?: Number): Uint8Array
}

external fun newUint8Array(length: Number): Uint8Array throws { JsError }
external fun uint8ArrayFrom(values: Number...): Uint8Array
```

Методы `getAt`/`setAt` используются вместо перегрузки оператора индексирования для
external-контрактов. Выход за границы возвращает `undefined`.

### 7.2. Текст

```lynx
external contract TextEncoder {
    fun encode(value: String): Uint8Array
}

external contract TextDecoder {
    fun decode(value: Uint8Array): String
}

external fun newTextEncoder(): TextEncoder
external fun newTextDecoder(encoding?: String): TextDecoder throws { JsError }
```

## 8. Fetch API

### 8.1. Headers

```lynx
external contract Headers {
    fun append(name: String, value: String): Unit
    fun get(name: String): String | Null
    fun has(name: String): Boolean
    fun set(name: String, value: String): Unit
    @JsName("delete")
    fun remove(name: String): Unit
    fun entries(): Array<HeaderEntry>
}

external record HeaderEntry {
    name: String
    value: String
}

external fun newHeaders(): Headers
```

`Headers.entries()` возвращает новый массив пар. Динамический JavaScript-итератор не
просачивается в Lynx.

### 8.2. Request и Response

```lynx
external record RequestInit {
    method: String = "GET"
    headers?: Headers
    body?: String
    signal?: AbortSignal
}

external contract Request {
    method: String
    url: String
    headers: Headers
    bodyUsed: Boolean

    fun clone(): Request
    fun text(): Promise<String, JsError>
    fun json(): Promise<Unknown, JsError>
    fun arrayBuffer(): Promise<ArrayBuffer, JsError>
    fun bytes(): Promise<Uint8Array, JsError>
}

external contract Response {
    ok: Boolean
    status: Number
    statusText: String
    url: String
    headers: Headers
    bodyUsed: Boolean

    fun clone(): Response
    fun text(): Promise<String, JsError>
    fun json(): Promise<Unknown, JsError>
    fun arrayBuffer(): Promise<ArrayBuffer, JsError>
    fun bytes(): Promise<Uint8Array, JsError>
}
```

`text`, `json`, `arrayBuffer` и `bytes` не выполняются повторно для уже consumed body:
ошибка JavaScript преобразуется через стандартный механизм Promise rejection.

### 8.3. fetch

```lynx
external fun fetch(
    input: String,
    init?: RequestInit
): Promise<Response, JsError>

external fun fetchRequest(
    request: Request
): Promise<Response, JsError>
```

Пример:

```lynx
async fun loadText(url: String): String throws { JsError } {
    val response = try await fetch(url)
    if !response.ok {
        return "HTTP " + toString(response.status)
    }
    return try await response.text()
}
```

В первой версии тело запроса ограничено `String`. `Uint8Array`, `FormData`, `Blob` и
streaming-body добавляются отдельными типизированными операциями, а не через `Any`.

## 9. URL API

```lynx
external contract URLSearchParams {
    fun append(name: String, value: String): Unit
    fun get(name: String): String | Null
    fun getAll(name: String): Array<String>
    fun has(name: String): Boolean
    fun set(name: String, value: String): Unit
    @JsName("delete")
    fun remove(name: String): Unit
    fun toString(): String
}

external contract URL {
    href: String
    protocol: String
    host: String
    pathname: String
    search: String
    hash: String
    searchParams: URLSearchParams

    fun toString(): String
}

external fun newUrl(value: String, base?: String): URL throws { JsError }
external fun newUrlSearchParams(value?: String): URLSearchParams
```

В первой версии свойства read-only. Изменение URL добавляется после отдельной фиксации
правил external-mutability.

## 10. AbortController

```lynx
external contract AbortSignal : EventTarget {
    aborted: Boolean
    reason: Unknown
    fun throwIfAborted() throws { JsError }
}

external contract AbortController {
    signal: AbortSignal
    fun abort(reason?: Unknown): Unit
}

external fun newAbortController(): AbortController
```

`reason` остаётся `Unknown`, потому что Web API разрешает произвольное значение. Для
стандартного случая адаптер использует `AbortError`, доступный через `JsErrorInfo`.

## 11. События

```lynx
external contract Event {
    type: String
    target: EventTarget | Null
    defaultPrevented: Boolean

    fun preventDefault(): Unit
    fun stopPropagation(): Unit
}

external contract EventTarget {
    fun addEventListener(kind: String, listener: (Event) -> Unit): Unit
    fun removeEventListener(kind: String, listener: (Event) -> Unit): Unit
    fun dispatchEvent(event: Event): Boolean
}
```

`removeEventListener` требует той же функции-ссылки, как и Web API. Специализированные
события добавляются отдельными контрактами:

```lynx
external contract MouseEvent : Event {
    clientX: Number
    clientY: Number
    button: Number
}

external contract KeyboardEvent : Event {
    key: String
    code: String
    repeat: Boolean
}
```

Строка имени события в первой версии не проверяется компилятором. Типизация аргументов
конкретных событий не должна приводить к автоматическому небезопасному downcast.

## 12. DOM

### 12.1. Базовые типы

```lynx
external contract Node : EventTarget {
    nodeName: String
    textContent: String | Null
    parentNode: Node | Null

    fun appendChild(child: Node): Node
    fun removeChild(child: Node): Node throws { JsError }
}

external contract Element : Node {
    tagName: String
    id: String
    className: String

    fun getAttribute(name: String): String | Null
    fun setAttribute(name: String, value: String) throws { JsError }
    fun removeAttribute(name: String): Unit
    fun querySelector(selector: String): Element | Null
    fun querySelectorAll(selector: String): Array<Element>
}

external contract HTMLElement : Element {
    innerText: String
    hidden: Boolean
}
```

### 12.2. Document

```lynx
external contract Document : Node {
    title: String
    documentElement: HTMLElement
    body: HTMLElement | Null

    fun getElementById(id: String): HTMLElement | Null
    fun createElement(tagName: String): HTMLElement throws { JsError }
    fun querySelector(selector: String): Element | Null
    fun querySelectorAll(selector: String): Array<Element>
}

@JsBuiltin("document")
external val document: Document
```

`querySelectorAll` возвращает снимок `Array<Element>`, а не живой `NodeList`.

### 12.3. Конкретные HTML-элементы

```lynx
external contract HTMLInputElement : HTMLElement {
    value: String
    checked: Boolean
    disabled: Boolean
}

external contract HTMLButtonElement : HTMLElement {
    disabled: Boolean
}
```

Внешний downcast не выполняется автоматически. Typed-фабрики вроде
`document.createInput()` могут быть добавлены адаптером позже. Проверка `is` для
external-контрактов не вводится: runtime-проверка должна иметь явно описанное правило.

## 13. Таймеры

```lynx
external fun setTimeout(callback: () -> Unit, delayMs: Number): Number
external fun clearTimeout(id: Number): Unit
external fun setInterval(callback: () -> Unit, delayMs: Number): Number
external fun clearInterval(id: Number): Unit
```

Идентификаторы таймеров имеют тип `Number`, как в браузерном Web API. Время указывается в
миллисекундах, что отражено именем `delayMs`.

## 14. Web Streams

Этот раздел входит в более поздний этап и не блокирует базовый Fetch API.

```lynx
external record StreamChunk {
    done: Boolean
    value: Uint8Array | Undefined = undefined
}

external contract ReadableStreamDefaultReader {
    fun read(): Promise<StreamChunk, JsError>
    fun cancel(reason?: Unknown): Promise<Unit, JsError>
    fun releaseLock(): Unit
}

external contract ReadableStream {
    locked: Boolean
    fun getReader(): ReadableStreamDefaultReader
    fun cancel(reason?: Unknown): Promise<Unit, JsError>
    fun pipeTo(destination: WritableStream): Promise<Unit, JsError>
}

external contract WritableStreamDefaultWriter {
    fun write(chunk: Uint8Array): Promise<Unit, JsError>
    fun close(): Promise<Unit, JsError>
    fun abort(reason?: Unknown): Promise<Unit, JsError>
    fun releaseLock(): Unit
}

external contract WritableStream {
    locked: Boolean
    fun getWriter(): WritableStreamDefaultWriter
}
```

`StreamChunk` создаётся адаптером из результата `reader.read()`. Потоки не преобразуются
в массив автоматически: это скрыло бы buffering, backpressure и стоимость материализации.

## 15. Генерация JavaScript

Пример Lynx:

```lynx
import std.web.fetch

async fun load(url: String): String throws { JsError } {
    val response = try await fetch(url)
    return try await response.text()
}
```

Упрощённый результат:

```js
import { fetch as $std_fetch } from "std/web/fetch.js";

async function load(url) {
    const response = await $std_fetch(url);
    return await response.text();
}
```

Адаптер:

```js
export async function fetch(input, init) {
    try {
        return await globalThis.fetch(input, init);
    } catch (cause) {
        throw wrapJsError(cause);
    }
}
```

`wrapJsError` и представление `JsError` создаются общим runtime слоем `std`, а не
копируются в каждый адаптер. Compile-time аннотации в вывод не попадают. Неиспользуемые
bindings не включаются.

## 16. Совместимость

Базовая цель — актуальные evergreen-браузеры. Отдельные модули могут также работать в
других окружениях, если те реализуют соответствующий стандартный API:

- `std.core` не зависит от DOM;
- `std.web.fetch`, `url`, `abort` и `streams` не требуют `document`;
- `std.web.dom` требует настоящий DOM, а не только наличие JavaScript;
- отсутствие API не должно маскироваться динамическим fallback с другой семантикой.

На первом этапе совместимость определяется импортируемым модулем. Позднее можно добавить
цель компиляции `web` или `neutral` и проверять недоступные API во время компиляции.

## 17. Тестирование

### Compile-time

- external-сигнатуры и наследование контрактов;
- запрет тел у external-объявлений;
- проверка допустимых external-типов;
- `null`/`undefined`, defaults и optional-поля;
- отсутствие классов для external-контрактов;
- structural plain objects для `external record`;
- отсутствие неиспользуемых bindings;
- ошибки для недоступных API.

### Browser runtime

- Fetch через локальный тестовый сервер без обращений к внешней сети;
- URL и AbortController;
- реальные DOM-операции и события;
- таймеры;
- текст и бинарные данные;
- потоки, cancellation и backpressure;
- отдельный browser smoke-test в CI без обязательной зависимости локальной сборки от
  установленного браузера.

## 18. Этапы внедрения

### Этап 1. Минимальный interop

- `external contract`, `external fun`, `external val`;
- `@JsBuiltin`, `@JsName`, `@JsConstructor`;
- runtime-ссылки и ES-импорты;
- базовые ошибки JavaScript и `Fault`;
- `null`, `undefined`, union-типы и optional external-параметры;
- structural `external record` и `@Checked external`;
- `ArrayBuffer`, `Uint8Array`, TextEncoder/TextDecoder;
- URL и синхронная база DOM.

### Этап 2. Async и Fetch

- `Promise<T, E>`, `async`/`await` и префиксный `try`;
- optional-поля `field?: T` для JS-словарей;
- преобразование rejection в проверяемые ошибки;
- Headers, Request, Response и fetch;
- AbortController;
- локальные runtime-тесты без внешней сети.

### Этап 3. DOM и события

- Event/EventTarget;
- специализированные события;
- Document, Node, Element, HTMLElement;
- типы основных HTML-элементов;
- browser test runner.

### Этап 4. Потоки и расширенные тела

- ReadableStream/WritableStream;
- бинарные и streaming-тела;
- Blob, FormData и дополнительные коллекции;
- итераторы без автоматической материализации в массив.

## 19. Что сознательно не входит в первую версию

- автоматическая генерация bindings из TypeScript `.d.ts`;
- все перегрузки и все свойства Web API;
- произвольный JavaScript `eval` или динамический доступ к любому свойству;
- скрытый `Any` вместо точных сигнатур;
- автоматическое преобразование всех JS-исключений в один неинформативный тип;
- единый глобальный объект `js` с непроверяемыми вызовами;
- неявные полифиллы с отличающейся семантикой;
- наследование metadata или reflection для external-объектов;
- автоматическая сериализация любых Lynx-классов в plain objects.

Главный критерий расширения — не количество описанных API, а сохранение понятной
семантики, статической типизации, явных ошибок и минимального размера runtime-адаптеров.
