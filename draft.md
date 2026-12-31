record User{
login:String
email:String
}


const jsonData= User{
login:"admin"
email:"admin@portal.ru"
}.toJson()


JSON.stringify({
login:"admin"
email:"admin@portal.ru"
})




Для операций которые могут вызвать панику


choice ErrorBonus{

ErrorCalcBonus

}

class Bonus{
let sum:Number

init(sum:Number){
self.sum=sum
}

}

impl DivWith for Bonus {

fn operator(other: Bonus) -> Bonus throws { ErrorBonus} {   // результат — дробный тип
guard(other.sum!=0, .ErrorCalcBonus) // Ранний выход с exception

    return Bonus(sum:self.sum/other.sum) 
}

}







Через pattern matching в `catch` — это же обычный switch по типам, порядок клауз имеет значение. Разберу на примере.

**Контекст.** С `throws(any Error)` у вас в руках existential — «какой-то объект, соответствующий `Error`». Конкретный тип известен только в точке `throw`, а на стороне ловли его надо вытащить обратно. Swift делает это кастами внутри `catch`-клауз:

```swift
do {
    let bonus = try divide(b, c)   // throws(any Error)
} catch let error as BonusError {
    // здесь error уже типа BonusError, а не any Error
    switch error {
    case .divisionByZero: print("деление на ноль")
    case .overflow: print("переполнение")
    }
} catch let error as NetworkError {
    // другой конкретный тип
} catch {
    // все остальные; error снова any Error
    print("неизвестная ошибка: \(error)")
}
```

Механика:

**1. `catch let error as T`** — это downcast с опциональным результатом: клауза срабатывает, только если ошибка реально типа `T` (или его подкласса, если классовая иерархия). Если нет — управление падает к следующей клаузе. Это идентично `if let error = error as? BonusError`.

**2. Порядок = приоритет.** Клаузы проверяются сверху вниз, первая совпавшая выигрывает. Поэтому конкретные типы ставят перед общими: если `BonusError` и `NetworkError` оба под `any Error`, то `catch { }` в самом низу ловит всё, что не поймали выше. Поменяйте местами — специфичные клаузы станут мёртвым кодом, и компилятор это подсветит.

**3. Без привязки: `catch is BonusError { }`** — если значение ошибки не нужно, только факт типа.

**4. Отдельные кейсы enum'а ловятся напрямую:**

```swift
} catch BonusError.divisionByZero {
    // сработает, если брошено именно этот кейс BonusError
}
```

То есть pattern matching в `catch` — тот же `switch` из нашего обсуждения Carbon, только контекстом является тип ошибки.

**Важное следствие для вашего языка.** Эта механика — аргумент в пользу `choice` для множественных ошибок. Если у вас `throws(BonusError)` (typed), а `BonusError` — `choice` с вариантами, то ловля конкретных вариантов — это матчинг по `choice`, который у вас уже есть, а не отдельный механизм кастов. Смотрите, как красиво сходится:

```text
fn divide(other: Bonus) -> Bonus throws(BonusError) { ... }

// вызывающий:
try {
  let r = a.divide(b);
} catch(.DivisionByZero) => { ... }     // pattern match по choice
catch(.Overflow) => { ... }
```

У Swift это два мира: typed throws ловится как обычный `switch` по конкретному enum, untyped (`any Error`) — через касты. У вас оба случая сводятся к одному: матчинг по `choice`, просто в первом случае выбор типа уже сделан сигнатурой, во втором — клаузы сами пробуют привести. Разница только в том, *известен ли тип статически*.

И последний нюанс, который стоит позаимствовать: **исчерпываемость**. Если `catch` покрывает все варианты `BonusError`, а функция объявлена `throws(BonusError)` — общая клауза не нужна и компилятор может её не требовать. Это прямое продолжение исчерпываемого `match`, о котором мы говорили в самом начале: та же проверка, просто applied к ошибкам.