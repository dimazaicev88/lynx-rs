# Распространение ошибки `try`

> **Статус в компиляторе:** не реализовано. Префиксный `try expression` и `try await` отсутствуют. Текущий компилятор поддерживает прежнее постфиксное распространение ошибки через `?`.

## Описание

Полный набор форм:

1. `try call()` — распространение ошибки непосредственного выражения;
2. несколько `try` в последовательных вычислениях;
3. `try (composite expression)` — распространение из всего составного выражения;
4. `try await promise` — распространение пользовательского rejection;
5. автоматическое распространение `Fault` без `try`.

При успехе `try` возвращает обычное значение. Пользовательская ошибка досрочно выбрасывается из текущей функции и должна входить в её `throws`. Для обработки применяется `do`/`catch`. Постфиксный `?` в целевой модели для этого не используется.

## Примеры

Формы 1–2:

```lynx
fun sum(first: String, second: String): Number throws { ParseError } {
  const a = try parseNumber(first)
  const b = try parseNumber(second)
  return a + b
}
```

Форма 3:

```lynx
const total = try (parseNumber(first) + parseNumber(second))
```

Форма 4:

```lynx
const config = try await loadConfig()
```

Форма 5:

```lynx
fun read(): Config {
  return externalRead() // Fault распространяется без try.
}
```

## Транспиляция в JavaScript

Форма 1 стирается: JS `throw` естественно прерывает функцию.

```lynx
const number = try parseNumber(text)
return number
```

```js
const number = parseNumber(text);
return number;
```

Форма 2 также не создаёт обёрток:

```lynx
const a = try parseNumber(first)
const b = try parseNumber(second)
return a + b
```

```js
const a = parseNumber(first);
const b = parseNumber(second);
return a + b;
```

Форма 3 сохраняет скобки и порядок вычисления:

```lynx
const total = try (parseNumber(first) + parseNumber(second))
```

```js
const total = parseNumber(first) + parseNumber(second);
```

Форма 4 преобразуется в обычный `await`:

```lynx
const config = try await loadConfig()
```

```js
const config = await loadConfig();
```

Форма 5 не требует JS-кода: любое исключение или rejection продолжает путь автоматически.

```lynx
return externalRead()
```

```js
return externalRead();
```

## Плюсы и минусы дизайна

### Плюсы

- Досрочный выход заметен в начале выражения.
- Нет конфликта с nullable- и optional-синтаксисом.
- Простое распространение не создаёт дополнительного runtime.

### Минусы

- Несколько вызовов требуют повторения `try`.
- Область префикса в составном выражении иногда требует скобок.
- Проверка эффектов усложняется callbacks и generics.
