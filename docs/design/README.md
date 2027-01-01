# Дизайн языка Lynx

Полный справочник целевой модели языка. Каждая конструкция описана в отдельном файле: статус реализации в компиляторе, все синтаксические формы и правила, примеры Lynx для каждой формы, соответствующий JavaScript для каждой формы, а также плюсы и минусы выбранного дизайна.

> **Внимание:** в справочнике принята целевая модель языка, отличающаяся от текущего компилятора:
> - ключевые слова `const` (бывший `val`) и `let` (бывший `var`) — для локальных переменных, полей и `external`, а также `choice` (бывший `enum`, включая `external choice`) и строковые перечисления `variant`;
> - каждое поле `record`, `class` и `contract` обязано иметь явный модификатор `const` или `let`;
> - контракты реализуются **только** через блоки `impl Contract for Type` (с правилом сироты и когерентностью); списков контрактов в заголовке класса (`class : Contract`), `extend type`, default-методов контрактов, функций и свойств расширения в языке **нет**.
>
> Компилятор пока разбирает прежние `val`/`var` и `enum` и поддерживает прежнюю модель контрактов и расширений.

## Состав справочника

### Значения, типы и операторы

- [Переменные `const` и `let`](variables.md)
- [Аннотации и базовые типы](type-annotations.md)
- [Union-типы](union-types.md)
- [Псевдонимы `type`](type-alias.md)
- [`null`, `undefined`, `T?` и optional](nullability.md)
- [Массивы и индексация](arrays.md)
- [Операторы](operators.md)
- [Generic-параметры и вариантность](generics.md)

### Управление вычислением

- [Условие `if`](if.md)
- [Циклы `for`, `break` и `continue`](for.md)
- [Сопоставление `match`](match.md)
- [Ошибки `error`, `raise` и `throws`](errors.md)
- [Распространение ошибки `try`](try.md)
- [Обработка `do`/`catch`/`finally`](do-catch.md)
- [`async`, `await` и `Promise`](async.md)

### Объявления

- [Функции `fun`](functions.md)
- [Аргументы и вызовы](calls.md)
- [Лямбды и функциональные типы](lambdas.md)
- [Классы и `init`](classes.md)
- [Record и object-литералы](records.md)
- [Контракты и `impl`](contracts.md)
- [Choice и варианты](choice.md)
- [Строковые перечисления `variant`](variant.md)

### Модули, interop и метаданные

- [Пакеты `package`](packages.md)
- [Импорты `import` и видимость](imports.md)
- [External-объявления и JS interop](external.md)
- [Metadata и аннотации](metadata.md)
- [Reflection и `metadataOf`](reflection.md)
- [Встроенные функции](builtins.md)
