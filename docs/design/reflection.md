# Reflection и `metadataOf`

> **Статус в компиляторе:** реализовано. `metadataOf`, дескрипторы типов, контрактов, расширений, полей и методов, а также типизированные `get<M>`, `all<M>` и `has<M>` поддерживаются.

## Описание

Полный набор форм:

1. `metadataOf(Type)` — `TypeInfo`;
2. `metadataOf(Contract)` — `ContractInfo` без runtime-класса контракта;
3. `metadataOf(GenericType)` — дескриптор объявления без аргументов;
4. `TypeInfo.fields`, `TypeInfo.extensions`, `TypeInfo.field(name)`;
5. `ContractInfo.methods`, `ContractInfo.method(name)`;
6. `ExtensionInfo.methods`, `ExtensionInfo.method(name)`;
7. `FieldInfo.name` и `MethodInfo.name`;
8. `get<M>(): M | Null` на дескрипторе объявления или члена;
9. `all<M>(): Array<M>`;
10. `has<M>(): Boolean`;
11. `null` при неизвестном имени члена и ошибка для compile-time схемы.

Metadata не наследуются и не объединяются между контрактом и реализацией. `metadataOf(Box<Number>)` запрещён, поскольку generic-аргументы стираются.

## Примеры

Формы 1–3:

```lynx
const typeInfo: TypeInfo = metadataOf(Config)
const contractInfo: ContractInfo = metadataOf(Named)
const declaration: TypeInfo = metadataOf(Box)
```

Формы 4–7:

```lynx
const fields = typeInfo.fields
const extensions = typeInfo.extensions
const host = typeInfo.field("host")
const methods = contractInfo.methods
const method = contractInfo.method("describe")
const extensionMethod = extensions[0]?.method("display")
const fieldName = host?.name
const methodName = method?.name
```

Формы 8–11:

```lynx
const route = typeInfo.get<Route>()
const routes = typeInfo.all<Route>()
const present = host?.has<Route>() ?? false
const missing = typeInfo.field("unknown") // null
// const invalid = typeInfo.get<CompileTimeOnly>() // Ошибка компиляции.
```

## Транспиляция в JavaScript

Форма 1 заменяет `metadataOf` ссылкой на дескриптор:

```lynx
const typeInfo = metadataOf(Config)
```

```js
const typeInfo = Config$info;
```

Форма 2 создаёт объект дескриптора без класса контракта:

```lynx
const contractInfo = metadataOf(Named)
```

```js
const contractInfo = Named$info;
```

Форма 3 ссылается на общий дескриптор generic-объявления:

```lynx
const declaration = metadataOf(Box)
```

```js
const declaration = Box$info;
```

Форма 4 использует массивы и метод `field`:

```lynx
const fields = typeInfo.fields
const extensions = typeInfo.extensions
const host = typeInfo.field("host")
```

```js
const fields = typeInfo.fields;
const extensions = typeInfo.extensions;
const host = typeInfo.field("host");
```

Формы 5–6 используют `methods` и `method` дескриптора:

```lynx
const methods = contractInfo.methods
const method = contractInfo.method("describe")
const extensionMethod = extensions[0]?.method("display")
```

```js
const methods = contractInfo.methods;
const method = contractInfo.method("describe");
const extensionMethod = extensions[0]?.method("display");
```

Форма 7 читает обычное свойство `name`:

```lynx
const fieldName = host?.name
const methodName = method?.name
```

```js
const fieldName = host?.name;
const methodName = method?.name;
```

Форма 8 преобразует generic-аргумент в идентичность схемы:

```lynx
const route = typeInfo.get<Route>()
```

```js
const route = typeInfo.get(Route);
```

Форма 9 вызывает `all` с той же схемой:

```lynx
const routes = typeInfo.all<Route>()
```

```js
const routes = typeInfo.all(Route);
```

Форма 10 вызывает `has`:

```lynx
const present = host?.has<Route>() ?? false
```

```js
const present = host?.has(Route) ?? false;
```

Форма 11 возвращает непосредственный `null` для неизвестного члена; compile-time схема не попадает в JS:

```lynx
const missing = typeInfo.field("unknown")
```

```js
const missing = typeInfo.field("unknown"); // null
```

Схематичный дескриптор содержит только запрошенные runtime-значения:

```js
const Config$info = $descriptor(
  "Config",
  [{name: "host", metadata: [[Route, {path: "/host"}]]}],
  [],
  [],
  [[Route, {path: "/config"}]],
);
```

## Плюсы и минусы дизайна

### Плюсы

- Типизированные запросы сохраняют тип результата.
- Сохраняются только запрошенные runtime-данные.
- Reflection контракта не требует JS-класса.

### Минусы

- Дескрипторы увеличивают код и сохраняют имена членов.
- Generic-инстанциации недоступны после стирания.
- Metadata не наследуются автоматически.
