# Вимір: парсер Rust для майбутніх метрик Осавула (протокол)

Це перша версія файла: лише протокол, зафіксований до офіційних прогонів. Результати дописуються нижче зі своїми датами. Розділ «Критерії і поріг» після цього не змінюється. Висновок і зіставлення шести пар — у розділі «Висновок» нижче; протокол і результати частин 2–5 йдуть за ним.

## Висновок (частина 6, 2026-11-30)

**Вибір не підтверджено, ADR не створено.** За критерієм 1 кожен кандидат на синтетичних і `local-cli` входах має відмови на тексті, який приймає еталон. Усі такі випадки — відкриті винятки: людина не погодила жодного (критерій 2). На 773 файлах корпусу (25 локальних + 748 реєстрових) усі три кандидати розбирають без позначок помилок, але в `tree-sitter` у 17 реєстрових файлах втрачено роздільники повторення `macro_rules!` (відкритий виняток E8), тож для нього критерій 1 на корпусі **не підтверджено**. Згідно з п. 4 критеріїв ADR відкладено, а вирішальне рішення належить людині.

| Пара | Критерій 1 (прийнятий еталоном файл розібрано; дані для 5 метрик) | Відкриті винятки | Швидкодія (поріг 5 с) | Вирішальні компроміси |
| --- | --- | --- | --- | --- |
| `syn` — А (рішає парсер) | корпус 773/773; синтетика — ні; редакція не вибирається | E1–E3 (нестабільні `gen`-блок, `do yeet`, `final fn`); **E4–E6 — три коректні приклади 2015** (`fn async`, `fn try`, анонімний параметр трейта); хибне прийняття `fn gen(){}` у 2024; `become` приймається як `Verbatim` (виклик відновлюється з токенів, див. «`syn`») | 0,162 с — виконано | чистий Rust, нових пакетів 0, +2 455 192 б у зафіксованій конфігурації (без `visit`); мажорний 3.x уже змінив API обходу |
| `syn` — Б (`rustc`, потім парсер) | те саме; хибних прийнять немає | ті самі E1–E3 і E4–E6 (`rustc` із власною редакцією їх приймає, `syn` відхиляє) | 0,162 с; разом із `rustc` 3,498 с (стенд без розбору 3,527 с) | як вище + ≈ 8 мс на файл за процес `rustc` |
| `tree-sitter` + `-rust` — А | корпус: 773/773 без `ERROR`/`MISSING`, але **критерій не підтверджено** — у 17 файлах бракує роздільників повторення в `macro_rules!` (E8); синтетика — ні; редакцій немає | E8 (відкритий, див. нижче), E1 (**стабільний** `safe fn`), E2–E5 (нестабільні), E6 (приклад із `tests/cli.rs`), E7 (2015); 4 хибні прийняття, зокрема `let` на верхньому рівні | 0,198 с — виконано | потрібен C-компілятор, +14 пакетів, +1 461 112 б; точні діапазони, коментарі як вузли; кросперевірку заблоковано |
| `tree-sitter` — Б | те саме; хибні прийняття зникають | E1–E8 лишаються (`rustc` пропускає ці файли до того самого парсера) | 0,198 с; разом 3,309 с (стенд без розбору 2,971 с) | як вище |
| `ra_ap_syntax` — А | корпус 773/773, дерево без втрат; синтетика — ні; редакція вибирається | E1 (нестабільний), E2 (`cfg`), E3 (BOM), E4 (CRLF у літералі), E5 (2015); хибне прийняття `const trait` | 0,130 с — виконано | без C-компілятора, структурні `cfg`/`cfg_attr`, +28 пакетів, +1 006 280 б; API `0.0.N` ламається між знімками, пререліз `rowan` |
| `ra_ap_syntax` — Б | те саме; хибне прийняття зникає | E1–E5 лишаються | 0,130 с; разом 3,206 с (стенд без розбору 2,916 с) | як вище |

Режим Б усуває хибні прийняття (4 у `tree-sitter`, по одному в `syn` і `ra_ap_syntax`), але жодної хибної відмови не лікує: `rustc` їх приймає, парсер — ні. Ціну режиму Б (≈ 7–8 мс на файл, 426 процесів на вибірку) визначає `rustc`, а не бібліотека. Режим Б повторено після зауваження рецензента: джерела завантажуються в пам'ять до заміру (кандидату йде лише номер входу), накладні стенда окремо — прогін `noop`; різниця між прогонами `parse` і `noop` лежить у шумі `rustc` (розкид 2,6–3,8 с), чистий внесок кандидата — частина «кандидат+канал»: `syn` 0,308 с, `tree-sitter` 0,337 с, `ra_ap_syntax` 0,182 с проти 0,033/0,020/0,020 с у `noop`. Дані для п'яти метрик (LOC, цикломатична, когнітивна, дублювання, покриття) доступні в усіх трьох (для `syn` допоміжні проби обходу цикломатичної, когнітивної, покриття й атрибутів виконано з додатковою можливістю `visit`, якої немає в зафіксованому протоколом наборі, див. розділ `syn`); макроси в усіх обмежують метрики однаково: вміст викликів — плоскі токени, розгортки немає. Метрики Rust ще не реалізовано, а `empty-test` лишається на локальному `rustc` і власному обході токенів.

**Наступний крок (потрібне рішення людини).** `syn` — єдиний кандидат, у якого відмови на синтетиці в редакції 2024 обмежені нестабільним синтаксисом (E1–E3, `rustc` приймає його в parse-only). Але критерій 1 вимагає розбору й коректних входів **у власній редакції**: три приклади 2015 (E4 `fn async() {}`, E5 `fn try() {}`, E6 `trait T { fn f(u8); }`) `rustc --edition 2015` приймає, `syn` відхиляє в обох режимах (редакція не вибирається). Погодження E1–E3 цих відмов не усуває: E4–E6 лишаються **окремими відкритими винятками**, кожен потребує погодження за своїм прикладом (результати в обох режимах — розділ `syn`). Доки E4–E6 не пройдуть критерій (вибір редакції в парсері) або людина не погодить їх, **ADR відкладено**. Для `tree-sitter` бракує рішення щодо стабільного `safe fn` (E1) і прикладу E6, для `ra_ap_syntax` — щодо E4 (CRLF) і E5 (2015). Якщо всі потрібні винятки погоджено, лишається створити ADR-0008 (за `docs/documentation-policy.md` (номер перевірити на момент створення; останній у знімку — 0007) і додати взаємні посилання з цього виміру.

### Дії людини після мержу

1. Знайти в хостовій історії завдання або PR базову ревізію знімка й окремо перший коміт, що додав цей файл разом із пунктом README; дописати обидва повні SHA в розділи «Умови» і «Умови і ревізії» (зараз там «ревізія недоступна в середовищі виміру»: у VM немає Git, хост не передав метаданих). SHA прикладу попереднього виміру, контрольна сума файла й SHA мержу — інші значення.
2. За версією файла з першого коміту підтвердити, що розділ «Критерії і поріг» збігається дослівно з поточним, а результати з'явилися лише в наступних комітах. У VM така звірка неможлива: доступна лише остаточна версія, а не первісний текст; нею не підтверджено. Також підтвердити, що різниця з базою містить лише цей файл і `README.md`.
3. Погодити або відхилити винятки за конкретними прикладами: для `syn` — E1–E3 (2024) **і** E4–E6 (2015); без E4–E6 критерій 1 не виконано навіть за погоджених E1–E3, тому ADR-0008 створюється лише після рішення щодо всіх відкритих винятків вибраного кандидата. Нативні запуски Windows і macOS — «не проведено», кросперевірки для цих цілей заблоковано відсутністю `std` цілі (`E0463`); це не змінює висновку.


### Примітка (2026-12-01): рішення людини

Людина прийняла `syn` 3.0.10 у режимі А з винятками E1–E6, хибним прийняттям `fn gen() {}` у редакції 2024 і `become` як `Verbatim`; критерій 1 при цьому формально не виконано. Рішення оформлено як [ADR-0008](../architecture/decisions/0008-rust-parser-dependency.md). Решту документа не змінено.

## Умови

- Дата початку офіційного виміру: 2026-11-30.
- Ревізія базового знімка Осавула: ревізію недоступна в середовищі виміру (хост не передав метаданих; Git-каталогу немає). Знайти за базою завдання в хостовій історії.
- Ревізія першого коміту (протокол і посилання README): ревізія недоступна в середовищі виміру (коміт створює хост). Знайти за першим додаванням цього файла в історії роботи.
- Платформа виміру: Ubuntu Linux x86_64; Windows і macOS — «не проведено». Область: написаний файл до розгортання макросів і вибору конфігурації Cargo.
- Інструменти: `rustc 1.100.0 (0ef1bc386 2026-11-09)`, `cargo 1.100.0 (3acc79c0c 2026-11-05)`, `cc`/`gcc` системні; ОС, CPU й версії gcc дописує вимір кожного прогону.

## Критерії і поріг

1. Обов'язково: кандидат розбирає без синтаксичних помилок кожен доступний файл корпусу, який приймає еталон, і дає дані для всіх п'яти метрик (LOC, цикломатична, когнітивна, дублювання, частина покриття, що залежить від розбору). Помилки, відновлення дерева та пропущені обов'язкові вузли рахуються, навіть коли повернуто кореневий вузол. Те саме правило діє для коректних прикладів у їхній редакції та для розбору після попередньої перевірки `rustc`.
2. Кожна розбіжність, що потребує винятку (зокрема нестабільний синтаксис, прийнятий еталоном), подається мінімальним прикладом: редакція, результати еталона й кандидата, вплив на метрики, спосіб прийняття файлів. Виняток погоджує людина за цим прикладом; без погодження він відкритий.
3. Єдиний поріг швидкодії: медіана п'яти вимірюваних прогонів послідовного розбору кандидатом вибірки в пам'яті не більше **5 секунд** (Ubuntu Linux x86_64, релізна збірка). Час `rustc`, збірка, розмір бінарника, супровід, платформи й обсяг адаптації — аргументи без порогів.
4. Якщо жоден кандидат не проходить п. 1, результат — звіт без ADR із причинами й наступним кроком. ADR створюється лише за підтвердженого вибору з урахуванням рішень людини щодо винятків.

## Кандидати (версії станом на 2026-11-30, crates.io)

| Кандидат | Версія | Параметри |
| --- | --- | --- |
| `syn` | 3.0.10 | `default-features = false`, `features = ["full", "parsing", "printing", "clone-impls", "extra-traits"]` + `proc-macro2` із `span-locations`; `3.0.10` уже є в `Cargo.lock` (поряд із `2.0.119`) |
| `tree-sitter` + `tree-sitter-rust` | 0.27.2 + 0.24.2 | типові можливості; потребує C-компілятора |
| `ra_ap_syntax` | 0.0.369 | типові можливості; обрано найновішу опубліковану версію; `rust-version` 1.98 |

Точні набори можливостей і граф залежностей з `Cargo.lock` прототипів дописує частина кандидата. Недоступний пакет позначається «заблоковано» з причиною. Прототипи, маніфести, архіви й копії для збірки лежать поза репозиторієм.

## Еталон

Для кожного UTF-8 файла: `rustc --edition 2024 -Z parse-crate-root-only -`, вихідний текст через stdin, `RUSTC_BOOTSTRAP=1` лише в дочірньому процесі (як `check_syntax` у `src/empty_rust_test.rs`). Код 0 — прийняття, звичайний ненульовий — відхилення. Збій запуску, очікування, завершення сигналом, помилки читання й декодування облікуються окремо. Для крейта чи проби з іншою редакцією перевірка повторюється з `--edition <редакція>`; обидва результати підписані («продукт: 2024», «власна редакція»). Режими прийняття: (А) вирішує парсер кандидата; (Б) пофайловий `rustc`, дерево будується після успіху.

## Корпус

1. Локальний: усі 25 відстежуваних `.rs` базового знімка (разом 421 023 байти), включно з `tests/` і фікстурами; приклади з BOM, shebang, CRLF, макросом у сигнатурі та помилкою після коректної функції беруться з `tests/cli.rs`; `tests/fixtures/empty-test/expected.tsv` стосується лише знахідок `empty-test`.
2. Синтетичний: автономні коректні й пошкоджені проби для редакцій 2015, 2018, 2021, 2024 (ключові слова `async`, `await`, `dyn`, `try`, `gen`; `let`-ланцюги, `let-else`, `async` замикання, `unsafe extern`, `gen`-блоки; синтаксис усередині `cfg`; код, що розбирається, але не компілюється). Тексти проб наводить частина 2.
3. Реєстровий (джерело `https://crates.io/api/v1/crates/<назва>/<версія>/download`; сторонній код не комітиться):

| Крейт | Версія | Редакція | SHA-256 архіву |
| --- | --- | --- | --- |
| `tokio` | 1.54.1 | 2021 | `b52fd3255258d26fac7264ab5a76b53c13367136dc011d3d6ad4f8ed070396a3` |
| `itertools` | 0.15.0 | 2018 | `8b4baf93f58d4425749ca49a51c50ebab072c5df6994d08fed93541c331481dc` |
| `regex-syntax` | 0.8.12 | 2021 | `d902046e6a28a1e4c3cab97258a0ce11e994903f01c2d97a9447a0b3df85f4f6` |
| `futures-util` | 0.3.34 | 2018 | `0d50a92467f8ba5dd6e3ee5d4bd04d73ab2e4e1c44474a0674821dfce14b79bc` |
| `serde_json` | 1.0.154 | 2021 | `e7e9cc8b1b85264074fbcc02a88680c4096b1e47df8f739dceb03bf482f04bd6` |
| `hyper` | 1.13.0 | 2021 | `229c6ff5584df4c6becbfe00567128bac768c8cd32ebc8a8366bd81ed072e8f3` |

Контрольні суми взято з метаданих реєстру; прогін звіряє їх із фактично отриманими архівами. Відбір: усі `*.rs` у `src/` кожного архіву. Макроси, `async` і узагальнення показуються підрахунком файлів зі збігом (`macro_rules!`, `async`, `<` у `impl`/`fn`).

## Вибірка швидкодії

Склад і порядок: (1) 25 локальних файлів за зростанням шляху (байтове порівняння); (2) файли реєстрового корпусу в порядку крейтів із таблиці, у кожному за зростанням шляху; файл, що перевищив би 4 194 304 байти сукупно, пропускається, подальші малі беруться; (3) синтетичне доповнення: детермінований файл із повторюваних функцій і макросів, доповнений рядками `//` до точного обсягу. Сумарний обсяг — рівно **4 194 304 байти (4 МіБ)**; кількість файлів і байти кожної групи записує частина 2 за цим правилом. Усі файли, зокрема малі, лишаються в порядку вибірки.

## Методика

- Розбір: читання окремо від розбору; один прогрів і п'ять вимірюваних прогонів на тих самих входах, щоразу з новим розбором, послідовно в пам'яті, релізна збірка. Для кандидата, пофайлового `rustc` і комбінованого режиму: медіана, розкид (мін–макс), кількість процесів, час на файл і на вибірку, кількість входів, що дійшли до кандидата.
- Збірка: у тимчасових копіях чиста `cargo build --release` Осавула та варіант, що справді викликає кандидата; однакові профіль, лінкування й стан кешу; окремо облікується отримання залежностей; розміри виконуваних файлів у байтах і різниця; внесок залежностей звіряється з `Cargo.lock`.
- Проби метрик: для кожної пари «кандидат — метрика» коротка проба, очікувані та фактичні дані, що дав API, що відновлено з тексту, обсяг власного коду. Атрибути (`#[test]`, `#[cfg(test)]`, `cfg_attr`), макроси (виклик, шаблон і підстановка `macro_rules!`, `derive`, процедурний атрибут) — токени, вузли, фізичні позиції.
- Платформи: `x86_64-unknown-linux-gnu`, `x86_64-pc-windows-msvc`, `aarch64-apple-darwin` (ADR-0003) — за графом залежностей і потребою в C-компіляторі з джерелом; нативні Windows і macOS «не проведено».
- Непідтверджене позначається явно; повторний вимір оформлюється новим датованим файлом.

## Спільний еталон і корпус (частина 2, виконано 2026-11-30)

### Умови і ревізії

- Ревізія базового знімка Осавула, з якого взято код корпусу: ревізія недоступна в середовищі виміру (у VM немає Git-каталогу, хост не передав метаданих). Знайти: базова ревізія завдання в хостовій історії PR; корпус = вміст `base/` на неї.
- Ревізія першого коміту протоколу (файл + пункт README): ревізія недоступна в середовищі виміру (коміт створює хост). Знайти: перший коміт, що додає цей файл. Ці два значення різні й не збігаються з SHA прикладу попереднього виміру, SHA мержу чи контрольною сумою файла.
- Середовище: Ubuntu 24.04.5 LTS, ядро 6.8.0-146-generic, x86_64, Intel Core Ultra 7 265 (4 vCPU у VM), `rustc 1.100.0 (0ef1bc386 2026-11-09)`, `cargo 1.100.0`, `gcc 13.3.0`, Python 3.12.3 (лише для прототипу). Windows і macOS — не проведено.
- Дата прогонів: 2026-11-30. Прототип лежить поза репозиторієм (`/tmp/lab/bin`, дані — `/tmp/lab/data`); повний вміст — нижче.

### Склад корпусу (832 входи, `manifest.tsv`: id, група, шлях, редакція, байти, SHA-256)

| Група | Входів | Байтів | Відбір |
| --- | --- | --- | --- |
| Локальна, файли | 25 | 421 023 | усі `.rs` базового знімка (`src/`, `tests/`, `tests/fixtures/`), редакція 2024 (`Cargo.toml`) |
| Локальна, проби з `tests/cli.rs` (`local-cli`) | 9 | — | дослівні входи тестів: BOM+shebang, CRLF із багаторядковим атрибутом, макрос у сигнатурі (2), `mod परीक्षा`, `#!`+`[allow]`, пізня помилка, зовнішній модуль із `compile_error!`, макроси-двійники в `macro_rules!` |
| Синтетична (`synth`) | 50 | — | `probes.py` нижче: ключові слова між редакціями, новіші й нестабільні конструкції, `cfg`, «розбирається, але не компілюється», пошкодження, порожній файл, недекодований UTF-8 |
| Реєстрова | 748 | 7 918 083 | усі `*.rs` у `src/` архівів із таблиці протоколу |

Архіви завантажено з `https://crates.io/api/v1/crates/<назва>/<версія>/download`; **SHA-256 усіх шести збігся з таблицею протоколу**, редакції з `Cargo.toml` архівів збіглися (tokio 2021, itertools 2018, regex-syntax 2021, futures-util 2018, serde_json 2021, hyper 2021). Жоден крейт не заблоковано. Сторонній код не комітиться. Файлів / байтів / із `macro_rules!` / із `async` / з узагальненням (`fn x<`, `impl<`) / з викликом `name!(…)`:

| Крейт | Файлів | Байтів | `macro_rules!` | `async` | узагальн. | виклик макроса |
| --- | --- | --- | --- | --- | --- | --- |
| tokio 1.54.1 | 380 | 3 622 880 | 27 | 168 | 199 | 283 |
| itertools 0.15.0 | 52 | 483 837 | 9 | 0 | 50 | 44 |
| regex-syntax 0.8.12 | 33 | 1 658 440 | 1 | 0 | 13 | 15 |
| futures-util 0.3.34 | 182 | 821 218 | 14 | 55 | 169 | 152 |
| serde_json 1.0.154 | 37 | 550 767 | 9 | 0 | 23 | 22 |
| hyper 1.13.0 | 64 | 780 941 | 7 | 22 | 37 | 50 |

(Підрахунок файлів зі збігом регулярного виразу — груба оцінка, не розбір.)

### Еталон: рішення `rustc` (`oracle.tsv`)

Для кожного UTF-8 входу виконано `RUSTC_BOOTSTRAP=1 rustc --edition 2024 -Z parse-crate-root-only -` зі stdin («продукт: 2024») і, якщо редакція входу інша, ще раз з `--edition <власна>` («власна редакція»). Збоїв запуску, таймаутів (60 с), сигналів і помилок читання: **0**. Недекодований вхід: 1 (`bad-invalid-utf8`, процес не запускався, як у продукті, де вхід — `&str`).

| Група | accept / accept | reject / reject | продукт reject, власна accept | decode-error |
| --- | --- | --- | --- | --- |
| Локальна, файли (25) | 25 | 0 | 0 | 0 |
| `local-cli` (9) | 8 | 1 (`cli-late-error`) | 0 | 0 |
| `synth` (50) | 27 | 18 | 4 | 1 |
| Реєстрова (748) | 748 | 0 | 0 | 0 |

Усі 773 файли корпусу (25 локальних + 748 реєстрових) і 8 із 9 проб `local-cli` прийняті `rustc` — це база обов'язкового критерію 1. Розбіжності між «продукт: 2024» і «власна редакція» (усі в `synth`; діагностика — перший рядок stderr):

- `kw-async-ident-fn` (2015: `fn async() {}`, `let await`, `let dyn`): продукт `reject` («expected identifier, found keyword `async`»), власна `accept`.
- `kw-try-ident` (2015: `fn try() {}`): продукт `reject` («reserved keyword `try`»), власна `accept`; `kw-try-ident-2018-bad` — `reject` в обох.
- `kw-gen-ident` (2021: `fn gen() {}`, `let gen`): продукт `reject` («reserved keyword `gen`»), власна `accept`; `kw-gen-ident-2024-bad` — обидва `reject`, `kw-gen-raw-ident` (`r#gen`) — обидва `accept`.
- `kw-anon-trait-param` (2015: `trait T { fn f(u8); }`): продукт `reject`, власна `accept`; `…-2018-bad` — обидва `reject`.

Отже коректний код 2015/2021 продукт-еталон відхиляє, хоч крейт у своїй редакції валідний; вимога критерію 1 «те саме правило для коректних прикладів у їхній редакції» перевіряється кандидатом проти колонки «власна редакція».

Прийняті продуктом (отже обов'язкові для критерію 1) нестабільні та «некомпільовні» входи: `unstable-try-block`, `unstable-gen-block`, `unstable-become`, `unstable-do-yeet`, `unstable-unsafe-binder`, `unstable-impl-alias`, `unstable-final-fn`, `unstable-guard-if-let`, `cfg-bad-expr` (`#[cfg(feature = )]`), `ok-type-error`, `ok-missing-mod-and-name`, `ok-self-in-free-fn`, `ok-compile-error-macro`, `cli-external-mod-compile-error`. Ці файли — кандидати на винятки частин 3–5; людина погоджує їх за конкретним прикладом. Відхилені продуктом `unstable-const-trait` (`impl const T for ()`), `unstable-pat-type` (`u32 is 1..=5`) і `cfg-bad-inside` до критерію 1 не входять.

Повний перелік за результатом: accept/accept (35) — 8 проб `cli-*` (крім `cli-late-error`), `kw-async-block-fn`, `kw-gen-raw-ident`, `kw-dyn-bare-trait`, 9 `new-*`, 8 прийнятих `unstable-*` з переліку вище, `cfg-valid-inside`, `cfg-bad-expr`, 4 `ok-*`, `bad-empty-file-ok`; reject/reject (19) — `cli-late-error`, три `kw-*-bad`, `unstable-const-trait`, `unstable-pat-type`, `cfg-bad-inside` і 12 `bad-*` (`missing-brace`, `late-expr`, `fn-params`, `unterminated-string`, `unterminated-block-comment`, `stray-brace`, `toplevel-stmt`, `if-no-cond`, `ident-digit`, `macro-unbalanced`, а також `ed2015-unfinished-expr` і `ed2021-let-else-no-block` із підрозділу нижче).

### Пошкоджені проби у власних редакціях 2015 і 2021 (додано за рецензією, 2026-11-30)

Перша версія корпусу мала пошкоджені проби лише в редакції 2024 (+ 2018 у трьох `kw-*-bad`), а проби 2015 і 2021 були коректними у власній редакції. Додано дві проби, **пошкоджені саме у своїй редакції** (старий ідентифікатор лишається коректним, синтаксична помилка — окремо). Критерії, поріг і вибірка швидкодії не змінювались: `sample.tsv` має ту саму SHA-256 `63b042c90971053b29682a90f82b633003e2068bdc7b5ae46d52328c37a592f4`, перелік локальних і реєстрових файлів той самий; змінився лише `manifest.tsv` (832 рядки) і `oracle.tsv`. Тексти — у `probes.py` нижче (`bad-ed2015-unfinished-expr`: `fn try() {}⏎fn main() { let await = (1 +); try(); }`; `bad-ed2021-let-else-no-block`: `fn gen() {}⏎fn f(a: Option<u8>) -> u8 { let Some(x) = a else ; x }`). Позиції — рядок:стовпець, стовпець з 1 у `rustc` і з 0 у прототипах.

| Проба | `rustc` у власній редакції | `rustc` 2024 (продукт) | `syn` (редакції немає) | `tree-sitter-rust` (редакції немає) | `ra_ap_syntax` у власній редакції |
| --- | --- | --- | --- | --- | --- |
| `bad-ed2015-unfinished-expr` (2015) | **reject**, 2:29 «expected expression, found `)`» | reject, 1:4 «reserved keyword `try`» | reject 1:3 «expected identifier, found keyword `try`»: зупинка на старому ідентифікаторі, справжню помилку 2:28 **не досягнуто** | reject: `has_error()`, `MISSING identifier` 2:28, `fn try`/`fn main` у дереві, `try` розібрано як ідентифікатор | reject: 1 помилка 2:28 «expected expression», 0 вузлів `ERROR`, `BIN_EXPR` без правого операнда, обидві `fn` на місці |
| `bad-ed2021-let-else-no-block` (2021) | **reject**, 2:50 «expected `{`, found `;`» | reject, 1:4 «reserved keyword `gen`» | reject 2:49 «expected curly braces» (збігається з `rustc`) | reject: `ERROR` 2:44–2:48 (токен `else`), обидві `function_item` у корені, `fn f` збережена | reject: 1 помилка 2:48 «expected a block», 0 вузлів `ERROR`, обидві `FN` на місці |

Висновки з проб. (1) Усі три кандидати **відхиляють** обидві проби у власній редакції, тобто збігаються з `rustc` (критерій 1: розбіжностей на прийнятому тексті немає, прийняття відхиленого немає). (2) У 2024 ті самі тексти відхиляє й `rustc` (через `try`/`gen`), тому режим Б їх до кандидата не пропускає ні в 2024, ні у власній редакції; у режимі А `ra_ap_syntax` у 2024 повертає 4 помилки/2 `ERROR` (2015-проба) і 2 помилки/1 `ERROR` (2021-проба) — у 2024 справжня помилка тоне серед помилок про ключове слово. (3) Через відсутність вибору редакції `syn` на 2015-пробі лишається на першій (хибній для 2015) помилці й **не показує** справжнього місця пошкодження; `tree-sitter-rust` і `ra_ap_syntax` показують його (2:28), `ra_ap_syntax` — без хибних помилок. (4) Часткове дерево існує в `tree-sitter-rust` і `ra_ap_syntax` (обидві функції на місці), в `syn` — ні (`Err` без дерева); ознака пошкодження для `ra_ap_syntax` — лише `errors()` (`ERROR`-вузлів у цих двох пробах немає). Відтворення: `lab.py build|oracle`, потім `<кандидат>-probe check manifest.tsv` і `<кандидат>-probe bad manifest.tsv bad-ed2015-unfinished-expr bad-ed2021-let-else-no-block` (для `ra_ap_syntax` власна редакція — стовпці 6–9 `ra.tsv`; дерево — `ra-probe sexp synth/<проба>.rs 2015`).

### Вибірка швидкодії і ціна процесу

Правило протоколу дало **426 файлів, рівно 4 194 304 байти**: локальні 25 файлів / 421 023 б; реєстрові 400 файлів / 3 773 177 б (tokio 380 файлів / 3 622 880 б — усі; itertools 20 файлів / 150 297 б — перші за порядком шляху, що вмістилися; решта itertools і всі крейти далі (regex-syntax, futures-util, serde_json, hyper) не потрапили, бо кошик заповнено); синтетичне доповнення 1 файл / 104 б (`filler.rs`, підібрано до точного обсягу). Наслідок: у вибірці немає `hyper` і `futures-util` (їхні `async`-файли), а синтетика замало, щоб щось означати; це прямий результат зафіксованого правила, а не відхилення. `rustc` прийняв усі 426 (425 з корпусу в `oracle.tsv` + `filler.rs` перевірено окремо), тож кандидат у режимі Б отримає всі 426 входів.

Пофайловий `rustc` (`--edition 2024`, `-Z parse-crate-root-only -`, один прогрів і 5 вимірюваних проходів по вибірці, 426 процесів на прохід, байти вже в пам'яті; читання вибірки з диска окремо — 23,5 мс):

| Показник | Значення |
| --- | --- |
| Медіана проходу | 2,791 с (мін. 2,385, макс. 2,993) |
| Час на файл (медіана / 426) | 6,55 мс |
| Файли < 1 КіБ (78 шт.), медіана | 6,51 мс |
| Файли 1–32 КіБ (319 шт.), медіана | 6,31 мс |
| Порожній вхід, процес (30 запусків) | медіана 7,33 мс (5,70–8,63) |

Висновок: вартість процесу майже стала (≈6–7 мс) і від розміру файла практично не залежить, тож для малих файлів запуск `rustc` — основна частина часу. Час кандидата й комбінованого режиму (кандидат після `rustc`) дописують частини 3–5; у комбінованому режимі ціна `rustc` ≈ 2,8 с на цю вибірку, порогу 5 с вона не підлягає (поріг стосується кандидата).

### Відтворення

```text
mkdir -p /tmp/lab/bin /tmp/lab/data; # зберегти lab.py і probes.py у /tmp/lab/bin; combo.py (розділ tree-sitter) і cmp.py (розділ ra_ap_syntax) — теж у /tmp/lab/bin, їх запускають за абсолютним шляхом /tmp/lab/bin/… із cwd /tmp/lab/data
cp -r <base> /work/base            # знімок Осавула (шлях BASE у lab.py)
cd /tmp/lab && python3 -I bin/lab.py build   # проби, завантаження й перевірка SHA-256 крейтів, manifest.tsv
python3 -I bin/lab.py oracle                 # oracle.tsv
python3 -I bin/lab.py sample                 # sample.tsv, filler.rs → «426 4194304 filler 104»
python3 -I bin/lab.py rustc-time             # ціна rustc
```

SHA-256 `manifest.tsv`: `81ba129dbf849903f701f6c39e6e76ec9f58bb513d1fb3bd0d03f4ec9bd82095`, `sample.tsv`: `63b042c90971053b29682a90f82b633003e2068bdc7b5ae46d52328c37a592f4` (звіряти після `build` і `sample`; шляхи у файлах абсолютні, тож збіг очікується за тих самих `BASE` і `/tmp/lab/data`).

<details><summary>lab.py</summary>

```python
# lab.py: спільна частина прототипу. Запуск: python3 -I /tmp/lab/bin/lab.py <build|oracle|sample|rustc-time> (cwd = /tmp/lab/data)
import hashlib, io, json, os, re, statistics, subprocess, sys, tarfile, time, urllib.request
BASE = "/work/base"          # знімок Осавула (копія репозиторію на момент виміру)
D = "/tmp/lab/data"
CRATES = [("tokio","1.54.1","b52fd3255258d26fac7264ab5a76b53c13367136dc011d3d6ad4f8ed070396a3"),
 ("itertools","0.15.0","8b4baf93f58d4425749ca49a51c50ebab072c5df6994d08fed93541c331481dc"),
 ("regex-syntax","0.8.12","d902046e6a28a1e4c3cab97258a0ce11e994903f01c2d97a9447a0b3df85f4f6"),
 ("futures-util","0.3.34","0d50a92467f8ba5dd6e3ee5d4bd04d73ab2e4e1c44474a0674821dfce14b79bc"),
 ("serde_json","1.0.154","e7e9cc8b1b85264074fbcc02a88680c4096b1e47df8f739dceb03bf482f04bd6"),
 ("hyper","1.13.0","229c6ff5584df4c6becbfe00567128bac768c8cd32ebc8a8366bd81ed072e8f3")]
CAP = 4194304
def probes():  # (id, редакція, байти) — тексти див. таблицю у вимірі; повний словник — probes.py
    exec(open("/tmp/lab/bin/probes.py", encoding="utf-8").read(), g := {}); return g["P"]
def build():
    rows = []  # id, group, path, own_edition, source
    for root, ds, fs in os.walk(BASE):
        ds[:] = [d for d in ds if d not in ("target", ".git", "node_modules")]
        for f in fs:
            if f.endswith(".rs"): rows.append(("local:" + os.path.relpath(os.path.join(root, f), BASE), "local", os.path.join(root, f), "2024"))
    rows.sort(key=lambda r: r[2].encode())
    os.makedirs("synth", exist_ok=True)
    for pid, ed, b, grp in probes():
        p = f"synth/{pid}.rs"; open(p, "wb").write(b); rows.append((f"{grp}:{pid}", grp, os.path.abspath(p), ed))
    cr = {}
    for n, v, sha in CRATES:
        data = urllib.request.urlopen(urllib.request.Request(f"https://crates.io/api/v1/crates/{n}/{v}/download", headers={"User-Agent": "parser-survey"})).read()
        got = hashlib.sha256(data).hexdigest(); cr[n] = (v, sha, got, got == sha)
        if got != sha: print("SHA MISMATCH", n, got); continue
        t = tarfile.open(fileobj=io.BytesIO(data)); pre = f"{n}-{v}/"; files = []
        for m in t.getmembers():
            if m.isfile() and m.name.startswith(pre + "src/") and m.name.endswith(".rs") and ".." not in m.name.split("/"):
                dst = os.path.join("reg", m.name); os.makedirs(os.path.dirname(dst), exist_ok=True)
                open(dst, "wb").write(t.extractfile(m).read()); files.append(dst)
            if m.name == pre + "Cargo.toml": cr[n] += (re.search(rb'edition\s*=\s*"(\d+)"', t.extractfile(m).read()).group(1).decode(),)
        for f in sorted(files, key=str.encode): rows.append((f"reg:{f[4:]}", "reg:" + n, os.path.abspath(f), cr[n][4]))
    with open("manifest.tsv", "w") as o:
        for pid, grp, p, ed in rows:
            b = open(p, "rb").read(); o.write(f"{pid}\t{grp}\t{p}\t{ed}\t{len(b)}\t{hashlib.sha256(b).hexdigest()}\n")
    json.dump(cr, open("crates.json", "w"), indent=1)
def rows(): return [l.rstrip("\n").split("\t") for l in open("manifest.tsv")]
def run(b, ed):
    try:
        t = time.perf_counter()
        r = subprocess.run(["rustc", "--edition", ed, "-Z", "parse-crate-root-only", "-"], input=b, capture_output=True, timeout=60, env={**os.environ, "RUSTC_BOOTSTRAP": "1"})
        dt = time.perf_counter() - t
    except subprocess.TimeoutExpired: return "timeout", "", 0
    except OSError as e: return "spawn-fail", str(e), 0
    c = r.returncode
    st = "accept" if c == 0 else "signal" if c < 0 else "reject" + (f":{c}" if c != 1 else "")
    d = r.stderr.decode("utf-8", "replace").strip().split("\n")[0] if c else ""
    return st, d, dt
def oracle():
    with open("oracle.tsv", "w") as o:
        for pid, grp, p, ed, n, sha in rows():
            try: b = open(p, "rb").read()
            except OSError as e: o.write(f"{pid}\tread-error\t\t{ed}\t{e}\t\n"); continue
            try: b.decode("utf-8")
            except UnicodeDecodeError: o.write(f"{pid}\tdecode-error\t\t{ed}\t\t\n"); continue
            a = run(b, "2024"); w = run(b, ed) if ed != "2024" else a
            o.write(f"{pid}\t{a[0]}\t{w[0]}\t{ed}\t{a[1]}\t{w[1]}\n")
def sample():
    rs = rows(); loc = [r for r in rs if r[1] == "local"]; reg = [r for r in rs if r[1].startswith("reg:")]
    out, tot = [], 0
    for r in loc + reg:
        if tot + int(r[4]) > CAP: continue
        out.append((r[0], r[2], int(r[4]))); tot += int(r[4])
    rem = CAP - tot; blk = "fn f{i}(a: u32, b: &str) -> Option<u32> {{\n    macro_rules! m {{ ($x:expr) => {{ $x + 1 }}; }}\n    if a > 1 && b.len() < 3 {{ Some(m!(a)) }} else {{ None }}\n}}\n"
    body, i = "", 0
    while len(body) + len(blk.format(i=i)) <= rem: body += blk.format(i=i); i += 1
    pad = rem - len(body); body += "\n" * pad if pad < 3 else "//" + "x" * (pad - 3) + "\n"
    if rem: open("filler.rs", "w").write(body); out.append(("synthetic:filler.rs", os.path.abspath("filler.rs"), rem))
    with open("sample.tsv", "w") as o:
        for r in out: o.write("\t".join(map(str, r)) + "\n")
    print(len(out), sum(r[2] for r in out), "filler", rem)
def rustc_time():
    S = [l.rstrip("\n").split("\t") for l in open("sample.tsv")]; B = [open(p, "rb").read() for _, p, _ in S]
    def once():
        per = []; t = time.perf_counter()
        for b in B:
            try: b.decode("utf-8")
            except UnicodeDecodeError: per.append(0); continue
            per.append(run(b, "2024")[2])
        return time.perf_counter() - t, per
    once(); R = [once() for _ in range(5)]; T = [r[0] for r in R]
    idx = sorted(range(5), key=lambda i: T[i])[2]; per = R[idx][1]
    small = sorted(p for p, b in zip(per, B) if len(b) < 1024); mid = sorted(p for p, b in zip(per, B) if 1024 <= len(b) < 32768)
    print("files", len(B), "procs/run", len(B), "median", statistics.median(T), "min", min(T), "max", max(T), "per-file ms", 1000*statistics.median(T)/len(B))
    print("small<1KiB n", len(small), "median ms", 1000*statistics.median(small) if small else None, "| 1-32KiB n", len(mid), "median ms", 1000*statistics.median(mid))
    json.dump(per, open("rustc_per_file.json", "w"))
if __name__ == "__main__":
    os.makedirs(D, exist_ok=True); os.chdir(D); {"build": build, "oracle": oracle, "sample": sample, "rustc-time": rustc_time}[sys.argv[1]]()
```

</details>

<details><summary>probes.py (тексти синтетичних і `local-cli` проб)</summary>

```python
# P: (id, власна редакція, байти, група). cli-проби — дослівні входи з tests/cli.rs.
def s(x): return x.encode("utf-8")
P = [
 ("cli-bom-shebang", "2024", s("﻿#!/usr/bin/env x\n#[test]\nfn a() {}\n"), "local-cli"),
 ("cli-crlf", "2024", s("// c\r\n#[test]\r\nfn a() {}\r\n\r\n#[\r\n  test\r\n]\r\n/* x\r\n*/ pub(crate)\r\nfn b() { /* a /* nested */ b */ // t\r\n}\r\n"), "local-cli"),
 ("cli-sig-macro-unit", "2024", s("#[test]\nfn a() -> unit! {} { helper() }"), "local-cli"),
 ("cli-sig-macro-type", "2024", s("#[test]\nfn a() -> as_type! { () } {}"), "local-cli"),
 ("cli-unicode-mod", "2024", s("mod परीक्षा {\n#[test]\nfn a() {}\n}"), "local-cli"),
 ("cli-shebang-vs-inner-attr", "2024", s("#!\n[allow(dead_code)]\n#[test]\nfn a() {}\n"), "local-cli"),
 ("cli-late-error", "2024", s("#[test]\nfn a() {}\nfn b() { let x = (1 +); }\n"), "local-cli"),
 ("cli-external-mod-compile-error", "2024", s('mod missing;\ncompile_error!("no");\nfn typed() -> u8 { "x" }\n#[test]\nfn a() {}\n'), "local-cli"),
 ("cli-macro-lookalikes", "2024", s('macro_rules! m { () => { #[test] fn g() {} }; }\nm! { #[test] fn h() {} }\nfn lt<\'a>(_: &\'a str) -> char { \'{\' }\n'), "local-cli"),
 # --- ключові слова між редакціями
 ("kw-async-ident-fn", "2015", s("fn async() {}\nfn main() { let await = 1; let dyn = 2; let _ = (await, dyn); async(); }\n"), "synth"),
 ("kw-async-block-fn", "2018", s("async fn f() { g().await; }\nasync fn g() {}\nfn h(_: &dyn Send) {}\n"), "synth"),
 ("kw-try-ident", "2015", s("fn try() {}\nfn main() { try(); }\n"), "synth"),
 ("kw-try-ident-2018-bad", "2018", s("fn try() {}\n"), "synth"),
 ("kw-gen-ident", "2021", s("fn gen() {}\nfn main() { let gen = 1; gen(); }\n"), "synth"),
 ("kw-gen-ident-2024-bad", "2024", s("fn gen() {}\n"), "synth"),
 ("kw-gen-raw-ident", "2024", s("fn r#gen() {}\nfn main() { r#gen(); }\n"), "synth"),
 ("kw-dyn-bare-trait", "2015", s("trait T {}\nfn f(_: Box<T>) {}\n"), "synth"),
 ("kw-anon-trait-param", "2015", s("trait T { fn f(u8); }\n"), "synth"),
 ("kw-anon-trait-param-2018-bad", "2018", s("trait T { fn f(u8); }\n"), "synth"),
 # --- новіші конструкції
 ("new-let-chain", "2024", s("fn f(a: Option<u8>) { if let Some(x) = a && x > 1 && let Some(y) = a { let _ = y; } }\n"), "synth"),
 ("new-let-else", "2021", s("fn f(a: Option<u8>) -> u8 { let Some(x) = a else { return 0 }; x }\n"), "synth"),
 ("new-async-closure", "2024", s("fn f() { let c = async || 1; let d = async move |x: u8| x; }\n"), "synth"),
 ("new-unsafe-extern", "2024", s('unsafe extern "C" { safe fn a(); pub unsafe fn b(); }\n'), "synth"),
 ("new-unsafe-attr", "2024", s("#[unsafe(no_mangle)]\npub extern \"C\" fn f() {}\n"), "synth"),
 ("new-use-bound", "2024", s("fn f<'a>(x: &'a u8) -> impl Sized + use<'a> { x }\n"), "synth"),
 ("new-const-block-raw-ref", "2024", s("fn f() { let x = 1; let _ = const { 1 + 2 }; let _ = &raw const x; }\n"), "synth"),
 ("new-gat-assoc-bounds", "2021", s("trait T { type A<'a>: Clone where Self: 'a; }\nfn f<I: Iterator<Item: Copy>>(_: I) {}\n"), "synth"),
 ("new-or-pattern-closure", "2021", s("fn f(x: u8) -> u8 { match x { 1 | 2 if x > 0 => 1, _ => 0 } }\nfn g() { let c = |(a | a): (u8, u8)| a; }\n"), "synth"),
 # --- нестабільний синтаксис, який може прийняти parse-only
 ("unstable-try-block", "2021", s("fn f() { let _ = try { 1 }; }\n"), "synth"),
 ("unstable-gen-block", "2024", s("fn f() { let _ = gen { yield 1; }; }\n"), "synth"),
 ("unstable-become", "2024", s("fn f() { become g() }\nfn g() {}\n"), "synth"),
 ("unstable-const-trait", "2024", s("const trait T { fn f(); }\nimpl const T for () { fn f() {} }\n"), "synth"),
 ("unstable-do-yeet", "2024", s("fn f() -> Result<(), u8> { do yeet 1u8 }\n"), "synth"),
 ("unstable-unsafe-binder", "2024", s("fn f(_: unsafe<'a> &'a u8) {}\n"), "synth"),
 ("unstable-impl-alias", "2024", s("type A = impl Sized;\n"), "synth"),
 ("unstable-final-fn", "2024", s("trait T { final fn f() {} }\n"), "synth"),
 ("unstable-guard-if-let", "2024", s("fn f(x: Option<u8>) -> u8 { match x { a if let Some(b) = a => b, _ => 0 } }\n"), "synth"),
 ("unstable-pat-type", "2024", s("fn f(x: u32 is 1..=5) {}\n"), "synth"),
 # --- cfg і атрибути
 ("cfg-valid-inside", "2024", s('#[cfg(any())]\nfn off() { let _ = try { 1 }; }\n#[cfg(test)]\nmod t { #[test] fn a() {} }\n#[cfg_attr(test, test)]\nfn b() {}\n'), "synth"),
 ("cfg-bad-inside", "2024", s('#[cfg(any())]\nfn off() { let x = (1 +); }\n'), "synth"),
 ("cfg-bad-expr", "2024", s('#[cfg(feature = )]\nfn a() {}\n'), "synth"),
 # --- розбирається, але не компілюється
 ("ok-type-error", "2024", s('fn f() -> u8 { "x" }\n'), "synth"),
 ("ok-missing-mod-and-name", "2024", s("mod missing;\nfn f() { undefined_fn(); }\n"), "synth"),
 ("ok-self-in-free-fn", "2024", s("fn f(self) {}\n"), "synth"),
 ("ok-compile-error-macro", "2024", s('compile_error!("x");\n'), "synth"),
 # --- пошкоджені
 ("bad-missing-brace", "2024", s("fn a() {}\nfn b() { let x = 1;\n"), "synth"),
 ("bad-late-expr", "2024", s("fn a() {}\nfn b() { let x = (1 +); }\n"), "synth"),
 ("bad-fn-params", "2024", s("fn a() {}\nfn c( {\n}\nfn d() {}\n"), "synth"),
 ("bad-unterminated-string", "2024", s('fn a() {}\nfn b() { let s = "abc; }\n'), "synth"),
 ("bad-unterminated-block-comment", "2024", s("fn a() {}\n/* x\nfn b() {}\n"), "synth"),
 ("bad-stray-brace", "2024", s("fn a() {}\n}\nfn b() {}\n"), "synth"),
 ("bad-toplevel-stmt", "2024", s("fn a() {}\nlet x = 1;\n"), "synth"),
 ("bad-if-no-cond", "2024", s("fn a() { if }\nfn b() {}\n"), "synth"),
 ("bad-ident-digit", "2024", s("fn 1a() {}\n"), "synth"),
 ("bad-macro-unbalanced", "2024", s("fn a() { m!(1, 2; }\n"), "synth"),
 ("bad-empty-file-ok", "2024", b"", "synth"),
 ("bad-invalid-utf8", "2024", b"fn a() {}\n\xff\xfe\n", "synth"),
 # --- пошкоджені у власній редакції (2015, 2021): старий ідентифікатор лишається коректним, пошкодження — окремо
 ("bad-ed2015-unfinished-expr", "2015", s("fn try() {}\nfn main() { let await = (1 +); try(); }\n"), "synth"),
 ("bad-ed2021-let-else-no-block", "2021", s("fn gen() {}\nfn f(a: Option<u8>) -> u8 { let Some(x) = a else ; x }\n"), "synth"),
]
```

</details>

## Кандидат `syn` 3.0.10 (частина 3, виконано 2026-11-30)

Умови: ті самі, що в «Умови і ревізії» вище (Ubuntu 24.04.5, Intel Core Ultra 7 265, `rustc`/`cargo 1.100.0`, `gcc 13.3.0` не потрібен). Корпус і вибірка відтворені заново за `lab.py`: `manifest.tsv` і `sample.tsv` мають ті самі SHA-256, що в частині 2. Конфігурація: `syn =3.0.10`, `default-features = false`, `full parsing printing clone-impls extra-traits` (**без `visit`**: набір точно як у протоколі). Допоміжна проба з окремою можливістю `visit` (`cargo build --release --features visit`; **не входить до зафіксованого протоколом набору**, нових пакетів не додає) потрібна лише для обходу в пробах `cyc`, `cog`, `cov`, `attr`, `macro`; без неї той самий обхід довелося б писати вручну по ~40 варіантах `Expr` (обсяг не вимірювано). Усі офіційні вимірювання — розбір, прийняття, швидкодія, збірка й розмір — виконано у зафіксованій конфігурації, `proc-macro2 =1.0.107` із `span-locations`, `quote =1.0.47` (для `ToTokens`; вже є в графі). `syn::parse_file` не має параметра редакції; єдиний налаштовуваний вхід — текст. Прототип лежить поза репозиторієм (`/tmp/lab/syn-probe`), повний вміст — наприкінці розділу.

### Прийняття файлів (`syn.tsv` проти `oracle.tsv`)

| Група | Еталон (продукт 2024 / власна) | `syn` accept | `syn` reject |
| --- | --- | --- | --- |
| Локальна, файли (25) | accept / accept | 25 | 0 |
| Реєстрова (748) | accept / accept | 748 | 0 |
| `local-cli` (9) | 8 accept, 1 reject (`cli-late-error`) | 8 | 1 (`cli-late-error`, 3:21) |
| `synth`, продукт accept (27) | accept / accept | 24 | **3** |
| `synth`, продукт reject, власна accept (4) | reject / accept | 1 (`kw-gen-ident`) | 3 (`kw-async-ident-fn`, `kw-try-ident`, `kw-anon-trait-param`) |
| `synth`, reject / reject (18) | reject / reject | 1 (`kw-gen-ident-2024-bad`) | 17 |

Режим А (рішає `syn`): **відмови на прийнятому тексті** — 3 (мінімальні приклади нижче), **прийняття відхиленого тексту** — `fn gen() {}` у 2024 (`kw-gen-ident-2024-bad`; `gen` для `syn` звичайний ідентифікатор), у власній редакції 2021 те саме правильно. Режим Б (`rustc` попереду, `syn` після коду 0): прийняття відхиленого тексту зникає (`rustc` відхиляє `fn gen(){}` у 2024), а три відмови на прийнятому тексті **лишаються**, бо `rustc` їх приймає. Для текстів, які приймає лише власна редакція (2015: `async`/`try` як ідентифікатори, анонімні параметри трейта), `rustc` у режимі Б з редакцією крейта передасть їх, а `syn` відхилить: редакція не вибирається. Усі 773 файли корпусу (25 + 748) і 8 прийнятих `local-cli` розібрано без помилок; 426 із 426 файлів вибірки пройшли обидва кроки режиму Б.

Відкриті винятки (редакція 2024, продукт — accept; `syn` — reject; людина ще не погодила жоден): 
- **E1** `fn f() { let _ = gen { yield 1; }; }` — `syn`: 1:23 «expected identifier or integer». 
- **E2** `fn f() -> Result<(), u8> { do yeet 1u8 }` — 1:27 «expected an expression». 
- **E3** `trait T { final fn f() {} }` — 1:10 «expected one of: `fn`, `const`, …».
Усі три — нестабільний синтаксис, який приймає `parse-only`. Вплив на метрики: файл із такою конструкцією не отримує дерева, отже жодної з п'яти метрик (у режимах А і Б однаково: в Б — після успіху `rustc`). Власна редакція: `kw-async-ident-fn` (`fn async() {}`, 2015), `kw-try-ident` (`fn try() {}`, 2015) — обидва reject 1:3; `kw-anon-trait-param` (`trait T { fn f(u8); }`, 2015) — reject 1:17 «expected `:`». Прийняті `syn` нестабільні конструкції: `try`-блок, `become` і `unsafe<'a>` (як `Verbatim`, див. нижче), `type A = impl`, `if let` у guard; `cfg-bad-expr` (`#[cfg(feature = )]`) прийнято; ``is`-шаблон відхилено, як і в продукту; `const trait T {}` (елемент) — прийнято як `Verbatim` (див. нижче).

Відкриті винятки за власною редакцією (**E4–E6**, редакція 2015; жодного не погоджено; до критерію 1 належать як коректні входи у власній редакції). Тексти — `synth/kw-async-ident-fn.rs` (`fn async() {}` + `fn main`, що викликає `async()`), `synth/kw-try-ident.rs` (`fn try() {}`), `synth/kw-anon-trait-param.rs` (`trait T { fn f(u8); }`), повні в `probes.py`.

| Приклад | `rustc` 2024 (продукт) | `rustc` 2015 (власна) | `syn` | Режим А | Режим Б | Вплив на метрики |
| --- | --- | --- | --- | --- | --- | --- |
| E4 `fn async() {}` | reject («found keyword `async`») | accept | reject 1:3 («found keyword `async`») | хибна відмова | `rustc` accept → `syn` reject: відмова лишається | файл без дерева: жодної з п'яти метрик |
| E5 `fn try() {}` | reject («found reserved keyword `try`») | accept | reject 1:3 | хибна відмова | те саме | те саме |
| E6 `trait T { fn f(u8); }` | reject («expected one of `:`, `@`, or `|`») | accept | reject 1:17 («expected `:`») | хибна відмова | те саме | те саме |

Нестабільні конструкції, які `syn` приймає, але подає без вузлів (**`Verbatim`**, сирі токени; проба `syn-probe verb`, 2026-11-30): `become` (`Expr::Verbatim`), `unsafe<'a>` (тип), `const trait` (елемент); `try`-блок, `type A = impl`, `if let` у guard розібрано повноцінними вузлами. Статус файла для `Verbatim` у обох режимах — «прийнято», тож перевірка статусу сама повноти вузлів не доводить. Для когнітивної метрики важливий лише `become`: `fn f() { become f() }` (еталон 2024 — accept) віддає `Expr::Verbatim` з токенів `become f ( )`; **відновлення працює**: перший токен `become`, решта токенів розбирається `syn::parse2::<Expr>` у `ExprCall` (func за 1:16) — форма самовиклику визначається так само, як для звичайного виклику (`self-call=true`); те саме для `become self.f()` (`ExprMethodCall`, `self-call=true`). Власний код — ≈ 15 рядків (`become_recover` у `syn-probe`), у продукті потрібне б для кожного `Verbatim`-вузла з відомим префіксом. `unsafe<'a>` і `const trait` на п'ять метрик вузлами не впливають (токени лишаються в `to_token_stream`; цикломатичні/когнітивні вузли в них відсутні за визначенням), але конкретну пробу метрик на них не писано — **не перевірено**. Якщо людина не прийме `Verbatim` як «розібрано», `become` стає окремим відкритим винятком (E7): режим А — файл прийнято без вузла виклику, режим Б — те саме, вплив — прямий самовиклик через `become` не знайдено без адаптера.

Пошкоджені входи у власних редакціях 2015 і 2021 — у підрозділі «Пошкоджені проби у власних редакціях 2015 і 2021» (`bad-ed2015-unfinished-expr`: `syn` 1:3 на старому ідентифікаторі `try`, справжню помилку не досягає; `bad-ed2021-let-else-no-block`: `syn` 2:49 «expected curly braces», збіг з `rustc`). Пошкоджені входи (позиція, діагностика). `syn::Error` дає один рядок:стовпець (стовпець у символах, з 0) і текст; повторного відновлення немає — **часткового дерева не існує** (`Result::Err` без дерева), тому «тихого» неповного дерева бути не може; позначки відновлення не потрібні. Лексичні помилки мають загальний текст «cannot parse string into token stream», але позицію вказують на конкретний токен: `bad-missing-brace` 2:7 (незакрита `{`), `bad-fn-params` 2:4 (незакрита `(`), `bad-unterminated-string` 2:17 (початок рядка), `bad-unterminated-block-comment` 2:0, `bad-stray-brace` 2:0, `bad-macro-unbalanced` 1:18 (невідповідна `}`). Синтаксичні: `bad-late-expr` 2:21 «unexpected end of input, expected an expression», `bad-if-no-cond` 1:12, `bad-toplevel-stmt` 2:0, `bad-ident-digit` 1:3, `cfg-bad-inside` 2:23 (код у вимкненому `cfg` теж розбирається, як у `rustc`), `cli-late-error` 3:21.

### Дані для метрик (`syn-probe loc|cyc|cog|dup|cov|attr|macro`; тексти проб — у коді нижче)

| Пара | Очікувано | Фактично (API / відновлено з тексту) | Власний код проби |
| --- | --- | --- | --- |
| `syn` — LOC | LF, CRLF і BOM+shebang: класи 9 рядків `shebang, comment, comment(doc), code, code, code, comment, blank, code`; літерал `"αβ⏎γ"` — рядки 5–6, 9/10 байтів | **збіг у трьох варіантах (повторено з Unicode-коментарями, див. нижче)**. API: токени з `start()/end()` (рядок, стовпець у символах) і `byte_range()` (відносно підстроки без BOM і shebang: додаємо зсув 3/довжину shebang; перевірено 68..77, 72..82, 71..80). Звичайні коментарі лексер **відкидає**: відновлено скануванням проміжків між токенами (вкладені `/* /* */ */`); документаційні коментарі приходять токенами `#[doc="…"]` із діапазоном коментаря (визначаються за `//`/`/*` у тексті) | ≈ 35 (токени, позиції) + ≈ 30 (класи рядків) |
| `syn` — цикломатична | `fn f`: let-else, `?`, `if`, `&&`, `\|\|`, `else if`, 3 `match`-гілки (одна з guard), `for`, `while`, `loop`; замикання — окрема одиниця; `trait T { fn d(); fn e(){} }` і `extern { fn x(); }` — декларації без тіла | **збіг**: `ItemFn/ImplItemFn/TraitItemFn.default/ForeignItemFn`, `ExprIf` у `else_branch`, `ExprMatch.arms`, `BinOp::And/Or`, `ExprTry`, `Local.init.diverge`. У 3.x guard — `Pat::Guard` (у 2.x — `Arm.guard`): API змінився | ≈ 66 (спільний обхід із когнітивною) |
| `syn` — когнітивна | вкладеність `if`→`for`→`if`=0/0/1; `else if`/`else` на рівні `if`; послідовності `&&,&&,\|\|` = 2; `continue 'o`; замикання вкладеність +1; вкладена `fn` — нова одиниця й `fn-boundary`; прямий самовиклик `fact(..)`, `Self::fact(..)`, `self.fact(..)` | **збіг** (`nest` у подіях `if@4:1 … continue'o@4:2 closure@5:1 fn-boundary@6:1`; самовиклики трьох форм знайдено за ім'ям функції) | у тому ж обході + ≈ 10 |
| `syn` — дублювання | `use a::b;` і `fn …` токенами: `ident/punct/open/close` і літерали `str/int/float/byte/char` із текстом, рядок/стовпець початку й кінця; діапазон `use` | **збіг**: `1u8`=int, `b'c'`=byte, `'c'`=char, `1.5e3`=float, `"x\ny"`=str; `->` дає два токени `-`,`>` (є `Punct::spacing`); `'a` — `'`+ident; діапазон елемента через `to_token_stream()` (мін/макс) і `Spanned::span()` — `(2,0)..(2,75)`, `use` — `(1,0)..(1,9)`. Документаційні коментарі — токени, їх слід відфільтрувати | ≈ 10 (поверх спільних токенів) |
| `syn` — покриття | LCOV-рядків 7 (хвостовий `\n` не рахується); різних рядків початку операторів `{2,3,5}` | **збіг**: `Stmt` (без `Stmt::Item`) → перший токен через `to_token_stream`; кількість рядків із тексту | ≈ 7 |

LOC-проба `syn` з не-ASCII коментарями (виправлено за зауваженням рецензента: сканер проміжків рухався по байтах і зрізав `str` посередині літери, `syn-probe time` паніка на «З»; тепер крок — довжина символа UTF-8). Вхід `syn-probe loc`: shebang, `// plain`, `/// doc`, блоковий `/* Зауваження⏎   надлишок */` (кирилиця), `/// Документ`, `//! inner`, далі `fn` із рядковим літералом `"αβ⏎γ"`, `// t`, `/* b⏎c */`. Очікувані й фактичні класи 13 рядків у LF, CRLF і BOM+LF збіглися: `shebang, comment, comment(doc), comment, comment, comment(doc), comment(doc), code, code, code, comment, blank, code` — звичайні (`//`, `/* */`) і документаційні (`///`, `//!`) коментарі тепер розрізняються (раніше обидва були «comment»). Точні діапазони коментарів у байтах початкового тексту (LF): `// plain` [17..25], `/// doc` (doc) [26..33], блоковий кириличний [34..80] (46 байт, 2 рядки), `/// Документ` (doc) [81..101], `//! inner` (doc) [102..111], `// t` [137..141], `/* b⏎c */` [156..165]; у CRLF діапазони `//`-коментарів містять кінцевий `\r` (напр. `// plain\r` [18..27]), у BOM+LF зсунуті на 3 байти (`// plain` [20..28]). Штатний `syn-probe time sample.tsv` (етап `lex+LOC`) на 426 файлах пройшов без паніки: 0,187 с.

Атрибути (`attr`): `#[test] fn a` — `attrs=[test]`; `#[cfg(test)] mod t` — `cfg (test)`, вміст розібрано (`content=true`); вкладений `fn b` бачить власний `#[test]`, але **не** успадковує `cfg(test)` — власний обхід має нести стек модулів; `#[cfg_attr(test, test)]` і `#[cfg_attr(test, cfg(test))]` приходять невиконаними сирими токенами (`cfg_attr (test , cfg (test))`), тож розпізнавання тестового коду через `cfg_attr` потребує власної розгортки; усе тіло `mod u`/`fn d` розібрано незалежно від `cfg`. Відбір тестового файла за шляхом — окреме джерело, не парсер.

Макроси (`macro`, тексти проби в коді): `macro_rules! m { ($x:expr) => { $x + 1 }; }` → `Item::Macro` з `ident=m` і 15 токенів із позиціями `(1,17)..(1,41)` (`$`, `x`, `:`, `expr` окремі токени; шаблон і підстановка не розібрані); `#[derive(Debug, Clone)]` — шлях `derive` і сирі токени (2,0); `#[tokio::main]` — шлях `tokio :: main` і позиція (4,0), а тіло `async fn main` розібране як звичайне; `vec![if true {1} else {2}, m!(3)]` — `Macro` із 15 токенами (6,17)..(6,48): `if` і виклик `m!(3)` усередині **невидимі** для обходу; `println!("{}", v.len())` — 7 токенів; макрос у сигнатурі `-> as_type! { u8 }` розібрано як `Type::Macro`. Наслідки (область — написаний файл до розгортання): LOC — рядки макросів рахуються як код за токенами, коментарі всередині виклику лексер відкидає (відновлюються з проміжків); цикломатична й когнітивна — розгалуження в аргументах макроса (`vec![if …]`, `matches!`, `assert!`) і код, що з'являється після розгортання, не враховуються (недооцінка); дублювання — токени аргументів видимі, розгортка ні, тіла `macro_rules!` порівнюються як сирі токени; покриття — оператор-макрос дає один рядок початку, рядки всередині багаторядкового виклику не дають окремих початків.

### Витрати

Розбір (в пам'яті, вибірка з частини 2: 426 файлів, 4 194 304 байти, **зафіксована конфігурація без `visit`**, релізна збірка, один прогрів і 5 прогонів, кожен із новим розбором; читання окремо — 17–20 мс; повторено 2026-11-30 після зауважень): `syn::parse_file` — медіана **0,162 с** (мін 0,160, макс 0,164; 0,381 мс/файл), у складі `osavul --syn-probe` — 0,166 с (0,162–0,167); лексер + класи рядків (адаптер LOC) — 0,187–0,190 с. Поріг 5 с виконано з запасом ≈ 30×. Режим Б (пофайловий `rustc`; байти джерел для `rustc` і тексти для `syn-probe serve` завантажено **до заміру**, у замірі кандидату йде лише номер входу; 426 процесів на прохід; 1 прогрів + 5 проходів): медіана **3,498 с** (3,476–3,701), 8,21 мс/файл, 426 із 426 дійшли до `syn`, помилок 0; частини проходу: `rustc` 3,188 с, кандидат + обмін по каналу 0,308 с; накладні стенда без розбору (команда `noop`, той самий цикл) — 0,033 с, повний прохід 3,527 с (розкид між прогонами `rustc` ≈ ±0,3 с більший за внесок `syn`, тому частки `rustc` ≈ 91 % оцінні). Режим А — лише 0,162 с. Не вимірювалась пам'ять: карта джерел `proc-macro2` у потоці лише росте (не перевірено вплив на довгий запуск).

Збірка (копії `/tmp/build/base` і `/tmp/build/syn`, `cargo build --release`, `rm -rf target`, кеш реєстру теплий, по одному прогону; 2026-11-30, **зафіксована конфігурація без `visit`**): база — **26,8 с** (user 55,6 с), `osavul` **3 364 976 байт**; з викликом `syn` (модуль `probe` без Visit-проб + `--syn-probe` у `main`) — **26,8 с** (user 68,9 с), **5 820 168 байт**, різниця **+2 455 192 байти (+73,0 %)**, за стінним часом різниці немає, за user-часом +13,3 с (+24 %). Попередній вимір із `visit` (+3 184 368 байт, +4,8 с стінного часу) вилучено з підсумків: він стосувався зміненої конфігурації. Отримання залежностей: нічого нового — усі пакети вже в кеші. `Cargo.lock` змінюється лише трьома рядками в списку залежностей `osavul` (`proc-macro2`, `quote`, `syn 3.0.10`); нових пакетів немає: `syn 3.0.10`, `proc-macro2 1.0.107`, `quote 1.0.47`, `unicode-ident 1.0.27` уже в графі як залежності процедурних макросів (`displaydoc`, …); для бінарника вони стають залежностями цільової збірки (виявлено за збільшенням розміру, склад одиниць компіляції не порівнювався). Нова можливість `span-locations` змінює збірку `proc-macro2` для всього графа (вплив на інші макроси не досліджувався; збірка пройшла).

Супровід (crates.io API, 2026-11-30): 363 версії; **19 релізів за 12 місяців** (2025-12-30 … 2026-11-09), 3.0.0 — 2026-07-18 (після 2.0.0 — 2023-03-17, 1.0.0 — 2019-08-13), 3.0.10 — 2026-11-09; `rust-version` 1.71. Стабільність API: між `2.0.119` і `3.0.10` (обидві в `Cargo.lock`) змінився тип guard (`Arm.guard` → `Pat::Guard`), поля замикання (`or1_token` → `inputs_begin`, додано `modifiers`) — мажорний бік змін відчутний уже для обходу метрик. Нові конструкції: `let`-ланцюги, `let-else`, асинхронні замикання, `unsafe extern`, `#[unsafe(..)]`, `use<..>`, `const {}`/`&raw const`, GAT, `try`-блоки розібрано (9 проб `new-*` і 5 нестабільних приймаються); відстає на `gen`-блоках, `do yeet`, `final fn`.

Платформи. `syn`, `proc-macro2`, `quote`, `unicode-ident` — чистий Rust без `cc` і C-компілятора (`syn` і `unicode-ident` без `build.rs`; `build.rs` у `proc-macro2` і `quote` лише перевіряє версію `rustc`) — джерела: `Cargo.toml`/`build.rs` крейтів у кеші реєстру. Висновок для `x86_64-unknown-linux-gnu` — перевірено збіркою й прогонами. Для `x86_64-pc-windows-msvc` і `aarch64-apple-darwin` кросперевірку **заблоковано**: `cargo check --target …` падає з `E0463` (немає стандартної бібліотеки цілі, `rustup` відсутній у VM), нативні запуски — **не проведено**; висновок про них спирається лише на відсутність нативних залежностей.

Обсяг адаптації (написано для проби / оцінка решти, оцінка не вимірювалась): токени й позиції — 35 рядків написано; LOC — 30 написано, у продукті ще Unicode-межі в рядках, `r#"…"#`, модульні атрибути `#![…]` і узгодження зі shebang (≈ 60–80 рядків разом); цикломатична/когнітивна — обхід 66 рядків без правил нарахування, правила й обробка `cfg_attr`, тестових модулів і самовиклику методами ≈ 150–250; дублювання — 10 рядків, фільтр doc-токенів і діапазони декларацій ≈ 40; покриття — 7 рядків, ≈ 20 для інтеграції.

### Підсумок за критеріями (`syn`)

Критерій 1 (прийнятий еталоном файл розбирається; дані для п'яти метрик): дані для всіх п'яти метрик є в AST (допоміжний обхід у пробах — з `visit`, поза протоколом; офіційна конфігурація без `visit` потребує ручного обходу варіантів `Expr`, цього не писано); на корпусі файлів Осавула й реєстру (773 файли) — **виконано**; на синтетиці — **не виконано**: відкриті E1–E3 (нестабільний синтаксис 2024), **E4–E6 (коректні входи 2015: редакція не вибирається)**, за потреби E7 (`become` як `Verbatim`). Швидкодія (5 с): виконано (0,162 с). Режим А дає ще й прийняття відхиленого `fn gen(){}` у 2024; режим Б його усуває, але не усуває відмов E1–E6.

<details><summary>Cargo.toml і src/main.rs прототипу syn-probe</summary>

```toml
[package]
name = "syn-probe"
version = "0.0.0"
edition = "2024"
[features]
# допоміжна проба: НЕ входить до зафіксованого протоколом набору можливостей syn
visit = ["syn/visit"]
[dependencies]
syn = { version = "=3.0.10", default-features = false, features = ["full", "parsing", "printing", "clone-impls", "extra-traits"] }
proc-macro2 = { version = "=1.0.107", features = ["span-locations"] }
quote = "=1.0.47"
```

Команди (cwd `/tmp/lab/data`, після `lab.py build|oracle|sample`): `cargo build --release` у `/tmp/lab/syn-probe`; `syn-probe check manifest.tsv > syn.tsv` (звірка з `oracle.tsv` скриптом `python3 -I /tmp/lab/bin/cmp.py syn.tsv`); `syn-probe time sample.tsv`; `python3 -I /tmp/lab/bin/combo.py /tmp/lab/syn-probe/target/release/syn-probe` (скрипти `combo.py` і `cmp.py` зберегти в `/tmp/lab/bin`, текст — у розділах `tree-sitter` і `ra_ap_syntax` нижче; у `/tmp/lab/data` лежать лише TSV) (**обов'язковий аргумент — шлях до виконуваного файла проби**; `combo.py` завантажує всі джерела наперед командами `load`, у замірі шле `parse <i>` і `noop <i>`, 1 прогрів + 5 прогонів); проби: `syn-probe loc|dup|macro|verb` у зафіксованій конфігурації, `cyc|cog|cov|attr` і повний `macro` — лише зі збіркою `--features visit` (`CARGO_TARGET_DIR` окремий). Збірка варіанта: копія репозиторію, `mod probe;` у `src/main.rs`, `probe.rs` = `main.rs` прототипу з `fn main` → `pub fn run_with(mut a: Vec<String>)` (`a.insert(0, String::new())`), гілка `--syn-probe` на початку `main`, три рядки залежностей (без `visit`) у `Cargo.toml`.

```rust
// syn-probe: прототип виміру (тимчасовий, поза репозиторієм).
use proc_macro2::{Delimiter, Span, TokenStream, TokenTree};
use quote::ToTokens;
use std::io::{BufRead, Write};
use std::{env, fs, hint::black_box, str::FromStr, time::Instant};
use syn::spanned::Spanned;
#[cfg(feature = "visit")]
use syn::visit::{self, Visit};
use syn::{Expr, Stmt};
#[cfg(feature = "visit")]
use syn::{BinOp, ExprIf};

type P = (usize, usize); // (рядок з 1, стовпець у символах з 0)
#[derive(Clone)]
struct Tok { kind: String, text: String, s: P, e: P }

// ==== позиції та токени (спільне для LOC і дублювання)
fn pos(s: Span) -> (P, P) { let a = s.start(); let b = s.end(); ((a.line, a.column), (b.line, b.column)) }
fn flat(ts: TokenStream, out: &mut Vec<Tok>) {
    fn push(out: &mut Vec<Tok>, kind: &str, text: String, sp: Span) { let (s, e) = pos(sp); out.push(Tok { kind: kind.into(), text, s, e }); }
    for tt in ts {
        match tt {
            TokenTree::Group(g) => {
                let (o, c) = match g.delimiter() { Delimiter::Parenthesis => ("(", ")"), Delimiter::Brace => ("{", "}"), Delimiter::Bracket => ("[", "]"), Delimiter::None => ("", "") };
                if !o.is_empty() { push(out, "open", o.into(), g.span_open()); }
                flat(g.stream(), out);
                if !c.is_empty() { push(out, "close", c.into(), g.span_close()); }
            }
            TokenTree::Ident(i) => push(out, "ident", i.to_string(), i.span()),
            TokenTree::Punct(p) => push(out, "punct", p.as_char().to_string(), p.span()),
            TokenTree::Literal(l) => { let k = lit_kind(&l); push(out, &k, l.to_string(), l.span()) }
        }
    }
}
fn lit_kind(l: &proc_macro2::Literal) -> String {
    match syn::Lit::new(l.clone()) { syn::Lit::Str(_) => "str", syn::Lit::ByteStr(_) => "bytestr", syn::Lit::CStr(_) => "cstr", syn::Lit::Byte(_) => "byte", syn::Lit::Char(_) => "char", syn::Lit::Int(_) => "int", syn::Lit::Float(_) => "float", _ => "other" }.into()
}
// BOM і shebang знімає syn::parse_file; тут те саме, щоб лексер бачив ту саму підстроку. Повертає зсув у байтах.
fn strip(src: &str) -> usize {
    let mut off = if src.starts_with('\u{feff}') { 3 } else { 0 };
    let r = &src[off..];
    if r.starts_with("#!") && !r[2..].trim_start().starts_with('[') { off += r.find('\n').unwrap_or(r.len()); }
    off
}
fn line_starts(src: &str) -> Vec<usize> { let mut v = vec![0]; for (i, b) in src.bytes().enumerate() { if b == b'\n' { v.push(i + 1); } } v }
fn byte_of(src: &str, ls: &[usize], p: P) -> usize { // (рядок, стовпець-символ) -> байт; стовпці proc-macro2 рахує в символах
    let st = ls[p.0 - 1]; st + src[st..].char_indices().nth(p.1).map(|x| x.0).unwrap_or(src.len() - st)
}
fn file_tokens(src: &str) -> (Vec<Tok>, usize) { let off = strip(src); let mut v = vec![]; flat(TokenStream::from_str(&src[off..]).expect("lex"), &mut v); (v, off) }
fn lines_of(src: &str) -> usize { src.split('\n').count() - usize::from(src.ends_with('\n')) }

// ==== LOC: класи фізичних рядків (code/comment/blank/shebang); коментарі беруться з проміжків між токенами
fn block_end(g: &str, i: usize) -> usize { let (mut d, mut j) = (0, i); loop { if g[j..].starts_with("/*") { d += 1; j += 2 } else if g[j..].starts_with("*/") { d -= 1; j += 2; if d == 0 { return j } } else { j += g[j..].chars().next().map_or(1, char::len_utf8) } if j >= g.len() { return g.len() } } }
fn classify(src: &str) -> Vec<&'static str> { classify_full(src).0 }
type Rng = (&'static str, usize, usize); // (клас, початок байта, кінець байта) коментаря
fn classify_full(src: &str) -> (Vec<&'static str>, Vec<Rng>) {
    let mut rngs: Vec<Rng> = vec![]; let mut docs: Vec<(usize, usize)> = vec![];
    let n = lines_of(src); let mut cls = vec!["blank"; n + 1]; let ls = line_starts(src); let (toks, off) = file_tokens(src);
    let line_of = |b: usize| ls.partition_point(|&s| s <= b); // 1-based
    let mut gaps: Vec<(usize, usize)> = vec![]; let mut prev = off; let mut code: Vec<(usize, usize)> = vec![];
    let mut skip_until = 0usize; // токени doc-коментаря (#, [, doc, =, літерал, ]) мають діапазон коментаря
    for t in &toks {
        let (sb, eb) = (byte_of(src, &ls, t.s), byte_of(src, &ls, t.e));
        if sb < skip_until { continue }
        if src[sb..].starts_with("//") || src[sb..].starts_with("/*") {
            let end = if src[sb..].starts_with("//") { src[sb..].find('\n').map_or(src.len(), |x| sb + x) } else { block_end(src, sb) };
            skip_until = end; docs.push((sb, end)); rngs.push(("comment(doc)", sb, end)); gaps.push((prev, sb)); prev = end; code.push((usize::MAX, end)); gaps.push((sb, end)); continue;
        }
        gaps.push((prev, sb)); prev = eb.max(prev); code.push((sb, eb));
    }
    gaps.push((prev, src.len()));
    for &(a, b) in &gaps { // у проміжку лише пробіли й коментарі
        let g = &src[a.min(b)..b]; let mut i = 0; let gb = g.as_bytes();
        while i < gb.len() {
            if g[i..].starts_with("//") { let e = g[i..].find('\n').map_or(g.len(), |x| i + x); for l in line_of(a + i)..=line_of(a + e.max(i + 1) - 1) { cls[l] = "comment"; } rngs.push(("comment", a + i, a + e)); i = e; }
            else if g[i..].starts_with("/*") { let (mut d, mut j) = (0, i); loop { if g[j..].starts_with("/*") { d += 1; j += 2 } else if g[j..].starts_with("*/") { d -= 1; j += 2; if d == 0 { break } } else { j += g[j..].chars().next().map_or(1, char::len_utf8) } if j >= g.len() { break } } for l in line_of(a + i)..=line_of(a + j - 1) { cls[l] = "comment"; } rngs.push(("comment", a + i, a + j)); i = j; }
            else { i += g[i..].chars().next().map_or(1, char::len_utf8) }
        }
    }
    for &(a, b) in &code { if a == usize::MAX { continue } for l in line_of(a)..=line_of(b.max(a + 1) - 1) { cls[l] = "code"; } }
    for &(a, b) in &docs { for l in line_of(a)..=line_of(b.max(a + 1) - 1) { cls[l] = "comment(doc)"; } }
    if off > 0 && src[..off].contains("#!") && src.trim_start_matches('\u{feff}').starts_with("#!") { cls[1] = "shebang"; }
    rngs.retain(|r| r.0 == "comment(doc)" || !docs.iter().any(|d| d.0 == r.1 && d.1 == r.2)); rngs.sort_by_key(|r| r.1); (cls[1..].to_vec(), rngs)
}

fn find_lit(ts: TokenStream) -> Option<Span> { for t in ts { match t { TokenTree::Group(g) => if let Some(x) = find_lit(g.stream()) { return Some(x) }, TokenTree::Literal(l) if l.to_string().starts_with("\"αβ") => return Some(l.span()), _ => {} } } None }
fn loc_probe() {
    let base = "#!/usr/bin/env x\n// plain\n/// doc\n/* \u{417}\u{430}\u{443}\u{432}\u{430}\u{436}\u{435}\u{43d}\u{43d}\u{44f}\n   \u{43d}\u{430}\u{434}\u{43b}\u{438}\u{448}\u{43e}\u{43a} */\n/// \u{414}\u{43e}\u{43a}\u{443}\u{43c}\u{435}\u{43d}\u{442}\n//! inner\nfn a() -> &'static str { // t\n    \"\u{3b1}\u{3b2}\n\u{3b3}\" /* b\nc */\n\n}\n";
    let want = ["shebang", "comment", "comment(doc)", "comment", "comment", "comment(doc)", "comment(doc)", "code", "code", "code", "comment", "blank", "code"];
    for (name, s) in [("LF", base.to_string()), ("CRLF", base.replace('\n', "\r\n")), ("BOM+LF", format!("\u{feff}{base}"))] {
        let got = classify(&s); let ok = got == want;
        let (toks, off) = file_tokens(&s); let ls = line_starts(&s);
        let lit = toks.iter().find(|t| t.text.starts_with("\"αβ")).unwrap();
        let (b0, b1) = (byte_of(&s, &ls, lit.s), byte_of(&s, &ls, lit.e));
        { let (_, r) = classify_full(&s); println!("  comment-ranges(byte): {}", r.iter().map(|(k, a, b)| format!("{k}[{a}..{b}]={}", s[*a..*b].replace('\r', "\\r").replace('\n', "\\n"))).collect::<Vec<_>>().join(" | ")); }
        println!("LOC {name}: lines={} classes={:?} {}", lines_of(&s), got, if ok { "OK" } else { "FAIL" });
        println!("  str-literal start={:?} end={:?} slice-ok={} (off={off}) byte_range+off={:?}", lit.s, lit.e, &s[b0..b1] == "\"αβ\nγ\"".replace('\n', if name == "CRLF" { "\r\n" } else { "\n" }), { let r = find_lit(TokenStream::from_str(&s[off..]).unwrap()).unwrap().byte_range(); (r.start + off, r.end + off) });
    }
    // що дає byte_range() від proc-macro2 (глобальна карта джерел між розборами)
    let a = TokenStream::from_str("fn a() {}").unwrap(); let b = TokenStream::from_str("fn b() {}").unwrap();
    println!("  byte_range перший токен: 1-й розбір {:?}, 2-й розбір {:?}", a.into_iter().next().unwrap().span().byte_range(), b.into_iter().next().unwrap().span().byte_range());
    // позиції syn::Error
    let e = syn::parse_file("fn a() {}\nfn b() { let x = (1 +); }\n").unwrap_err(); let (s, _) = pos(e.span()); println!("  помилка: {s:?} {e}");
}

// ==== події для цикломатичної та когнітивної складності
#[cfg(feature = "visit")]
struct Unit { name: String, kind: &'static str, line: usize, ev: Vec<(P, String)>, fname: String }
#[cfg(feature = "visit")]
struct Ev { units: Vec<Unit>, stack: Vec<usize>, nest: usize, macros: Vec<String> }
#[cfg(feature = "visit")]
impl Ev {
    fn cur(&mut self) -> &mut Unit { let i = *self.stack.last().unwrap(); &mut self.units[i] }
    fn ev(&mut self, k: &str, sp: Span) { let (s, _) = pos(sp); let n = self.nest; self.cur().ev.push((s, format!("{k}@{}:{}", s.0, n))); }
    fn unit(&mut self, name: String, kind: &'static str, sp: Span, f: impl FnOnce(&mut Self), fresh: bool) {
        let fname = if kind == "closure" { self.cur().fname.clone() } else { name.clone() };
        let (s, _) = pos(sp); self.units.push(Unit { name, kind, line: s.0, ev: vec![], fname }); self.stack.push(self.units.len() - 1);
        let saved = self.nest; if fresh { self.nest = 0 } else { self.nest += 1 } f(self); self.nest = saved; self.stack.pop();
    }
    fn nested(&mut self, f: impl FnOnce(&mut Self)) { self.nest += 1; f(self); self.nest -= 1; }
    fn if_chain(&mut self, i: &ExprIf, els: bool) {
        self.ev(if els { "else-if" } else { "if" }, i.if_token.span);
        self.visit_expr(&i.cond); self.nested(|s| s.visit_block(&i.then_branch));
        if let Some((e, b)) = &i.else_branch { match &**b { Expr::If(n) => self.if_chain(n, true), o => { self.ev("else", e.span); self.nested(|s| s.visit_expr(o)) } } }
    }
}
#[cfg(feature = "visit")]
fn logic<'a>(e: &'a Expr, ops: &mut Vec<(&'static str, Span)>, leaves: &mut Vec<&'a Expr>) {
    if let Expr::Binary(b) = e { let k = match b.op { BinOp::And(_) => "and", BinOp::Or(_) => "or", _ => { leaves.push(e); return } };
        logic(&b.left, ops, leaves); ops.push((k, b.op.span())); logic(&b.right, ops, leaves); } else { leaves.push(e) }
}
#[cfg(feature = "visit")]
fn call_form(e: &Expr, me: &str) -> Option<&'static str> {
    match e { Expr::Path(p) if p.qself.is_none() => { let s: Vec<_> = p.path.segments.iter().map(|x| x.ident.to_string()).collect();
        if s.len() == 1 && s[0] == me { Some("path") } else if s.len() == 2 && s[0] == "Self" && s[1] == me { Some("Self::path") } else { None } } _ => None }
}
#[cfg(feature = "visit")]
impl<'a> Visit<'a> for Ev {
    fn visit_item_fn(&mut self, f: &'a syn::ItemFn) { let n = f.sig.ident.to_string(); if !self.stack.is_empty() { self.ev("fn-boundary", f.sig.fn_token.span) } self.unit(n, "fn", f.sig.fn_token.span, |s| visit::visit_block(s, &f.block), true) }
    fn visit_impl_item_fn(&mut self, f: &'a syn::ImplItemFn) { let n = f.sig.ident.to_string(); self.unit(n, "fn", f.sig.fn_token.span, |s| visit::visit_block(s, &f.block), true) }
    fn visit_trait_item_fn(&mut self, f: &'a syn::TraitItemFn) { let n = f.sig.ident.to_string(); match &f.default { Some(b) => self.unit(n, "fn", f.sig.fn_token.span, |s| visit::visit_block(s, b), true), None => self.unit(n, "decl(trait)", f.sig.fn_token.span, |_| {}, true) } }
    fn visit_foreign_item_fn(&mut self, f: &'a syn::ForeignItemFn) { self.unit(f.sig.ident.to_string(), "decl(extern)", f.sig.fn_token.span, |_| {}, true) }
    fn visit_expr_closure(&mut self, c: &'a syn::ExprClosure) { self.ev("closure", c.inputs_begin.span); self.unit("closure".into(), "closure", c.inputs_begin.span, |s| visit::visit_expr_closure(s, c), false) }
    fn visit_expr_if(&mut self, i: &'a ExprIf) { self.if_chain(i, false) }
    fn visit_expr_match(&mut self, m: &'a syn::ExprMatch) { self.ev("match", m.match_token.span); self.visit_expr(&m.expr);
        for a in &m.arms { let g = matches!(a.pat, syn::Pat::Guard(_)); self.ev(if g { "arm+guard" } else { "arm" }, a.fat_arrow_token.span()); self.nested(|s| { s.visit_pat(&a.pat); s.visit_expr(&a.body) }) } }
    fn visit_expr_for_loop(&mut self, f: &'a syn::ExprForLoop) { self.ev("for", f.for_token.span); self.visit_expr(&f.expr); self.nested(|s| s.visit_block(&f.body)) }
    fn visit_expr_while(&mut self, f: &'a syn::ExprWhile) { self.ev("while", f.while_token.span); self.visit_expr(&f.cond); self.nested(|s| s.visit_block(&f.body)) }
    fn visit_expr_loop(&mut self, f: &'a syn::ExprLoop) { self.ev("loop", f.loop_token.span); self.nested(|s| s.visit_block(&f.body)) }
    fn visit_expr_try(&mut self, t: &'a syn::ExprTry) { self.ev("try?", t.question_token.span); visit::visit_expr_try(self, t) }
    fn visit_expr_let(&mut self, l: &'a syn::ExprLet) { self.ev("let-cond", l.let_token.span); visit::visit_expr_let(self, l) }
    fn visit_local(&mut self, l: &'a syn::Local) { if let Some(i) = &l.init { if let Some((e, _)) = &i.diverge { self.ev("let-else", e.span) } } visit::visit_local(self, l) }
    fn visit_expr_break(&mut self, b: &'a syn::ExprBreak) { if let Some(l) = &b.label { self.ev(&format!("break'{}", l.ident), l.span()) } visit::visit_expr_break(self, b) }
    fn visit_expr_continue(&mut self, b: &'a syn::ExprContinue) { if let Some(l) = &b.label { self.ev(&format!("continue'{}", l.ident), l.span()) } }
    fn visit_expr_binary(&mut self, b: &'a syn::ExprBinary) {
        let e: Expr = Expr::Binary(b.clone()); let (mut ops, mut leaves) = (vec![], vec![]); logic(&e, &mut ops, &mut leaves);
        if ops.is_empty() { return visit::visit_expr_binary(self, b) }
        for (k, sp) in &ops { self.ev(k, *sp) }
        let runs = 1 + ops.windows(2).filter(|w| w[0].0 != w[1].0).count(); let sp = ops[0].1; self.ev(&format!("logic-seq={runs}"), sp);
        for l in leaves { self.visit_expr(l) }
    }
    fn visit_expr_call(&mut self, c: &'a syn::ExprCall) { let me = self.cur().fname.clone(); if let Some(f) = call_form(&c.func, &me) { self.ev(&format!("self-call({f})"), c.func.span()) } visit::visit_expr_call(self, c) }
    fn visit_expr_method_call(&mut self, c: &'a syn::ExprMethodCall) { let me = self.cur().fname.clone();
        if c.method == me && matches!(&*c.receiver, Expr::Path(p) if p.path.is_ident("self")) { self.ev("self-call(self.method)", c.method.span()) } visit::visit_expr_method_call(self, c) }
    fn visit_macro(&mut self, m: &'a syn::Macro) { let t: Vec<_> = { let mut v = vec![]; flat(m.tokens.clone(), &mut v); v };
        let (a, b) = (t.first().map(|x| x.s), t.last().map(|x| x.e)); let n = m.path.segments.last().unwrap().ident.to_string();
        let tag = format!("macro {n}! {:?} tokens={} {:?}..{:?}", m.delimiter.span().open().start().line, t.len(), a, b); self.macros.push(tag.clone());
        if !self.stack.is_empty() { self.ev(&format!("macro({n}!,opaque)"), m.path.span()) } }
}
#[cfg(feature = "visit")]
fn run_ev(src: &str) -> Ev { let f = syn::parse_file(src).unwrap(); let mut v = Ev { units: vec![], stack: vec![], nest: 0, macros: vec![] }; v.visit_file(&f); v }
#[cfg(feature = "visit")]
fn show_ev(src: &str, tag: &str) {
    let v = run_ev(src);
    for u in &v.units { let mut e = u.ev.clone(); e.sort_by_key(|x| x.0); println!("{tag} {}:{}@{}: {}", u.kind, u.name, u.line, e.iter().map(|x| x.1.as_str()).collect::<Vec<_>>().join(" ")); }
}
#[cfg(feature = "visit")]
const CYC: &str = "fn f(x: Option<u8>) -> Result<u8, ()> {\n    let Some(a) = x else { return Err(()) };\n    let v = g()?;\n    let c = |y: bool| if y { 1 } else { 2 };\n    if a > 1 && v < 2 || a == 0 { 1 } else if a == 3 { 2 } else { 3 };\n    match v { 1 | 2 if a > 0 => {} 3 => {} _ => {} }\n    for _ in 0..a { while false { loop { break; } } }\n    Ok(c(true))\n}\ntrait T { fn d(&self); fn e(&self) { } }\nextern \"C\" { fn x(); }\nfn g() -> Result<u8, ()> { Ok(1) }\n";
#[cfg(feature = "visit")]
const COG: &str = "fn fact(n: u32) -> u32 {\n    if n == 0 { return 1; }\n    'o: for i in 0..n {\n        if i > 1 && i > 2 && i > 3 || i > 4 { continue 'o; }\n        let h = |z: u32| { if z > 0 { 1 } else { 0 } };\n        fn inner() { if true {} }\n    }\n    let r = if n > 5 { 1 } else if n > 3 { 2 } else { 3 };\n    n * fact(n - 1) + Self::fact(1) + self.fact(2)\n}\n";

// ==== дублювання
fn dup_probe() {
    let src = "use a::b;\nfn f() -> u8 { let s = \"x\\ny\"; 1u8 + b'c' as u8 + 'c' as u8 + 1.5e3 as u8 }\n";
    let (t, _) = file_tokens(src);
    println!("DUP токени: {}", t.iter().map(|t| format!("{}:{}@{}:{}-{}:{}", t.kind, t.text, t.s.0, t.s.1, t.e.0, t.e.1)).collect::<Vec<_>>().join(" "));
    let f = syn::parse_file(src).unwrap();
    for it in &f.items { let mut v = vec![]; flat(it.to_token_stream(), &mut v); let kind = if matches!(it, syn::Item::Use(_)) { "use" } else { "item" };
        println!("DUP діапазон {kind}: {:?}..{:?}", v.first().unwrap().s, v.last().unwrap().e); }
    println!("DUP Spanned::span() = {:?} (перший токен чи join?)", pos(f.items[1].span()));
}
// ==== покриття
#[cfg(feature = "visit")]
fn cov_probe() {
    let src = "fn f(a: u8) -> u8 {\n    let x = a; let y = x;\n    let z = x\n        + y;\n    z\n}\n// tail\n";
    struct S(std::collections::BTreeSet<usize>); impl<'a> Visit<'a> for S { fn visit_stmt(&mut self, s: &'a Stmt) { if !matches!(s, Stmt::Item(_)) { let mut v = vec![]; flat(s.to_token_stream(), &mut v); self.0.insert(v[0].s.0); } visit::visit_stmt(self, s) } }
    let mut s = S(Default::default()); s.visit_file(&syn::parse_file(src).unwrap());
    println!("COV фізичних рядків (LCOV)={} різних рядків початку операторів={:?}", lines_of(src), s.0);
}
// ==== атрибути й макроси
#[cfg(feature = "visit")]
fn attr_probe() {
    let src = "#[test]\nfn a() {}\n#[cfg(test)]\nmod t { #[test] fn b() {} mod n { #[cfg_attr(test, test)] fn c() {} } }\n#[cfg_attr(test, cfg(test))]\nmod u { fn d() {} }\n";
    struct A(Vec<String>); impl A { fn at(&self, a: &[syn::Attribute]) -> String { a.iter().map(|a| a.meta.to_token_stream().to_string()).collect::<Vec<_>>().join(" | ") } }
    impl<'a> Visit<'a> for A {
        fn visit_item_fn(&mut self, f: &'a syn::ItemFn) { let s = format!("fn {} @{} attrs=[{}] body-parsed=true", f.sig.ident, f.sig.fn_token.span.start().line, self.at(&f.attrs)); self.0.push(s) }
        fn visit_item_mod(&mut self, m: &'a syn::ItemMod) { let s = format!("mod {} @{} attrs=[{}] content={}", m.ident, m.mod_token.span.start().line, self.at(&m.attrs), m.content.is_some()); self.0.push(s); visit::visit_item_mod(self, m) }
    }
    let mut a = A(vec![]); a.visit_file(&syn::parse_file(src).unwrap()); for l in a.0 { println!("ATTR {l}") }
}
#[cfg(feature = "visit")]
fn macro_probe() {
    let src = "macro_rules! m { ($x:expr) => { $x + 1 }; }\n#[derive(Debug, Clone)]\nstruct S;\n#[tokio::main]\nasync fn main() {\n    let v = vec![if true { 1 } else { 2 }, m!(3)];\n    println!(\"{}\", v.len());\n}\nfn sig() -> as_type! { u8 } { 0 }\n";
    let f = syn::parse_file(src).unwrap();
    for it in &f.items { match it {
        syn::Item::Macro(m) => { let mut t = vec![]; flat(m.mac.tokens.clone(), &mut t); println!("MAC macro_rules ident={:?} tokens={} first={:?} last={:?} text={}", m.ident.as_ref().map(|i| i.to_string()), t.len(), t[0].s, t.last().unwrap().e, t.iter().map(|x| x.text.clone()).collect::<Vec<_>>().join(" ")) }
        syn::Item::Struct(s) => println!("MAC attrs {:?}", s.attrs.iter().map(|a| (a.path().to_token_stream().to_string(), a.meta.to_token_stream().to_string(), pos(a.span()).0)).collect::<Vec<_>>()),
        syn::Item::Fn(f) => println!("MAC fn {} attrs {:?}", f.sig.ident, f.attrs.iter().map(|a| (a.path().to_token_stream().to_string(), pos(a.span()).0)).collect::<Vec<_>>()),
        _ => {} } }
    let v = run_ev(src); for m in &v.macros { println!("MAC {m}") }
    show_ev(src, "MAC");
}
fn type_macro_probe() { let f = syn::parse_file("fn sig() -> as_type! { u8 } { 0 }").unwrap(); if let syn::Item::Fn(f) = &f.items[0] { if let syn::ReturnType::Type(_, t) = &f.sig.output { println!("MAC тип у сигнатурі: {}", matches!(&**t, syn::Type::Macro(_))) } } }

// ==== перевірка файлів, швидкодія, обслуговування
fn read_manifest(p: &str) -> Vec<Vec<String>> { fs::read_to_string(p).unwrap().lines().map(|l| l.split('\t').map(String::from).collect()).collect() }
fn check(p: &str) { // manifest.tsv -> id, статус syn, рядок, стовпець, повідомлення
    for r in read_manifest(p) { let b = fs::read(&r[2]).unwrap_or_default();
        match String::from_utf8(b) { Err(_) => println!("{}\tdecode-error\t\t\t", r[0]),
            Ok(s) => match syn::parse_file(&s) { Ok(_) => println!("{}\taccept\t\t\t", r[0]), Err(e) => { let (a, _) = pos(e.span()); println!("{}\treject\t{}\t{}\t{}", r[0], a.0, a.1, e.to_string().replace('\n', " ")) } } } }
}
fn timing(p: &str) {
    let t = Instant::now(); let files: Vec<String> = read_manifest(p).iter().map(|r| fs::read_to_string(&r[1]).unwrap()).collect(); let rd = t.elapsed();
    let bytes: usize = files.iter().map(|s| s.len()).sum(); println!("files={} bytes={} read={:.1}ms", files.len(), bytes, rd.as_secs_f64() * 1e3);
    for (name, f) in [("parse_file", 0), ("lex+LOC", 1)] {
        let mut ts = vec![]; let mut ok = 0;
        for i in 0..6 { let t = Instant::now(); ok = 0;
            for s in &files { if f == 0 { if black_box(syn::parse_file(black_box(s))).is_ok() { ok += 1 } } else { black_box(classify(black_box(s))); ok += 1 } }
            if i > 0 { ts.push(t.elapsed().as_secs_f64()) } }
        ts.sort_by(|a, b| a.partial_cmp(b).unwrap()); println!("{name}: ok={ok} median={:.3}s min={:.3}s max={:.3}s per-file={:.3}ms", ts[2], ts[0], ts[4], ts[2] * 1e3 / files.len() as f64);
    }
}
// serve: джерела завантажуються наперед ("load <шлях>"), у замірі лише "parse <i>" / "noop <i>" (noop — накладні стенда)
fn serve() { let (si, mut so) = (std::io::stdin(), std::io::stdout()); let mut src: Vec<String> = vec![];
    for l in si.lock().lines() { let l = l.unwrap(); let (cmd, arg) = l.split_once(' ').unwrap_or((l.as_str(), ""));
        let out = match cmd { "load" => { src.push(fs::read_to_string(arg).unwrap_or_default()); "ok" }
            "parse" => if syn::parse_file(&src[arg.parse::<usize>().unwrap()]).is_ok() { "ok" } else { "err" },
            "noop" => { black_box(&src[arg.parse::<usize>().unwrap()]); "ok" } _ => "err" };
        writeln!(so, "{out}").unwrap(); so.flush().unwrap(); } }

// ==== конструкції, які syn приймає, але віддає як Verbatim (сирі токени без вузлів)
fn verbatim_probe() {
    let cases = [
        ("become", "fn f() { become f() }"), ("become-assoc", "impl S { fn f(&self) { become self.f() } }"),
        ("try-block", "fn f() { let _ = try { 1 }; }"), ("unsafe-binder", "fn f(x: unsafe<'a> &'a u8) {}"),
        ("type-impl", "type A = impl Copy;"), ("const-trait", "const trait T {}"), ("if-let-guard", "fn f(x: Option<u8>) { match x { Some(a) if let Some(b) = Some(a) => {}, _ => {} } }"),
    ];
    for (n, src) in cases {
        match syn::parse_file(src) {
            Err(e) => println!("VERB {n}: syn reject {e}"),
            Ok(f) => {
                let dbg = format!("{f:?}"); let v = dbg.matches("Verbatim").count();
                println!("VERB {n}: accept, Verbatim-вузлів={v}");
                if n.starts_with("become") { become_recover(&f); }
            }
        }
    }
}
fn become_recover(f: &syn::File) {
    // відновлення виклику з токенів Verbatim: `become` + решта як звичайний вираз
    fn expr_of(b: &syn::Block) -> Option<&Expr> { match b.stmts.last()? { Stmt::Expr(e, _) => Some(e), _ => None } }
    let (name, blk) = match &f.items[0] { syn::Item::Fn(i) => (i.sig.ident.to_string(), &*i.block),
        syn::Item::Impl(i) => match &i.items[0] { syn::ImplItem::Fn(m) => (m.sig.ident.to_string(), &m.block), _ => return }, _ => return };
    let Some(Expr::Verbatim(ts)) = expr_of(blk) else { println!("  не Verbatim"); return };
    let mut it = ts.clone().into_iter(); let first = it.next();
    let rest: TokenStream = it.collect();
    let first_ok = matches!(&first, Some(TokenTree::Ident(i)) if i == "become");
    match syn::parse2::<Expr>(rest) {
        Ok(Expr::Call(c)) => { let p = pos(c.func.span()).0; println!("  Verbatim: перший токен `become`={first_ok}; відновлено ExprCall (func за {:?}); self-call={}", p, matches!(&*c.func, Expr::Path(p) if p.path.is_ident(&name))) }
        Ok(Expr::MethodCall(c)) => println!("  Verbatim: перший токен `become`={first_ok}; відновлено ExprMethodCall `{}`; self-call={}", c.method, c.method == name.as_str()),
        Ok(_) => println!("  відновлено інший вираз"), Err(e) => println!("  відновити не вдалося: {e}"),
    }
}

fn main() {
    let a: Vec<String> = env::args().collect();
    match a.get(1).map(String::as_str) {
        Some("check") => check(&a[2]), Some("time") => timing(&a[2]), Some("serve") => serve(),
        Some("loc") => loc_probe(),
        Some("verb") => verbatim_probe(), Some("dup") => dup_probe(), Some("macro") => { #[cfg(feature = "visit")] macro_probe(); type_macro_probe() }
        #[cfg(feature = "visit")] Some("cyc") => show_ev(CYC, "CYC"),
        #[cfg(feature = "visit")] Some("cog") => show_ev(COG, "COG"),
        #[cfg(feature = "visit")] Some("cov") => cov_probe(),
        #[cfg(feature = "visit")] Some("attr") => attr_probe(),
        _ => eprintln!("usage"),
    }
}
```

</details>

## Кандидат `tree-sitter` 0.27.2 + `tree-sitter-rust` 0.24.2 (частина 4, виконано 2026-11-30)

Умови: ті самі, що в «Умови і ревізії» (Ubuntu 24.04.5, Intel Core Ultra 7 265, `rustc`/`cargo 1.100.0`, **`gcc 13.3.0` потрібен**: `parser.c` граматики — 6 505 510 байт, плюс C-ядро бібліотеки). Корпус і вибірка відтворені за `lab.py`: `manifest.tsv` і `sample.tsv` мають ті самі SHA-256, що в частині 2. Конфігурація: `tree-sitter =0.27.2` і `tree-sitter-rust =0.24.2`, типові можливості (`tree-sitter`: `std`; `wasm`, `bindgen` вимкнені), `Parser::set_language(&tree_sitter_rust::LANGUAGE.into())`, `parse(text, None)` без `timeout` і `included_ranges`. **Вибору редакції немає**: у `binding_rust/lib.rs` бібліотеки слова «edition» нема, а граматика одна на всі редакції (перевірено `grep`). `parse` повертає дерево завжди (`None` лише за скасування чи таймауту, яких не задано); ознака пошкодження — `root_node().has_error()` (є `ERROR` або `MISSING`, із позицією). Прототип `/tmp/lab/ts-probe` поза репозиторієм, зміст — наприкінці розділу.

### Прийняття файлів (`ts.tsv` проти `oracle.tsv`; «відмова» = `has_error()`)

| Група | Еталон (продукт 2024 / власна) | tree-sitter accept | reject |
| --- | --- | --- | --- |
| Локальна, файли (25) | accept / accept | 25 | 0 |
| Реєстрова (748) | accept / accept | 748 | 0 |
| `local-cli` (9) | 8 accept, 1 reject (`cli-late-error`) | 7 | 2 (`cli-late-error` — вірно; `cli-shebang-vs-inner-attr` — **відмова на прийнятому**) |
| `synth`, продукт accept (27) | accept / accept | 22 | **5** |
| `synth`, продукт reject, власна accept (4) | reject / accept | 2 (`kw-gen-ident`, `kw-anon-trait-param`) | 2 (`kw-async-ident-fn`, `kw-try-ident`) |
| `synth`, reject / reject (18) | reject / reject | **4** | 14 |

Режим А (вирішує tree-sitter): **відмови на прийнятому тексті** — 6 за продуктовим еталоном (E1–E6 нижче) і ще 2 за еталоном власної редакції (E7); **прийняття відхиленого** — 4 за власною редакцією: `fn try() {}` у 2018, `fn gen() {}` у 2024, `trait T { fn f(u8); }` у 2018 (граматика не знає редакцій) і `let x = 1;` на верхньому рівні (`bad-toplevel-stmt`: у корені лишається `let_declaration` без помилки); за продуктовим еталоном 2024 додаються `kw-gen-ident` і `kw-anon-trait-param` (прийняті; продукт відхиляє, власна редакція приймає). Режим Б (`rustc` попереду, tree-sitter після коду 0): прийняття відхиленого зникає, **відмови на прийнятому лишаються** (E1–E6; у власній редакції ще E7). 773 файли корпусу (25 + 748) і 7 із 8 прийнятих `local-cli` розібрано без `ERROR` і `MISSING`; 426 із 426 файлів вибірки пройшли обидва кроки режиму Б. Перевірено також, що дерево повне, а не лише без позначки: у 773 файлах 9 281 `function_item`, 1 837 замикань, 2 813 `if`, 1 592 `match` і ще 5 видів вузлів мають усі обов'язкові поля (`name`/`body`, `condition`/`consequence`, `value`/`body`, `left`/`operator`/`right`, `function`/`arguments`) — **0 пропусків** (`ts-probe req`). Перевірка токенів (`ts-probe cover`): у 17 із 773 файлів 366 непробільних байтів тексту не належать жодному листку дерева; вибірково (4 файли: `tokio/macros/pin.rs:126`, `select.rs:1222`, `itertools/impl_macros.rs:5`, `cons_tuples_impl.rs:9`) це роздільники повторення `$(…),*`, `$(…).+`, `$(…)::*` у `macro_rules!` — **токен-роздільник у дереві відсутній** (решту 13 файлів не розглядали). Відновлення роздільника з тексту між діапазонами сусідніх листків **не перевірено** — прототип його не містить, повторного прогону на 17 файлах не проведено, тому критерій не зараховано, а втрату оформлено як відкритий виняток E8.

Відкриті винятки (редакція 2024, продукт — accept; tree-sitter — `ERROR`; людина жодного не погодила):
- **E1** `unsafe extern "C" { safe fn a(); pub unsafe fn b(); }` — `ERROR` 1:20–1:24 (`safe`); **це стабільний синтаксис**, не нестабільний. Функції `a`, `b` дерево зберегло, але без `safe`.
- **E2** `fn f() { become g() }` — 1:16 (`become`); **E3** `fn f() -> Result<(), u8> { do yeet 1u8 }` — 1:27; **E4** `fn f(_: unsafe<'a> &'a u8) {}` — 1:5 (3 вузли `ERROR`); **E5** `trait T { final fn f() {} }` — 1:10. Усі чотири — нестабільний синтаксис.
- **E6** `#!⏎[allow(dead_code)]⏎#[test]⏎fn a() {}` (`cli-shebang-vs-inner-attr` з `tests/cli.rs`): `rustc` бачить внутрішній атрибут, tree-sitter — `shebang` і вираз-масив `[allow(dead_code)]` із `MISSING ;` 2:18; наступні `#[test] fn a` розібрано.
- **E8** (відкритий, `macro_rules!`, дублювання): `macro_rules! m { ($($x:expr),*) => {}; }` у 2024 — `rustc` приймає, `ts-probe check` повертає `accept` без `ERROR`/`MISSING`, але `ts-probe cover` показує, що кома між `)` та `*` не належить жодному листку; потік токенів для дублювання без роздільника (LOC, цикломатична, когнітивна, покриття не страждають: це шаблон, а не код). Режим А і режим Б (`rustc` пропускає файл) — однаково. На корпусі — 17 файлів, 366 байтів. Усунення вимагає адаптера, який відновить роздільник із тексту між кінцем `)` і початком `*`; його не перевірено.
- **E7** (лише власна редакція 2015): `fn async() {}` + `async();` — `ERROR` 2:62; `fn try() {}` + `try();` — 2:12 (сам оголошення розібрано, виклик — ні).
Вплив на метрики: у вузлі з помилкою (`!` у виводі `bad`) функція не отримує метрик, недоторкнуті елементи дерева лишаються придатними (див. нижче), але для критерію 1 файл не пройдено; у режимах А і Б однаково. Прийняті tree-sitter нестабільні конструкції: `try`-блок (`try_block`), `gen`-блок (`gen_block`), `if let` у guard (`let_condition` у `match_pattern`), `type A = impl Sized` (`abstract_type`), `cfg-bad-expr` (`token_tree` не перевіряється, як і в `rustc` parse-only); `const trait`/`is`-шаблон відхилено, як і в продукту.

Пошкоджені входи у власних редакціях 2015 і 2021 (підрозділ «Пошкоджені проби у власних редакціях 2015 і 2021»): `bad-ed2015-unfinished-expr` — `MISSING identifier` 2:28, обидві функції в дереві; `bad-ed2021-let-else-no-block` — `ERROR` 2:44–2:48 (`else`), обидві функції в корені, `has_error()` істинний. Пошкоджені входи (`ts-probe bad`; рядок з 1, стовпець — байти). Часткове дерево **існує завжди**, його видно за `has_error()` і за вузлами `ERROR`/`MISSING` (`MISSING` — нульова ширина, вставлений відновленням): `bad-missing-brace` — `ERROR` 2:0–2:19, у корені `function_item` + додатковий `ERROR` (вся пошкоджена `fn b` виключена з дерева); `bad-late-expr` — `MISSING identifier` 2:21, `fn b` лишилась у дереві з позначкою; `bad-fn-params` — `MISSING )` 2:5, наступна `fn d` (рядок 4) розібрана без помилок; `bad-unterminated-string` — `ERROR` 2:17–2:18; `bad-unterminated-block-comment` — `block_comment` із `MISSING */` 3:9 (коментар до кінця файла); `bad-stray-brace` — `ERROR` 2:0–2:1, `fn b` розібрана; `bad-if-no-cond` — `ERROR` 1:9–1:11, `fn b` розібрана; `bad-ident-digit` — `ERROR` 1:3–1:4; `bad-macro-unbalanced` — `MISSING )` 1:17; `cli-late-error` — `MISSING identifier` 3:21; `cfg-bad-inside` — `MISSING identifier` 2:23 (код у вимкненому `cfg` розбирається, як у `rustc`). Єдина пропущена помилка — `bad-toplevel-stmt` (вище). Висновок: «корінь є» нічого не гарантує, потрібна обов'язкова перевірка `has_error()` для кожного файла; позиція й локалізація пошкодженого елемента надійні, відновлення невеликих помилок зберігає сусідні елементи.

### Дані для метрик (`ts-probe loc|cyc|cog|dup|cov|attr|macro`; тексти проб — ті самі, що в `syn-probe`, див. код нижче)

| Пара | Очікувано | Фактично (API / відновлено з тексту) | Власний код проби |
| --- | --- | --- | --- |
| tree-sitter — LOC | LF, CRLF, BOM+shebang: класи `shebang, comment, comment, code, code, code, comment, blank, code`; літерал `"αβ⏎γ"` — рядки 5–6 | **збіг у трьох варіантах** (BOM, shebang, CRLF), з розрізненням документаційного коментаря (`comment(doc)`). API: листки з `start_byte/end_byte` і `(row, column)` — **стовпець у байтах**; діапазон літерала 68..77, 72..82, 71..80 — **збігається з `syn`**, зсуву на BOM/shebang не потрібно (BOM пропускається лексером, `shebang` — вузол). Коментарі (`line_comment`, `block_comment`, вкладені `/* /* */ */`) — **вузли дерева**, документаційні мають дочірній `doc_comment`; кінець `line_comment` за CRLF включає `\r` (діапазон 1:0–1:9 для `// plain`) — відсікається | ≈ 14 (токени) + ≈ 11 (класи рядків) |
| tree-sitter — цикломатична | як для `syn`: let-else, `?`, `if`/`else if`/`else`, `&&`/`\|\|`, 3 гілки `match` (одна з guard), цикли, замикання окремо, декларації без тіла | **збіг**: `function_item` (є `body`) і `function_signature_item` (декларація трейта чи `extern`), `let_declaration` з полем `alternative`, `try_expression`, `else_clause`, `match_arm` + поле `condition` у `match_pattern`, `closure_expression`. `let`-ланцюги — окремий вузол `let_chain`, його `&&` — анонімні діти (не `binary_expression`): окрема гілка в обході, у пробі **не реалізована** | ≈ 58 (спільний обхід із когнітивною) |
| tree-sitter — когнітивна | як для `syn`: `if@2:0 for@3:0 if@4:1`, послідовності `&&,&&,\|\|` = 2, `continue 'o`, замикання +1, вкладена `fn` — межа, самовиклики трьох форм | **збіг** (події ідентичні `syn`: `closure@5:1 fn-boundary@6:1`); форми виклику: `identifier` = ім'я, `scoped_identifier` `Self::ім'я`, `field_expression` `self.ім'я` — усі три знайдено синтаксично | у тому ж обході + ≈ 8 |
| tree-sitter — дублювання | 31 токен із видом і текстом літерала, початком і кінцем, діапазон `use` | **збіг**: `1u8`=int, `b'c'`=byte, `'c'`=char, `1.5e3`=float, `"x\ny"`=str; `->` — **один** токен (у `syn` два), `'a` — вузол `lifetime`; `use` (1,0)–(1,9), `fn` (2,0)–(2,75), байти 0..9 / 10..85. Нюанс: роздільники повторення в `macro_rules!` у дерево не потрапляють (вище) | ≈ 7 поверх спільних токенів |
| tree-sitter — покриття | LCOV-рядків 7; різні рядки початку операторів `{2,3,5}` | **збіг**: `let_declaration` ×3 і хвостовий вираз (`identifier`) — іменовані діти `block` крім елементів і коментарів → `[2,3,5]`; рядків із тексту 7 | ≈ 5 |

Атрибути (`attr`): атрибути — **окремі вузли-сусіди** `attribute_item`, а не діти елемента; зв'язок власний (`prev_named_sibling`, пропускаючи коментарі): `#[test] fn a` → `[#[test]]`; `#[cfg(test)] mod t` → є, тіло `declaration_list` розібрано; вкладений `fn b` бачить свій `#[test]`, вкладений `mod n` **не успадковує** `cfg(test)` — потрібен стек модулів; `#[cfg_attr(test, test)]` і `#[cfg_attr(test, cfg(test))]` — сирі токени (`# [ cfg_attr ( test , cfg ( test`), розгортка власна; тіло `mod u` розібрано незалежно від `cfg`. Відбір тестового файла за шляхом — окреме джерело, не парсер.

Макроси (`macro`; токени з позиціями — у виводі проби): `macro_rules! m { ($x:expr) => { $x + 1 }; }` → `macro_definition` із `macro_rule`: шаблон — `token_tree_pattern` (`metavariable $x`@(1,18), `fragment_specifier expr`@(1,21)), підстановка — `token_tree` (`$x`@(1,32), `+`, `1`), 16 токенів з позиціями — **структурніше, ніж у `syn`** (там сирі токени); `#[derive(Debug, Clone)]` → `attribute_item`: `identifier derive`, токени `Debug`, `,`, `Clone`; `#[tokio::main]` → `tokio :: main`, `async fn main` розібрана як звичайна; `vec![if true {1} else {2}, m!(3)]` → `macro_invocation` (6,12)–(6,49), 19 плоских токенів: `if`, `true`, `else`, вкладений `m!(3)` — **не вузли виразів і не вкладений `macro_invocation`**; `println!("{}", v.len())` — 11 токенів, літерал `string_literal`; `-> as_type! { u8 }` — `macro_invocation` у позиції типу (9,12)–(9,27). Наслідки (область — написаний файл до розгортання): LOC — токени й коментарі всередині викликів видимі, рядки точні; цикломатична й когнітивна — розгалуження в аргументах макросів (`vec![if …]`, `matches!`, `assert!`) і код після розгортання **не враховуються** (недооцінка; обхід не заходить у `macro_invocation`); дублювання — токени аргументів видимі, розгортка ні, роздільники повторення в шаблонах втрачено, тож порівняння тіл `macro_rules!` неточне; покриття — макрос-оператор дає один рядок початку, вміст не розкладається.

### Витрати

Розбір (в пам'яті, вибірка з частини 2: 426 файлів, 4 194 304 байти, релізна збірка, один прогрів і 5 прогонів, кожен із новим `parse`; читання окремо — 20 мс; повторено 2026-11-30): `parse` — медіана **0,198 с** (мін 0,196, макс 0,207; 0,465 мс/файл; 0 файлів із помилками), у складі `osavul --ts-probe` — 0,199 с (перший прогін, не повторювався). Поріг 5 с виконано з запасом ≈ 25×. Режим Б (пофайловий `rustc`, джерела завантажено в `ts-probe serve` до заміру, у замірі лише номер входу; 426 процесів на прохід): медіана **3,309 с** (3,153–3,786), 7,77 мс/файл, 426 із 426 дійшли до tree-sitter, помилок 0; частини проходу: `rustc` 2,991 с, кандидат + канал 0,337 с; накладні стенда без розбору (`noop`) — 0,020 с, повний прохід 2,971 с. Режим А — лише 0,198 с. Пам'ять не вимірювалась.

Збірка (копії `/tmp/build/base` і `/tmp/build/ts`, `cargo build --release`, `rm -rf target`, кеш реєстру теплий, по одному прогону; `ts` = `mod probe;` із прототипом + гілка `--ts-probe` у `main` + два рядки залежностей): база — **26,03 с** (user 54,08 с), `osavul` **3 364 976 байт**; з викликом tree-sitter — **29,05 с** (user 74,02 с), **4 826 088 байт**; різниця **+1 461 112 байт (+43,4 %)**, +3,02 с (+11,6 %), +19,9 с CPU. Отримання залежностей: `cargo fetch` у `ts` 0,47 с (пакети вже були в кеші після збірки прототипу, тож час **не** відображає холодне завантаження). `Cargo.lock`: 81 → 95 пакетів, **+14**, жоден не було в графі: у бінарник — `tree-sitter`, `tree-sitter-rust`, `tree-sitter-language`, `streaming-iterator`, `regex`, `regex-automata`, `regex-syntax`, `aho-corasick`; лише на етапі збірки — `cc`, `find-msvc-tools`, `shlex`; ще `equivalent`, `foldhash`, `indexmap` потрапили до графа через `serde_json` як build-залежність `tree-sitter` (склад одиниць компіляції не порівнювався). Прямі нові залежності продукту — дві.

Супровід (crates.io API, 2026-11-30): `tree-sitter` — 83 версії, **14 релізів за 12 місяців** (2025-12-01 … 2026-11-30), мінорні лінії 0.24 → 0.27 за 24 місяці, `0.27.2` — 2026-11-07, `rust-version` 1.90; `tree-sitter-rust` — 16 версій, **2 релізи за 12 місяців** (0.24.1 — 2026-03-19, 0.24.2 — 2026-03-27), попередня мінорна лінія 0.24.0 — 2025-04-01, `tree-sitter-language` — 4 релізи за 12 місяців. Відставання від мови виміряно пробами: `let`-ланцюги, `let-else`, `async`-замикання, GAT, `use<..>`, `const {}`/`&raw`, `try`/`gen`-блоки розібрано, а **стабільний** `safe fn` в `unsafe extern` (з Rust 1.82) — ні (E1); нестабільні `become`, `do yeet`, `final fn`, `unsafe<'a>` не розібрано. Стабільність API: між мінорними лініями бібліотеки й граматики змін API не вимірювали (**не перевірено**); контрактом для метрик є імена вузлів граматики, зміна яких між версіями граматики не досліджувалась.

Платформи. `tree-sitter` і `tree-sitter-rust` збираються через `cc` (`std("c11")`; `build.rs` граматики додає `-utf-8` лише для MSVC) — **потрібен C-компілятор** на кожній цілі: `x86_64-unknown-linux-gnu` — `gcc 13.3.0` (перевірено збіркою й прогонами). Для `x86_64-pc-windows-msvc` `cc` шукає `cl.exe` через `find-msvc-tools`, для `aarch64-apple-darwin` — системний `cc`/`clang` (джерело: `build.rs` двох крейтів і залежності `cc 1.12.0` у кеші реєстру; на цілях **не перевірено**; припущення, що компілятор є, бо його постачають MSVC Build Tools і Xcode Command Line Tools, потрібні й для лінкування). Кросперевірку **заблоковано**: `cargo check --target x86_64-pc-windows-msvc` і `--target aarch64-apple-darwin` падають з `E0463` у `stable_deref_trait` (немає `std` цілі, `rustup` відсутній у VM) ще до `build.rs` tree-sitter; нативні запуски Windows і macOS — **не проведено**. Отже, на відміну від `syn`, кандидат додає C-компіляцію до трьох цілей ADR-0003 без підтвердження на двох із них.

Обсяг адаптації (написано для проби / оцінка решти, оцінка не вимірювалась): токени й позиції — ≈ 14 рядків написано; LOC — ≈ 11 (класи рядків, відсікання кінця рядка в коментарях), у продукті ще ≈ 20–30 (нерозпізнані `#!`, `\r`, межі файла); цикломатична/когнітивна — обхід ≈ 58 рядків без правил нарахування, правила, `let_chain`, `cfg_attr`, тестові модулі, самовиклик методами ≈ 150–250; дублювання — ≈ 7, фільтр коментарів і діапазони декларацій ≈ 40 (+ відсутні роздільники повторення); покриття — ≈ 5, ≈ 20 на інтеграцію; зв'язок атрибутів із елементами (через сусідів) ≈ 10 написано.

### Підсумок за критеріями (tree-sitter)

Критерій 1: на корпусі файлів Осавула й реєстру (773 файли) — **не підтверджено в обох режимах**: без `ERROR`/`MISSING` і з повними обов'язковими полями, але в 17 файлах 366 непробільних байтів (роздільники повторення `macro_rules!`) не належать жодному листку, а відновлення роздільника з початкового тексту й діапазонів не перевірялося — E8 відкритий виняток; на синтетиці й `local-cli` — **не виконано до погодження E1–E6** (E1 — стабільний синтаксис, E6 — приклад із тестів Осавула) і ще E7 за власною редакцією; вибору редакції немає. Дані для п'яти метрик є. Швидкодія (5 с): виконано (0,206 с). Режим А додає прийняття відхиленого (4 приклади) і не вловлює їх; режим Б їх усуває, але не усуває E1–E6. Вирішальні компроміси: потреба в C-компіляторі й +14 пакетів проти точних діапазонів, коментарів як вузлів і структурованих `macro_rules!`.

<details><summary>Cargo.toml, combo.py і src/main.rs прототипу ts-probe</summary>

```toml
[package]
name = "ts-probe"
version = "0.0.0"
edition = "2024"
[dependencies]
tree-sitter = "=0.27.2"
tree-sitter-rust = "=0.24.2"
```

Команди (cwd `/tmp/lab/data`, після `lab.py build|oracle|sample`): `cargo build --release` у `/tmp/lab/ts-probe`; `ts-probe check manifest.tsv > ts.tsv` (звірка з `oracle.tsv` скриптом на Python, порівняння стовпців статусу); `ts-probe bad manifest.tsv <id…>`; `ts-probe cover manifest.tsv`; `ts-probe req manifest.tsv`; `ts-probe time sample.tsv`; `python3 -I /tmp/lab/bin/combo.py <шлях до ts-probe>` (скрипт зберегти в `/tmp/lab/bin`, запускати з `/tmp/lab/data`, де лежать TSV); проби — `ts-probe loc|cyc|cog|dup|cov|attr|macro`, `ts-probe sexp <файл|-> [named]` для дерева. Збірка варіанта: копія репозиторію, `mod probe;` у `src/main.rs`, `probe.rs` = `main.rs` прототипу з `fn main` → `pub fn run(a: Vec<String>)` (без `env::args`), гілка `if env::args().nth(1).as_deref() == Some("--ts-probe") { probe::run(env::args().skip(1).collect()); return ExitCode::SUCCESS; }` на початку `main`, два рядки залежностей вище в `Cargo.toml`.

```python
# combo.py: режим Б. cwd=/tmp/lab/data. Запуск: python3 -I /tmp/lab/bin/combo.py <шлях до виконуваного файла проби> [serve-аргумент=serve]
# Джерела завантажуються в пам'ять і для rustc (байти), і для кандидата (команда "load" до заміру);
# у замірі кандидату йде лише номер входу. Накладні стенда (обмін по каналу) міряються окремо командою "noop".
import os, statistics, subprocess, sys, time
sys.path.insert(0, "/tmp/lab/bin"); import lab
S = [l.rstrip("\n").split("\t") for l in open("sample.tsv")]; B = [open(p, "rb").read() for _, p, _ in S]
srv = subprocess.Popen([sys.argv[1], "serve"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
def ask(c):
    srv.stdin.write(c + "\n"); srv.stdin.flush(); return srv.stdout.readline().strip()
for _, p, _ in S: ask("load " + p)           # поза заміром: одне читання кожного файла
def once(cmd):
    t0 = time.perf_counter(); fed = bad = 0; trc = tcand = 0.0
    for i, b in enumerate(B):
        t = time.perf_counter(); st = lab.run(b, "2024")[0]; trc += time.perf_counter() - t
        if st != "accept": continue
        t = time.perf_counter(); r = ask(f"{cmd} {i}"); tcand += time.perf_counter() - t
        fed += 1; bad += r != "ok"
    return time.perf_counter() - t0, fed, bad, trc, tcand
def run(cmd):
    once(cmd); R = [once(cmd) for _ in range(5)]; return R
def med(R, k): v = sorted(r[k] for r in R); return v[2], v[0], v[4]
for cmd in ("parse", "noop"):
    R = run(cmd); m = med(R, 0)
    print(cmd, "files", len(S), "procs/run", len(S), "fed", R[0][1], "bad", [r[2] for r in R],
          "total median %.3f min %.3f max %.3f | rustc-part median %.3f | candidate-part(+pipe) median %.3f per-file-ms %.2f"
          % (m[0], m[1], m[2], med(R, 3)[0], med(R, 4)[0], 1000 * m[0] / len(S)))
srv.stdin.close()
```

```rust
// ts-probe: прототип виміру tree-sitter (тимчасовий, поза репозиторієм).
use std::io::{BufRead, Write};
use std::{env, fs, hint::black_box, time::Instant};
use tree_sitter::{Node, Parser, Tree};

fn parser() -> Parser { let mut p = Parser::new(); p.set_language(&tree_sitter_rust::LANGUAGE.into()).unwrap(); p }
fn parse(p: &mut Parser, s: &str) -> Tree { p.parse(s, None).expect("parse returned None") }
fn t<'a>(n: Node, s: &'a str) -> &'a str { &s[n.start_byte()..n.end_byte()] }
fn rc(n: Node) -> (usize, usize) { let p = n.start_position(); (p.row + 1, p.column) } // рядок з 1, стовпець — байт від початку рядка
fn rce(n: Node) -> (usize, usize) { let p = n.end_position(); (p.row + 1, p.column) }

// ==== діагностика: перший ERROR/MISSING у прямому порядку, кількості
fn diag(n: Node, errs: &mut usize, miss: &mut usize, first: &mut Option<(String, (usize, usize), (usize, usize))>) {
    if n.is_missing() { *miss += 1; first.get_or_insert((format!("MISSING {}", n.kind()), rc(n), rce(n))); }
    else if n.is_error() { *errs += 1; first.get_or_insert(("ERROR".into(), rc(n), rce(n))); }
    if !n.has_error() && !n.is_missing() { return; }
    for i in 0..n.child_count() { diag(n.child(i as u32).unwrap(), errs, miss, first); }
}
fn check(manifest: &str) {
    let mut p = parser();
    for l in fs::read_to_string(manifest).unwrap().lines() {
        let f: Vec<&str> = l.split('\t').collect();
        let Ok(src) = fs::read_to_string(f[2]) else { println!("{}\tdecode-error\t\t\t", f[0]); continue };
        let tr = parse(&mut p, &src); let r = tr.root_node();
        let (mut e, mut m, mut first) = (0, 0, None);
        if r.has_error() { diag(r, &mut e, &mut m, &mut first); }
        let st = if r.has_error() { "reject" } else { "accept" };
        let fs = first.map(|(k, a, b)| format!("{k} {}:{}-{}:{}", a.0, a.1, b.0, b.1)).unwrap_or_default();
        println!("{}\t{st}\t{e}\t{m}\t{fs}", f[0]);
    }
}
// ==== пошкоджені: що лишилося від дерева після помилки
fn bad(manifest: &str, ids: &[String]) {
    let mut p = parser();
    for l in fs::read_to_string(manifest).unwrap().lines() {
        let f: Vec<&str> = l.split('\t').collect();
        if !ids.iter().any(|i| f[0] == format!("synth:{i}") || f[0] == format!("local-cli:{i}")) { continue }
        let Ok(src) = fs::read_to_string(f[2]) else { continue };
        let tr = parse(&mut p, &src); let r = tr.root_node(); let (mut e, mut m, mut first) = (0, 0, None);
        diag(r, &mut e, &mut m, &mut first);
        let items: Vec<String> = (0..r.child_count()).map(|i| r.child(i as u32).unwrap()).map(|c| format!("{}{}@{}{}", c.kind(), if c.has_error() { "!" } else { "" }, rc(c).0, if c.is_extra() { "x" } else { "" })).collect();
        println!("{}: err={e} miss={m} first={first:?}\n   root children: {}", f[0], items.join(" "));
    }
}
fn sexp(n: Node, s: &str, d: usize, named_only: bool) {
    if named_only && !n.is_named() { return }
    let txt = if n.child_count() == 0 { format!(" {:?}", t(n, s)) } else { String::new() };
    println!("{}{}{} [{}:{}-{}:{}]{}", "  ".repeat(d), n.kind(), if n.is_missing() { " MISSING" } else { "" }, rc(n).0, rc(n).1, rce(n).0, rce(n).1, txt);
    for i in 0..n.child_count() { sexp(n.child(i as u32).unwrap(), s, d + 1, named_only); }
}

// ==== токени (спільне для LOC і дублювання): листки; літерали, коментарі, лайфтайми — атомарні
fn atomic(k: &str) -> bool { matches!(k, "string_literal" | "raw_string_literal" | "char_literal" | "integer_literal" | "float_literal" | "boolean_literal" | "line_comment" | "block_comment" | "shebang" | "lifetime" | "label") }
fn lit_kind<'a>(n: Node, s: &str) -> &'a str {
    let x = t(n, s);
    match n.kind() { "string_literal" if x.starts_with("b\"") => "bytestr", "string_literal" if x.starts_with("c\"") => "cstr", "string_literal" => "str", "raw_string_literal" => "str(raw)", "char_literal" if x.starts_with("b'") => "byte", "char_literal" => "char",
        "integer_literal" => "int", "float_literal" => "float", "boolean_literal" => "bool", "lifetime" | "label" => "lifetime", "line_comment" | "block_comment" => "comment", "shebang" => "shebang", _ => "tok" }
}
fn tokens<'t>(n: Node<'t>, out: &mut Vec<Node<'t>>) {
    if atomic(n.kind()) || n.child_count() == 0 { if n.end_byte() > n.start_byte() { out.push(n) } return }
    for i in 0..n.child_count() { tokens(n.child(i as u32).unwrap(), out); }
}
fn line_starts(s: &str) -> Vec<usize> { let mut v = vec![0]; for (i, b) in s.bytes().enumerate() { if b == b'\n' { v.push(i + 1) } } v }
fn lines_of(s: &str) -> usize { s.split('\n').count() - usize::from(s.ends_with('\n')) }

// ==== LOC: класи фізичних рядків
fn classify(s: &str, root: Node) -> Vec<&'static str> {
    let n = lines_of(s); let ls = line_starts(s); let row = |b: usize| ls.partition_point(|&x| x <= b); // 1-based
    let mut cls = vec!["blank"; n + 1]; let mut tk = vec![]; tokens(root, &mut tk);
    let span = |x: Node| { let mut e = x.end_byte(); while e > x.start_byte() && (s.as_bytes()[e - 1] == b'\n' || s.as_bytes()[e - 1] == b'\r') { e -= 1 } (row(x.start_byte()), row(e.max(x.start_byte() + 1) - 1)) };
    for x in &tk { let (a, b) = span(*x); let k = x.kind();
        if k == "line_comment" || k == "block_comment" { let doc = (0..x.named_child_count()).any(|i| x.named_child(i as u32).unwrap().kind() == "doc_comment"); for r in a..=b { if cls[r] == "blank" { cls[r] = if doc { "comment(doc)" } else { "comment" } } } } }
    for x in &tk { let (a, b) = span(*x); let k = x.kind();
        if k == "shebang" { cls[a] = "shebang" } else if k != "line_comment" && k != "block_comment" { for r in a..=b { cls[r] = "code" } } }
    cls[1..].to_vec()
}
fn loc_probe() {
    let base = "#!/usr/bin/env x\n// plain\n/// doc\nfn a() -> &'static str { // t\n    \"αβ\nγ\" /* b\nc */\n\n}\n";
    for (name, src) in [("LF", base.to_string()), ("CRLF", base.replace('\n', "\r\n")), ("BOM+LF", format!("\u{feff}{base}"))] {
        let mut p = parser(); let tr = parse(&mut p, &src); let r = tr.root_node();
        let (mut e, mut m, mut f) = (0, 0, None); diag(r, &mut e, &mut m, &mut f);
        println!("LOC {name}: err={e} miss={m} first={f:?}\n  classes={:?}", classify(&src, r));
        let mut tk = vec![]; tokens(r, &mut tk);
        if let Some(l) = tk.iter().find(|x| t(**x, &src).starts_with("\"αβ")) { let want = "\"αβ\nγ\"".replace('\n', if name == "CRLF" { "\r\n" } else { "\n" }); println!("  str-literal start={:?} end={:?} bytes={}..{} slice-ok={}", rc(*l), rce(*l), l.start_byte(), l.end_byte(), t(*l, &src) == want) }
        let shebang = tk.iter().find(|x| x.kind() == "shebang").map(|x| (x.start_byte(), x.end_byte())); println!("  shebang node={shebang:?}");
    }
}

// ==== події для цикломатичної та когнітивної складності
struct Unit { name: String, kind: &'static str, line: usize, ev: Vec<String> }
struct Ev<'s> { s: &'s str, units: Vec<Unit>, stack: Vec<usize>, fname: Vec<String>, macros: Vec<String> }
impl<'s> Ev<'s> {
    fn ev(&mut self, k: &str, n: Node, nest: usize) { if let Some(&i) = self.stack.last() { self.units[i].ev.push(format!("{k}@{}:{nest}", rc(n).0)) } }
    fn unit(&mut self, name: String, kind: &'static str, n: Node) { self.units.push(Unit { name, kind, line: rc(n).0, ev: vec![] }); self.stack.push(self.units.len() - 1) }
    fn logic<'t>(&self, n: Node<'t>, ops: &mut Vec<(String, Node<'t>)>, leaves: &mut Vec<Node<'t>>) {
        if n.kind() == "binary_expression" { let op = n.child_by_field_name("operator").map(|o| t(o, self.s)).unwrap_or(""); if op == "&&" || op == "||" {
            self.logic(n.child_by_field_name("left").unwrap(), ops, leaves); ops.push((op.into(), n.child_by_field_name("operator").unwrap())); self.logic(n.child_by_field_name("right").unwrap(), ops, leaves); return } }
        leaves.push(n)
    }
    fn ifx(&mut self, n: Node, nest: usize, els: bool) {
        self.ev(if els { "else-if" } else { "if" }, n, nest);
        if let Some(c) = n.child_by_field_name("condition") { self.v(c, nest) }
        if let Some(c) = n.child_by_field_name("consequence") { self.v(c, nest + 1) }
        if let Some(a) = n.child_by_field_name("alternative") { // else_clause
            let inner = a.named_child(0).unwrap();
            if inner.kind() == "if_expression" { self.ifx(inner, nest, true) } else { self.ev("else", a, nest); self.v(inner, nest + 1) }
        }
    }
    fn v(&mut self, n: Node, nest: usize) {
        let k = n.kind();
        match k {
            "function_item" => { let name = n.child_by_field_name("name").map(|x| t(x, self.s).to_string()).unwrap_or_default();
                if !self.stack.is_empty() { self.ev("fn-boundary", n, nest) }
                self.unit(name.clone(), "fn", n); self.fname.push(name);
                if let Some(b) = n.child_by_field_name("body") { self.v(b, 0) } self.fname.pop(); self.stack.pop(); }
            "function_signature_item" => { let name = n.child_by_field_name("name").map(|x| t(x, self.s).to_string()).unwrap_or_default(); self.unit(name, "decl(no body)", n); self.stack.pop(); }
            "closure_expression" => { self.ev("closure", n, nest); self.unit("closure".into(), "closure", n); if let Some(b) = n.child_by_field_name("body") { self.v(b, nest + 1) } self.stack.pop(); }
            "if_expression" => self.ifx(n, nest, false),
            "match_expression" => { self.ev("match", n, nest); if let Some(x) = n.child_by_field_name("value") { self.v(x, nest) }
                if let Some(b) = n.child_by_field_name("body") { for i in 0..b.named_child_count() { let a = b.named_child(i as u32).unwrap(); if a.kind() != "match_arm" { continue }
                    self.ev("arm", a, nest + 1);
                    if let Some(pt) = a.child_by_field_name("pattern") { if let Some(c) = pt.child_by_field_name("condition") { self.ev("guard", c, nest + 1); self.v(c, nest + 1) } }
                    if let Some(x) = a.child_by_field_name("value") { self.v(x, nest + 1) } } } }
            "for_expression" | "while_expression" | "loop_expression" => { self.ev(&k.replace("_expression", ""), n, nest);
                for i in 0..n.child_count() { let c = n.child(i as u32).unwrap(); if !c.is_named() { continue }
                    let body = n.child_by_field_name("body").map(|b| b.id() == c.id()).unwrap_or(false); self.v(c, if body { nest + 1 } else { nest }) } }
            "binary_expression" => { let mut ops = vec![]; let mut leaves = vec![]; self.logic(n, &mut ops, &mut leaves);
                if ops.is_empty() { for i in 0..n.child_count() { self.v(n.child(i as u32).unwrap(), nest) } } else {
                    let mut runs = 0; let mut prev = ""; for (o, x) in &ops { self.ev(o, *x, nest); if o != prev { runs += 1 } prev = o }
                    self.ev(&format!("logic-runs={runs}"), n, nest); for l in leaves { self.v(l, nest) } } }
            "try_expression" => { self.ev("?", n, nest); for i in 0..n.child_count() { self.v(n.child(i as u32).unwrap(), nest) } }
            "let_declaration" => { if let Some(a) = n.child_by_field_name("alternative") { self.ev("let-else", a, nest); for i in 0..n.child_count() { let c = n.child(i as u32).unwrap(); self.v(c, if c.id() == a.id() { nest + 1 } else { nest }) } } else { for i in 0..n.child_count() { self.v(n.child(i as u32).unwrap(), nest) } } }
            "break_expression" | "continue_expression" => { if let Some(l) = (0..n.child_count()).map(|i| n.child(i as u32).unwrap()).find(|c| c.kind() == "label") { self.ev(&format!("{}-label({})", k.replace("_expression", ""), t(l, self.s)), n, nest) } for i in 0..n.child_count() { self.v(n.child(i as u32).unwrap(), nest) } }
            "call_expression" => { let me = self.fname.last().cloned().unwrap_or_default(); let f = n.child_by_field_name("function");
                if let Some(f) = f { let form = match f.kind() {
                    "identifier" if t(f, self.s) == me => Some("path"),
                    "scoped_identifier" if t(f, self.s) == format!("Self::{me}") => Some("Self::path"),
                    "field_expression" if t(f, self.s) == format!("self.{me}") => Some("self.method"), _ => None };
                    if let Some(fm) = form { self.ev(&format!("self-call({fm})"), n, nest) } }
                for i in 0..n.child_count() { self.v(n.child(i as u32).unwrap(), nest) } }
            "macro_invocation" => { self.macros.push(format!("{}@{}", t(n, self.s).split('!').next().unwrap(), rc(n).0)); }
            _ => for i in 0..n.child_count() { self.v(n.child(i as u32).unwrap(), nest) },
        }
    }
}
fn units(src: &str) -> Ev<'_> { let mut p = parser(); let tr = Box::leak(Box::new(parse(&mut p, src))); let mut e = Ev { s: src, units: vec![], stack: vec![], fname: vec![], macros: vec![] }; e.v(tr.root_node(), 0); e }
const CYC: &str = "fn f(x: Option<u8>) -> Result<u8, ()> {\n    let Some(a) = x else { return Err(()) };\n    let v = g()?;\n    let c = |y: bool| if y { 1 } else { 2 };\n    if a > 1 && v < 2 || a == 0 { 1 } else if a == 3 { 2 } else { 3 };\n    match v { 1 | 2 if a > 0 => {} 3 => {} _ => {} }\n    for _ in 0..a { while false { loop { break; } } }\n    Ok(c(true))\n}\ntrait T { fn d(&self); fn e(&self) { } }\nextern \"C\" { fn x(); }\nfn g() -> Result<u8, ()> { Ok(1) }\n";
const COG: &str = "fn fact(n: u32) -> u32 {\n    if n == 0 { return 1; }\n    'o: for i in 0..n {\n        if i > 1 && i > 2 && i > 3 || i > 4 { continue 'o; }\n        let h = |z: u32| { if z > 0 { 1 } else { 0 } };\n        fn inner() { if true {} }\n    }\n    let r = if n > 5 { 1 } else if n > 3 { 2 } else { 3 };\n    n * fact(n - 1) + Self::fact(1) + self.fact(2)\n}\n";
fn dump_units(src: &str) { let e = units(src); for u in &e.units { println!("  unit {} [{}] @{}: {}", u.name, u.kind, u.line, u.ev.join(" ")) } if !e.macros.is_empty() { println!("  macro calls (unwalked): {}", e.macros.join(" ")) } }

// ==== дублювання
fn dup_probe() {
    let src = "use a::b;\nfn f() -> u8 { let s = \"x\\ny\"; 1u8 + b'c' as u8 + 'c' as u8 + 1.5e3 as u8 }\n";
    let mut p = parser(); let tr = parse(&mut p, src); let mut tk = vec![]; tokens(tr.root_node(), &mut tk);
    println!("DUP tokens ({}):", tk.len());
    println!("  {}", tk.iter().map(|x| format!("{}:{:?}@{:?}-{:?}", lit_kind(*x, src), t(*x, src), rc(*x), rce(*x))).collect::<Vec<_>>().join(" "));
    let r = tr.root_node(); for i in 0..r.named_child_count() { let c = r.named_child(i as u32).unwrap(); println!("  decl {} {:?}-{:?} bytes {}..{}", c.kind(), rc(c), rce(c), c.start_byte(), c.end_byte()) }
}
// ==== покриття
fn stmts<'t>(n: Node<'t>, out: &mut Vec<Node<'t>>) {
    if n.kind() == "block" || n.kind() == "match_block" && false { for i in 0..n.named_child_count() { let c = n.named_child(i as u32).unwrap(); if c.kind().ends_with("_item") || c.kind().contains("comment") || c.kind() == "empty_statement" { continue } out.push(c) } }
    for i in 0..n.child_count() { stmts(n.child(i as u32).unwrap(), out) }
}
fn cov_probe() {
    let src = "fn f(a: u8) -> u8 {\n    let x = a; let y = x;\n    let z = x\n        + y;\n    z\n}\n// tail\n";
    let mut p = parser(); let tr = parse(&mut p, src); let mut st = vec![]; stmts(tr.root_node(), &mut st);
    let mut rows: Vec<usize> = st.iter().map(|x| rc(*x).0).collect(); rows.sort(); rows.dedup();
    println!("COV lcov-lines={} stmt-kinds={:?} distinct-start-rows={rows:?}", lines_of(src), st.iter().map(|x| x.kind()).collect::<Vec<_>>());
}
// ==== атрибути
fn attr_walk(n: Node, s: &str, d: usize) {
    for i in 0..n.named_child_count() { let c = n.named_child(i as u32).unwrap();
        if matches!(c.kind(), "function_item" | "mod_item") {
            let mut at = vec![]; let mut q = c.prev_named_sibling(); while let Some(x) = q { if x.kind() == "attribute_item" { at.push(t(x, s)) } else if !x.kind().contains("comment") { break } q = x.prev_named_sibling() }
            at.reverse(); let nm = c.child_by_field_name("name").map(|x| t(x, s)).unwrap_or("?");
            let body = c.child_by_field_name("body"); println!("  {}{} {nm} @{} attrs(siblings)={at:?} body-parsed={} body-kind={:?}", "  ".repeat(d), c.kind(), rc(c).0, body.is_some(), body.map(|b| b.kind()));
        }
        attr_walk(c, s, d + (c.kind() == "mod_item" || c.kind() == "declaration_list") as usize);
    }
}
fn attr_probe() {
    let src = "#[test]\nfn a() {}\n#[cfg(test)]\nmod t { #[test] fn b() {} mod n { #[cfg_attr(test, test)] fn c() {} } }\n#[cfg_attr(test, cfg(test))]\nmod u { fn d() {} }\n";
    let mut p = parser(); let tr = parse(&mut p, src); println!("ATTR"); attr_walk(tr.root_node(), src, 0);
    let mut tk = vec![]; tokens(tr.root_node(), &mut tk); let a = tk.iter().filter(|x| x.start_byte() >= src.find("#[cfg_attr(test, cfg").unwrap()).take(9).map(|x| t(*x, src)).collect::<Vec<_>>(); println!("  cfg_attr tokens (raw, unexpanded): {a:?}");
}
// ==== макроси
fn macro_probe() {
    let src = "macro_rules! m { ($x:expr) => { $x + 1 }; }\n#[derive(Debug, Clone)]\nstruct S;\n#[tokio::main]\nasync fn main() {\n    let v = vec![if true { 1 } else { 2 }, m!(3)];\n    println!(\"{}\", v.len());\n}\nfn sig() -> as_type! { u8 } { 0 }\n";
    let mut p = parser(); let tr = parse(&mut p, src); let r = tr.root_node(); println!("MACRO");
    for i in 0..r.named_child_count() { let c = r.named_child(i as u32).unwrap(); println!("  root {} {:?}-{:?}", c.kind(), rc(c), rce(c)) }
    fn find<'t>(n: Node<'t>, k: &str, out: &mut Vec<Node<'t>>) { if n.kind() == k { out.push(n) } for i in 0..n.child_count() { find(n.child(i as u32).unwrap(), k, out) } }
    let mut v = vec![]; find(r, "macro_invocation", &mut v);
    for m in v { let mut tk = vec![]; tokens(m, &mut tk); println!("  macro_invocation {:?}-{:?} tokens={} kinds={:?}", rc(m), rce(m), tk.len(), tk.iter().map(|x| format!("{}[{}]", x.kind(), t(*x, src))).collect::<Vec<_>>().join(" ")) }
    let mut v = vec![]; find(r, "macro_definition", &mut v);
    for m in v { let mut tk = vec![]; tokens(m, &mut tk); println!("  macro_definition tokens={} {}", tk.len(), tk.iter().map(|x| format!("{}[{}]@{:?}", x.kind(), t(*x, src), rc(*x))).collect::<Vec<_>>().join(" ")); }
    let mut v = vec![]; find(r, "attribute_item", &mut v);
    for m in v { let mut tk = vec![]; tokens(m, &mut tk); println!("  attribute_item {:?}: {}", rc(m), tk.iter().map(|x| format!("{}[{}]", x.kind(), t(*x, src))).collect::<Vec<_>>().join(" ")) }
}

fn timing(sample: &str) {
    let files: Vec<String> = { let t0 = Instant::now(); let v: Vec<String> = fs::read_to_string(sample).unwrap().lines().map(|l| fs::read_to_string(l.split('\t').nth(1).unwrap()).unwrap()).collect(); eprintln!("read {:?}", t0.elapsed()); v };
    let total: usize = files.iter().map(|f| f.len()).sum(); let mut ts = vec![]; let mut bad = 0;
    for i in 0..6 { let t0 = Instant::now(); bad = 0; let mut p = parser();
        for f in &files { let tr = parse(&mut p, f); if black_box(&tr).root_node().has_error() { bad += 1 } }
        let d = t0.elapsed().as_secs_f64(); if i > 0 { ts.push(d) } else { eprintln!("warmup {d:.3}") } }
    ts.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!("files={} bytes={total} median={:.4} min={:.4} max={:.4} per-file-ms={:.3} files-with-error={bad}", files.len(), ts[2], ts[0], ts[4], 1000.0 * ts[2] / files.len() as f64);
}
// ==== повнота токенів: байти тексту поза листками дерева (крім пробілів і BOM)
fn cover(manifest: &str) {
    let mut p = parser();
    for l in fs::read_to_string(manifest).unwrap().lines() {
        let f: Vec<&str> = l.split('\t').collect(); let Ok(src) = fs::read_to_string(f[2]) else { continue };
        let tr = parse(&mut p, &src); let mut tk = vec![]; tokens(tr.root_node(), &mut tk);
        let mut c = vec![false; src.len()]; for x in &tk { for b in x.start_byte()..x.end_byte() { c[b] = true } }
        let bom = if src.starts_with('\u{feff}') { 3 } else { 0 };
        let miss = src.char_indices().filter(|(i, ch)| *i >= bom && !ch.is_whitespace() && !c[*i]).count();
        if miss > 0 { let ex: Vec<String> = src.char_indices().filter(|(i, ch)| *i >= bom && !ch.is_whitespace() && !c[*i]).take(3).map(|(i, ch)| format!("{ch:?}@{}", src[..i].matches('\n').count() + 1)).collect(); println!("{}\t{miss}\t{}", f[0], ex.join(" ")) }
    }
}
// ==== обов'язкові вузли: поля, без яких метрики не можна нарахувати
fn req(manifest: &str) {
    let mut p = parser(); let want: &'static [(&'static str, &'static [&'static str])] = &[("function_item", &["name", "body"]), ("closure_expression", &["body"]), ("if_expression", &["condition", "consequence"]), ("match_expression", &["value", "body"]), ("for_expression", &["pattern", "value", "body"]), ("while_expression", &["body"]), ("loop_expression", &["body"]), ("binary_expression", &["left", "operator", "right"]), ("call_expression", &["function", "arguments"])];
    let mut cnt = std::collections::BTreeMap::<&'static str, (usize, usize)>::new(); let mut files = 0;
    fn go(n: Node, want: &'static [(&'static str, &'static [&'static str])], cnt: &mut std::collections::BTreeMap<&'static str, (usize, usize)>) {
        for (k, fl) in want { if n.kind() == *k { let e = cnt.entry(k).or_default(); e.0 += 1; if fl.iter().any(|f| n.child_by_field_name(f).is_none()) { e.1 += 1 } } }
        for i in 0..n.child_count() { go(n.child(i as u32).unwrap(), want, cnt) }
    }
    let want_static = want;
    for l in fs::read_to_string(manifest).unwrap().lines() {
        let f: Vec<&str> = l.split('\t').collect(); if !(f[1] == "local" || f[1].starts_with("reg:")) { continue }
        let src = fs::read_to_string(f[2]).unwrap(); let tr = parse(&mut p, &src); files += 1;
        let mut c2 = std::collections::BTreeMap::new(); go(tr.root_node(), want_static, &mut c2);
        for (k, v) in c2 { let e = cnt.entry(k).or_default(); e.0 += v.0; e.1 += v.1 }
    }
    println!("req files={files}"); for (k, v) in cnt { println!("  {k}: nodes={} missing-required-field={}", v.0, v.1) }
}
// serve: "load <шлях>" наперед, у замірі "parse <i>" / "noop <i>" (noop — накладні стенда)
fn serve() { let mut p = parser(); let (si, so) = (std::io::stdin(), std::io::stdout()); let mut o = so.lock(); let mut src: Vec<String> = vec![];
    for l in si.lock().lines() { let l = l.unwrap(); let (cmd, arg) = l.split_once(' ').unwrap_or((l.as_str(), ""));
        let r = match cmd { "load" => { src.push(fs::read_to_string(arg).unwrap_or_default()); "ok" }
            "parse" => { let tr = parse(&mut p, &src[arg.parse::<usize>().unwrap()]); if tr.root_node().has_error() { "err" } else { "ok" } }
            "noop" => { std::hint::black_box(&src[arg.parse::<usize>().unwrap()]); "ok" } _ => "err" };
        writeln!(o, "{r}").unwrap(); o.flush().unwrap() } }

fn main() {
    let a: Vec<String> = env::args().collect();
    match a[1].as_str() {
        "check" => check(&a[2]), "cover" => cover(&a[2]), "req" => req(&a[2]), "time" => timing(&a[2]), "serve" => serve(), "bad" => bad(&a[2], &a[3..]),
        "sexp" => { let s = if a[2] == "-" { std::io::read_to_string(std::io::stdin()).unwrap() } else { fs::read_to_string(&a[2]).unwrap() }; let mut p = parser(); let tr = parse(&mut p, &s); sexp(tr.root_node(), &s, 0, a.get(3).is_some()) }
        "loc" => loc_probe(), "dup" => dup_probe(), "cov" => cov_probe(), "attr" => attr_probe(), "macro" => macro_probe(),
        "cyc" => { println!("CYC"); dump_units(CYC) } "cog" => { println!("COG"); dump_units(COG) }
        _ => panic!("?"),
    }
}
```

</details>

## Кандидат `ra_ap_syntax` 0.0.369 (частина 5, виконано 2026-11-30)

Умови: ті самі, що в «Умови і ревізії» (Ubuntu 24.04.5, Intel Core Ultra 7 265, `rustc`/`cargo 1.100.0`, C-компілятор не потрібен). Корпус і вибірка відтворені за `lab.py`: `manifest.tsv` і `sample.tsv` мають ті самі SHA-256, що в частині 2 (звірено). Конфігурація: `ra_ap_syntax =0.0.369`, типові можливості (`default = []`, `in-rust-tree` вимкнено), `SourceFile::parse(text, Edition)`; тип `Edition` реекспортовано з `ra_ap_syntax` (`Edition2015…Edition2024`), окремої залежності не потрібно. Рішення «прийнято / відхилено» прототип бере як `Parse::errors().is_empty()` **і** відсутність вузлів `ERROR` (самих `ERROR` лише в 3 із 10 пошкоджень, див. нижче). У режимі «власна редакція» передається редакція з `manifest.tsv`, у «продукт: 2024» — `Edition2024`. Прототип лежить поза репозиторієм (`/tmp/lab/ra-probe`), повний вміст — наприкінці розділу.

### Прийняття файлів (`ra.tsv` проти `oracle.tsv`)

| Група | Еталон (продукт 2024 / власна) | `ra_ap_syntax` accept (2024 / власна) | reject |
| --- | --- | --- | --- |
| Локальна, файли (25) | accept / accept | 25 / 25 | 0 |
| Реєстрова (748) | accept / accept | 748 / 748 | 0 |
| `local-cli` (9) | 8 accept, 1 reject (`cli-late-error`) | 7 | 2 (`cli-late-error` — вірно; `cli-bom-shebang` — **відмова на прийнятому**) |
| `synth`, продукт accept (27) | accept / accept | 25 | **2** (`unstable-unsafe-binder`, `cfg-bad-expr`) |
| `synth`, продукт reject, власна accept (4) | reject / accept | 2024: reject у всіх 4 (збіг із продуктом); власна: accept у 3 (`kw-async-ident-fn`, `kw-try-ident`, `kw-gen-ident`), reject у 1 (`kw-anon-trait-param`) | — |
| `synth`, reject / reject (18) | reject / reject | accept 1 (`unstable-const-trait`) | 17 |

**Вибір редакції працює**: `kw-async-ident-fn`, `kw-try-ident`, `kw-gen-ident` відхиляються в 2024 і приймаються у власній редакції; `kw-try-ident-2018-bad` і `kw-gen-ident-2024-bad` відхиляються (на відміну від `tree-sitter`, який редакцій не знає, і `syn`, який приймає `fn gen(){}`); `kw-gen-raw-ident` приймається. Усі 773 файли корпусу (25 + 748) і 7 із 8 прийнятих `local-cli` розібрано без помилок. Повнота дерева (`ra-probe req`, власна редакція кожного файла): помилок 0, **текст дерева збігається з вихідним у всіх 773 файлах** (дерево без втрат, зокрема роздільники повторення `$(…),*` у `macro_rules!` — токени `COMMA`, `STAR` на місці), і 0 пропущених обов'язкових дітей у 5 224 `BIN_EXPR`, 15 523 `CALL_EXPR`, 1 837 `CLOSURE_EXPR`, 9 454 `FN` (ім'я і тіло або `;`), 2 813 `IF_EXPR`, 8 202 `LET_STMT`, 4 401 `MATCH_ARM`, 1 592 `MATCH_EXPR`, 860 `TRY_EXPR`. Усі 426 файлів вибірки пройшли обидва кроки режиму Б.

Режим А (вирішує парсер): **відмови на прийнятому тексті** — E1–E5 нижче; **прийняття відхиленого** — `impl const T for () {}` (`unstable-const-trait`, rustc відхиляє). Режим Б (`rustc` попереду, парсер після коду 0): прийняття відхиленого зникає, відмови на прийнятому **лишаються** (E1–E5 `rustc` приймає). Усі приклади — редакція 2024, якщо не сказано іншого; результат `rustc` — зі спільного еталона.

Відкриті винятки (жодного не погоджено людиною):
- **E1** `fn f(_: unsafe<'a> &'a u8) {}` — нестабільний синтаксис; `ra_ap_syntax`: 1:14 «expected `fn`» (10 помилок, 2 вузли `ERROR`). Вплив: файл не пройшов критерій 1; метрик у файлі немає (режими А і Б однаково).
- **E2** `#[cfg(feature = )]⏎fn a() {}` — `rustc -Z parse-crate-root-only` приймає (вміст атрибута — токени), `ra_ap_syntax` розбирає предикат структурно і відхиляє: 1:15 «expected STRING». Дерево повне, помилка одна; без `ERROR`-вузла. Вплив: файл зі зламаним `cfg` не оцінюється.
- **E3** BOM: `\u{feff}fn a() {}` (з `tests/cli.rs`, `cli-bom-shebang` — BOM + shebang) — `rustc` приймає; `ra_ap_syntax`: вузол `ERROR` 1:0–1:3 («expected an item»), далі дерево нормальне. Парсер BOM не знімає; **без BOM той самий текст розбирається без помилок** (перевірено), тож обхід — зняти префікс 3 байти до `parse` і додати зсув 3 до діапазонів (адаптер). Прийняття файла самим парсером без цього кроку хибне.
- **E4** CRLF усередині багаторядкового літерала: `fn a() { let s = "x⏎y"; }` із `\r\n` — `rustc` приймає (`\r\n` у літералі нормалізується), `ra_ap_syntax`: помилка валідації «Character must be escaped: `\r`» (також для `b"…"`; для `r"…"` і блокових коментарів з `\r\n` помилки немає), тоді як дерево повне і діапазони точні. Пересічений `\r` без `\n` `rustc` відхиляє, як і парсер. У корпусі таких файлів немає (CRLF-файлів і файлів із BOM у 773 файлах 0; `cli-crlf` проходить, бо літералів із переносом не має) — виявлено пробою LOC. Вплив: файли з CRLF і багаторядковими літералами відхиляються хибно; обхід — відфільтрувати цей клас помилок за текстом повідомлення (хитко) або нормалізувати рядки до розбору (втрачаються байтові зсуви, потрібна карта).
- **E5** (власна редакція 2015) `trait T { fn f(u8); }` — `rustc --edition 2015` приймає (анонімні параметри), `ra_ap_syntax`: 1:17 «missing type for function parameter» в усіх редакціях. Вплив: стабільний синтаксис 2015 не розбирається.

Пошкоджені входи у власних редакціях 2015 і 2021 (підрозділ «Пошкоджені проби у власних редакціях 2015 і 2021»; редакція вибирається): `bad-ed2015-unfinished-expr` — 2:28 «expected expression», `bad-ed2021-let-else-no-block` — 2:48 «expected a block», по одній помилці без `ERROR`, обидві `FN` на місці, у 2024 ті самі тексти дають 4 і 2 помилки через ключові слова. Пошкоджені входи (`ra-probe bad`; рядок:стовпець, стовпець у байтах; діапазон помилки здебільшого нульової ширини): `bad-missing-brace` — 2:19 «expected R_CURLY», `fn b` лишилась у дереві; `bad-late-expr` — 2:21 «expected expression», `BIN_EXPR` без правого операнда, `fn b` на місці; `bad-fn-params` — 2:5 «expected value parameter» і «expected R_PAREN», наступна `fn d` розібрана; `bad-unterminated-string` — 3 помилки (2:17–3:0 «Missing trailing `"` symbol…» — це **валідація**, не парсер; 3:0 «expected SEMICOLON», «expected R_CURLY»); `bad-unterminated-block-comment` — 2:0–4:0 «Missing trailing `*/`…» (єдина помилка, дерево без `ERROR`, коментар до кінця файла); `bad-stray-brace` — 2:0 «unmatched `}`», вузол `ERROR`, `fn b` розібрана; `bad-toplevel-stmt` — 2:0 «expected an item», вузол `ERROR`; `bad-if-no-cond` — 1:11 «expected expression» і «expected a block»; `bad-ident-digit` — 1:3 «expected a name», `ERROR`; `bad-macro-unbalanced` — 1:17 «unmatched `}`»; `cli-late-error` — 3:21 «expected expression», `fn a`, `fn b` на місці; `cfg-bad-inside` — 2:23 (код у вимкненому `cfg` теж розбирається, як у `rustc`). **Часткове дерево існує завжди**, воно не позначене вузлами-заглушками: `MISSING`-вузлів немає, пропущений операнд просто відсутній. Ознаку дає лише `Parse::errors()` (вузли `ERROR` — у 3 із 10 випадків), тому обов'язкова перевірка `errors().is_empty()` для кожного файла; `rustc`-відхилений `bad-toplevel-stmt` відхиляється також, на відміну від `tree-sitter`.

### Дані для метрик (`ra-probe loc|cyc|cog|dup|cov|attr|macro`; тексти проб ті самі, що в `syn-probe`, див. код нижче)

| Пара | Очікувано | Фактично (API / відновлено з тексту) | Власний код проби |
| --- | --- | --- | --- |
| `ra_ap_syntax` — LOC | LF, CRLF, BOM+LF: класи `shebang, comment, comment(doc), code, code, code, comment, blank, code`; літерал `"αβ⏎γ"` — рядки 5–6 | **LF і CRLF — збіг**; BOM+LF — збіг лише після зняття BOM (без зняття 10 помилок і перший рядок стає `code`, E3). API: токени (`descendants_with_tokens`) із `text_range()` у байтах початкового тексту: літерал 68..77, 72..82, 71..80 (збігається з `syn` і `tree-sitter`; сиру BOM-версію дерево теж має в координатах тексту). Коментарі — **токени**, документаційні мають окремі види `OUTER_DOC_COMMENT`/`INNER_DOC_COMMENT` (звичайні — `COMMENT`); `SHEBANG` включає кінцевий `\n`; у CRLF токени `//`-коментарів містять кінцевий `\r` (як у `tree-sitter`) — відсікається. Стовпці — у байтах | ≈ 11 (токени, класи рядків) |
| `ra_ap_syntax` — цикломатична | як для `syn`: `let-else`, `?`, `if`/`else if`/`else`, `&&`/`\|\|`, 3 гілки `match` (одна з guard), цикли, замикання окремо, декларації без тіла | **збіг**: `ast::Fn::body()` (є/немає — декларація в `trait`/`extern`), `IfExpr::else_branch()`, `MatchArm::guard()`, `BinExpr::op_token()`, `TryExpr`, `LetStmt::let_else()`, `ClosureExpr`; події `let-else ? closure if && \|\| else-if else match arm guard arm arm for while loop`. `let`-ланцюги — `BIN_EXPR(&&)` над `LET_EXPR` (звичайна логічна послідовність, окремої гілки не треба; перевірено `sexp`) | ≈ 59 (спільний обхід із когнітивною) |
| `ra_ap_syntax` — когнітивна | `if@2:0 for@3:0 if@4:1`, `&&,&&,\|\|` = 2, `continue 'o`, замикання +1, вкладена `fn` — межа, самовиклики трьох форм | **збіг** з `syn` і `tree-sitter` (`closure@5:1 fn-boundary@6:1`, `else-if@8:0`, `self-call(path)`, `self-call(Self::path)`, `self-call(self.method)`): `CallExpr::expr()` → `PathExpr` за текстом шляху, `MethodCallExpr::receiver()` + `name_ref()`; мітка — токен `LIFETIME_IDENT` **усередині вузла `LIFETIME`**, який є дочірнім вузлом `BREAK_EXPR`/`CONTINUE_EXPR` (не безпосередній токен виразу; перша версія проби шукала лише безпосередні токени й мітку не бачила, виправлено за зауваженням рецензента). Повторна проба: `continue-label('o)@4:2` (позиція рядок 4, вкладеність 2) у `ra-probe cog`; для `break 'o` — `ra-probe cogf` на `'o: loop { loop { continue 'o; } break 'o; }` дає `continue-label('o)@1:2 break-label('o)@1:1` (та сама гілка обходу). Збіг із `syn` (`continue'o@4:2`) і `tree-sitter` (вузол `label`) підтверджено після виправлення | у тому ж обході + ≈ 8 |
| `ra_ap_syntax` — дублювання | 31 токен із видом і текстом літерала, початком і кінцем, діапазон `use` | **збіг** за видами: `1u8`=`INT_NUMBER`, `b'c'`=`BYTE`, `'c'`=`CHAR`, `1.5e3`=`FLOAT_NUMBER`, `"x\ny"`=`STRING`; `->` і `::` — **по одному** токену (як у `tree-sitter`), `'a` — `LIFETIME_IDENT`. **Пастка**: вузол декларації включає передуючий коментар (`// lead⏎use a::b;` — діапазон вузла `USE` 1:0–2:9, байти 0..17), тож діапазон треба брати від першого й до останнього **не-тривіального** токена (2:0–2:9, 8..17) — для `fn` без коментаря збігається (3:0–3:75) | ≈ 3 (`trivia`, `code_range`) + фільтр коментарів |
| `ra_ap_syntax` — покриття | LCOV-рядків 7; різні рядки початку операторів `{2,3,5}` | **збіг**: `StmtList::statements()` (без `Stmt::Item`) і `tail_expr()` → `LET_STMT`×3 + `PATH_EXPR`, початок — перший не-тривіальний токен → `[2,3,5]`; рядків із тексту 7 | ≈ 4 |

Атрибути (`attr`): атрибути — **діти вузла елемента** (`HasAttrs::attrs()`), без пошуку сусідів (на відміну від `tree-sitter`), і **структурні**: `#[test]` → `PATH_META`; `#[cfg(test)]` → `CFG_META` із `cfg_predicate` `test`; `#[cfg_attr(test, test)]` → `CFG_ATTR_META` із предикатом і вкладеними `PATH_META`/`CFG_META` (`#[cfg_attr(test, cfg(test))]` → вкладений `CFG_META`) — розгортка `cfg_attr` не потребує розбору сирих токенів (у `syn` і `tree-sitter` потребує). Вкладений `mod n` усередині `#[cfg(test)] mod t` **не успадковує** атрибут — потрібен стек модулів; тіла `mod t`, `mod u` і `fn` розібрано незалежно від `cfg` (`body-parsed=true`). Відбір тестового файла за шляхом — окреме джерело, не парсер.

Макроси (`macro`; токени з позиціями — у виводі проби): `macro_rules! m { ($x:expr) => { $x + 1 }; }` → вузол `MACRO_RULES` з `NAME` і одним `TOKEN_TREE`: 17 плоских токенів із позиціями (`DOLLAR`@(1,18), `IDENT x`, `COLON`, `IDENT expr`, … `$x`@(1,32)); шаблон і підстановка **не розділені** і не розібрані (менш структурно, ніж у `tree-sitter`), а `=>` усередині токен-дерева — **два** токени `EQ`, `R_ANGLE` (поза макросом `->` — один); `#[derive(Debug, Clone)]` → `TOKEN_TREE_META` (@(2,0), токени `Debug , Clone`); `#[tokio::main]` → `PATH_META` (@(4,0)), `async fn main` розібрана звичайно; `vec![if true { 1 } else { 2 }, m!(3)]` → `MACRO_EXPR`>`MACRO_CALL` (6,12)–(6,49), 17 токенів: `if`, `true`, `else` і `m ! ( 3 )` — **плоскі токени**, вкладених `MACRO_CALL` і `IF_EXPR` немає (0 і 0); `println!("{}", v.len())` — 9 токенів; `-> as_type! { u8 }` у сигнатурі — `MACRO_TYPE`. Наслідки (область — написаний файл до розгортання): LOC — токени й коментарі всередині викликів є в дереві (дерево без втрат), рядки точні; цикломатична й когнітивна — розгалуження в аргументах макросів (`vec![if …]`, `matches!`, `assert!`) і код після розгортання **не враховуються** (недооцінка; обхід не заходить у `MACRO_CALL` — у пробі `walk` усі виклики лише переліковано: `vec@6 println@7`); дублювання — токени аргументів видимі, розгортка ні, тіла `macro_rules!` порівнюються як плоскі токени (роздільники повторення є); покриття — макрос-оператор дає один рядок початку, вміст не розкладається.

### Витрати

Розбір (в пам'яті, вибірка з частини 2: 426 файлів, 4 194 304 байти, релізна збірка, один прогрів і 5 прогонів, кожен із новим `parse`; читання окремо — 13 мс; повторено 2026-11-30): `SourceFile::parse` — медіана **0,1300 с** (мін 0,1159, макс 0,1325; 0,305 мс/файл; файлів із помилками 0), у складі `osavul --ra-probe` — 0,1231 с (перший прогін, не повторювався). Поріг 5 с виконано із запасом ≈ 38×. Режим Б (пофайловий `rustc`, джерела завантажено в `ra-probe serve` до заміру, у замірі лише номер входу; 426 процесів на прохід): медіана **3,206 с** (3,061–3,448), 7,53 мс/файл, 426 із 426 дійшли до парсера, помилок 0; частини проходу: `rustc` 3,014 с, кандидат + канал 0,182 с; накладні стенда без розбору (`noop`) — 0,020 с, повний прохід 2,916 с. Режим А — лише 0,130 с. Пам'ять не вимірювалась.

Збірка (копії `/tmp/build/base` і `/tmp/build/ra`, `cargo build --release`, `rm -rf target`, кеш реєстру теплий, по одному прогону; `ra` = `mod probe;` із прототипом + гілка `--ra-probe` у `main` + рядок залежності): база — **27,54 с** (user 56,99 с), `osavul` **3 364 976 байт**; з викликом `ra_ap_syntax` — **28,36 с** (user 71,70 с), **4 371 256 байт**; різниця **+1 006 280 байт (+29,9 %)**, +0,82 с (+3,0 %), +14,7 с CPU. Отримання залежностей: холодний `cargo fetch` у `ra-probe` — 0,89 с (завантажено лише пакети кандидата), у копії `ra` після цього — 2,31 с (оновлення `Cargo.lock`, пакети вже в кеші). `Cargo.lock`: 81 → 115 записів, **+34**: у дереві `x86_64-unknown-linux-gnu` (і `aarch64-apple-darwin`) — **28** нових пакетів (`ra_ap_syntax`, `ra_ap_parser`, `ra_ap_edition`, `ra_ap_stdx`, `ra-ap-rustc_lexer`, `rowan 0.18.0-alpha.2`, `text-size`, `countme`, `hashbrown 0.14.5`, `memoffset`, `rustc-hash 1.1.0`, `rustc-literal-escaper`, `smol_str`, `triomphe`, `either`, `itertools 0.15.0`, `unicode-properties`, `winnow`, `drop_bomb`, `thin-vec`, `tracing`, `tracing-core`, `pin-project-lite`, `once_cell`, `crossbeam-channel`, `crossbeam-utils`, `jod-thread`, `libc`), для `x86_64-pc-windows-msvc` ще 3 (`miow`, `windows-link`, `windows-sys`), а `borsh`, `bytes`, `cfg_aliases` є лише записами в lock-файлі (в дерево жодної з трьох цілей не входять). Склад одиниць компіляції не порівнювався. Прямих нових залежностей продукту — одна.

Супровід (crates.io API, 2026-11-30): `ra_ap_syntax` — 308 версій, **56 релізів за 12 місяців** (2025-12 … 2026-11, по 2–6 на місяць), три версії в день вимірювання (0.0.367–0.0.369), `rust-version` 1.98; `ra_ap_parser` — 56, `ra-ap-rustc_lexer` — 50, `rowan` — лише 5 за 12 місяців і **пререліз** `0.18.0-alpha.2` (2026-10-21; 3 версії відкликано). Схема `0.0.N` не обіцяє семвер: це публікація знімків `rust-analyzer`. Стабільність API виміряно: проба, написана під 0.0.369, на 0.0.334 (2026-05-25) і 0.0.350 (2026-08-31) **не збирається** — 4 помилки `E0599` (немає видів `INNER_DOC_COMMENT`/`OUTER_DOC_COMMENT`: документаційні коментарі були `COMMENT`), решта API збіглася; на 0.0.360 (2026-10-26) із **новим розв'язанням залежностей** (без `Cargo.lock`) збірка падає всередині залежності (`ra-ap-rustc_lexer`, `E0080`: `unicode-properties` і `unicode-ident` різних версій Unicode) — з `Cargo.lock` цього не видно, але це ризик оновлення залежностей. Нові конструкції: усі 9 `new-*` (`let`-ланцюги, `let-else`, `async`-замикання, `unsafe extern` з `safe fn`, `#[unsafe(..)]`, `use<..>`, `const {}`/`&raw const`, GAT, or-шаблони) і більшість нестабільних (`try`, `gen`, `become`, `do yeet`, `final fn`, `if let` у guard, `type A = impl`, `const trait`) розібрано; відставання — `unsafe<'a>` (E1), анонімні параметри 2015 (E5), BOM (E3), CRLF у літералі (E4).

Платформи. Усі 28 крейтів — чистий Rust: `build.rs` немає в жодному з `ra_ap_*`, `rowan`, `ra-ap-rustc_lexer` (перевірено списком файлів пакетів у кеші реєстру); `cc`/`cmake`/`find-msvc-tools` у `cargo tree -e normal,build --target …` для **трьох** цілей ADR-0003 відсутні (+32 рядки дерева на `x86_64-unknown-linux-gnu` і `aarch64-apple-darwin`, +35 на `x86_64-pc-windows-msvc`; у рядках враховано повтори `(*)`). C-компілятор потрібен лише продукту як і раніше (лінкер). Висновок для `x86_64-unknown-linux-gnu` перевірено збіркою й прогонами; для Windows і macOS — лише за графом залежностей (джерело: `cargo tree --target`, `Cargo.toml` пакетів). Кросперевірку **заблоковано**: `cargo check --target x86_64-pc-windows-msvc` падає з `E0463` у `once_cell`, `--target aarch64-apple-darwin` — у `pin-project-lite` (немає `core`/`std` цілі, `rustup` відсутній у VM); нативні запуски Windows і macOS — **не проведено**.

Обсяг адаптації (написано для проби / оцінка решти, оцінка не вимірювалась): токени й позиції — ≈ 11 рядків написано (`tokens`, `classify`); LOC — у продукті ще ≈ 30–40 (зняття BOM із зсувом, відсікання `\r`, E4, межі файла); цикломатична/когнітивна — обхід ≈ 59 рядків без правил нарахування, правила, стек `cfg(test)` і самовиклик методами ≈ 100–200 (розгортка `cfg_attr` не потрібна — є `CFG_ATTR_META`); дублювання — ≈ 3, фільтр коментарів і діапазони декларацій ≈ 30; покриття — ≈ 4, ≈ 20 на інтеграцію; атрибути — зв'язок із елементом готовий (`attrs()`), ≈ 6 рядків для друку.

### Підсумок за критеріями (`ra_ap_syntax`)

Критерій 1: на корпусі файлів Осавула й реєстру (773 файли) — **виконано**, дерево повне й без втрат; дані для п'яти метрик є. На синтетиці й `local-cli` — **не виконано до погодження E1–E3** (E3 — BOM — обходиться зняттям префікса, E2 — структурний розбір `cfg`) і ще E4–E5; вибір редакції є, 2024 і власна поводяться правильно, крім E5. Швидкодія (5 с): виконано (0,128 с). Режим А додає прийняття відхиленого (`const trait`) і хибні відмови E1–E5; режим Б усуває прийняття відхиленого, але не відмови. Вирішальні компроміси: без C-компілятора, точні діапазони, структурні `cfg`/`cfg_attr`, вибір редакції й розбір без втрат — проти слабкого API (`0.0.N`, пререліз `rowan`, поломки між знімками) і хибних відмов на BOM, CRLF у літералах, `cfg`.

<details><summary>Cargo.toml, cmp.py і src/main.rs прототипу ra-probe</summary>

```toml
[package]
name = "ra-probe"
version = "0.0.0"
edition = "2024"
[dependencies]
ra_ap_syntax = "=0.0.369"
```

Команди (cwd `/tmp/lab/data`, після `lab.py build|oracle|sample`): `cargo build --release` у `/tmp/lab/ra-probe`; `ra-probe check manifest.tsv > ra.tsv` (стовпці: id, статус 2024, кількість помилок, кількість `ERROR`, перша помилка, статус власної редакції, …) і `python3 -I /tmp/lab/bin/cmp.py ra.tsv` (скрипт зберегти в `/tmp/lab/bin`; текст нижче); `ra-probe bad manifest.tsv bad-missing-brace …`; `ra-probe req manifest.tsv`; `ra-probe time sample.tsv`; `python3 -I /tmp/lab/bin/combo.py <шлях до ra-probe>` (скрипт зберегти в `/tmp/lab/bin`, запускати з `/tmp/lab/data`) (`combo.py` із виправленої версії: `serve` приймає `load <шлях>`, `parse <i>`, `noop <i>`; розбір у 2024); `ra-probe cogf <файл>` — когнітивні події довільного файла; проби — `ra-probe loc|cyc|cog|dup|cov|attr|macro`, `ra-probe sexp <файл|-> [редакція]` для дерева; BOM: `tail -c +4 synth/cli-bom-shebang.rs | ra-probe sexp -`. Перевірка API: `Cargo.toml` із `=0.0.334|0.0.350|0.0.360` і `cargo check --release`. Збірка варіанта: копія репозиторію, `mod probe;` у `src/main.rs`, `probe.rs` = `main.rs` прототипу без останнього рядка `fn main()` і з `#![allow(dead_code)]`, гілка `if env::args().nth(1).as_deref() == Some("--ra-probe") { probe::run(env::args().skip(1).collect()); return ExitCode::SUCCESS; }` на початку `main`, рядок `ra_ap_syntax = "=0.0.369"` у `Cargo.toml`.

```python
# cmp.py: звірка кандидата з oracle.tsv. cwd=/tmp/lab/data. Запуск: python3 -I /tmp/lab/bin/cmp.py ra.tsv
import sys,collections
orc={l.rstrip("\n").split("\t")[0]:l.rstrip("\n").split("\t") for l in open("oracle.tsv")}
cand={l.rstrip("\n").split("\t")[0]:l.rstrip("\n").split("\t") for l in open(sys.argv[1])}
def grp(i):
    if i.startswith("reg:"): return "reg"
    return i.split(":")[0]
C=collections.Counter(); ex=collections.defaultdict(list)
for i,o in orc.items():
    c=cand[i]; g=grp(i)
    if o[1]=="decode-error": C[(g,"decode-error")]+=1; continue
    prod,own=o[1],o[2]
    rp="accept" if prod=="accept" else "reject"; ro="accept" if own=="accept" else "reject"
    cp,co=c[1],c[5] if len(c)>5 else c[1]
    key=(g,f"oracle {rp}/{ro} -> cand {cp}/{co}")
    C[key]+=1; ex[key].append(i)
for k,v in sorted(C.items()): print(v,k, (ex[k] if v<=8 and k[0]!="reg" else "")) 
```

```rust
// ra-probe: прототип виміру ra_ap_syntax (тимчасовий, поза репозиторієм).
use ra_ap_syntax::ast::{self, AstNode, HasArgList, HasAttrs, HasName};
use ra_ap_syntax::{Edition, NodeOrToken, SourceFile, SyntaxKind, SyntaxNode, SyntaxToken};
use std::io::{BufRead, Write};
use std::{env, fs, hint::black_box, time::Instant};

fn ed(s: &str) -> Edition { match s { "2015" => Edition::Edition2015, "2018" => Edition::Edition2018, "2021" => Edition::Edition2021, _ => Edition::Edition2024 } }
fn parse(s: &str, e: Edition) -> ra_ap_syntax::Parse<SourceFile> { SourceFile::parse(s, e) }
struct Ix { ls: Vec<usize> }
impl Ix {
    fn new(s: &str) -> Ix { let mut v = vec![0]; for (i, b) in s.bytes().enumerate() { if b == b'\n' { v.push(i + 1) } } Ix { ls: v } }
    fn rc(&self, o: usize) -> (usize, usize) { let r = self.ls.partition_point(|&x| x <= o); (r, o - self.ls[r - 1]) } // рядок з 1, стовпець — байти
}
fn lines_of(s: &str) -> usize { s.split('\n').count() - usize::from(s.ends_with('\n')) }
fn so(n: &SyntaxNode) -> usize { usize::from(n.text_range().start()) }
fn to(t: &SyntaxToken) -> (usize, usize) { let r = t.text_range(); (usize::from(r.start()), usize::from(r.end())) }
fn trivia(k: SyntaxKind) -> bool { matches!(k, SyntaxKind::WHITESPACE | SyntaxKind::COMMENT | SyntaxKind::INNER_DOC_COMMENT | SyntaxKind::OUTER_DOC_COMMENT) }
fn code_tokens(n: &SyntaxNode) -> Vec<SyntaxToken> { n.descendants_with_tokens().filter_map(|e| e.into_token()).filter(|t| !trivia(t.kind()) && t.kind() != SyntaxKind::SHEBANG).collect() }
fn code_range(n: &SyntaxNode) -> Option<(usize, usize)> { let v = code_tokens(n); Some((to(v.first()?).0, to(v.last()?).1)) }

// ==== діагностика
fn diag(src: &str, e: Edition) -> (String, usize, usize, String) {
    let p = parse(src, e); let ix = Ix::new(src); let errs = p.errors(); let root = p.syntax_node();
    let nerr = root.descendants().filter(|n| n.kind() == SyntaxKind::ERROR).count();
    let first = errs.first().map(|x| { let (l, c) = ix.rc(usize::from(x.range().start())); format!("{l}:{c} {x}") }).unwrap_or_default();
    let st = if errs.is_empty() && nerr == 0 { "accept" } else { "reject" };
    (st.into(), errs.len(), nerr, first)
}
fn check(manifest: &str) {
    for l in fs::read_to_string(manifest).unwrap().lines() {
        let f: Vec<&str> = l.split('\t').collect();
        let Ok(src) = fs::read_to_string(f[2]) else { println!("{}\tdecode-error", f[0]); continue };
        let a = diag(&src, Edition::Edition2024); let b = if f[3] == "2024" { a.clone() } else { diag(&src, ed(f[3])) };
        println!("{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", f[0], a.0, a.1, a.2, a.3, b.0, b.1, b.2, b.3);
    }
}
fn bad(manifest: &str, ids: &[String]) {
    for l in fs::read_to_string(manifest).unwrap().lines() {
        let f: Vec<&str> = l.split('\t').collect();
        if !ids.iter().any(|i| f[0] == format!("synth:{i}") || f[0] == format!("local-cli:{i}")) { continue }
        let Ok(src) = fs::read_to_string(f[2]) else { continue };
        let p = parse(&src, Edition::Edition2024); let ix = Ix::new(&src); let root = p.syntax_node();
        let errs: Vec<String> = p.errors().iter().map(|x| { let r = x.range(); format!("{}:{}-{}:{} «{x}»", ix.rc(usize::from(r.start())).0, ix.rc(usize::from(r.start())).1, ix.rc(usize::from(r.end())).0, ix.rc(usize::from(r.end())).1) }).collect();
        let items: Vec<String> = root.children().map(|c| { let nm = ast::Fn::cast(c.clone()).and_then(|f| f.name()).map(|n| n.text().to_string()).unwrap_or_default(); format!("{:?}{nm}{}@{}", c.kind(), if c.descendants().any(|d| d.kind() == SyntaxKind::ERROR) { "!" } else { "" }, ix.rc(code_range(&c).map(|r| r.0).unwrap_or(so(&c))).0) }).collect();
        println!("{}: errors={} error-nodes={}\n   {}\n   root children: {}", f[0], errs.len(), root.descendants().filter(|n| n.kind() == SyntaxKind::ERROR).count(), errs.join(" ; "), items.join(" "));
    }
}
fn sexp(n: &SyntaxNode, ix: &Ix, d: usize, toks: bool) {
    let r = n.text_range(); println!("{}{:?} [{}:{}-{}:{}]", "  ".repeat(d), n.kind(), ix.rc(usize::from(r.start())).0, ix.rc(usize::from(r.start())).1, ix.rc(usize::from(r.end())).0, ix.rc(usize::from(r.end())).1);
    for c in n.children_with_tokens() { match c { NodeOrToken::Node(x) => sexp(&x, ix, d + 1, toks), NodeOrToken::Token(t) => if toks { let (a, b) = to(&t); println!("{}{:?} {:?} [{}:{}-{}:{}]", "  ".repeat(d + 1), t.kind(), t.text(), ix.rc(a).0, ix.rc(a).1, ix.rc(b).0, ix.rc(b).1) } } }
}

// ==== обов'язкові вузли й повнота тексту
fn req(manifest: &str) {
    let mut cnt = std::collections::BTreeMap::<&'static str, (usize, usize)>::new(); let (mut files, mut lossy, mut errfiles) = (0, 0, 0);
    let mut bump = |k: &'static str, miss: bool| { let e = cnt.entry(k).or_default(); e.0 += 1; if miss { e.1 += 1 } };
    for l in fs::read_to_string(manifest).unwrap().lines() {
        let f: Vec<&str> = l.split('\t').collect(); if !(f[1] == "local" || f[1].starts_with("reg:")) { continue }
        let src = fs::read_to_string(f[2]).unwrap(); let p = parse(&src, ed(f[3])); let root = p.syntax_node(); files += 1;
        if !p.errors().is_empty() { errfiles += 1 }
        if root.text().to_string() != src { lossy += 1 }
        for n in root.descendants() {
            if let Some(x) = ast::Fn::cast(n.clone()) { bump("FN", x.name().is_none() || (x.body().is_none() && !x.syntax().children_with_tokens().any(|t| t.kind() == SyntaxKind::SEMICOLON))) }
            else if let Some(x) = ast::ClosureExpr::cast(n.clone()) { bump("CLOSURE_EXPR", x.body().is_none()) }
            else if let Some(x) = ast::IfExpr::cast(n.clone()) { bump("IF_EXPR", x.condition().is_none() || x.then_branch().is_none()) }
            else if let Some(x) = ast::MatchExpr::cast(n.clone()) { bump("MATCH_EXPR", x.expr().is_none() || x.match_arm_list().is_none()) }
            else if let Some(x) = ast::MatchArm::cast(n.clone()) { bump("MATCH_ARM", x.pat().is_none() || x.expr().is_none()) }
            else if let Some(x) = ast::BinExpr::cast(n.clone()) { bump("BIN_EXPR", x.lhs().is_none() || x.rhs().is_none() || x.op_token().is_none()) }
            else if let Some(x) = ast::CallExpr::cast(n.clone()) { bump("CALL_EXPR", x.expr().is_none() || x.arg_list().is_none()) }
            else if let Some(x) = ast::TryExpr::cast(n.clone()) { bump("TRY_EXPR", x.expr().is_none()) }
            else if let Some(x) = ast::LetStmt::cast(n.clone()) { bump("LET_STMT", x.pat().is_none()) }
        }
    }
    println!("req files={files} files-with-errors={errfiles} files-where-tree-text!=source={lossy}"); for (k, v) in cnt { println!("  {k}: nodes={} missing-required-child={}", v.0, v.1) }
}

// ==== токени (спільне для LOC і дублювання)
fn lit_kind(k: SyntaxKind) -> &'static str { match k { SyntaxKind::STRING => "str", SyntaxKind::BYTE_STRING => "bytestr", SyntaxKind::C_STRING => "cstr", SyntaxKind::CHAR => "char", SyntaxKind::BYTE => "byte", SyntaxKind::INT_NUMBER => "int", SyntaxKind::FLOAT_NUMBER => "float", SyntaxKind::LIFETIME_IDENT => "lifetime", SyntaxKind::IDENT => "ident", k if is_cmt(k) => "comment", SyntaxKind::SHEBANG => "shebang", _ => "punct/kw" } }
fn is_cmt(k: SyntaxKind) -> bool { matches!(k, SyntaxKind::COMMENT | SyntaxKind::INNER_DOC_COMMENT | SyntaxKind::OUTER_DOC_COMMENT) }
fn tokens(n: &SyntaxNode) -> Vec<SyntaxToken> { n.descendants_with_tokens().filter_map(|e| e.into_token()).collect() }
fn classify(src: &str, root: &SyntaxNode) -> Vec<&'static str> {
    let ix = Ix::new(src); let n = lines_of(src); let mut cls = vec!["blank"; n + 1];
    let span = |t: &SyntaxToken| { let (a, mut b) = to(t); while b > a && (src.as_bytes()[b - 1] == b'\n' || src.as_bytes()[b - 1] == b'\r') { b -= 1 } (ix.rc(a).0, ix.rc(b.max(a)).0) };
    let tk = tokens(root);
    for t in &tk { if is_cmt(t.kind()) { let (a, b) = span(t); let doc = t.kind() != SyntaxKind::COMMENT; for r in a..=b { if cls[r] == "blank" { cls[r] = if doc { "comment(doc)" } else { "comment" } } } } }
    for t in &tk { let (a, b) = span(t); match t.kind() { SyntaxKind::WHITESPACE => {} k if is_cmt(k) => {} SyntaxKind::SHEBANG => cls[a] = "shebang", _ => for r in a..=b { cls[r] = "code" } } }
    cls[1..].to_vec()
}
fn loc_probe() {
    let base = "#!/usr/bin/env x\n// plain\n/// doc\nfn a() -> &'static str { // t\n    \"αβ\nγ\" /* b\nc */\n\n}\n";
    for (name, s) in [("LF", base.to_string()), ("CRLF", base.replace('\n', "\r\n")), ("BOM+LF", format!("\u{feff}{base}"))] {
        let p = parse(&s, Edition::Edition2024); let r = p.syntax_node(); let ix = Ix::new(&s);
        println!("LOC {name}: errors={} tree-text==source:{} tree-text-len={} source-len={}\n  classes={:?}", p.errors().len(), r.text().to_string() == s, usize::from(r.text_range().len()), s.len(), classify(&s, &r));
        let tk = tokens(&r);
        if let Some(l) = tk.iter().find(|t| t.text().starts_with("\"αβ")) { let (a, b) = to(l); let want = "\"αβ\nγ\"".replace('\n', if name == "CRLF" { "\r\n" } else { "\n" }); println!("  str-literal bytes {a}..{b} start={:?} end={:?} slice-ok={}", ix.rc(a), ix.rc(b), s.get(a..b) == Some(&want)) }
        println!("  first-tokens={:?}", tk.iter().take(3).map(|t| format!("{:?}{:?}@{:?}", t.kind(), t.text(), to(t))).collect::<Vec<_>>());
        let cm: Vec<_> = tk.iter().filter(|t| is_cmt(t.kind())).map(|t| format!("{:?}:{:?}@{:?}", t.kind(), t.text(), to(t))).collect(); println!("  comments={cm:?}");
    }
}

// ==== події для цикломатичної та когнітивної складності
struct Unit { name: String, kind: &'static str, line: usize, ev: Vec<String> }
struct Ev<'a> { ix: &'a Ix, units: Vec<Unit>, stack: Vec<usize>, fname: Vec<String>, macros: Vec<String> }
impl<'a> Ev<'a> {
    fn ln(&self, n: &SyntaxNode) -> usize { self.ix.rc(code_range(n).map(|r| r.0).unwrap_or(so(n))).0 }
    fn ev(&mut self, k: &str, n: &SyntaxNode, nest: usize) { let l = self.ln(n); if let Some(&i) = self.stack.last() { self.units[i].ev.push(format!("{k}@{l}:{nest}")) } }
    fn unit(&mut self, name: String, kind: &'static str, n: &SyntaxNode) { let line = self.ln(n); self.units.push(Unit { name, kind, line, ev: vec![] }); self.stack.push(self.units.len() - 1) }
    fn logic(&self, n: &SyntaxNode, ops: &mut Vec<(String, SyntaxNode)>, leaves: &mut Vec<SyntaxNode>) {
        if let Some(b) = ast::BinExpr::cast(n.clone()) { if let Some(t) = b.op_token() { if matches!(t.text(), "&&" | "||") {
            self.logic(b.lhs().unwrap().syntax(), ops, leaves); ops.push((t.text().to_string(), t.parent().unwrap())); self.logic(b.rhs().unwrap().syntax(), ops, leaves); return } } }
        leaves.push(n.clone())
    }
    fn kids(&mut self, n: &SyntaxNode, nest: usize) { for c in n.children() { self.v(&c, nest) } }
    fn ifx(&mut self, x: ast::IfExpr, nest: usize, els: bool) {
        self.ev(if els { "else-if" } else { "if" }, x.syntax(), nest);
        if let Some(c) = x.condition() { self.v(c.syntax(), nest) }
        if let Some(c) = x.then_branch() { self.v(c.syntax(), nest + 1) }
        match x.else_branch() { Some(ast::ElseBranch::IfExpr(i)) => self.ifx(i, nest, true), Some(ast::ElseBranch::Block(b)) => { self.ev("else", b.syntax(), nest); self.v(b.syntax(), nest + 1) } None => {} }
    }
    fn v(&mut self, n: &SyntaxNode, nest: usize) {
        use SyntaxKind as K;
        match n.kind() {
            K::FN => { let f = ast::Fn::cast(n.clone()).unwrap(); let name = f.name().map(|x| x.text().to_string()).unwrap_or_default();
                if f.body().is_none() { self.unit(name, "decl(no body)", n); self.stack.pop(); return }
                if !self.stack.is_empty() { self.ev("fn-boundary", n, nest) }
                self.unit(name.clone(), "fn", n); self.fname.push(name); self.v(f.body().unwrap().syntax(), 0); self.fname.pop(); self.stack.pop(); }
            K::CLOSURE_EXPR => { self.ev("closure", n, nest); self.unit("closure".into(), "closure", n); if let Some(b) = ast::ClosureExpr::cast(n.clone()).unwrap().body() { self.v(b.syntax(), nest + 1) } self.stack.pop(); }
            K::IF_EXPR => self.ifx(ast::IfExpr::cast(n.clone()).unwrap(), nest, false),
            K::MATCH_EXPR => { let m = ast::MatchExpr::cast(n.clone()).unwrap(); self.ev("match", n, nest); if let Some(x) = m.expr() { self.v(x.syntax(), nest) }
                if let Some(l) = m.match_arm_list() { for a in l.arms() { self.ev("arm", a.syntax(), nest + 1);
                    if let Some(g) = a.guard() { if let Some(c) = g.condition() { self.ev("guard", c.syntax(), nest + 1); self.v(c.syntax(), nest + 1) } }
                    if let Some(x) = a.expr() { self.v(x.syntax(), nest + 1) } } } }
            K::FOR_EXPR | K::WHILE_EXPR | K::LOOP_EXPR => { self.ev(&format!("{:?}", n.kind()).replace("_EXPR", "").to_lowercase(), n, nest);
                let body = n.children().filter(|c| c.kind() == K::BLOCK_EXPR).last();
                for c in n.children() { let is_body = Some(&c) == body.as_ref(); self.v(&c, if is_body { nest + 1 } else { nest }) } }
            K::BIN_EXPR => { let mut ops = vec![]; let mut leaves = vec![]; self.logic(n, &mut ops, &mut leaves);
                if ops.is_empty() { self.kids(n, nest) } else { let (mut runs, mut prev) = (0, String::new());
                    for (o, x) in &ops { self.ev(o, x, nest); if *o != prev { runs += 1 } prev = o.clone() }
                    self.ev(&format!("logic-runs={runs}"), n, nest); for l in leaves { self.v(&l, nest) } } }
            K::TRY_EXPR => { self.ev("?", n, nest); self.kids(n, nest) }
            K::LET_STMT => { let s = ast::LetStmt::cast(n.clone()).unwrap(); let els = s.let_else();
                if let Some(e) = &els { self.ev("let-else", e.syntax(), nest) }
                for c in n.children() { let is_else = els.as_ref().map(|e| e.syntax() == &c).unwrap_or(false); self.v(&c, if is_else { nest + 1 } else { nest }) } }
            K::BREAK_EXPR | K::CONTINUE_EXPR => { let lab = n.children().find(|c| c.kind() == K::LIFETIME).and_then(|c| c.children_with_tokens().filter_map(|e| e.into_token()).find(|t| t.kind() == K::LIFETIME_IDENT)); // мітка лежить у вузлі LIFETIME, а не безпосередньо в *_EXPR
                if let Some(l) = lab { self.ev(&format!("{}-label({})", format!("{:?}", n.kind()).replace("_EXPR", "").to_lowercase(), l.text()), n, nest) } self.kids(n, nest) }
            K::CALL_EXPR => { let me = self.fname.last().cloned().unwrap_or_default(); let c = ast::CallExpr::cast(n.clone()).unwrap();
                if let Some(ast::Expr::PathExpr(p)) = c.expr() { let t = p.syntax().text().to_string();
                    let form = if t == me { Some("path") } else if t == format!("Self::{me}") { Some("Self::path") } else { None };
                    if let Some(f) = form { self.ev(&format!("self-call({f})"), n, nest) } }
                self.kids(n, nest) }
            K::METHOD_CALL_EXPR => { let me = self.fname.last().cloned().unwrap_or_default(); let c = ast::MethodCallExpr::cast(n.clone()).unwrap();
                if c.receiver().map(|r| r.syntax().text() == "self").unwrap_or(false) && c.name_ref().map(|x| x.text() == me.as_str()).unwrap_or(false) { self.ev("self-call(self.method)", n, nest) }
                self.kids(n, nest) }
            K::MACRO_CALL => { let c = ast::MacroCall::cast(n.clone()).unwrap(); let l = self.ln(n); self.macros.push(format!("{}@{l}", c.path().map(|p| p.syntax().text().to_string()).unwrap_or_default())) }
            K::MACRO_RULES => {}
            _ => self.kids(n, nest),
        }
    }
}
fn units(src: &str, ix: &Ix) -> Vec<Unit> { let p = parse(src, Edition::Edition2024); let mut e = Ev { ix, units: vec![], stack: vec![], fname: vec![], macros: vec![] }; e.v(&p.syntax_node(), 0); let m = e.macros.clone(); e.units.push(Unit { name: "(macro calls, not entered)".into(), kind: "macros", line: 0, ev: m }); e.units }
const CYC: &str = "fn f(x: Option<u8>) -> Result<u8, ()> {\n    let Some(a) = x else { return Err(()) };\n    let v = g()?;\n    let c = |y: bool| if y { 1 } else { 2 };\n    if a > 1 && v < 2 || a == 0 { 1 } else if a == 3 { 2 } else { 3 };\n    match v { 1 | 2 if a > 0 => {} 3 => {} _ => {} }\n    for _ in 0..a { while false { loop { break; } } }\n    Ok(c(true))\n}\ntrait T { fn d(&self); fn e(&self) { } }\nextern \"C\" { fn x(); }\nfn g() -> Result<u8, ()> { Ok(1) }\n";
const COG: &str = "fn fact(n: u32) -> u32 {\n    if n == 0 { return 1; }\n    'o: for i in 0..n {\n        if i > 1 && i > 2 && i > 3 || i > 4 { continue 'o; }\n        let h = |z: u32| { if z > 0 { 1 } else { 0 } };\n        fn inner() { if true {} }\n    }\n    let r = if n > 5 { 1 } else if n > 3 { 2 } else { 3 };\n    n * fact(n - 1) + Self::fact(1) + self.fact(2)\n}\n";
fn dump_units(src: &str) { let ix = Ix::new(src); for u in units(src, &ix) { println!("  unit {} [{}] @{}: {}", u.name, u.kind, u.line, u.ev.join(" ")) } }

// ==== дублювання
fn dup_probe() {
    let src = "// lead\nuse a::b;\nfn f() -> u8 { let s = \"x\\ny\"; 1u8 + b'c' as u8 + 'c' as u8 + 1.5e3 as u8 }\n";
    let p = parse(src, Edition::Edition2024); let ix = Ix::new(src); let root = p.syntax_node();
    let tk: Vec<_> = tokens(&root).into_iter().filter(|t| !trivia(t.kind())).collect();
    println!("DUP tokens ({}):\n  {}", tk.len(), tk.iter().map(|t| { let (a, b) = to(t); format!("{}:{:?}@{:?}-{:?}", lit_kind(t.kind()), t.text(), ix.rc(a), ix.rc(b)) }).collect::<Vec<_>>().join(" "));
    for c in root.children() { let r = c.text_range(); let cr = code_range(&c).unwrap(); println!("  decl {:?} node-range {:?}-{:?} (bytes {}..{}) code-range {:?}-{:?} (bytes {}..{})", c.kind(), ix.rc(usize::from(r.start())), ix.rc(usize::from(r.end())), usize::from(r.start()), usize::from(r.end()), ix.rc(cr.0), ix.rc(cr.1), cr.0, cr.1) }
}
// ==== покриття
fn stmts(n: &SyntaxNode, out: &mut Vec<SyntaxNode>) {
    if let Some(l) = ast::StmtList::cast(n.clone()) { for s in l.statements() { if !matches!(s, ast::Stmt::Item(_)) { out.push(s.syntax().clone()) } } if let Some(t) = l.tail_expr() { out.push(t.syntax().clone()) } }
    for c in n.children() { stmts(&c, out) }
}
fn cov_probe() {
    let src = "fn f(a: u8) -> u8 {\n    let x = a; let y = x;\n    let z = x\n        + y;\n    z\n}\n// tail\n";
    let p = parse(src, Edition::Edition2024); let ix = Ix::new(src); let mut st = vec![]; stmts(&p.syntax_node(), &mut st);
    let mut rows: Vec<usize> = st.iter().map(|x| ix.rc(code_range(x).unwrap().0).0).collect(); rows.sort(); rows.dedup();
    println!("COV lcov-lines={} stmt-kinds={:?} distinct-start-rows={rows:?}", lines_of(src), st.iter().map(|x| x.kind()).collect::<Vec<_>>());
}
// ==== атрибути
fn attr_text(a: &ast::Attr) -> String {
    let Some(m) = a.meta() else { return "(no meta)".into() };
    let flat = |n: &SyntaxNode| tokens(n).iter().filter(|x| !trivia(x.kind())).map(|x| x.text().to_string()).collect::<Vec<_>>().join(" ");
    let extra = match &m { ast::Meta::CfgAttrMeta(c) => format!(" predicate=[{}] inner={:?}", c.cfg_predicate().map(|p| flat(p.syntax())).unwrap_or_default(), c.metas().map(|x| x.syntax().kind()).collect::<Vec<_>>()), ast::Meta::CfgMeta(c) => format!(" predicate=[{}]", c.cfg_predicate().map(|p| flat(p.syntax())).unwrap_or_default()), _ => String::new() };
    format!("{:?}«{}»{extra}", m.syntax().kind(), flat(m.syntax()))
}
fn attr_probe() {
    let src = "#[test]\nfn a() {}\n#[cfg(test)]\nmod t { #[test] fn b() {} mod n { #[cfg_attr(test, test)] fn c() {} } }\n#[cfg_attr(test, cfg(test))]\nmod u { fn d() {} }\n";
    let p = parse(src, Edition::Edition2024); let ix = Ix::new(src); println!("ATTR");
    for n in p.syntax_node().descendants() {
        if let Some(f) = ast::Fn::cast(n.clone()) { println!("  fn {} @{} attrs(children of node)={:?} body-parsed={}", f.name().unwrap(), ix.rc(code_range(&n).unwrap().0).0, f.attrs().map(|a| attr_text(&a)).collect::<Vec<_>>(), f.body().is_some()) }
        if let Some(m) = ast::Module::cast(n.clone()) { println!("  mod {} @{} attrs(children of node)={:?} body-parsed={}", m.name().unwrap(), ix.rc(code_range(&n).unwrap().0).0, m.attrs().map(|a| attr_text(&a)).collect::<Vec<_>>(), m.item_list().is_some()) }
    }
}
// ==== макроси
fn macro_probe() {
    let src = "macro_rules! m { ($x:expr) => { $x + 1 }; }\n#[derive(Debug, Clone)]\nstruct S;\n#[tokio::main]\nasync fn main() {\n    let v = vec![if true { 1 } else { 2 }, m!(3)];\n    println!(\"{}\", v.len());\n}\nfn sig() -> as_type! { u8 } { 0 }\n";
    let p = parse(src, Edition::Edition2024); let ix = Ix::new(src); let r = p.syntax_node(); println!("MACRO errors={}", p.errors().len());
    for c in r.children() { let cr = code_range(&c).unwrap(); println!("  root {:?} {:?}-{:?}", c.kind(), ix.rc(cr.0), ix.rc(cr.1)) }
    let show = |n: &SyntaxNode| { let tk: Vec<_> = tokens(n).into_iter().filter(|t| !trivia(t.kind())).collect(); format!("tokens={} {}", tk.len(), tk.iter().map(|t| format!("{:?}[{}]@{:?}", t.kind(), t.text(), ix.rc(to(t).0))).collect::<Vec<_>>().join(" ")) };
    for n in r.descendants() {
        if let Some(m) = ast::MacroRules::cast(n.clone()) { println!("  macro_rules {:?} {}", m.name().map(|x| x.text().to_string()), show(m.token_tree().unwrap().syntax())) }
        if let Some(m) = ast::MacroCall::cast(n.clone()) { let cr = code_range(&n).unwrap(); println!("  macro_call {} parent={:?} {:?}-{:?} nested-macro-call-nodes={} nested-expr-nodes-in-args={} {}", m.path().unwrap().syntax().text(), n.parent().map(|p| p.kind()), ix.rc(cr.0), ix.rc(cr.1), n.descendants().filter(|d| d.kind() == SyntaxKind::MACRO_CALL && d != &n).count(), n.descendants().filter(|d| d.kind() == SyntaxKind::IF_EXPR).count(), show(m.token_tree().unwrap().syntax())) }
        if let Some(a) = ast::Attr::cast(n.clone()) { println!("  attr @{:?} path={:?} {}", ix.rc(so(&n)), a.meta().map(|m| m.syntax().kind()), show(&n)) }
    }
    println!("  walk (units/macros): "); dump_units(src);
}
fn timing(sample: &str) {
    let files: Vec<String> = { let t0 = Instant::now(); let v: Vec<String> = fs::read_to_string(sample).unwrap().lines().map(|l| fs::read_to_string(l.split('\t').nth(1).unwrap()).unwrap()).collect(); eprintln!("read {:.1} ms", t0.elapsed().as_secs_f64() * 1000.0); v };
    let total: usize = files.iter().map(|f| f.len()).sum(); let mut ts = vec![]; let mut bad = 0;
    for i in 0..6 { let t0 = Instant::now(); bad = 0;
        for f in &files { let p = parse(f, Edition::Edition2024); if !black_box(&p).errors().is_empty() { bad += 1 } }
        let d = t0.elapsed().as_secs_f64(); if i > 0 { ts.push(d) } else { eprintln!("warmup {d:.3}") } }
    ts.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!("files={} bytes={total} median={:.4} min={:.4} max={:.4} per-file-ms={:.3} files-with-error={bad}", files.len(), ts[2], ts[0], ts[4], 1000.0 * ts[2] / files.len() as f64);
}
// serve: "load <шлях>" наперед, у замірі "parse <i>" / "noop <i>" (noop — накладні стенда)
fn serve() { let (si, so) = (std::io::stdin(), std::io::stdout()); let mut o = so.lock(); let mut src: Vec<String> = vec![];
    for l in si.lock().lines() { let l = l.unwrap(); let (cmd, arg) = l.split_once(' ').unwrap_or((l.as_str(), ""));
        let r = match cmd { "load" => { src.push(fs::read_to_string(arg).unwrap_or_default()); "ok" }
            "parse" => if parse(&src[arg.parse::<usize>().unwrap()], Edition::Edition2024).errors().is_empty() { "ok" } else { "err" },
            "noop" => { std::hint::black_box(&src[arg.parse::<usize>().unwrap()]); "ok" } _ => "err" };
        writeln!(o, "{r}").unwrap(); o.flush().unwrap() } }

pub fn run(a: Vec<String>) {
    match a[1].as_str() {
        "check" => check(&a[2]), "req" => req(&a[2]), "time" => timing(&a[2]), "serve" => serve(), "bad" => bad(&a[2], &a[3..]),
        "sexp" => { let s = if a[2] == "-" { std::io::read_to_string(std::io::stdin()).unwrap() } else { fs::read_to_string(&a[2]).unwrap() }; let p = parse(&s, ed(a.get(3).map(|x| x.as_str()).unwrap_or("2024"))); let ix = Ix::new(&s); println!("errors: {:?}", p.errors().iter().map(|e| e.to_string()).collect::<Vec<_>>()); sexp(&p.syntax_node(), &ix, 0, true) }
        "loc" => loc_probe(), "dup" => dup_probe(), "cov" => cov_probe(), "attr" => attr_probe(), "macro" => macro_probe(),
        "cyc" => { println!("CYC"); dump_units(CYC) } "cog" => { println!("COG"); dump_units(COG) } "cogf" => dump_units(&fs::read_to_string(&a[2]).unwrap()),
        _ => panic!("?"),
    }
}
fn main() { run(env::args().collect()) }
```

</details>
