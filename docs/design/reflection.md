# Reflection и `metadataOf`

> **Статус в компиляторе:** реализовано. `metadataOf`, дескрипторы типов, контрактов, расширений, полей и методов, а также типизированные `get<M>`, `all<M>` и `has<M>` поддерживаются.

## Описание

`metadataOf(Name)` возвращает типизированный дескриптор объявления с runtime metadata. Принимаются имя типа или контракта без generic-аргументов, поскольку аргументы типа стираются.

Доступные дескрипторы:

- `TypeInfo` — поля, расширения и `field(name)`;
- `ContractInfo` — методы и `method(name)`;
- `ExtensionInfo` — методы и `method(name)`;
- `FieldInfo`, `MethodInfo` — имя и metadata конкретного члена.

Intrinsic-операции `get<M>()`, `all<M>()` и `has<M>()` возвращают соответственно `M | Null`, `Array<M>` и `Boolean`. Поиск неизвестного поля или метода возвращает `null`. Обращение к compile-time схеме через reflection — ошибка компиляции.

Metadata контракта и реализации не наследуются и не объединяются. Контракт может иметь дескриптор без создания runtime-класса.

## Примеры

```lynx
runtime metadata Route targets[Type, TypeField] {
  path: String
}

@Route(path = "/config")
class Config {
  @Route(path = "/host")
  val host: String
}

val info: TypeInfo = metadataOf(Config)
val path = info.get<Route>()?.path ?? "no route"
val hasRoute = info.field("host")?.has<Route>() ?? false

val declaration = metadataOf(Box) // Дескриптор Box<T>.
```

## Транспиляция в JavaScript

`metadataOf` заменяется ссылкой на сгенерированный дескриптор. Схематичный результат:

```js
const Config$info = $descriptor(
  "Config",
  [
    {
      name: "host",
      metadata: [[Route, {path: "/host"}]],
    },
  ],
  [],
  [],
  [[Route, {path: "/config"}]],
);

const info = Config$info;
const path = info.get(Route)?.path ?? "no route";
```

Явный generic-аргумент intrinsic-операции становится ссылкой на идентичность схемы. Дескриптор предоставляет `field`, `method`, `get`, `all` и `has` без создания класса для контракта.

Генератор включает только запрошенные runtime-схемы и связанные значения. Точная структура хелпера может меняться; статические типы, `null` для отсутствующих данных и отсутствие неявного наследования сохраняются.

## Плюсы и минусы дизайна

### Плюсы

- Типизированные `get<M>`, `all<M>` и `has<M>` сохраняют проверку схемы и тип результата при обращении к metadata.
- Генерация только запрошенных дескрипторов ограничивает объём runtime-данных.
- Reflection контракта не требует создавать для него искусственный JavaScript-класс.

### Минусы

- Дескрипторы и хелперы увеличивают сгенерированный код и сохраняют имена членов, которые иначе могли бы быть оптимизированы.
- Нельзя получить metadata конкретной generic-инстанциации, поскольку аргументы типа стираются.
- Отсутствие неявного наследования metadata требует отдельных запросов к родительским объявлениям и более явной обработки иерархии.
