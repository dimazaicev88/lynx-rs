# Условие `if`

> **Статус в компиляторе:** частично реализовано. `if`/`else if`/`else` как инструкция и проверка инициализации поддерживаются. `if`-выражение, вывод union из ветвей и тип `Nothing` не реализованы.

## Описание

Полный набор форм:

1. `if condition { ... }` без `else`;
2. `if ... else if ... else ...`;
3. `if`-выражение с одинаковым или ожидаемым типом ветвей;
4. выражение с union-результатом или динамическим `Any`;
5. выражение, где одна ветвь имеет тип `Nothing` через `return`, `raise`, `break` или `continue`;
6. сужение через `is`, `!is`, `null`, `undefined`, `&&`, `||` и ранний выход;
7. отложенная инициализация `let` на всех ветвях.

Условие имеет тип `Boolean` или динамический `Any`. Скобки условия необязательны, фигурные скобки обязательны. В выражении `else` обязательна. Каждая ветвь создаёт область видимости.

## Примеры

Формы 1–2:

```lynx
if ready {
  println("ready")
}
if value > 0 {
  println("positive")
} else if value < 0 {
  println("negative")
} else {
  println("zero")
}
```

Формы 3–4:

```lynx
const label: String = if ready { "yes" } else { "no" }
const mixed = if ready { 1 } else { "one" } // Number | String
const dynamicResult = if ready { dynamic } else { "one" } // Any
```

Форма 5:

```lynx
fun answer(ready: Boolean): Number {
  const value = if ready { 42 } else { return 0 }
  return value
}
```

Формы 6–7:

```lynx
fun length(value: String | Null): Number {
  if value == null {
    return 0
  }
  return value.length
}
let result: Number
if ready { result = 1 } else { result = 2 }
```

## Транспиляция в JavaScript

Форма 1 сохраняет `if` без добавления пустого `else`:

```lynx
if ready { println("ready") }
```

```js
if (ready) {
  console.log("ready");
}
```

Форма 2 сохраняет цепочку:

```lynx
if value > 0 { println("+") } else if value < 0 { println("-") } else { println("0") }
```

```js
if (value > 0) {
  console.log("+");
} else if (value < 0) {
  console.log("-");
} else {
  console.log("0");
}
```

Формы 3–4 сохраняют результат во временной переменной либо используют условное выражение:

```lynx
const label = if ready { "yes" } else { "no" }
const mixed = if ready { 1 } else { "one" }
```

```js
const label = ready ? "yes" : "no";
const mixed = ready ? 1 : "one";
```

Для блоков с несколькими инструкциями применяется временная переменная:

```js
let $result;
if (ready) {
  $result = "yes";
} else {
  $result = "no";
}
const label = $result;
```

Форма 5 сохраняет досрочный выход завершающей ветви:

```lynx
const value = if ready { 42 } else { return 0 }
return value
```

```js
let $value;
if (ready) {
  $value = 42;
} else {
  return 0;
}
const value = $value;
return value;
```

Форма 6 стирает сужение и оставляет проверку:

```lynx
if value == null { return 0 }
return value.length
```

```js
if (value === null) {
  return 0;
}
return value.length;
```

Форма 7 оставляет обычные присваивания; анализ инициализации не создаёт JS:

```lynx
let result: Number
if ready { result = 1 } else { result = 2 }
```

```js
let result;
if (ready) {
  result = 1;
} else {
  result = 2;
}
```

## Плюсы и минусы дизайна

### Плюсы

- Одна конструкция работает как инструкция и выражение.
- Обязательная `else` гарантирует значение на каждом пути.
- Сужение и инициализация уменьшают явные приведения и проверки.

### Минусы

- Union и `Nothing` усложняют вывод типа.
- Блочные выражения могут требовать временных JS-переменных.
- Консервативный анализ изменяемых значений иногда требует локальной `const`.
