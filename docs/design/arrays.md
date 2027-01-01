# Массивы и индексация

> **Статус в компиляторе:** частично реализовано. Литералы, индексация, запись и `.length` поддерживаются. Индексация пока использует прежнюю nullable-модель; `T | Undefined`, `ReadonlyArray` и `index in array` не реализованы.

## Описание

Полный набор форм:

1. непустой литерал `[a, b]`;
2. пустой литерал `[]` с ожидаемым типом;
3. смешанный литерал с union или `Any` элементов;
4. типы `Array<T>`, сокращение `[T]` и `Array = Array<Unknown>`;
5. `ReadonlyArray<T>` для чтения;
6. чтение `array[index]` и `string[index]` с результатом `T | Undefined`;
7. запись `array[index] = value` в изменяемый массив;
8. `.length` массива и строки;
9. `index in array` и `array.hasIndex(index)` для проверки наличия индекса;
10. присваивание `Array<T>` к ковариантному `ReadonlyArray<out T>`.

`Array<T>` инвариантен. Пустой литерал без ожидаемого типа запрещён. Строка индексируется по кодовым единицам UTF-16. Запись через `ReadonlyArray` запрещена.

## Примеры

Формы 1–5:

```lynx
const numbers: Array<Number> = [1, 2, 3]
const empty: [String] = []
const mixed = [1, "two"]
const open: Array = [1, "two"]
const readonly: ReadonlyArray<Number> = numbers
```

Формы 6–8:

```lynx
const first: Number | Undefined = numbers[0]
const character: String | Undefined = "Lynx"[0]
numbers[0] = 10
const size = numbers.length
const stringSize = "Lynx".length
```

Формы 9–10:

```lynx
const present = 0 in numbers
const alsoPresent = numbers.hasIndex(0)
const readonlyAgain: ReadonlyArray<Number> = numbers
```

## Транспиляция в JavaScript

Формы 1–4 создают обычный Array:

```lynx
const numbers: Array<Number> = [1, 2, 3]
const empty: [String] = []
const mixed = [1, "two"]
const open: Array = [1, "two"]
```

```js
const numbers = [1, 2, 3];
const empty = [];
const mixed = [1, "two"];
const open = [1, "two"];
```

Формы 5 и 10 не копируют массив:

```lynx
const readonly: ReadonlyArray<Number> = numbers
```

```js
const readonly = numbers;
```

Форма 6 использует прямую индексацию:

```lynx
const first = numbers[0]
const character = "Lynx"[0]
```

```js
const first = numbers[0];
const character = "Lynx"[0];
```

Формы 7–8 сохраняют запись и `.length`:

```lynx
numbers[0] = 10
const size = numbers.length
const stringSize = "Lynx".length
```

```js
numbers[0] = 10;
const size = numbers.length;
const stringSize = "Lynx".length;
```

Форма 9 использует семантику JS `in` для обеих записей:

```lynx
const present = 0 in numbers
const alsoPresent = numbers.hasIndex(0)
```

```js
const present = 0 in numbers;
const alsoPresent = 0 in numbers;
```

Отсутствующий индекс естественно возвращает `undefined`; статический `ReadonlyArray` не создаёт прокси или копию.

## Плюсы и минусы дизайна

### Плюсы

- Нативный Array обеспечивает interop без копирования.
- `T | Undefined` явно отражает выход за границы.
- `ReadonlyArray` разрешает безопасную ковариантность для чтения.

### Минусы

- Индексация требует обработки `Undefined`.
- Инвариантность изменяемого массива менее удобна и требует readonly-типа.
- Сохраняются алиасинг, разреженные массивы и изменяемость содержимого через `const`.
