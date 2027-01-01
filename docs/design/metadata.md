# Metadata и аннотации

> **Статус в компиляторе:** частично реализовано под прежней моделью. Типизированные `metadata`, проверка targets и аргументов, compile-time обработчик `@Env`, `runtime metadata` и стирание обычных аннотаций поддерживаются, но текущий компилятор использует прежние targets `ExtendType`/`ExtendTypeMethod` вместо целевых `Impl`/`ImplMethod`.

## Описание

Полный набор форм:

1. `metadata Name targets[...] { ... }` — compile-time схема;
2. `runtime metadata Name targets[...] { ... }` — схема с reflection;
3. обязательный параметр и параметр с default;
4. применение `@Name`, `@Name(value)` и `@Name(name = value)`;
5. targets `Type`, `TypeField`, `Impl`, `ImplMethod`, `Contract`, `ContractMethod`, `Method`, `Initializer`, `Parameter`;
6. константные `String`, `Number`, `Boolean`, `null` и массивы констант;
7. `@Env` на `String`, `Number`, `Boolean` и nullable-полях;
8. default поля и `required = false` при наличии default;
9. генерируемый `static fun fromEnv()` и варианты `EnvError`.

Аргументы проверяются и нормализуются при компиляции. Повтор одной схемы по умолчанию запрещён. Обычная схема полностью стирается; runtime-значения сохраняются только при reflection-запросах. Targets `ExtendType` и `ExtendTypeMethod` убраны вместе с `extend type` и расширениями: вместо них используются `Impl` (блок `impl` целиком) и `ImplMethod` (метод внутри блока `impl`), а `Method` относится только к методу тела `class`. После вшивания метода `impl` в JS-класс его metadata сохраняются за этим методом класса и не смешиваются с metadata одноимённой сигнатуры контракта.

## Примеры

Формы 1–6:

```lynx
metadata Route targets[Type, TypeField, Method] {
  path: String
  methods: Array<String> = ["GET"]
}
@Route(path = "/config")
class Config {
  @Route("/host", methods = ["GET", "HEAD"])
  const host: String
  @Route(path = "/load")
  fun load() {}
}
runtime metadata Route targets[Type, TypeField] {
  path: String
}
```

Остальные targets применяются к соответствующим объявлениям:

```lynx
metadata Inject targets[Impl, ImplMethod, Contract, ContractMethod, Initializer, Parameter] {}
@Inject
contract Service {}
class App {
  @Inject
  init(@Inject service: Service) {}
}
@Inject
impl Service for App {}
```

Формы 7–9:

```lynx
class Config {
  @Env(name = "DB_HOST")
  const dbHost: String
  @Env(name = "DB_PORT")
  const dbPort: Number = 5432
  @Env(name = "DB_DEBUG", required = false)
  const debug: Boolean = false
  @Env(name = "DB_PROXY")
  const proxy: String | Null
  static fun fromEnv(): Config throws { EnvError } {}
}
```

## Транспиляция в JavaScript

Форма 1 полностью стирает схему:

```lynx
metadata Route targets[Type] { path: String }
```

```js
// JS-объявление отсутствует.
```

Форма 2 сохраняет идентичность схемы только при reflection-запросе:

```lynx
runtime metadata Route targets[Type] { path: String }
const route = metadataOf(Config).get<Route>()
```

```js
const Route = $metadataSchema("Route");
const route = Config$info.get(Route);
```

Форма 3 стирает параметры схемы и подставляет defaults в нормализованное значение:

```lynx
@Route(path = "/config")
class Config {}
```

```js
// Compile-time: {path: "/config", methods: ["GET"]}
class Config {}
```

Форма 4 для всех способов записи аргументов не создаёт декоратора JS:

```lynx
@Route(path = "/config")
class Config {}
```

```js
class Config {}
```

Форма 5: все перечисленные targets имеют одинаковое стирание для compile-time metadata; меняется только проверяемое место применения.

```lynx
@Inject
init(@Inject service: Service) {}
```

```js
constructor(service) {}
```

Форма 6 сохраняет константы только при runtime reflection:

```lynx
runtime metadata Route targets[Type] { path: String }
@Route(path = "/config")
class Config {}
const route = metadataOf(Config).get<Route>()
```

```js
class Config {}
const route = Config$info.get(Route); // {path: "/config"}
```

Форма 7 генерирует чтение и преобразование каждого типа:

```lynx
static fun fromEnv(): Config throws { EnvError } {}
```

```js
static fromEnv() {
  const dbHost = process.env.DB_HOST;
  if (dbHost === undefined) {
    throw $envMissing("DB_HOST", "dbHost");
  }
  const dbPortText = process.env.DB_PORT;
  const dbPort = dbPortText === undefined ? 5432 : $envNumber(dbPortText, "DB_PORT", "dbPort");
  const debugText = process.env.DB_DEBUG;
  const debug = debugText === undefined ? false : $envBoolean(debugText, "DB_DEBUG", "debug");
  const proxyText = process.env.DB_PROXY;
  const proxy = proxyText === undefined ? null : proxyText;
  return new Config({dbHost, dbPort, debug, proxy});
}
```

Форма 8 использует default при отсутствии переменной; `required = false` не создаёт отдельного runtime-флага:

```js
const debug = process.env.DB_DEBUG === undefined
  ? false
  : $envBoolean(process.env.DB_DEBUG, "DB_DEBUG", "debug");
```

Форма 9 преобразует ошибки чтения в `EnvError` канала `Domain`:

```lynx
raise EnvError.Missing("DB_HOST", "dbHost")
```

```js
throw new LynxFailure({
  channel: "Domain",
  error: new EnvError$Missing("DB_HOST", "dbHost"),
  context: [],
});
```

`InvalidNumber` и `InvalidBoolean` дополнительно хранят исходную строку. Каждая переменная читается один раз.

## Плюсы и минусы дизайна

### Плюсы

- Схема проверяет targets, имена и типы аргументов.
- Compile-time metadata не увеличивают JS.
- Compiler-pass заменяет шаблонный код проверенной генерацией.

### Минусы

- Поведение аннотации зависит от обработчика и менее очевидно из исходника.
- Аргументы ограничены константами.
- Runtime reflection добавляет данные и усложняет конвейер.
