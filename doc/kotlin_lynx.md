# Проблемы Kotlin/JS и рекомендации для Lynx

> **Статус:** рекомендации учтены в целевой модели `README.md`; документ сохраняет
> сравнительный анализ исходной платформы.

Главное отличие Kotlin/JS от Haxe — более развитые экспорт, TypeScript-декларации и отображение типов. Но за счёт этого сильнее проявляется другая проблема: **сложность преобразования между двумя разными моделями типов и выполнения**.

## 1. `external` и приведения типов не проверяют JavaScript-данные

Как и Haxe, Kotlin доверяет external-декларации. Более того, приведение к external interface **всегда завершается успешно** и производит только предупреждение компилятора:

```kotlin
external interface RequestOptions {
  var timeout: Int
}

val options = externalValue as RequestOptions
// Unchecked cast to external interface
```

External interfaces нельзя использовать в `is`, передавать как reified-тип или получать через `I::class` ([Use JavaScript code from Kotlin](https://kotlinlang.org/docs/js-interop.html)).

**Что учесть в Lynx:**

- external record или contract должен быть compile-time описанием формы, а не runtime-гарантией;
- `@Checked external` должен выполнять настоящую проверку полей;
- `as ExternalType` нельзя делать незаметно успешным;
- для неизвестных данных использовать `Unknown` и явные проверки;
- запретить `is ExternalRecord`, если тип не имеет runtime-метки.

## 2. Nullable-тип объединяет `null` и `undefined`

При экспорте Kotlin-тип `Type?` отображается в JavaScript как:

```text
Type, null или undefined
```

Это указано в официальной таблице соответствия типов ([Use Kotlin code from JavaScript](https://kotlinlang.org/docs/js-to-kotlin-interop.html)).

Следовательно, nullable-тип не различает два состояния, которые для JS-библиотеки могут быть разными:

```js
findUser(); // undefined — пользователь не найден
getUser();  // null — пользователь явно отсутствует в данных
```

**Что учесть в Lynx:**

```lynx
User | Null
User | Undefined
User | Null | Undefined
```

Не следует отображать все три типа в один `User?`. Иначе на границе снова потребуется `Any` и ручные platform-specific проверки.

## 3. Options-объекты требуют отдельного механизма

External interfaces удобны для описания формы объекта, но обычный безопасный литерал такого объекта не предоставляется автоматически. Kotlin предлагает отдельный compiler plugin `js-plain-objects` с `@JsPlainObject` ([JS plain objects](https://kotlinlang.org/docs/js-plain-objects.html)).

Это решает задачу, но показывает проблему: для обычного JS options-объекта нужна дополнительная инфраструктура.

**Что учесть в Lynx:**

Создание plain object должно быть встроенной операцией:

```lynx
external record RequestOptions {
  method: String = "GET"
  timeout?: Number
  signal: AbortSignal | Null
}

val options = RequestOptions {
  signal: null
}
```

При этом желательно различать:

- `timeout?: Number` — ключ можно опустить;
- `timeout: Number | Undefined` — ключ обязателен;
- `timeout: Number | Null` — допускается `null`, но не `undefined`.

## 4. Публичный JS API зависит от экспорта и искажения имён

Kotlin может добавлять хешированные суффиксы к именам перегруженных функций:

```text
hello_61zpoe$
```

Для стабильного имени требуется `@JsName`. Экспорт выполняется через `@JsExport`, а статические члены и интерфейсы могут требовать дополнительных аннотаций.

**Что учесть в Lynx:**

- публичный JS API должен создаваться только через явный `@JsExport`;
- экспортируемое имя не должно зависеть от внутреннего mangling;
- перегрузки должны получать явные внешние имена;
- внутренние имена компилятора не должны попадать в стабильный контракт библиотеки.

Полезное решение Kotlin стоит перенять: **генерацию `.d.ts` для экспортируемого API**. Lynx может генерировать TypeScript-декларации одновременно с ES modules.

## 5. Форма модуля влияет на способ обращения к API

В Kotlin/JS структура пакетов сохраняется в CommonJS, Plain и UMD, но не в ESM. Поэтому один Kotlin API может вызываться по-разному в зависимости от module kind:

```js
myModule.my.package.foo()
```

или:

```js
import { foo } from "myModule";
```

**Что учесть в Lynx:**

- сделать ES modules основным и стабильным представлением;
- не менять путь экспорта при смене внутреннего пакета без явного указания;
- разделить `@JsExport`, `@JsImport`, default export и namespace export;
- CommonJS и global script поддерживать как явные режимы совместимости;
- dynamic import должен сохранять тип модуля.

## 6. Коллекции имеют разные runtime-представления

В Kotlin/JS отображение коллекций неоднородно:

| Kotlin | JavaScript |
|---|---|
| `Array<T>` | `Array` |
| `IntArray` | `Int32Array` |
| `List` | `KtList` |
| `Map` | `KtMap` |
| `Set` | `KtSet` |

Для получения обычных JavaScript Array, Map и Set предоставляются view-функции вроде `asJsReadonlyArrayView` и `asJsMapView`.

Это создаёт вопросы:

- является ли значение оригиналом, копией или view;
- видны ли изменения в обе стороны;
- кто владеет коллекцией;
- сохраняется ли сложность операций;
- можно ли использовать значение с обычной JS-библиотекой.

**Что учесть в Lynx:**

- `Array<T>` должен всегда оставаться обычным JavaScript Array;
- `Map` и `Set`, если появятся, должны иметь однозначное JS-представление;
- TypedArray следует моделировать отдельными external-типами;
- копирование и view должны быть разными явными операциями;
- нельзя незаметно преобразовывать коллекции на каждом вызове.

## 7. Несколько числовых типов стираются в один `Number`

Kotlin `Byte`, `Short`, `Int`, `Float` и `Double` представляются JavaScript `Number`. В runtime компилятор не может различить эти типы.

Из-за этого возможны неожиданные приведения:

```kotlin
val value: Any = 23
println(value as Float) // работает в Kotlin/JS
```

Также различается смысл `===` между платформами: для строк Kotlin/JS использует JavaScript strict equality, поэтому строки с одинаковым содержимым могут быть референциально равны в JS, но не на других платформах.

**Что учесть в Lynx:**

Текущий единый `Number` избегает проблемы различения нескольких Kotlin-типов. Но необходимо явно определить:

- поддержку `NaN` и `Infinity`;
- поведение при переполнении;
- safe integer range;
- проверку внешних чисел в `@Checked`;
- преобразования, если позже появятся `Int`, `Float` или `BigInt`.

Нельзя добавлять несколько числовых типов с одинаковым runtime-представлением и одновременно обещать надёжные runtime-проверки между ними.

## 8. Отдельная async-модель усложняет Promise interop

Kotlin `suspend` и JavaScript Promise — разные абстракции. Для экспорта suspending lambdas как async-функций требуется отдельный compiler option.

В документации также описан случай, когда объект реализует `suspend () -> Unit`: прямой вызов работает, а после upcast к функциональному типу JavaScript пытается вызвать объект как обычную функцию и получает `TypeError`.

**Что учесть в Lynx:**

- `async fun` должен непосредственно соответствовать JavaScript async function;
- результат должен быть обычным JavaScript Promise с внутренним типом `Promise<T, E>`;
- `await` должен использовать нативную Promise-семантику;
- не требуется отдельная корутинная модель для JS target;
- async callback должен объявляться как `async`-функция или функция, возвращающая Promise;
- rejection должен сохранять исходную ошибку без промежуточной нетипизированной обёртки.

## 9. `Throwable` → `Error` не описывает все JS-исключения

В таблице экспорта Kotlin `Throwable` соответствует JavaScript `Error`. Но JavaScript разрешает:

```js
throw "failure";
throw null;
throw undefined;
throw {code: 42};
```

Promise rejection также может содержать любое значение. Поэтому одного отображения `Throwable` → `Error` недостаточно для точного interop.

**Что учесть в Lynx:**

Предложенная модель `Error`/`Fault` подходит лучше:

- нативные `TypeError`, `ReferenceError` и другие ошибки сохраняют тип;
- произвольные значения становятся `UnknownThrownValue`;
- исходное значение доступно через `cause`;
- stack trace сохраняется;
- Promise rejection использует тот же канал `Fault`;
- повторная обёртка запрещена.

## 10. JS default-параметры требуют особой обработки

Kotlin использует `definedExternally`, чтобы значение по умолчанию вычисляла сама JavaScript-функция:

```kotlin
external fun connect(
  url: String,
  mode: String = definedExternally
)
```

Это важно, поскольку JavaScript default активируется при `undefined`, но не при `null`.

**Что учесть в Lynx:**

- external default не должен вычисляться на стороне Lynx, если его уже содержит JS-функция;
- пропущенный аргумент должен превращаться в `undefined` или сокращать арность вызова;
- `null` нельзя подставлять вместо пропущенного аргумента;
- trailing optional-аргументы следует опускать в сгенерированном вызове;
- named arguments Lynx не должны менять порядок вычисления external-аргументов незаметно для программиста.

## Приоритеты для Lynx

В первую очередь стоит принять следующие решения:

1. Единое нативное представление `Array<T>`, `Promise<T, E>` и plain object.
2. Раздельные типы `T | Null` и `T | Undefined`.
3. Встроенные typed external records без отдельного плагина.
4. Явный `@Checked external` для недоверенных данных.
5. Стабильные `@JsExport` и автоматическая генерация `.d.ts`.
6. Нативный `async`/`await` без дополнительной асинхронной абстракции.
7. Сохранение произвольных JS-исключений через `Fault` и `cause`.
8. Чёткая документация runtime-ограничений: стирание generic-типов, отсутствие `is` для external records и отсутствие полноценной reflection для erased-типов.

Kotlin/JS подтверждает полезность генерации TypeScript-деклараций и типизированных plain objects, но также показывает, что чем больше незаметных преобразований выполняет компилятор, тем сложнее программисту предсказать поведение JS-границы.
