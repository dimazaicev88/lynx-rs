# `async`, `await` и `Promise`

> **Статус в компиляторе:** не реализовано. `async` и `await` зарезервированы лексером, но парсер, проверка типов `Promise<T, E>` и генерация асинхронного кода отсутствуют.

## Описание

Полный набор форм:

1. `Promise<T>` с параметром ошибки `Nothing` по умолчанию;
2. `Promise<T, E>` с проверяемой пользовательской ошибкой;
3. `async fun` без `throws` и `async fun ... throws { E }`;
4. `await promise` для получения `T` и учёта `E`;
5. `try await promise` для распространения пользовательской ошибки;
6. async-функция как значение `() -> Promise<T, E>`;
7. Promise в переменных, коллекциях, callbacks и результатах;
8. `@Checked external` с проверкой значения после разрешения Promise;
9. ожидаемая отмена как вариант пользовательской ошибки.

`Fault` возможен независимо от `E` и распространяется автоматически. `E` стирается из JS и `.d.ts`.

## Примеры

Формы 1–3:

```lynx
const plain: Promise<Config> = loadPlain()
const checked: Promise<Config, ConfigError> = loadChecked()
async fun simple(): Config = fetchConfig()
async fun load(): Config throws { ConfigError } {
  return try parseConfig(try await fetchConfig())
}
```

Формы 4–7:

```lynx
async fun use(): Unit throws { ConfigError } {
  const direct = await loadPlain()
  const checked = try await loadChecked()
  println(toString(direct))
}
const loader: () -> Promise<Config, ConfigError> = loadChecked
const pending: Array<Promise<Config, ConfigError>> = [loadChecked()]
const callback: (Promise<Config, ConfigError>) -> Unit = report
```

Формы 8–9:

```lynx
@Checked
@JsImport(module = "client", name = "load")
external fun loadExternal(): Promise<Config, ConfigError>

error RequestError {
  Cancelled,
  Timeout,
  Network(FaultInfo),
}
```

## Транспиляция в JavaScript

Формы 1–2 используют один обычный Promise без параметра `E`:

```lynx
const plain: Promise<Config> = loadPlain()
const checked: Promise<Config, ConfigError> = loadChecked()
```

```js
const plain = loadPlain();
const checked = loadChecked();
```

Форма 3 преобразуется в нативную `async function`; `throws` стирается:

```lynx
async fun simple(): Config = fetchConfig()
async fun load(): Config throws { ConfigError } = try await loadChecked()
```

```js
async function simple() {
  return fetchConfig();
}
async function load() {
  return await loadChecked();
}
```

Формы 4–5 преобразуются в `await`:

```lynx
const direct = await loadPlain()
const checked = try await loadChecked()
```

```js
const direct = await loadPlain();
const checked = await loadChecked();
```

Формы 6–7 сохраняют функцию, Promise и контейнеры без обёрток:

```lynx
const loader: () -> Promise<Config, ConfigError> = loadChecked
const pending: Array<Promise<Config, ConfigError>> = [loadChecked()]
const callback: (Promise<Config, ConfigError>) -> Unit = report
```

```js
const loader = loadChecked;
const pending = [loadChecked()];
const callback = report;
```

Форма 8 добавляет `.then` с декодером к разрешённому значению:

```lynx
@Checked
@JsImport(module = "client", name = "load")
external fun loadExternal(): Promise<Config, ConfigError>
const pending = loadExternal()
```

```js
import {load as loadExternal} from "client";
const pending = loadExternal().then($decodeConfig);
```

Форма 9 использует tagged-вариант ошибки и обычный rejection:

```lynx
raise RequestError.Cancelled
```

```js
throw new LynxFailure({
  channel: "Domain",
  error: RequestError$Cancelled,
  context: [],
});
```

## Плюсы и минусы дизайна

### Плюсы

- Нативные Promise и `async`/`await` обеспечивают прямой interop.
- `E` сохраняет ожидаемую ошибку через типизированные значения.
- Пользовательские и системные отказы используют единую модель.

### Минусы

- Проверяемый канал ошибки распространяется через async-сигнатуры.
- `E` не виден внешнему TS-коду после стирания.
- Нормализация rejection и checked-декодирование усложняют runtime-границу.
