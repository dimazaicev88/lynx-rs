# Roadmap TextMate-бандла Lynx

Бандл: `textmate/Lynx.tmbundle` — портирование в IDEA через плагин TextMate
(scope `source.lynx`, файлы `*.lynx`, формат plist).

## Добавлено

### Синтаксис переменных

- Объявления `val` / `var` — ключевое слово и имя переменной, включая
  инициализатор цикла `for var i = 0; ...`.
- Свойства расширения `val Type.property: Type get() = ...` — получатель,
  точка, имя свойства.
- Аннотации типов: двоеточие, встроенные типы (`Number`, `String`,
  `Boolean`, `Any`, `Unknown`, `Void`, `Array`, `NullOr`, `UndefOr`, `Nullish`),
  nullable-метка `?`, пользовательские типы с заглавной буквы
  (покрывает `Array<Number>`, `[String]`, `NullOr<String>`).
- Контекст инициализаторов: строки с эскейп-последовательностями, числа,
  `true` / `false` / `null`, операторы, пунктуация, однострочные и блочные
  комментарии.

### Модули

- `package a.b.c` — ключевое слово и квалифицированный путь как namespace.
- `import app.user.User`, импорт нескольких имён `import a.b.{A, B}`,
  алиас `import a.b as alias` — пакетные сегменты, импортируемые имена
  и переменная-алиас.

## Планы

- Функции: `fun`, параметры (default, именованные, вариадические),
  функциональные типы, лямбды `->`.
- Управляющие конструкции: `if` / `else if` / `else` как выражения,
  циклы `for` (условие, трёхчастный, бесконечный), `break`, `continue`,
  `return`.
- Объявления типов: `type` / `struct`, `contract`, `extend` / `impl`,
  `init`, `static`, `self`.
- `enum` и `match`: варианты, образцы, `_`, `->` в ветвях.
- Ошибки: `throws`, `raise`, `try` / `catch`, оператор `?`, `.error()`.
- Модули: `package`, `import`, `as`, `external`, `public` / `private`.
- Snippets и Preferences (автоотступы, парные скобки) для IDEA.
