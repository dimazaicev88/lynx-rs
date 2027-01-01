# External-объявления и JS interop

> **Статус в компиляторе:** не реализовано. `external`, `@JsImport`, `@JsExport`, `@Checked`, `@MapErrors`, typed dynamic import и связанная генерация `.d.ts` отсутствуют в текущем компиляторе.

## Описание

`external` описывает JavaScript-значение без реализации на Lynx. Применяется к функциям, классам, контрактам, значениям и record. Сигнатура использует обычные типы Lynx; `null`, `undefined`, массивы, record и callbacks передаются без универсальных обёрток.

Форма подключения задаётся аннотацией:

- `@JsImport` — named import;
- `@JsDefaultImport` — default import;
- `@JsNamespaceImport` — namespace import;
- `@JsCommonJS` — CommonJS `module.exports`;
- `@JsGlobal` — глобальный script.

`jsImport<M>(path)` выполняет типизированный dynamic import и возвращает `Promise<M, Nothing>`. `@JsExport` задаёт стабильное внешнее имя и участвует в генерации `.d.ts`.

Обычный external доверяет сигнатуре. `@Checked` добавляет runtime-декодирование результатов, полей, callback-аргументов и разрешённых Promise там, где тип имеет проверяемое представление. `@MapErrors` явно преобразует ожидаемые JS-исключения в пользовательские ошибки.

`external enum` стирается в строки `@JsValue`. JS `this`, callable-объекты и symbol keys описываются отдельными аннотациями без неявной привязки.

## Примеры

```lynx
@JsImport(module = "net", name = "connect")
external fun connect(url: String, timeout?: Number): Connection

@JsDefaultImport(module = "client")
external class Client

@JsNamespaceImport(module = "client")
external val client: ClientModule

val module = try await jsImport<ClientModule>("client")
val connection = connect("localhost")
```

Проверка и экспорт:

```lynx
@Checked
@JsImport(module = "client", name = "findUser")
external fun findUser(id: String): User | Null

@JsExport(name = "parse")
public fun parse(text: String): Number | Null = ...
```

## Транспиляция в JavaScript

External-объявление создаёт импорт, а вызов остаётся прямым:

```lynx
@JsImport(module = "net", name = "connect")
external fun connect(url: String, timeout?: Number): Connection
val connection = connect("localhost")
```

```js
import {connect} from "net";
const connection = connect("localhost");
```

Default и namespace-формы соответствуют `import Client from "client"` и `import * as client from "client"`. Dynamic import преобразуется в `import(path)`.

Пропущенный хвостовой optional-аргумент сокращает арность вызова; пропущенный аргумент в середине заменяется `undefined`. Для `@Checked` генератор добавляет декодер по сигнатуре, а `@JsExport` создаёт стабильный экспортируемый идентификатор независимо от внутреннего манглинга. Параметр ошибки `Promise<T, E>` в `.d.ts` стирается.

## Плюсы и минусы дизайна

### Плюсы

- Прямые external-вызовы и непосредственное представление значений минимизируют runtime-стоимость JS interop.
- Явные формы import/export и typed dynamic import сохраняют особенности различных JS-модулей.
- Обычный доверенный режим и `@Checked` позволяют выбирать между минимальным кодом и проверкой недоверенной границы.

### Минусы

- Доверенная сигнатура может ошибаться: без `@Checked` несоответствие библиотеки обнаруживается позже в типизированном коде.
- Декодеры добавляют runtime-проверки и код, а стёртые generic- и structural-типы требуют дополнительных схем.
- Большое число interop-аннотаций делает точное описание сложного JS API трудоёмким и требует поддержки каждой формы в компиляторе.
