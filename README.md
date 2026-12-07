# Lynx

**Lynx** — экспериментальный статически типизированный язык, компилируемый в
JavaScript. Компилятор `lynxc` написан на Rust: он разбирает исходный код,
проверяет типы и генерирует JavaScript только для корректной программы.

> Проект находится в разработке. Синтаксис и поведение языка могут меняться.
> Этот документ описывает текущую реализацию; нереализованные возможности
> перечислены отдельно в разделе [Ограничения и планы](#ограничения-и-планы).

## Содержание

- [Обзор языка](#обзор-языка)
- [Быстрый старт](#быстрый-старт)
- [Основы синтаксиса](#основы-синтаксиса)
- [Переменные и области видимости](#переменные-и-области-видимости)
- [Типы](#типы)
    - [Базовые типы](#базовые-типы)
    - [`Any` и `Unknown`](#any-и-unknown)
    - [Nullable-типы](#nullable-типы)
    - [Массивы и строки](#массивы-и-строки)
- [Операторы и выражения](#операторы-и-выражения)
- [Условия и циклы](#условия-и-циклы)
- [Функции](#функции)
- [Лямбды и функциональные типы](#лямбды-и-функциональные-типы)
- [Составные типы](#составные-типы)
- [Контракты](#контракты)
- [Enum и сопоставление с образцом](#enum-и-сопоставление-с-образцом)
- [Проверяемые ошибки](#проверяемые-ошибки)
- [Метаданные и Env](#метаданные-и-env)
- [Стандартная библиотека](#стандартная-библиотека)
- [Компиляция в JavaScript](#компиляция-в-javascript)
- [Пакеты и модули](#пакеты-и-модули)
- [Командная строка](#командная-строка)
- [Диагностика ошибок](#диагностика-ошибок)
- [Ограничения и планы](#ограничения-и-планы)
- [Разработка компилятора](#разработка-компилятора)

## Обзор языка

Lynx сочетает объявления переменных и функций в стиле Kotlin, циклы в стиле Go,
варианты `enum` в стиле Rust и компиляцию в обычный JavaScript.

Основные возможности текущей версии:

- `val` и `var`, вывод типов и проверка инициализации;
- `Number`, `String`, `Boolean`, `Any`, `Unknown`, `Null`, `Void`,
  `Array<T>` и nullable-типы `T?`;
- сужение `val` и параметров по проверкам `null`, `is` и `!is`;
- выражения, условия `if` и несколько форм цикла `for`;
- именованные функции, тело-выражение, аргументы по умолчанию, именованные и
  вариадические параметры;
- функции и свойства расширения с синтаксисом `fun Type.name()` и
  `val Type.property: Type get() = ...`;
- лямбды, функциональные типы и замыкания;
- составные типы `type`, методы и инициализаторы `extend type`;
- контракты `contract` с наследованием и реализациями по умолчанию;
- generic-параметры у типов, контрактов, перечислений, методов, функций расширения
  и лямбд, включая ограничения контрактами и вывод аргументов типа;
- `enum` с единичными, структурными и кортежными вариантами;
- исчерпывающий `match` для `enum` и сопоставление произвольных значений;
- проверяемые ошибки через `throws`, `raise`, `?`, `.error(...)` и
  `try`/`catch`;
- пакеты, явные импорты, псевдонимы пакетов и видимость `public`/`private`;
- компиляция файлов проекта в связанные ES-модули;
- встроенные функции `println` и `toString`;
- диагностика с именем файла, строкой, столбцом и фрагментом исходного кода.

Программа на Lynx не требует функции `main`: инструкции верхнего уровня
выполняются последовательно.

## Быстрый старт

### Требования

- **Rust 1.85 или новее** и Cargo — для сборки компилятора;
- **Node.js** — необязательно, для запуска сгенерированного JavaScript. Runtime-тесты
  выполняются при наличии Node.js и пропускаются с сообщением, если он не найден.

### Сборка

Соберите оптимизированную версию компилятора:

```bash
cargo build --release
```

Исполняемый файл появится по пути `target/release/lynxc` (на Windows —
`target/release/lynxc.exe`).

### Первая программа

Сохраните следующий код в файле `hello.lynx`:

```lynx
fun greeting(name: String = "Lynx"): String = "Hello, " + name + "!"

println(greeting())
println(greeting(name = "world"))
```

Скомпилируйте и запустите программу:

```bash
./target/release/lynxc -o hello.js hello.lynx
node hello.js
```

Ожидаемый вывод:

```text
Hello, Lynx!
Hello, world!
```

Чтобы только проверить программу без генерации JavaScript, используйте `-check`:

```bash
./target/release/lynxc -check hello.lynx
```

В репозитории также есть расширенный пример `test.lynx`:

```bash
cargo run -- -check test.lynx
```

## Основы синтаксиса

Объявления и инструкции обычно разделяются переводом строки. Точка с запятой
необязательна, но позволяет записать несколько инструкций в одной строке:

```lynx
val first = 1
val second = 2;
val third = first + second; println(toString(third))
```

Поддерживаются однострочные и блочные комментарии:

```lynx
// Однострочный комментарий

/* Блочный
   комментарий */

val answer = 42
```

Блок `{ ... }` создаёт вложенную область видимости:

```lynx
val value = 1

{
  val value = 2
  println(toString(value)) // 2
}

println(toString(value)) // 1
```

## Переменные и области видимости

### Не переприсваиваемые переменные: `val`

`val` объявляет переменную, которую нельзя присвоить повторно. Начальное
значение обязательно:

```lynx
val answer = 42
val language: String = "Lynx"
```

Если аннотация типа отсутствует, компилятор выводит её из начального значения.
`val` запрещает повторное присваивание переменной, но не делает внутреннее
состояние значения неизменяемым.

### Изменяемые переменные: `var`

`var` разрешает повторное присваивание, но тип переменной остаётся фиксированным:

```lynx
var count = 0
count = count + 1

var total: Number = 10
total = 20
```

Для `var` можно отложить инициализацию. В этом случае аннотация типа обязательна:

```lynx
var pending: Number
pending = 5
println(toString(pending))
```

Читать переменную до присваивания нельзя. После `if` переменная считается
инициализированной только тогда, когда значение присвоено на каждом возможном
пути:

```lynx
var result: Number

if true {
  result = 1
} else {
  result = 2
}

println(toString(result))
```

Присваивание внутри цикла не гарантирует инициализацию после него, поскольку тело
цикла может не выполниться ни разу.

### Области видимости

- внутренний блок может обращаться к именам внешней области;
- вложенная область может затенять имя из внешней области;
- переменная или параметр не может конфликтовать с именем функции, в том числе
  при затенении;
- повторное объявление одного имени в той же области запрещено;
- именованные функции объявляются только на верхнем уровне программы.

При компиляции `val` преобразуется в JavaScript `const`, а `var` — в `let`.

## Типы

### Базовые типы

| Тип             | Описание                                                     |
|-----------------|--------------------------------------------------------------|
| `Number`        | Число                                                        |
| `String`        | Строка                                                       |
| `Boolean`       | `true` или `false`                                           |
| `Null`          | Тип литерала `null`                                          |
| `Array<T>`      | Массив с элементами типа `T`                                 |
| `[T]`           | Сокращённая запись `Array<T>`                                |
| `Array`         | Эквивалент `Array<Unknown>`                                  |
| `T?`            | Значение типа `T` или `null`                                 |
| `Void`          | Отсутствие возвращаемого значения у функции                  |
| `(T1, T2) -> R` | Функция с параметрами `T1`, `T2` и результатом `R`           |
| `Type<T>`       | Пользовательский тип, контракт или `enum` с аргументами типа |
| `Undefined`     | Эквивалент js undefined                                      |
| T1\|T2\|T3\|T4  | Анонимный Union type                                         |

Примеры аннотаций:

```lynx
val count: Number = 10
val name: String = "Lynx"
val ready: Boolean = true
val numbers: Array<Number> = [1, 2, 3]
val words: [String] = ["one", "two"]
var nickname: String? = null 
var nickname2: String | Null = null

var undefined:Undefined // Запрещено объявлять переменные у которых тип только Undefined
var undefined:Undefined|SomeType //  так можно
```

`Void` используется как тип результата функции. Если аннотация результата не
указана, функция также получает результат `Void`:

```lynx
fun log(value: String) {
  println(value)
}

fun logNumber(value: Number): Void {
  println(toString(value))
  return
}
```

Значения типа `Void` не существует: его нельзя использовать как тип переменной,
параметра или элемента массива. В функциональных типах `Void` допустим как тип
результата.

### `Any` и `Unknown`

Оба типа могут принимать значения любого типа, но предназначены для разных
ситуаций.

`Unknown` — безопасный тип для внешних или заранее неизвестных данных. Над
значением `Unknown` нельзя напрямую выполнять арифметические операции,
индексацию или обращение к `.length`:

```lynx
fun printExternal(value: Unknown) {
  println(toString(value))
}

printExternal(42)
printExternal("text")
```

`Any` явно выбирает динамическое поведение JavaScript. Арифметические операции
и динамические вызовы с `Any` обычно возвращают `Any`, индексация возвращает
`Any?`, а сравнения — `Boolean`:

```lynx
val dynamic: Any = 40
val result: Any = dynamic + 2
println(toString(result))
```

Правила совместимости:

- любое значение можно присвоить в `Any` или `Unknown`;
- значение `Any` можно присвоить в `Any` или `Unknown`, но не напрямую в
  конкретный тип;
- значение `Unknown` можно присвоить в `Unknown` или `Any`, но не напрямую в
  конкретный тип;
- для обычных данных предпочтителен `Unknown`, а `Any` стоит использовать только
  там, где динамическое поведение необходимо.

Проверки `is` и `!is` сужают `Unknown` и `Any` для `val` и параметров:

```lynx
fun describe(value: Unknown): String {
  if value is String {
    return value
  }
  return "not a string"
}
```

На истинной ветви `is` значение получает проверяемый тип. Оператор `!is` даёт
аналогичное сужение на ложной ветви. Поддерживаются проверки `Number`, `String`,
`Boolean`, `Null`, `Array` и не-generic составных типов. Проверка `is Array`
сужает значение до `Array<Unknown>`: тип элементов во время выполнения неизвестен.
Generic-типы, контракты и `enum` в `is` не поддерживаются.

### Nullable-типы

Обычный тип `T` не допускает `null`. Тип `T?` обозначает значение типа `T` или
`null`:

```lynx
val requiredName: String = "Lynx"
val optionalName: String? = null
val anotherName: String? = "world"
```

Nullable-тип не делает параметр необязательным. В следующем примере аргумент
обязателен, хотя может быть равен `null`:

```lynx
fun printName(name: String?) {
  println(toString(name))
}

printName(null)
printName("Lynx")
```

Значение `T?` нельзя напрямую использовать там, где требуется `T`. В частности,
к нему нельзя применять арифметические операторы, индексацию или `.length` без
сужения типа.

Для `val` и параметров проверки `value != null` и `value == null` сужают тип на
соответствующих путях выполнения, в том числе после раннего `return`:

```lynx
fun length(value: String?): Number {
  if value == null {
    return 0
  }
  return value.length
}
```

Сужение учитывается в ветвях `if`, телах циклов и правой части `&&` или `||`:

```lynx
fun notEmpty(value: String?): Boolean {
  return value != null && value.length > 0
}
```

После `if` без `else` исходный тип сохраняется, если выполнение может продолжиться
по обеим ветвям. Для изменяемых `var`, полей и элементов массивов сужение пока не
выполняется. Операторы `?.`, `??` и `!!` также отсутствуют.

`null` можно присвоить в `Null`, nullable-тип, `Any` или `Unknown`.

### Массивы и строки

Массивы создаются литералами:

```lynx
val numbers: Array<Number> = [1, 2, 3]
val empty: Array<Number> = []
val size: Number = numbers.length
val first: Number? = numbers[0]
```

Тип литерала выводится по элементам:

```lynx
val numbers = [1, 2, 3]       // Array<Number>
val mixed = [1, "two"]       // Array<Unknown>
val nullable = [1, null]     // Array<Number?>
val empty = []                // Array<Unknown>
```

Если хотя бы один элемент имеет тип `Any`, литерал получает тип `Array<Any>`.
Если ожидаемый тип указан явно, пустой литерал использует его:

```lynx
val dynamic: Any = 1
val values = [dynamic, "text"] // Array<Any>
val empty: Array<String> = []  // Array<String>
```

Индекс должен иметь тип `Number` или `Any`. Индексация всегда возвращает
nullable-значение: при выходе за границы результатом является `null`:

```lynx
val numbers = [10, 20]
val first: Number? = numbers[0]
val missing: Number? = numbers[100]

if first != null {
  println(toString(first))
}
```

Тот же принцип действует для строк:

```lynx
val word = "Lynx"
val firstCharacter: String? = word[0]
val length: Number = word.length
```

Строки индексируются по кодовым единицам UTF-16, как в JavaScript. Результат
`word[i]` содержит одну кодовую единицу, которая не всегда соответствует целому
символу Unicode или графеме. `.length` возвращает количество кодовых единиц.

## Операторы и выражения

Операторы перечислены в порядке убывания приоритета:

| Приоритет | Операторы                                                                           |
|-----------|-------------------------------------------------------------------------------------|
| 1         | Вызов `f(x)`, индексация `a[i]`, свойство `a.length`, распространение ошибки `f()?` |
| 2         | Унарные `+`, `-`, `!`                                                               |
| 3         | `*`, `/`, `%`                                                                       |
| 4         | `+`, `-`                                                                            |
| 5         | `<`, `<=`, `>`, `>=`, `is`, `!is`                                                   |
| 6         | `==`, `!=`, `===`, `!==`                                                            |
| 7         | `&&`                                                                                |
| 8         | `                                                                                   ||` |

Скобки изменяют порядок вычисления:

```lynx
val result = -(1 + 2) * 3
val ready = !false || 1 < 2 && 3 >= 3
```

`-`, `*`, `/`, `%` и упорядочивающие сравнения работают с числами. Оператор `+`
складывает числа или выполняет строковую конкатенацию:

```lynx
val sum = 20 + 22
val message = "Result: " + 42
```

`&&` и `||` принимают `Boolean` и вычисляют правый операнд только при
необходимости. Оператор `!` выполняет логическое отрицание. `Any` сохраняет
динамическое поведение без полной статической проверки.

Равенство строгое, без неявного преобразования типов. `==` и `===` эквивалентны,
как и `!=` с `!==`:

- числа, строки и булевы значения сравниваются по значению;
- `null` равен только `null`;
- массивы, функции и объекты сравниваются по ссылке;
- сравнение несовместимых статических типов вызывает ошибку компиляции;
- для `Any` и `Unknown` результат определяется во время выполнения.

## Условия и циклы

### Условный оператор `if`

Скобки вокруг условия не требуются, фигурные скобки обязательны. Условие должно
иметь тип `Boolean` (`Any` сохраняет динамическое поведение):

```lynx
fun sign(value: Number): String {
  if value > 0 {
    return "positive"
  } else if value < 0 {
    return "negative"
  } else {
    return "zero"
  }
}

println(sign(1))
println(sign(-1))
println(sign(0))
```

Выполняется только первая подходящая ветвь. Каждая ветвь создаёт собственную
область видимости.

### Цикл с условием

Такой цикл повторяет тело, пока условие истинно:

```lynx
var i = 0

for i < 3 {
  println(toString(i))
  i = i + 1
}
```

### Трёхчастный цикл

Трёхчастная форма содержит инициализацию, условие и пост-инструкцию:

```lynx
for var i = 0; i < 3; i = i + 1 {
  println(toString(i))
}
```

Переменная, объявленная в инициализации, видна только внутри цикла.
Пост-инструкцией может быть присваивание или вызов функции. Условие можно
опустить.

### Бесконечный цикл, `break` и `continue`

`for { ... }` обозначает бесконечный цикл. `break` завершает ближайший цикл,
а `continue` переходит к следующей итерации:

```lynx
var i = 0

for {
  i = i + 1
  if i == 2 {
    continue
  }
  if i > 3 {
    break
  }
  println(toString(i))
}
```

## Функции

### Объявление функции

Общий синтаксис:

```text
fun имя(параметр: Тип, параметр: Тип = значение): ТипРезультата {
  ...
  return выражение
}

fun имя(параметры): ТипРезультата = выражение
```

Все параметры должны иметь аннотацию типа. Тип результата можно опустить — тогда
функция имеет тип `Void`:

```lynx
fun add(a: Number, b: Number): Number {
  return a + b
}

fun printSum(a: Number, b: Number) {
  println(toString(add(a, b)))
}

printSum(2, 3)
```

Функция с телом-выражением эквивалентна блоку с одним `return`:

```lynx
fun square(value: Number): Number = value * value
fun isPositive(value: Number): Boolean = value > 0

println(toString(square(4)))
println(toString(isPositive(1)))
```

Последнее выражение обычного блока не возвращается неявно. Функция с результатом
`Void` должна иметь блочное тело: форма `= выражение` для неё запрещена.
В функции с результатом, отличном от `Void`, каждый достижимый путь должен
вернуть значение либо завершиться через `raise` или распространение ошибки.

Пустой `return` допустим только в функции с результатом `Void`. В функции с
результатом `Void` инструкция `return выражение` запрещена.

Сигнатуры собираются до проверки тел, поэтому доступны рекурсия, вызов функций,
объявленных ниже, и взаимная рекурсия.

### Параметры по умолчанию

Значение по умолчанию задаётся через `=` и проверяется на совместимость с типом
параметра. Оно может ссылаться на ранее объявленные параметры:

```lynx
fun wrap(prefix: String, value: String = prefix): String = prefix + value

println(wrap("id"))
println(wrap("id", "42"))
```

### Именованные аргументы

Lynx поддерживает позиционные и именованные аргументы:

```lynx
fun add(a: Number, b: Number = 1): Number = a + b

val first = add(1, 2)
val second = add(1)
val third = add(b = 5, a = 2)
```

Правила вызова:

- позиционный аргумент не может идти после именованного;
- один параметр нельзя передать дважды;
- все обязательные параметры должны получить аргумент;
- именованные аргументы переставляются в позиционные при генерации JavaScript;
- выражения аргументов вычисляются слева направо уже после перестановки, поэтому
  перестановка может изменить порядок побочных эффектов;
- если пропущен параметр со значением по умолчанию, компилятор подставляет
  JavaScript `undefined`.

Например:

```lynx
fun second(a: Number = 1, b: Number = 2): Number = b

val result = second(b = 5)
// JavaScript: second(undefined, 5)
// undefined активирует a = 1; b = 5; результат: 5
```

### Вариадические параметры

Вариадический параметр записывается через `...` после типа:

```lynx
fun first(numbers: Number...): Number? = numbers[0]

val value = first(1, 2, 3)
val missing = first()
```

Он должен быть последним и единственным вариадическим параметром, не может иметь
значения по умолчанию и не может быть передан по имени. Внутри функции `numbers`
имеет тип `Array<Number>`; в JavaScript используется rest-параметр `...numbers`.

### Функции расширения

Функция расширения добавляет операцию, которую можно вызвать через получатель,
не изменяя объявление его типа. Получатель указывается перед именем через точку,
а внутри тела доступен как `self`:

```lynx
type UserDto {
  uid: String
  login: String
}

type UserModel {
  uid: String
  login: String
}

fun UserDto.toModel(): UserModel = UserModel {
  uid: self.uid
  login: self.login
}

val dto = UserDto { uid: "1", login: "Lynx" }
val model = dto.toModel()
println(model.login)
```

Расширения объявляются только на верхнем уровне. Поддерживаются обычные параметры,
значения по умолчанию, именованные и вариадические аргументы, блочное тело,
тело-выражение и `throws`:

```lynx
fun Number.plus(value: Number = 1): Number = self + value

val result = 2.plus(value = 3)
println(toString(result))
```

Как и в Kotlin, расширение не изменяет класс получателя и не переопределяет его
виртуальные методы. Выбор расширения выполняется статически по типу выражения:

- обычный метод типа или контракта имеет приоритет над расширением;
- одинаковые имена разрешены для разных получателей;
- если подходят несколько получателей, выбирается наиболее специфичный;
- если однозначно выбрать расширение нельзя, компилятор сообщает о неоднозначности;
- вызвать расширение как обычную функцию без получателя нельзя.

Получателем может быть встроенный, составной, контрактный, `enum`, generic- или
nullable-тип.

### Generic-функции расширения

Собственные параметры типа указываются после `fun` и могут использоваться в получателе,
параметрах, результате и ограничениях:

```lynx
type Box<T> {
  value: T
}

fun <T, R> Box<T>.map(transform: (T) -> R): Box<R> =
  Box { value: transform(self.value) }

val strings: Box<String> = Box { value: 42 }.map(
  { value: Number -> toString(value) }
)
```

Аргументы типа выводятся из получателя, аргументов вызова и ожидаемого результата.
Повторные вхождения одного параметра в получателе должны быть согласованы: расширение
`Pair<T, T>` нельзя вызвать для `Pair<Number, String>`. Nullable-получатели и
ограничения контрактами поддерживаются. Выведенные аргументы проверяются на
соответствие ограничениям.

Конкретный получатель имеет приоритет над generic-шаблоном, а структурный шаблон вроде
`Box<T>` — над произвольным `T`. Объявления, отличающиеся только именами параметров
получателя (`Box<T>` и `Box<U>`), считаются дубликатами.

### Свойства расширения

Свойство расширения вычисляется геттером и не создаёт нового поля в объекте.
У `val` обязательно объявляется `get()` с телом-выражением или блоком:

```lynx
type User {
  name: String
}

val User.displayName: String get() = "User: " + self.name

val user = User { name: "Lynx" }
println(user.displayName)
```

Изменяемое свойство расширения объявляется через `var` и должно иметь геттер и
сеттер. Параметр сеттера имеет тип свойства; его имя обычно `value`:

```lynx
type Counter {
  var value: Number
}

var Counter.double: Number
  get() = self.value * 2
  set(value) {
    self.value = value / 2
  }

val counter = Counter { value: 3 }
println(toString(counter.double))
counter.double = 10
println(toString(counter.value))
```

Свойство расширения не имеет backing field и не может иметь инициализатор.
Присваивание `val`-свойству запрещено. Обычное поле типа имеет приоритет над
одноимённым расширением, включая проверку его изменяемости. Геттер и сеттер
проверяются как функции: геттер должен возвращать тип свойства на каждом пути,
а сеттер имеет результат `Void`.

## Лямбды и функциональные типы

Лямбда записывается в фигурных скобках: типизированные параметры, `->` и одно
выражение, результат которого возвращается:

```lynx
val sum = { x: Number, y: Number -> x + y }
val total = sum(1, 5)
println(toString(total))
```

Тип можно указать явно:

```lynx
val sum: (Number, Number) -> Number = { x: Number, y: Number -> x + y }
```

Функциональные типы допустимы в параметрах и результатах функций. Именованную
функцию можно передавать как значение:

```lynx
fun increment(value: Number): Number = value + 1

fun apply(action: (Number) -> Number, value: Number): Number = action(value)

val result = apply(increment, 41)
println(toString(result))
```

Лямбда без параметров записывается как `{ -> 42 }`. Лямбды поддерживают замыкания:

```lynx
val outer = { x: Number -> { y: Number -> x + y } }
val addOne = outer(1)
val result = addOne(41)
println(toString(result))
```

### Generic-лямбды

Параметры типа лямбды указываются после открывающей фигурной скобки:

```lynx
val identity = { <T> value: T -> value }

val number: Number = identity(42)
val text: String = identity("Lynx")

val apply = { <T, R> value: T, transform: (T) -> R ->
  transform(value)
}

val incremented: Number = apply(41, { value: Number -> value + 1 })
```

Тип лямбды выводится отдельно для каждого вызова из аргументов и ожидаемого результата.
Ограничения записываются как `<T: Contract>` и проверяются при вызове. Generic-лямбды
поддерживают вложенные замыкания и могут использовать параметры внешнего метода или
внешней лямбды.

Обобщённый функциональный тип записывается аналогично:

```lynx
val aliased: <R>(R) -> R = identity

fun applyNumber(action: (Number) -> Number, value: Number): Number = action(value)
val result = applyNumber(identity, 41)
```

Имена параметров не влияют на совместимость: `<T>(T) -> T` и `<R>(R) -> R`
эквивалентны. Generic-функция может быть инстанцирована в конкретный функциональный
тип, если сигнатуры совместимы и выполнены ограничения. Обратное присваивание
мономорфной функции к generic-типу не разрешается.

Текущие ограничения лямбд:

- тело состоит из одного выражения; блок и `return` недоступны;
- все параметры должны иметь типы;
- значения по умолчанию и вариадические параметры не поддерживаются;
- тело должно производить значение, поэтому вызов функции с результатом `Void`
  не может быть результатом лямбды;
- именованные аргументы при вызове функции-значения не поддерживаются;
- вызывать можно только имя функции или переменной: вызов произвольного
  выражения, например `functions[0](1)`, пока недоступен.

## Составные типы

`type` определяет составной тип с полями. Поле без модификатора неизменяемо,
а `var` задаёт изменяемое поле. Модификатор `val` в полях не используется:

```lynx
type User {
  name: String
  var age: Number = 0
}

val user = User { name: "Lynx" }
user.age = 4
println(user.name)
println(toString(user.age))
```

Поля со значениями по умолчанию можно опускать в литерале. Остальные поля
обязательны. Тип без полей можно объявить без фигурных скобок:

```lynx
type File

val file = File {}
```

Поля, которые могут быть Undefined можно обьявить с помощью сокращённого синтаксиса:

```lynx
type SomeType{
    field: Undefined|String
}
//Эквивалент
type SomeType{
    field?: String
}
```

### Инициализаторы и методы

Блок `extend type` добавляет инициализатор `init`, методы экземпляра и
static-методы. Внутри метода текущий экземпляр доступен как `self`:

```lynx
type User {
  name: String
  var age: Number = 0
}

extend type User {
  init(name: String, age: Number) {
    self.name = name
    self.age = age
  }

  fun describe(): String = self.name + ": " + toString(self.age)

  static fun kind(): String = "user"
}

val user = User(name = "Lynx", age = 4)
println(user.describe())
println(User.kind())
```

Вызов `Type(...)` доступен только для типа, у которого есть хотя бы один блок
`extend type`. Если объявлен явный `init`, используются его параметры, а литерал
`Type { ... }` запрещён. Так нельзя обойти проверки инициализатора.

Если `extend type` есть, но `init` не объявлен, вызов без аргументов разрешён
только для типа без полей:

```lynx
type Db
extend type Db {}

val db = Db()
```

Если у типа есть поля, для вызова `Type(...)` необходимо явно объявить `init`.
Без `init` такой тип создаётся литералом `Type { ... }`. Если ни одного
`extend type` нет, вызов через `()` запрещён даже для пустого типа; используйте
`Type {}`.

Каждое поле без значения по умолчанию должно быть инициализировано на каждом пути
`init`. Неизменяемое поле можно присвоить в `init` один раз; после завершения
инициализации его переприсваивание запрещено.

Транспиляция в js:

```lynx
type Db
extend type Db {}
```

Транспилируется в js:

```js
const db = {}
```

```lynx
type Db
extend type Db {
 login:String 
 password:String   
}
```

Транспилируется в js:

```js
const db = {
    login: undefined
    password: undefined
}
```

```lynx
type Db
extend type Db {
 login:String="" 
 password:String=""   
}
```

Транспилируется в js:

```js
const db = {
    login: "",
    password: "",
}
```

```js
type
User
{
    name: String
    var age: Number = 0
}

extend
type
User
{
    init(name
:
    String, age
:
    Number
)
    {
        self.name = name
        self.age = age
    }

    fun
    describe()
:
    String = self.name + ": " + toString(self.age)

    static
    fun
    kind()
:
    String = "user"
}
```

Конвертируется в js с классами и методами

### Generic-типы

Параметры типа перечисляются после имени. Generic `extend type` повторяет
параметры объявленного типа:

```lynx
type Box<T> {
  value: T
}

extend type Box<T> {
  fun get(): T = self.value

  static fun of(value: T): Box<T> = Box { value: value }
}

val box = Box.of(value = 42)
val value: Number = box.get()
println(toString(value))
```

Аргументы generic-типа проверяются во время компиляции и не попадают в
JavaScript.

### Ограничения generic-параметров

После имени параметра через `:` указывается контракт, который должен реализовать
аргумент типа. Несколько обязательных контрактов перечисляются через `+`:

```lynx
contract Contract1 {}
contract Contract2 {}

type SomeType<T: Contract1 + Contract2> {
  buffer: Any = null
  length: Number = 0
  someValue: T
}

type Implementation
extend type Implementation : Contract1, Contract2 {}

extend type SomeType<T: Contract1 + Contract2> {
  fun get(): T = self.someValue
}

val value = SomeType { someValue: Implementation {} }
println(toString(value.length))
```

Для одного ограничения используется сокращённая форма `SomeType<T: Contract1>`.
Ограничения можно объявлять у generic-параметров типов, контрактов и `enum`, а также
у собственных параметров методов и функций расширения.

Компилятор проверяет каждый аргумент независимо от того, указан он явно (`SomeType<Implementation>`) или выведен из
значения. Реализация дочернего
контракта засчитывается как реализация всех его родителей. Тип `Implementation`
выше подходит, а `SomeType<Number>` вызовет ошибку, потому что `Number` не
реализует `Contract1` и `Contract2`.

В качестве ограничений разрешены только контракты, не конкретные типы или
примитивы. Generic `extend type` повторяет имена параметров и их ограничения,
как в методе `get` выше.

Ограничения стираются вместе с остальной информацией generic-типов и не создают
дополнительных проверок в JavaScript.

### Generic-методы типов

Метод в `extend type` может объявлять собственные параметры типа после `fun`. Они
дополняют параметры содержащего типа и поддерживают ограничения контрактами:

```lynx
type Box<T> {
  value: T
}

extend type Box<T> {
  fun <R> map(transform: (T) -> R): Box<R> =
    Box { value: transform(self.value) }

  static fun <R> of(value: R): Box<R> = Box { value: value }
}

val numbers = Box.of(42)
val strings: Box<String> = numbers.map(
  { value: Number -> toString(value) }
)
```

Аргументы типа выводятся из получателя, фактических аргументов и ожидаемого типа
результата. Поддерживаются instance- и static-методы, именованные аргументы, значения
по умолчанию, variadic-параметры и подстановка типов в `throws`. Выведенные аргументы
проверяются на соответствие ограничениям. Если тип нельзя вывести, компилятор сообщает
`cannot infer generic argument`.

Для static-метода неиспользуемые параметры содержащего типа не требуют вывода. В
примере `Box.of(42)` выводится только собственный параметр `R`, даже если метод
объявлен внутри `extend type Box<T>`. Явные аргументы типа при вызове, например
`map<String>(...)`, пока не поддерживаются.

## Контракты

Контракт задаёт обязательные свойства и поведение без состояния. Метод без тела —
абстрактный; метод с телом предоставляет реализацию по умолчанию:

```lynx
contract Named {
  name: String
  fun describe(): String
}

contract Serializable : Named {
  fun serialize(): String = self.describe()
}

type User {
  name: String
}

extend type User : Serializable {
  fun describe(): String = "named " + self.name
}

fun render(value: Named): String = value.describe()

val user = User { name: "Lynx" }
println(user.serialize())
println(render(user))
```

Реализация объявляется через `extend type Type : Contract`. Ключевое слово
`override` не используется.

Правила контрактов:

- контракт наследует свойства и методы родительских контрактов;
- реализация дочернего контракта автоматически является реализацией родительских;
- тип обязан предоставить все свойства и абстрактные методы;
- методы с реализацией по умолчанию можно не переопределять;
- если два контракта предоставляют конфликтующие реализации одного метода, тип
  должен определить собственную реализацию;
- значение конкретного типа можно передавать там, где ожидается реализованный им
  контракт;
- контракты существуют только во время компиляции: реализации по умолчанию
  копируются в сгенерированные классы типов.

Контракты могут быть generic:

```lynx
contract Boxed<T> {
  value: T
  fun get(): T = self.value
}

type Box<T> {
  value: T
}

extend type Box<T> : Boxed<T> {}

fun readBoxed(value: Boxed<Number>): Number = value.get()

val box = Box { value: 42 }
println(toString(readBoxed(box)))
```

## Enum и сопоставление с образцом

### Объявление `enum`

`enum` определяет один тип с несколькими именованными вариантами. Вариант может
содержать дополнительные данные:

```lynx
enum Message {
  Quit,
  Move { x: Number, y: Number },
  Write(String),
  ChangeColor(Number, Number, Number),
}

val quit = Message.Quit
val move = Message.Move(x = 10, y = 20)
val write = Message.Write("Hello")
val color = Message.ChangeColor(255, 128, 0)
```

Поддерживаются три формы вариантов:

- **единичный** — `Quit`, не содержит данных;
- **структурный** — `Move { x: Number, y: Number }`, содержит именованные поля;
- **кортежный** — `Write(String)`, содержит позиционные значения.

Все варианты `Message` имеют тип `Message`, а не отдельные несовместимые типы.

### `match` для `enum`

`match` — выражение, которое разбирает значение по вариантам и связывает их данные
с переменными:

```lynx
enum Message {
  Quit,
  Move { x: Number, y: Number },
  Write(String),
  ChangeColor(Number, Number, Number),
}

fun render(message: Message): String {
  return match message {
    Message.Quit -> "quit",
    Message.Move { x, y } -> "move to " + toString(x) + ", " + toString(y),
    Message.Write(text) -> text,
    Message.ChangeColor(_, _, blue) -> "blue: " + toString(blue),
  }
}

println(render(Message.Write("Hello")))
```

Правила:

- результат `match` получает общий тип результатов ветвей; несовместимые типы
  дают `Unknown`;
- сопоставление `enum` должно быть исчерпывающим;
- `_` обозначает универсальный образец или игнорируемое поле;
- поля структурного варианта можно записывать сокращённо: `{ x, y }` вместо
  `{ x = x, y = y }`;
- структурный образец должен перечислять все поля варианта; ненужное поле
  записывается как `{ x = _ }`, сокращение `..` не поддерживается;
- полю можно дать другое локальное имя: `{ x = horizontal }`;
- переменные образца доступны только внутри соответствующей ветви;
- ветви не проваливаются друг в друга и не требуют `break`.

Универсальный образец обрабатывает все оставшиеся варианты:

```lynx
enum Message {
  Quit,
  Write(String),
}

val message = Message.Quit
val description = match message {
  Message.Write(text) -> text,
  _ -> "other message",
}
```

### Generic `enum`

Перечисления могут иметь параметры типа:

```lynx
enum Either<L, R> {
  Left(L),
  Right(R),
}

fun describe(value: Either<Number, String>): String {
  return match value {
    Either.Left(number) -> "number: " + toString(number),
    Either.Right(text) -> "string: " + text,
  }
}

val left: Either<Number, String> = Either.Left(42)
val right: Either<Number, String> = Either.Right("ok")
println(describe(left))
println(describe(right))
```

### Сопоставление произвольных значений

`match` также принимает числа, строки, `Boolean`, `null` и другие значения.
Образцом может быть литерал, переменная или выражение:

```lynx
fun encodingName(number: Number): String {
  return match number {
    0 -> "Raw",
    1 -> "CopyRect",
    -260 -> "TightPNG",
    _ -> "unknown encoding: " + toString(number),
  }
}

println(encodingName(0))
```

Для таких образцов используется строгое сравнение `===`. Тип образца должен быть
совместим с типом сопоставляемого значения. Поскольку компилятор не может доказать
исчерпываемость произвольных значений, завершающая ветвь `_` обязательна. Массивы,
объекты и функции сравниваются по ссылке, а не по содержимому.

## Проверяемые ошибки

Lynx явно отделяет успешный результат функции от возможных ошибок. Тип успешного
результата указывается после `:`, а допустимые enum-типы ошибок — в `throws`:

```lynx
enum ParseError {
  InvalidNumber(String),
}

fun parseNumber(text: String): Number throws { ParseError } {
  if text == "42" {
    return 42
  }
  raise ParseError.InvalidNumber(text)
}
```

Компилятор не позволяет поднять или молча распространить ошибку, не перечисленную
в `throws`. В `throws` можно указывать только типы `enum`.

### `raise`

`raise` завершает выполнение функции и передаёт ошибку вызывающей стороне. Ошибка
может быть единичным, кортежным или структурным вариантом `enum`, поэтому вместе с
ней сохраняются связанные данные.

### Распространение ошибки: `?`

Постфиксный `?` возвращает успешное значение либо досрочно завершает текущую
функцию с той же ошибкой:

```lynx
enum ParseError {
  InvalidNumber(String),
}

fun parseNumber(text: String): Number throws { ParseError } {
  if text == "42" {
    return 42
  }
  raise ParseError.InvalidNumber(text)
}

fun loadNumber(text: String): Number throws { ParseError } {
  return parseNumber(text)?
}
```

Каждый распространяемый тип должен входить в `throws` текущей функции. Неявных
преобразований между типами ошибок нет. Оператор `?` относится к ошибкам и не
заменяет проверки nullable-типов.

### Контекст ошибки

`.error(message)` добавляет человекочитаемый контекст, сохраняя исходный тип и
вариант ошибки:

```lynx
enum ParseError {
  InvalidNumber(String),
}

fun parseNumber(text: String): Number throws { ParseError } {
  if text == "42" {
    return 42
  }
  raise ParseError.InvalidNumber(text)
}

fun loadNumber(text: String): Number throws { ParseError } {
  return parseNumber(text).error("loading number")?
}
```

Несколько вложенных вызовов `.error(...)` образуют цепочку контекстов.

### Обработка через `try`/`catch`

Функция без подходящего `throws` обязана обработать ошибку явно:

```lynx
enum ParseError {
  InvalidNumber(String),
}

fun parseNumber(text: String): Number throws { ParseError } {
  if text == "42" {
    return 42
  }
  raise ParseError.InvalidNumber(text)
}

fun describeNumber(text: String): String {
  try {
    val number = parseNumber(text)
    return "Parsed number: " + toString(number)
  } catch (error: ParseError.InvalidNumber(value)) {
    return "Invalid number: " + value
  }
}

println(describeNumber("42"))
println(describeNumber("wrong"))
```

`catch` выбирается по типу и, при необходимости, по варианту ошибки. Типы из
`throws` должны быть покрыты обработчиками либо перечислены в `throws` текущей
функции. Для сложного разбора ошибки внутри `catch` можно использовать
исчерпывающий `match`.

В функциональном типе набор ошибок записывается после типа результата:

```lynx
enum ParseError {
  InvalidNumber(String),
}

fun parseNumber(text: String): Number throws { ParseError } {
  if text == "42" {
    return 42
  }
  raise ParseError.InvalidNumber(text)
}

val parser: (String) -> Number throws { ParseError } = {
  text: String -> parseNumber(text)?
}
```

## Метаданные и Env

Встроенная compile-time схема `core.Env` доступна через `@Env` без импорта. Она
помечает поля типа, для которых компилятор генерирует статический метод `fromEnv()`:

```lynx
type Config {
    @Env(name = "DB_HOST")
    dbHost: String

    @Env(name = "DB_PORT")
    dbPort: Number = 5432

    @Env(name = "DB_PROXY")
    proxy: String?

    @Env(name = "DB_DEBUG")
    debug: Boolean = false
}
```

Метод возвращает `Config` и имеет проверяемую ошибку `EnvError`:

```lynx
fun loadConfig(): String {
    try {
        val config = Config.fromEnv()
        return config.dbHost + ":" + toString(config.dbPort)
    } catch (error: EnvError.Missing(variable, field)) {
        return "Missing " + variable + " for " + field
    } catch (error: EnvError) {
        return "Invalid environment value"
    }
}
```

Правила чтения:

- `name` задаёт имя переменной `process.env`; каждая переменная читается один раз;
- non-nullable поле обязательно по умолчанию, `required = false` разрешено только при
  наличии default;
- nullable-поле optional и получает `null`, если переменная отсутствует;
- default поля используется, если переменная отсутствует;
- `Number` должен быть непустым конечным числом, иначе возникает
  `EnvError.InvalidNumber`;
- `Boolean` принимает только строки `"true"` и `"false"`, иначе возникает
  `EnvError.InvalidBoolean`.

Варианты `Missing`, `InvalidNumber` и `InvalidBoolean` содержат имя переменной и поля;
ошибки преобразования дополнительно содержат исходное значение. Аннотации и схема
полностью стираются: runtime-таблицы metadata и reflection в JavaScript не
добавляются.

### Runtime metadata и reflection

Схема, значения которой нужны программе во время выполнения, объявляется с модификатором
`runtime`:

```lynx
runtime metadata Route targets[Type, TypeField] {
    path: String
}

@Route("/config")
type Config {
    @Route("/host")
    host: String
}

val info: TypeInfo = metadataOf(Config)
val route: Route? = info.get<Route>()
if route != null {
    println(route.path)
}

val field = info.field("host")
if field != null {
    println(field.has<Route>())
}
```

`metadataOf` принимает имя типа или контракта. Дескрипторы поддерживают типизированные
intrinsic-операции `get<M>(): M?`, `all<M>(): Array<M>` и `has<M>(): Boolean`. `TypeInfo`
предоставляет `fields`, `extensions` и `field(name)`; `ContractInfo` и `ExtensionInfo` —
`methods` и `method(name)`. `FieldInfo` и `MethodInfo` содержат `name`. Поиск члена с
неизвестным именем возвращает `null`.

Обращение к обычной compile-time схеме через reflection является ошибкой компиляции.
В JavaScript попадают только значения схем, фактически запрошенных через `get`, `all` или
`has`; единого реестра проекта и runtime-классов для контрактов не создаётся. Метаданные
контракта, реализации и разных блоков `extend type` не наследуются и не объединяются.

## Стандартная библиотека

Минимальная стандартная библиотека доступна без импорта:

| Функция                | Результат | Назначение                                   |
|------------------------|-----------|----------------------------------------------|
| `println(value: Any)`  | `Void`    | Вывести значение в stdout с переводом строки |
| `toString(value: Any)` | `String`  | Преобразовать значение в строку              |

```lynx
val answer = 42
println("Answer: " + toString(answer))
```

В JavaScript `println` преобразуется в `console.log`, а `toString` — в `String`.
Встроенные функции нельзя переобъявить.

## Компиляция в JavaScript

Компилятор стирает аннотации типов, generic-параметры, контракты и объявления
`throws`. Основные преобразования:

| Lynx                            | JavaScript                               |
|---------------------------------|------------------------------------------|
| `val`, `var`                    | `const`, `let`                           |
| `fun`                           | `function`                               |
| функция или свойство расширения | функция с получателем в первом аргументе |
| лямбда                          | стрелочная функция                       |
| `type`, `extend type`           | `class`, конструктор и методы            |
| `init`, `self`                  | `constructor`, `this`                    |
| `enum` с данными                | отдельные классы вариантов               |
| единичный вариант `enum`        | общий неизменяемый объект                |
| `match` по `enum`               | `switch` по служебному полю `$tag`       |
| `match` по значениям            | цепочка `if`/`else if` и `===`           |
| `raise`, `try`/`catch`          | `throw`, `try`/`catch`                   |
| `println`, `toString`           | `console.log`, `String`                  |

Например, программа:

```lynx
val answer: Number = 42
println("Answer: " + toString(answer))
```

преобразуется в:

```js
const answer = 42;
console.log("Answer: " + String(answer));
```

Для каждого варианта `enum` с данными создаётся класс, хранящий только поля этого
варианта и служебное числовое поле `$tag`. Кортежные поля получают имена `_0`,
`_1` и так далее; структурные поля сохраняют исходные имена. Единичный вариант
представлен одним общим объектом и не требует повторных выделений памяти.

Безопасная индексация массива или строки компилируется с подстановкой `null`,
если обращение вернуло JavaScript `undefined`.

## Пакеты и модули

Пакет задаёт пространство имён и должен соответствовать расположению файла внутри
корня исходников. Объявление `package` ставится первым, импорты следуют за ним:

```text
src/
  app/
    main/Main.lynx       // package app.main
    user/UserDto.lynx    // package app.user
    user/UserModel.lynx  // package app.user
```

Каждый файл является отдельным модулем. Публичные объявления одного пакета доступны
друг другу без импорта. Между пакетами используются явные импорты:

```text
package app.main

import app.user.UserService
import app.user.{UserDto, UserModel}
import app.user as user
```

Первая форма импортирует одно объявление, вторая — несколько. Псевдоним позволяет
использовать квалифицированные обращения:

```text
val service = user.UserService(repository)
```

Импортировать можно типы, контракты, `enum`, функции, функции и свойства
расширения. Расширения не становятся глобальными: из другого пакета их нужно
импортировать по имени либо подключить пакет через псевдоним.

### Видимость

По умолчанию объявления имеют видимость `public`. Ключевое слово `private`
ограничивает объявление текущим файлом:

```text
public type UserModel { ... }
private fun validate() { ... }
```

Приватные объявления недоступны другим файлам даже в том же пакете. В первой
версии модульной системы `private` не применяется к `extend type`; его методы
следуют видимости основного типа.

Автоматически доступны только объявления из core: сейчас это `println` и
`toString`. Другие пакеты не добавляют имена в глобальную область.

Циклы импортов запрещены. Каждый загруженный JavaScript-модуль выполняется
средой ES modules не более одного раза, зависимости загружаются перед модулем,
который их использует. Компилятор создаёт импорты для фактически используемых
runtime-объявлений; ссылки, существующие только в аннотациях типов, стираются.

### Выходные файлы

Для проекта каждый `.lynx`-файл преобразуется в отдельный `.js`-файл с сохранением
структуры пакетов. Публичные объявления получают `export`, а внутренние
квалифицированные имена преобразуются в уникальные JavaScript-идентификаторы.
Например, `app.user.UserModel` может быть представлен как `app$user$UserModel`.

Например, `app/main/Main.lynx` импортирует `app/user/UserModel.lynx` так:

```js
import {app$user$UserModel} from "../user/UserModel.js";
```

Запускать результат следует в среде с поддержкой ES modules. В Node.js для этого
можно использовать `.mjs`, настройку `type: "module"` или соответствующий флаг
командной строки.

## Командная строка

```text
lynxc [опции] <файл.lynx|->
```

| Опция          | Назначение                                             |
|----------------|--------------------------------------------------------|
| `-o <путь>`    | Записать один модуль в `.js`-файл или проект в каталог |
| `-check`       | Только проверить программу, не генерировать JavaScript |
| `-version`     | Вывести версию компилятора                             |
| `-h`, `--help` | Показать краткую справку                               |

Опции можно располагать до или после имени исходного файла:

```bash
./target/release/lynxc test.lynx -o test.js
./target/release/lynxc src/app/main/Main.lynx -o build
```

Для многофайлового проекта `-o` обязателен и задаёт выходной каталог. Один модуль
можно записать в указанный `.js`-файл.

По умолчанию JavaScript одиночного модуля выводится в stdout:

```bash
./target/release/lynxc test.lynx
```

Для чтения программы из stdin передайте `-`:

```bash
./target/release/lynxc - < test.lynx
```

Коды завершения:

- `0` — успех;
- `1` — ошибка ввода-вывода или компиляции;
- `2` — неверные аргументы командной строки.

## Диагностика ошибок

Компилятор сообщает имя файла, строку, столбец и показывает фрагмент исходника:

```text
bad.lynx:1:17: error: cannot assign a value of type String to a location of type Number
val a: Number = "x";
                ^
```

JavaScript не генерируется, если программа содержит ошибки. При использовании
`-check` результат проверки сообщается кодом завершения и диагностикой без
создания выходного файла.

## Ограничения и планы

Следующие возможности могут встречаться в проектных обсуждениях или быть
зарезервированы синтаксисом, но **не поддерживаются текущим компилятором**:

- внешние зависимости через манифест, wildcard-импорты и видимость `internal`;
- оператор `switch` и `fallthrough`;
- сужение изменяемых `var`, полей и элементов массивов;
- отрицательное сужение произвольных типов после `is` и `!is`;
- проверки `is` для generic-типов, контрактов и `enum`;
- безопасное обращение `?.`, операторы `??` и `!!`;
- типы `Unit` и `Nothing`, литерал `undefined` в исходном коде Lynx;
- специальная поддержка JSON;
- атрибут `@[Default]` и автоматические стандартные значения полей;  //TODO переработать
- собственные generic-параметры обычных функций и методов контрактов;
- явные аргументы типа при вызове вроде `map<String>(...)`;
- независимое накопление нескольких ошибок за одну компиляцию.

Зарезервированное ключевое слово не означает, что соответствующая конструкция уже
работает. Актуальное состояние реализации отслеживается в `roadmap.md` и тестах
компилятора.

## Разработка компилятора

Проверьте полный пример и запустите тесты:

```bash
cargo run -- -check test.lynx
cargo test
```

Перед отправкой изменений также выполните форматирование и стандартные проверки
Rust:

```bash
cargo fmt --check
cargo clippy
```

Основные части проекта:

| Путь                        | Назначение                                    |
|-----------------------------|-----------------------------------------------|
| `src/main.rs`               | Аргументы командной строки, ввод и вывод      |
| `src/compiler.rs`           | Конвейер компиляции и интеграционные тесты    |
| `src/compiler/lexer.rs`     | Лексический анализ                            |
| `src/compiler/parser.rs`    | Разбор синтаксиса                             |
| `src/compiler/ast.rs`       | Представление программы и типов               |
| `src/compiler/checker.rs`   | Проверка типов и семантики                    |
| `src/compiler/metadata.rs`  | Нормализованные значения и таблица метаданных |
| `src/compiler/env.rs`       | Встроенные определения Env и `EnvError`       |
| `src/compiler/generator.rs` | Генерация JavaScript                          |
| `src/compiler/error.rs`     | Диагностика ошибок                            |
| `test.lynx`                 | Расширенный пример возможностей языка         |
| `roadmap.md`                | План и статус разработки                      |
