# Проблемы Haxe JS и рекомендации для Lynx

> **Статус:** рекомендации учтены в целевой модели `README.md`; документ сохраняет
> сравнительный анализ исходной платформы.

Основные проблемы Haxe JS связаны не с генерацией JavaScript, а с **границей между статической типизацией Haxe и динамическим JavaScript**. Для Lynx важно не повторить следующие компромиссы.

## 1. Extern-декларации не проверяют реальный API

Haxe доверяет объявлению:

```haxe
@:jsRequire("client")
extern class Client {
  public static function getName():String;
}
```

Если библиотека вернёт `undefined`, `null` или объект, компилятор не добавит проверку. Externs берут из Haxelib или пишут вручную, поэтому они могут не соответствовать установленной версии библиотеки ([Using external JavaScript libraries](https://haxe.org/manual/target-javascript-external-libraries.html)).

**Что учесть в Lynx:**

- обычный `external` оставить нулевым по стоимости для доверенных API;
- добавить `@Checked external` с проверкой результата, аргументов callback и вложенных полей;
- сообщать путь к ошибочному значению, например `response.user.name`;
- хранить имя модуля и внешней функции в диагностике;
- для непроверенных данных использовать `Unknown`, а не сразу конкретный тип.

## 2. `Dynamic` легко отключает типизацию целого участка программы

`js.Lib.require()` и `dynamicImport()` возвращают `Dynamic`. После этого компилятор не проверяет поля, вызовы и операторы:

```haxe
var library:Dynamic = js.Lib.require("library");
library.nonexistentMethod();
```

`EitherType<A, B>` также является abstract над `Dynamic` с неявными преобразованиями, а не проверяемым union-типом.

**Что учесть в Lynx:**

- неизвестный external-результат по умолчанию должен иметь тип `Unknown`;
- `Any` должен быть явным выбором динамического поведения;
- запретить неявное преобразование `Unknown` в конкретный тип;
- не вводить аналог `EitherType` с неявными unchecked-преобразованиями;
- typed import должен сохранять тип экспорта, без промежуточного `Any`.

## 3. `null`, `undefined` и отсутствие свойства не различаются типами

В Haxe основное отсутствующее значение — `null`. `js.Lib.undefined` имеет тип `Dynamic`, поэтому нельзя выразить:

```text
String | Undefined
String | Null | Undefined
```

Optional-поле и optional-аргумент также не дают полного типового различия между:

- отсутствующим аргументом;
- явным `undefined`;
- `null`;
- отсутствующим свойством;
- свойством со значением `undefined`.

Это критично для JS API, где эти состояния могут иметь разное поведение.

**Решение для Lynx:**

```lynx
String | Null
String | Undefined
String | Null | Undefined
```

И отдельно:

```lynx
param?: T        // можно опустить; внутри T | Undefined
param: T = value // значение по умолчанию
field?: T        // свойство может отсутствовать
field: T | Null  // свойство обязательно, но может быть null
```

Для присутствия свойства нужны `in` и `delete`.

## 4. Null safety включается отдельно и имеет пробелы

На JavaScript target базовые типы допускают `null` без `Null<T>`, если не включён `@:nullSafety`. Сама проверка имеет режимы `Off`, `Loose`, `Strict`, `StrictThreaded` ([Null Safety](https://haxe.org/manual/cr-null-safety.html)).

Кроме того, документация прямо указывает на небезопасную индексацию:

```haxe
var values:Array<String> = ["hello"];
var value:String = values[100]; // фактически null
```

То есть тип `String` не соответствует результату.

**Что учесть в Lynx:**

- non-null по умолчанию должен быть постоянным правилом, а не отдельным режимом;
- индексация массива должна возвращать `T | Undefined`;
- nullable-поля внешних объектов должны явно отражаться в типе;
- сужение должно учитывать возможные изменения полей, callbacks и external-вызовы;
- нельзя считать проверку изменяемого поля постоянной без дополнительных гарантий.

## 5. Подключение модулей неоднородно

В Haxe используются разные механизмы:

- `@:jsRequire` — генерирует CommonJS `require`;
- `@:native` — обращение к глобальному объекту;
- `js.Lib.require()` — динамический CommonJS с результатом `Dynamic`;
- `dynamicImport()` — динамический импорт с `Promise<Dynamic>`;
- `@:expose` — экспорт Haxe-кода в глобальную область или `exports`.

Это практично, но не даёт единой типизированной модели ES modules ([Loading extern classes using require](https://haxe.org/manual/target-javascript-require.html)).

**Что учесть в Lynx:**

В `@JsImport` следует явно различать:

```text
named export
default export
namespace import
CommonJS module.exports
global script
dynamic import
```

Например:

```lynx
@JsImport(module = "client", name = "Client")
external class Client

@JsDefaultImport(module = "client")
external class Client

@JsNamespaceImport(module = "client")
external val client: ClientModule
```

Dynamic import должен возвращать типизированный `Promise<Module, Nothing>`, а не всегда `Promise<Any>`. Системный `Fault` при отказе загрузки сохраняется отдельно.

## 6. Сложные JS API требуют множества специальных аннотаций

Для описания библиотек Haxe использует:

- `@:overload`;
- `@:selfCall`;
- `@:native`;
- optional-аргументы;
- `Rest<T>`;
- `EitherType`;
- structural typedef.

Это покрывает много случаев, но безопасность зависит от точности ручной декларации. Особенно сложны API, где результат зависит от типа аргумента или количества переданных параметров.

**Что учесть в Lynx:**

- overloads разрешить прежде всего в external-объявлениях;
- поддерживать optional/default/variadic без неявного `Any`;
- зависимость результата от аргументов выражать через generics и перегрузки;
- для options-объектов использовать структурную совместимость или отдельный external record;
- не пытаться автоматически угадывать перегрузку во время выполнения.

## 7. JavaScript может выбросить любое значение

Haxe тоже разрешает `throw` произвольных значений. Современные версии нормализуют исключения через `haxe.Exception`, а для исходного JS-исключения предусмотрен `js.Lib.getOriginalException()` ([try/catch](https://haxe.org/manual/expression-try-catch.html)).

Это создаёт сложности с:

- `throw "error"`;
- `throw null`;
- нативными `TypeError`;
- повторным оборачиванием;
- сохранением stack trace;
- Promise rejection, который не проходит обычный синхронный `try/catch`.

Предложенная для Lynx модель `Error`/`Fault` уже учитывает эту проблему. Важно сохранить:

- исходное выброшенное значение в `cause`;
- оригинальный stack trace;
- тип нативной ошибки;
- запрет повторной обёртки;
- тот же канал ошибок для `await` и Promise rejection.

## 8. JavaScript `this` и callable-объекты требуют явной модели

В Haxe `this` всегда привязан к экземпляру класса, а для нативного JavaScript `this` существует `js.Lib.nativeThis`. Для вызова объекта как функции применяется `@:selfCall`.

JS-библиотека может:

- вызывать callback с конкретным `this`;
- требовать отвязанную функцию;
- вызывать объект без `new`;
- зависеть от `arguments.length`;
- по-разному обрабатывать метод и отдельно взятую функцию.

**Что учесть в Lynx:**

- external-объявление должно при необходимости описывать receiver;
- отделённый метод не должен незаметно сохранять или терять `this`;
- callable-объекту нужна явная аннотация;
- пропущенный последний аргумент должен действительно уменьшать арность вызова;
- нельзя автоматически привязывать все callbacks к месту создания.

## 9. Callback и Promise имеют собственные границы ошибок

Тип callback в Haxe описывает аргументы и результат, но не исключения. Внешний `try/catch` не защищает callback, вызванный позже, а rejection Promise не становится автоматически синхронным исключением.

Для Lynx необходимо закрепить:

- собственный `throws` у функционального типа;
- собственную область обработки ошибок callback;
- сохранение канала ошибки через `await`;
- обработку ошибок на границе event handler, timer или scheduler;
- явную обёртку при передаче Lynx callback в JS.

## 10. Экспорт в JavaScript требует отдельного контракта

Haxe использует `@:expose`, но пример в документации ориентирован на глобальные объекты и `exports` ([Exposing Haxe classes](https://haxe.org/manual/target-javascript-expose.html)).

Для Lynx лучше сразу сделать ES export основным механизмом:

```lynx
@JsExport
public fun parse(text: String): Number | Null
```

Такой экспорт должен иметь:

- стабильное внешнее имя;
- понятное JS-представление типов;
- проверку аргументов в checked-режиме;
- документированное поведение при `null`, `undefined` и ошибках;
- сохранение исходных исключений при вызове JS → Lynx → JS.

**Главный вывод:** Lynx стоит взять у Haxe лёгкие extern-декларации без универсальных runtime-обёрток, но усилить четыре области: типизированные `null`/`undefined`, ES modules, проверку внешних данных и сохранение исходных JS-ошибок.
