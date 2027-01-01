# Generic-параметры и вариантность

> **Статус в компиляторе:** частично реализовано. Generic-типы, контракты, choice (пока под ключевым словом `enum`), методы, расширения, лямбды и ограничения контрактами поддерживаются. Модификаторы `in`/`out`, ковариантный `ReadonlyArray` и целевые правила вариантности функциональных типов не реализованы.

## Описание

Полный набор форм:

1. generic `class`, record, контракт и `choice`: `Name<T>`;
2. generic-метод `fun <R> method(...)`;
3. generic-функция и функция расширения `fun <T> ...`;
4. generic-лямбда `{ <T> value: T -> ... }` и тип `<T>(T) -> T`;
5. ограничение `<T: Contract>` и несколько ограничений `<T: A + B>`;
6. вывод аргументов из значений, получателя и ожидаемого результата;
7. инвариантность по умолчанию;
8. `out T` и `in T` у параметров контрактов;
9. контравариантность параметров и ковариантность результата/`throws` функциональных типов.

Повторные вхождения параметра должны быть согласованы. Недостающий аргумент не заменяется `Unknown`. `Array<T>` инвариантен, `ReadonlyArray<out T>` ковариантен.

## Примеры

Формы 1–4:

```lynx
class Box<T> { const value: T }
record Pair<T> { first: T, second: T }
contract Producer<T> { fun get(): T }
choice Either<L, R> { Left(L), Right(R) }

class Mapper<T> {
  const value: T
  fun <R> map(transform: (T) -> R): R = transform(self.value)
}

fun <T> identity(value: T): T = value
fun <T, R> Box<T>.map(transform: (T) -> R): Box<R> = Box(value = transform(self.value))
const identityLambda = { <T> value: T -> value }
const typed: <T>(T) -> T = identityLambda
```

Форма 5:

```lynx
fun <T: Readable + Serializable> read(value: T): String = value.serialize()
```

Формы 6–7:

```lynx
const numberBox = Box(value = 42) // Box<Number>
const stringBox: Box<String> = Box(value = "Lynx")
const cats: Array<Cat> = [Cat()]
// const animals: Array<Animal> = cats // Ошибка инвариантности.
```

Формы 8–9:

```lynx
contract Producer<out T> { fun get(): T }
contract Consumer<in T> { fun accept(value: T): Unit }
const animals: ReadonlyArray<Animal> = cats
const createAnimal: () -> Animal = createCat
const printCatValue: (Cat) -> Unit = printAnimal
```

## Транспиляция в JavaScript

Форма 1 стирает параметры всех generic-объявлений:

```lynx
class Box<T> { const value: T }
const box: Box<Number> = Box(value = 42)
```

```js
class Box {
  constructor(fields) {
    this.value = fields.value;
  }
}
const box = new Box({value: 42});
```

Формы 2–4 создают одну неспециализированную функцию или стрелочную функцию:

```lynx
fun <T> identity(value: T): T = value
const identityLambda = { <T> value: T -> value }
```

```js
function identity(value) {
  return value;
}
const identityLambda = (value) => value;
```

Generic-метод и расширение аналогично теряют `<T, R>`:

```lynx
fun <T, R> Box<T>.map(transform: (T) -> R): Box<R> =
  Box(value = transform(self.value))
```

```js
function Box$map(self, transform) {
  return new Box({value: transform(self.value)});
}
```

Форма 5 полностью стирает ограничения:

```lynx
fun <T: Readable + Serializable> read(value: T): String = value.serialize()
```

```js
function read(value) {
  return value.serialize();
}
```

Форма 6 не создаёт специализаций или проверок инстанцирования:

```lynx
const numberBox = Box(value = 42)
const stringBox: Box<String> = Box(value = "Lynx")
```

```js
const numberBox = new Box({value: 42});
const stringBox = new Box({value: "Lynx"});
```

Формы 7–9 не создают копий и runtime-проверок вариантности:

```lynx
const animals: ReadonlyArray<Animal> = cats
const createAnimal: () -> Animal = createCat
const printCatValue: (Cat) -> Unit = printAnimal
```

```js
const animals = cats;
const createAnimal = createCat;
const printCatValue = printAnimal;
```

## Плюсы и минусы дизайна

### Плюсы

- Обобщения переиспользуют код без специализаций и потери статической проверки.
- Ограничения документируют требуемые операции.
- Вариантность защищает изменяемые коллекции и разрешает безопасные read-only API.

### Минусы

- Вывод из нескольких источников усложняет диагностику.
- Инвариантность требует отдельных readonly-интерфейсов.
- Стирание исключает runtime-проверки и диспетчеризацию по аргументу типа.
