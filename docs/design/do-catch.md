# Обработка `do`/`catch`/`finally`

> **Статус в компиляторе:** не реализовано. Целевые `do`, `catch fault`, `finally` и `rethrow` отсутствуют. Компилятор поддерживает только прежний блок `try`/`catch` для ошибок на основе `enum`.

## Описание

Полный набор форм:

1. `do { ... } catch (error: Error.Variant) { ... }` для единичного варианта;
2. `catch (error: Error.Variant(field))` для связывания данных;
3. несколько `catch` в порядке проверки;
4. `catch fault (error: FaultType)` для конкретного системного отказа;
5. `catch fault (error: Fault)` для общей границы;
6. `finally { ... }` при успехе, ошибке, `return`, `break` и `continue`;
7. `rethrow` внутри обработчика;
8. распространение неподошедшей ошибки и независимость отложенных callbacks.

Внутри `do` префиксный `try` не нужен. Необработанная пользовательская ошибка должна входить в `throws`; `Fault` распространяется автоматически.

## Примеры

Формы 1–3:

```lynx
fun render(text: String): String {
  do {
    return toString(parseNumber(text))
  } catch (error: ParseError.EmptyInput) {
    return "empty"
  } catch (error: ParseError.InvalidNumber(value)) {
    return "invalid: " + value
  }
}
```

Формы 4–6:

```lynx
fun executeSafely() {
  do {
    execute()
  } catch fault (error: TypeError) {
    reportType(error)
  } catch fault (error: Fault) {
    reportFatal(error)
  } finally {
    cleanup()
  }
}
```

Форма 7:

```lynx
do {
  load()
} catch (error: LoadError.Failed) {
  rethrow
}
```

Форма 8:

```lynx
const callback = { ->
  do {
    parseNumber("wrong")
  } catch (error: ParseError.InvalidNumber(value)) {
    report(value)
  }
}
```

## Транспиляция в JavaScript

Формы 1–3 используют JS `try`/`catch` и последовательные проверки канала/варианта:

```lynx
do {
  return toString(parseNumber(text))
} catch (error: ParseError.EmptyInput) {
  return "empty"
} catch (error: ParseError.InvalidNumber(value)) {
  return "invalid: " + value
}
```

```js
try {
  return String(parseNumber(text));
} catch ($thrown) {
  if ($isDomainVariant($thrown, ParseError$EmptyInput)) {
    return "empty";
  }
  if ($isDomainVariant($thrown, ParseError$InvalidNumber)) {
    const value = $thrown.error._0;
    return "invalid: " + value;
  }
  throw $thrown;
}
```

Форма 4 нормализует системный отказ и проверяет его тип:

```lynx
do {
  execute()
} catch fault (error: TypeError) {
  reportType(error)
}
```

```js
try {
  execute();
} catch ($thrown) {
  const $fault = $normalizeFault($thrown);
  if ($fault instanceof TypeError) {
    reportType($fault);
  } else {
    throw $thrown;
  }
}
```

Форма 5 перехватывает любой `Fault`:

```lynx
do {
  execute()
} catch fault (error: Fault) {
  reportFatal(error)
}
```

```js
try {
  execute();
} catch ($thrown) {
  const error = $normalizeFault($thrown);
  reportFatal(error);
}
```

Форма 6 отображается в JS `finally`:

```lynx
do {
  execute()
} finally {
  cleanup()
}
```

```js
try {
  execute();
} finally {
  cleanup();
}
```

Форма 7 повторно выбрасывает исходное значение:

```lynx
catch (error: LoadError.Failed) {
  rethrow
}
```

```js
if ($isDomainVariant($thrown, LoadError$Failed)) {
  throw $thrown;
}
```

Форма 8 оставляет `do` внутри стрелочной функции: внешний обработчик места создания не переносится.

```lynx
const callback = { -> parseNumber("wrong") }
```

```js
const callback = () => parseNumber("wrong");
```

Ошибка будет обработана в месте вызова callback по его собственной сигнатуре, а не захвачена внешним `do` автоматически.

## Плюсы и минусы дизайна

### Плюсы

- Пользовательские и системные ошибки обрабатываются раздельно.
- `finally` работает при всех способах выхода.
- `rethrow` и общий `Fault` сохраняют причину и дают границу восстановления.

### Минусы

- Типизированные обработчики требуют runtime-проверок и нормализации.
- Несколько вариантов ошибки могут порождать длинный JS.
- Отложенные callbacks требуют собственных границ обработки.
