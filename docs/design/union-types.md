# Union-типы

> **Статус в компиляторе:** не реализовано. AST и парсер не содержат `A | B`; нормализация union, вывод из ветвей и исчерпывающее сопоставление закрытых объединений отсутствуют.

## Описание

Union имеет следующие формы использования:

1. явный `A | B | C` в аннотации;
2. вложенные и повторяющиеся компоненты, которые нормализуются;
3. вывод union из разных ветвей `if` и `match`;
4. вывод union элемента смешанного массива;
5. расширение значения компонента до union и сужение через `is`, `!is`, `null`, `undefined`;
6. исчерпывающий `match` закрытого union;
7. динамический результат с `Any`.

Выполняются тождества `A | A = A`, `A | (B | C) = A | B | C`, `Nothing | A = A`, `Unknown | A = Unknown`. Порядок не важен. Union не создаёт номинального типа и `$tag`.

## Примеры

Формы 1–2:

```lynx
const id: String | Number = "user-42"
const same: String | (Number | String) = 42
const response: String | Null | Undefined = undefined
```

Формы 3–4:

```lynx
const value = if ready { 1 } else { "one" } // Number | String
const values = [1, "two"] // Array<Number | String>
```

Форма 5:

```lynx
fun render(value: String | Number): String {
  if value is String {
    return value
  }
  return toString(value)
}
```

Форма 6:

```lynx
fun describe(value: String | Null | Undefined): String = match value {
  is String -> value,
  null -> "null",
  undefined -> "undefined",
}
```

Форма 7:

```lynx
const dynamic: Any = 1
const result = if ready { dynamic } else { "two" } // Any
```

## Транспиляция в JavaScript

Формы 1–4 стираются и сохраняют значение или литерал без преобразования:

```lynx
const id: String | Number = "user-42"
const value = if ready { 1 } else { "one" }
const values = [1, "two"]
```

```js
const id = "user-42";
let $value;
if (ready) {
  $value = 1;
} else {
  $value = "one";
}
const value = $value;
const values = [1, "two"];
```

Форма 5 создаёт только явно записанную runtime-проверку:

```lynx
if value is String {
  return value
}
return toString(value)
```

```js
if (typeof value === "string") {
  return value;
}
return String(value);
```

Форма 6 преобразует типовые и литеральные образцы в проверки JS:

```lynx
match value {
  is String -> value,
  null -> "null",
  undefined -> "undefined",
}
```

```js
let $result;
if (typeof value === "string") {
  $result = value;
} else if (value === null) {
  $result = "null";
} else {
  $result = "undefined";
}
```

Форма 7 не добавляет проверок или преобразований `Any`:

```lynx
const result = if ready { dynamic } else { "two" }
```

```js
const result = ready ? dynamic : "two";
```

Для экспортируемого API union сохраняется в `.d.ts` как `A | B`.

## Плюсы и минусы дизайна

### Плюсы

- Union описывает JS API и разные ветви без классов-обёрток.
- Нормализация упрощает сравнение типов.
- Исчерпываемость помогает не пропустить компонент закрытого union.

### Минусы

- Стёртые generics и structural record не всегда различимы во время выполнения.
- Нормализация и вычитание компонентов усложняют checker и диагностику.
- Plain object может требовать явного discriminator.
