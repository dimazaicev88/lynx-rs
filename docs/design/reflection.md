# Reflection и `metadataOf`

> **Статус в компиляторе:** частично реализовано под прежней моделью. `metadataOf`, дескрипторы типов, контрактов, полей и методов, а также типизированные `get<M>`, `all<M>` и `has<M>` поддерживаются. Текущий компилятор также сохраняет дескрипторы расширений (`ExtensionInfo`, `TypeInfo.extensions`), которые убраны из целевого дизайна. Слияние методов `impl` в дескриптор типа в компилятор ещё не перенесено.

## Описание

Полный набор форм:

1. `metadataOf(Type)` — `TypeInfo`;
2. `metadataOf(Contract)` — `ContractInfo` без runtime-класса контракта;
3. `metadataOf(GenericType)` — дескриптор объявления без аргументов;
4. `TypeInfo.fields`, `TypeInfo.methods`, `TypeInfo.field(name)`, `TypeInfo.method(name)`;
5. `ContractInfo.methods`, `ContractInfo.method(name)`;
6. `FieldInfo.name` и `MethodInfo.name`;
7. `get<M>(): M | Null` на дескрипторе объявления или члена;
8. `all<M>(): Array<M>`;
9. `has<M>(): Boolean`;
10. `null` при неизвестном имени члена и ошибка для compile-time схемы.

Правила дескрипторов:

- Методы, написанные в блоках `impl` класса, входят в `TypeInfo.methods` этого класса вместе с методами его тела `class` — поскольку при транспиляции все они вливаются в одно JS-описание класса. Отдельных дескрипторов реализаций контрактов и расширений (`ExtensionInfo`) в языке нет.
- `TypeInfo` описывает итоговый класс; при этом различить в reflection, был ли метод объявлен в теле `class` или в `impl`, нельзя. `ContractInfo` описывает сигнатуры контракта (не реализации).
- Metadata не наследуются и не объединяются между контрактом и реализацией: metadata на сигнатуре в `contract` видна только через `ContractInfo.method(...)`, а metadata на методе в `impl` — через `TypeInfo.method(...)` соответствующего класса.
- `metadataOf(Box<Number>)` запрещён, поскольку generic-аргументы стираются; дескриптор содержит только запрошенные runtime-значения.

## Примеры

Формы 1–3:

```lynx
const typeInfo: TypeInfo = metadataOf(Config)
const contractInfo: ContractInfo = metadataOf(Named)
const declaration: TypeInfo = metadataOf(Box)
```

Формы 4–6:

```lynx
const fields = typeInfo.fields
const methods = typeInfo.methods
const host = typeInfo.field("host")
const describeMethod = typeInfo.method("describe")
const contractMethods = contractInfo.methods
const contractMethod = contractInfo.method("describe")
const fieldName = host?.name
const methodName = describeMethod?.name
```

Формы 7–10:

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

Форма 4 использует массивы и методы `field`/`method` дескриптора типа. Методы из `impl` уже находятся в `methods` дескриптора вместе с методами тела класса:

```lynx
const fields = typeInfo.fields
const methods = typeInfo.methods
const host = typeInfo.field("host")
const describeMethod = typeInfo.method("describe")
```

```js
const fields = typeInfo.fields;
const methods = typeInfo.methods;
const host = typeInfo.field("host");
const describeMethod = typeInfo.method("describe");
```

Форма 5 использует `methods` и `method` дескриптора контракта (только сигнатуры контракта, без методов `impl`):

```lynx
const contractMethods = contractInfo.methods
const contractMethod = contractInfo.method("describe")
```

```js
const contractMethods = contractInfo.methods;
const contractMethod = contractInfo.method("describe");
```

Форма 6 читает обычное свойство `name`:

```lynx
const fieldName = host?.name
const methodName = describeMethod?.name
```

```js
const fieldName = host?.name;
const methodName = describeMethod?.name;
```

Форма 7 преобразует generic-аргумент в идентичность схемы:

```lynx
const route = typeInfo.get<Route>()
```

```js
const route = typeInfo.get(Route);
```

Форма 8 вызывает `all` с той же схемой:

```lynx
const routes = typeInfo.all<Route>()
```

```js
const routes = typeInfo.all(Route);
```

Форма 9 вызывает `has`:

```lynx
const present = host?.has<Route>() ?? false
```

```js
const present = host?.has(Route) ?? false;
```

Форма 10 возвращает непосредственный `null` для неизвестного члена; compile-time схема не попадает в JS:

```lynx
const missing = typeInfo.field("unknown")
```

```js
const missing = typeInfo.field("unknown"); // null
```

Схематичный дескриптор содержит только запрошенные runtime-значения (методы из тела класса и `impl` объединены в общем списке `methods`):

```js
const Config$info = $descriptor({
  name: "Config",
  fields: [{name: "host", metadata: [[Route, {path: "/host"}]]}],
  methods: [{name: "describe", metadata: []}],
  metadata: [[Route, {path: "/config"}]],
});
```

## Плюсы и минусы дизайна

### Плюсы

- Типизированные запросы сохраняют тип результата.
- Сохраняются только запрошенные runtime-данные.
- Reflection контракта не требует JS-класса, а reflection класса видит единый итоговый набор методов.

### Минусы

- Дескрипторы увеличивают код и сохраняют имена членов.
- Generic-инстанциации недоступны после стирания.
- По `TypeInfo` нельзя отличить метод из тела класса от метода, вшитого из `impl`, или узнать, какому контракту он реализует.
- Metadata не наследуются между сигнатурой контракта и методом реализации.
