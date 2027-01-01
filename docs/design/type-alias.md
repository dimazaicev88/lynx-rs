# Псевдонимы `type`

> **Статус в компиляторе:** не реализовано. Форма `type Name = Type` и generic-псевдонимы отсутствуют. Текущее объявление `type Name { ... }` задаёт номинальный составной тип, а не псевдоним.

## Описание

Поддерживаются следующие формы:

1. `type Name = Type` — обычный псевдоним;
2. `type Name<T> = Type` — generic-псевдоним;
3. псевдоним функционального типа;
4. псевдоним, использующий другой псевдоним;
5. рекурсивная ссылка через именованный generic-тип, останавливающая развёртывание.

Псевдоним не создаёт номинального типа и полностью взаимозаменяем с развёрнутым типом. Прямая или косвенная рекурсия без именованного типа запрещена. Видимость и импорт подчиняются общим модульным правилам.

## Примеры

Формы 1–2:

```lynx
type Identifier = String | Number
type Nullable<T> = T | Null
const id: Identifier = 42
const name: Nullable<String> = null
```

Форма 3:

```lynx
type Callback<T> = (T) -> Unit
const callback: Callback<String> = { value: String -> println(value) }
```

Форма 4:

```lynx
type UserId = Identifier
const nextId: UserId = "next"
```

Форма 5:

```lynx
record Node<T> {
  const value: T
  const next: NodeLink<T>
}
type NodeLink<T> = Node<T> | Null
const node: Node<Number> = Node { value: 1, next: null }
```

## Транспиляция в JavaScript

Форма 1: объявление стирается, остаётся значение.

```lynx
type Identifier = String | Number
const id: Identifier = 42
```

```js
const id = 42;
```

Форма 2: generic-параметр также стирается.

```lynx
type Nullable<T> = T | Null
const name: Nullable<String> = null
```

```js
const name = null;
```

Форма 3: функциональный псевдоним не меняет стрелочную функцию.

```lynx
type Callback<T> = (T) -> Unit
const callback: Callback<String> = { value: String -> println(value) }
```

```js
const callback = (value) => console.log(value);
```

Форма 4: цепочка псевдонимов не создаёт промежуточных сущностей.

```lynx
type UserId = Identifier
const nextId: UserId = "next"
```

```js
const nextId = "next";
```

Форма 5: рекурсивный псевдоним стирается, record создаёт plain object.

```lynx
type NodeLink<T> = Node<T> | Null
const node: Node<Number> = Node { value: 1, next: null }
```

```js
const node = {value: 1, next: null};
```

При генерации `.d.ts` экспортируемые псевдонимы могут сохраняться как TypeScript `type`, но JS-объектов для них не создаётся.

## Плюсы и минусы дизайна

### Плюсы

- Псевдонимы сокращают сложные повторяющиеся сигнатуры.
- Полное стирание даёт нулевую runtime-стоимость.
- Generic-формы фиксируют типовые шаблоны.

### Минусы

- Псевдоним не защищает от смешивания предметно разных значений одного типа.
- Развёртывание может усложнять сообщения об ошибках.
- Проверка рекурсии требует отдельного анализа циклов.
