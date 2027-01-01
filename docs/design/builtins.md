# Встроенные функции

> **Статус в компиляторе:** реализовано. `println` преобразуется в `console.log`, `toString` — в `String`. Тип `Unit` из целевых сигнатур пока не реализован; текущий компилятор использует `Void`.

## Описание

Полный набор встроенных функций:

1. `println(value: Any): Unit` — вывод значения с переводом строки;
2. `toString(value: Any): String` — преобразование значения в строку;
3. использование результата `println` как `Unit`;
4. использование `toString` в явной строковой конкатенации.

Функции доступны без импорта и не могут быть переобъявлены. Остальные intrinsics описываются в файлах соответствующих конструкций.

## Примеры

Форма 1:

```lynx
println("done")
println(42)
```

Форма 2:

```lynx
const text = toString(42)
```

Форма 3:

```lynx
fun log(value: String): Unit = println(value)
```

Форма 4:

```lynx
const message = "Answer: " + toString(42)
```

## Транспиляция в JavaScript

Форма 1 преобразуется в `console.log`:

```lynx
println("done")
println(42)
```

```js
console.log("done");
console.log(42);
```

Форма 2 преобразуется в `String`:

```lynx
const text = toString(42)
```

```js
const text = String(42);
```

Форма 3 использует `undefined` от `console.log` как `Unit`:

```lynx
fun log(value: String): Unit = println(value)
```

```js
function log(value) {
  return console.log(value);
}
```

Форма 4 сохраняет конкатенацию с явным `String`:

```lynx
const message = "Answer: " + toString(42)
```

```js
const message = "Answer: " + String(42);
```

## Плюсы и минусы дизайна

### Плюсы

- Функции доступны без импорта и собственного runtime.
- Явное преобразование исключает неявную JS-коэрцию при `+`.
- Сигнатуры просты для базового вывода.

### Минусы

- `console.log` не предоставляет уровни и backend логирования.
- `String` сохраняет JS-правила преобразования объектов.
- `Any` не выражает строгих требований к форматируемым данным.
