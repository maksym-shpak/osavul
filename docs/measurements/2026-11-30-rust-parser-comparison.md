# Вимір: парсер Rust для майбутніх метрик Осавула (протокол)

Це перша версія файла: лише протокол, зафіксований до офіційних прогонів. Результати дописуються нижче зі своїми датами. Розділ «Критерії і поріг» після цього не змінюється.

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

### Склад корпусу (830 входів, `manifest.tsv`: id, група, шлях, редакція, байти, SHA-256)

| Група | Входів | Байтів | Відбір |
| --- | --- | --- | --- |
| Локальна, файли | 25 | 421 023 | усі `.rs` базового знімка (`src/`, `tests/`, `tests/fixtures/`), редакція 2024 (`Cargo.toml`) |
| Локальна, проби з `tests/cli.rs` (`local-cli`) | 9 | — | дослівні входи тестів: BOM+shebang, CRLF із багаторядковим атрибутом, макрос у сигнатурі (2), `mod परीक्षा`, `#!`+`[allow]`, пізня помилка, зовнішній модуль із `compile_error!`, макроси-двійники в `macro_rules!` |
| Синтетична (`synth`) | 48 | — | `probes.py` нижче: ключові слова між редакціями, новіші й нестабільні конструкції, `cfg`, «розбирається, але не компілюється», пошкодження, порожній файл, недекодований UTF-8 |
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
| `synth` (48) | 27 | 16 | 4 | 1 |
| Реєстрова (748) | 748 | 0 | 0 | 0 |

Усі 773 файли корпусу (25 локальних + 748 реєстрових) і 8 із 9 проб `local-cli` прийняті `rustc` — це база обов'язкового критерію 1. Розбіжності між «продукт: 2024» і «власна редакція» (усі в `synth`; діагностика — перший рядок stderr):

- `kw-async-ident-fn` (2015: `fn async() {}`, `let await`, `let dyn`): продукт `reject` («expected identifier, found keyword `async`»), власна `accept`.
- `kw-try-ident` (2015: `fn try() {}`): продукт `reject` («reserved keyword `try`»), власна `accept`; `kw-try-ident-2018-bad` — `reject` в обох.
- `kw-gen-ident` (2021: `fn gen() {}`, `let gen`): продукт `reject` («reserved keyword `gen`»), власна `accept`; `kw-gen-ident-2024-bad` — обидва `reject`, `kw-gen-raw-ident` (`r#gen`) — обидва `accept`.
- `kw-anon-trait-param` (2015: `trait T { fn f(u8); }`): продукт `reject`, власна `accept`; `…-2018-bad` — обидва `reject`.

Отже коректний код 2015/2021 продукт-еталон відхиляє, хоч крейт у своїй редакції валідний; вимога критерію 1 «те саме правило для коректних прикладів у їхній редакції» перевіряється кандидатом проти колонки «власна редакція».

Прийняті продуктом (отже обов'язкові для критерію 1) нестабільні та «некомпільовні» входи: `unstable-try-block`, `unstable-gen-block`, `unstable-become`, `unstable-do-yeet`, `unstable-unsafe-binder`, `unstable-impl-alias`, `unstable-final-fn`, `unstable-guard-if-let`, `cfg-bad-expr` (`#[cfg(feature = )]`), `ok-type-error`, `ok-missing-mod-and-name`, `ok-self-in-free-fn`, `ok-compile-error-macro`, `cli-external-mod-compile-error`. Ці файли — кандидати на винятки частин 3–5; людина погоджує їх за конкретним прикладом. Відхилені продуктом `unstable-const-trait` (`impl const T for ()`), `unstable-pat-type` (`u32 is 1..=5`) і `cfg-bad-inside` до критерію 1 не входять.

Повний перелік за результатом: accept/accept (35) — 8 проб `cli-*` (крім `cli-late-error`), `kw-async-block-fn`, `kw-gen-raw-ident`, `kw-dyn-bare-trait`, 9 `new-*`, 8 прийнятих `unstable-*` з переліку вище, `cfg-valid-inside`, `cfg-bad-expr`, 4 `ok-*`, `bad-empty-file-ok`; reject/reject (17) — `cli-late-error`, три `kw-*-bad`, `unstable-const-trait`, `unstable-pat-type`, `cfg-bad-inside` і 10 `bad-*` (`missing-brace`, `late-expr`, `fn-params`, `unterminated-string`, `unterminated-block-comment`, `stray-brace`, `toplevel-stmt`, `if-no-cond`, `ident-digit`, `macro-unbalanced`).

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
mkdir -p /tmp/lab/bin /tmp/lab/data; # зберегти lab.py і probes.py у /tmp/lab/bin
cp -r <base> /work/base            # знімок Осавула (шлях BASE у lab.py)
cd /tmp/lab && python3 -I bin/lab.py build   # проби, завантаження й перевірка SHA-256 крейтів, manifest.tsv
python3 -I bin/lab.py oracle                 # oracle.tsv
python3 -I bin/lab.py sample                 # sample.tsv, filler.rs → «426 4194304 filler 104»
python3 -I bin/lab.py rustc-time             # ціна rustc
```

SHA-256 `manifest.tsv`: `ed3a30840f22c5bc00a6516cc9f5675d27a09977504210a54d88f9a8c434199c`, `sample.tsv`: `63b042c90971053b29682a90f82b633003e2068bdc7b5ae46d52328c37a592f4` (звіряти після `build` і `sample`; шляхи у файлах абсолютні, тож збіг очікується за тих самих `BASE` і `/tmp/lab/data`).

<details><summary>lab.py</summary>

```python
# lab.py: спільна частина прототипу. Запуск: python3 -I lab.py <build|oracle|sample|rustc-time> (cwd = /tmp/lab/data)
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
]
```

</details>

## Кандидат `syn` 3.0.10 (частина 3, виконано 2026-11-30)

Умови: ті самі, що в «Умови і ревізії» вище (Ubuntu 24.04.5, Intel Core Ultra 7 265, `rustc`/`cargo 1.100.0`, `gcc 13.3.0` не потрібен). Корпус і вибірка відтворені заново за `lab.py`: `manifest.tsv` і `sample.tsv` мають ті самі SHA-256, що в частині 2. Конфігурація: `syn =3.0.10`, `default-features = false`, `full parsing printing clone-impls extra-traits` + **`visit`** (додано до протоколу: без `Visit` довелося б вручну обходити ~40 варіантів `Expr`; нових пакетів це не додає), `proc-macro2 =1.0.107` із `span-locations`, `quote =1.0.47` (для `ToTokens`; вже є в графі). `syn::parse_file` не має параметра редакції; єдиний налаштовуваний вхід — текст. Прототип лежить поза репозиторієм (`/tmp/lab/syn-probe`), повний вміст — наприкінці розділу.

### Прийняття файлів (`syn.tsv` проти `oracle.tsv`)

| Група | Еталон (продукт 2024 / власна) | `syn` accept | `syn` reject |
| --- | --- | --- | --- |
| Локальна, файли (25) | accept / accept | 25 | 0 |
| Реєстрова (748) | accept / accept | 748 | 0 |
| `local-cli` (9) | 8 accept, 1 reject (`cli-late-error`) | 8 | 1 (`cli-late-error`, 3:21) |
| `synth`, продукт accept (27) | accept / accept | 24 | **3** |
| `synth`, продукт reject, власна accept (4) | reject / accept | 1 (`kw-gen-ident`) | 3 (`kw-async-ident-fn`, `kw-try-ident`, `kw-anon-trait-param`) |
| `synth`, reject / reject (16) | reject / reject | 1 (`kw-gen-ident-2024-bad`) | 15 |

Режим А (рішає `syn`): **відмови на прийнятому тексті** — 3 (мінімальні приклади нижче), **прийняття відхиленого тексту** — `fn gen() {}` у 2024 (`kw-gen-ident-2024-bad`; `gen` для `syn` звичайний ідентифікатор), у власній редакції 2021 те саме правильно. Режим Б (`rustc` попереду, `syn` після коду 0): прийняття відхиленого тексту зникає (`rustc` відхиляє `fn gen(){}` у 2024), а три відмови на прийнятому тексті **лишаються**, бо `rustc` їх приймає. Для текстів, які приймає лише власна редакція (2015: `async`/`try` як ідентифікатори, анонімні параметри трейта), `rustc` у режимі Б з редакцією крейта передасть їх, а `syn` відхилить: редакція не вибирається. Усі 773 файли корпусу (25 + 748) і 8 прийнятих `local-cli` розібрано без помилок; 426 із 426 файлів вибірки пройшли обидва кроки режиму Б.

Відкриті винятки (редакція 2024, продукт — accept; `syn` — reject; людина ще не погодила жоден): 
- **E1** `fn f() { let _ = gen { yield 1; }; }` — `syn`: 1:23 «expected identifier or integer». 
- **E2** `fn f() -> Result<(), u8> { do yeet 1u8 }` — 1:27 «expected an expression». 
- **E3** `trait T { final fn f() {} }` — 1:10 «expected one of: `fn`, `const`, …».
Усі три — нестабільний синтаксис, який приймає `parse-only`. Вплив на метрики: файл із такою конструкцією не отримує дерева, отже жодної з п'яти метрик (у режимах А і Б однаково: в Б — після успіху `rustc`). Власна редакція: `kw-async-ident-fn` (`fn async() {}`, 2015), `kw-try-ident` (`fn try() {}`, 2015) — обидва reject 1:3; `kw-anon-trait-param` (`trait T { fn f(u8); }`, 2015) — reject 1:17 «expected `:`». Прийняті `syn` нестабільні конструкції: `try`-блок, `become`, `unsafe<'a>`, `type A = impl`, `if let` у guard; `cfg-bad-expr` (`#[cfg(feature = )]`) прийнято; `const trait`/`is`-шаблон відхилено, як і в продукту.

Пошкоджені входи (позиція, діагностика). `syn::Error` дає один рядок:стовпець (стовпець у символах, з 0) і текст; повторного відновлення немає — **часткового дерева не існує** (`Result::Err` без дерева), тому «тихого» неповного дерева бути не може; позначки відновлення не потрібні. Лексичні помилки мають загальний текст «cannot parse string into token stream», але позицію вказують на конкретний токен: `bad-missing-brace` 2:7 (незакрита `{`), `bad-fn-params` 2:4 (незакрита `(`), `bad-unterminated-string` 2:17 (початок рядка), `bad-unterminated-block-comment` 2:0, `bad-stray-brace` 2:0, `bad-macro-unbalanced` 1:18 (невідповідна `}`). Синтаксичні: `bad-late-expr` 2:21 «unexpected end of input, expected an expression», `bad-if-no-cond` 1:12, `bad-toplevel-stmt` 2:0, `bad-ident-digit` 1:3, `cfg-bad-inside` 2:23 (код у вимкненому `cfg` теж розбирається, як у `rustc`), `cli-late-error` 3:21.

### Дані для метрик (`syn-probe loc|cyc|cog|dup|cov|attr|macro`; тексти проб — у коді нижче)

| Пара | Очікувано | Фактично (API / відновлено з тексту) | Власний код проби |
| --- | --- | --- | --- |
| `syn` — LOC | LF, CRLF і BOM+shebang: класи 9 рядків `shebang, comment, comment(doc), code, code, code, comment, blank, code`; літерал `"αβ⏎γ"` — рядки 5–6, 9/10 байтів | **збіг у трьох варіантах**. API: токени з `start()/end()` (рядок, стовпець у символах) і `byte_range()` (відносно підстроки без BOM і shebang: додаємо зсув 3/довжину shebang; перевірено 68..77, 72..82, 71..80). Звичайні коментарі лексер **відкидає**: відновлено скануванням проміжків між токенами (вкладені `/* /* */ */`); документаційні коментарі приходять токенами `#[doc="…"]` із діапазоном коментаря (визначаються за `//`/`/*` у тексті) | ≈ 35 (токени, позиції) + ≈ 30 (класи рядків) |
| `syn` — цикломатична | `fn f`: let-else, `?`, `if`, `&&`, `\|\|`, `else if`, 3 `match`-гілки (одна з guard), `for`, `while`, `loop`; замикання — окрема одиниця; `trait T { fn d(); fn e(){} }` і `extern { fn x(); }` — декларації без тіла | **збіг**: `ItemFn/ImplItemFn/TraitItemFn.default/ForeignItemFn`, `ExprIf` у `else_branch`, `ExprMatch.arms`, `BinOp::And/Or`, `ExprTry`, `Local.init.diverge`. У 3.x guard — `Pat::Guard` (у 2.x — `Arm.guard`): API змінився | ≈ 66 (спільний обхід із когнітивною) |
| `syn` — когнітивна | вкладеність `if`→`for`→`if`=0/0/1; `else if`/`else` на рівні `if`; послідовності `&&,&&,\|\|` = 2; `continue 'o`; замикання вкладеність +1; вкладена `fn` — нова одиниця й `fn-boundary`; прямий самовиклик `fact(..)`, `Self::fact(..)`, `self.fact(..)` | **збіг** (`nest` у подіях `if@4:1 … continue'o@4:2 closure@5:1 fn-boundary@6:1`; самовиклики трьох форм знайдено за ім'ям функції) | у тому ж обході + ≈ 10 |
| `syn` — дублювання | `use a::b;` і `fn …` токенами: `ident/punct/open/close` і літерали `str/int/float/byte/char` із текстом, рядок/стовпець початку й кінця; діапазон `use` | **збіг**: `1u8`=int, `b'c'`=byte, `'c'`=char, `1.5e3`=float, `"x\ny"`=str; `->` дає два токени `-`,`>` (є `Punct::spacing`); `'a` — `'`+ident; діапазон елемента через `to_token_stream()` (мін/макс) і `Spanned::span()` — `(2,0)..(2,75)`, `use` — `(1,0)..(1,9)`. Документаційні коментарі — токени, їх слід відфільтрувати | ≈ 10 (поверх спільних токенів) |
| `syn` — покриття | LCOV-рядків 7 (хвостовий `\n` не рахується); різних рядків початку операторів `{2,3,5}` | **збіг**: `Stmt` (без `Stmt::Item`) → перший токен через `to_token_stream`; кількість рядків із тексту | ≈ 7 |

Атрибути (`attr`): `#[test] fn a` — `attrs=[test]`; `#[cfg(test)] mod t` — `cfg (test)`, вміст розібрано (`content=true`); вкладений `fn b` бачить власний `#[test]`, але **не** успадковує `cfg(test)` — власний обхід має нести стек модулів; `#[cfg_attr(test, test)]` і `#[cfg_attr(test, cfg(test))]` приходять невиконаними сирими токенами (`cfg_attr (test , cfg (test))`), тож розпізнавання тестового коду через `cfg_attr` потребує власної розгортки; усе тіло `mod u`/`fn d` розібрано незалежно від `cfg`. Відбір тестового файла за шляхом — окреме джерело, не парсер.

Макроси (`macro`, тексти проби в коді): `macro_rules! m { ($x:expr) => { $x + 1 }; }` → `Item::Macro` з `ident=m` і 15 токенів із позиціями `(1,17)..(1,41)` (`$`, `x`, `:`, `expr` окремі токени; шаблон і підстановка не розібрані); `#[derive(Debug, Clone)]` — шлях `derive` і сирі токени (2,0); `#[tokio::main]` — шлях `tokio :: main` і позиція (4,0), а тіло `async fn main` розібране як звичайне; `vec![if true {1} else {2}, m!(3)]` — `Macro` із 15 токенами (6,17)..(6,48): `if` і виклик `m!(3)` усередині **невидимі** для обходу; `println!("{}", v.len())` — 7 токенів; макрос у сигнатурі `-> as_type! { u8 }` розібрано як `Type::Macro`. Наслідки (область — написаний файл до розгортання): LOC — рядки макросів рахуються як код за токенами, коментарі всередині виклику лексер відкидає (відновлюються з проміжків); цикломатична й когнітивна — розгалуження в аргументах макроса (`vec![if …]`, `matches!`, `assert!`) і код, що з'являється після розгортання, не враховуються (недооцінка); дублювання — токени аргументів видимі, розгортка ні, тіла `macro_rules!` порівнюються як сирі токени; покриття — оператор-макрос дає один рядок початку, рядки всередині багаторядкового виклику не дають окремих початків.

### Витрати

Розбір (в пам'яті, вибірка з частини 2: 426 файлів, 4 194 304 байти, релізна збірка, один прогрів і 5 прогонів, кожен із новим розбором; читання окремо — 14–18 мс): `syn::parse_file` — медіана **0,159 с** (мін 0,155, макс 0,161; 0,373 мс/файл), у складі `osavul --syn-probe` — 0,159 с (0,154–0,160); лексер + класи рядків (адаптер LOC) — 0,177–0,179 с. Поріг 5 с виконано з запасом ≈ 31×. Режим Б (пофайловий `rustc`, після успіху шлях іде в довгоживучий процес `syn-probe serve`; 426 процесів на прохід): медіана **3,408 с** (3,286–3,752), 8,0 мс/файл, 426 із 426 дійшли до `syn` і розібрані; для порівняння `rustc` сам — 2,791 с (частина 2), `syn` сам — 0,159 с, отже ціну режиму Б визначає `rustc` (≈ 95 %). Режим А — лише 0,159 с. Не вимірювалась пам'ять: карта джерел `proc-macro2` у потоці лише росте (не перевірено вплив на довгий запуск).

Збірка (копії `/tmp/build/base` і `/tmp/build/syn`, `cargo build --release`, `rm -rf target`, кеш реєстру теплий, по одному прогону): база — **25,2 с** (user 53,5 с), `osavul` **3 364 976 байт**; з викликом `syn` (модуль `probe` + `--syn-probe` у `main`) — **30,0 с** (user 75,2 с), **6 549 344 байти**, різниця **+3 184 368 байт (+94,6 %)** і +4,8 с (+19 %). Отримання залежностей: нічого нового — `cargo fetch` 0,35 с, усі пакети вже в кеші. `Cargo.lock` змінюється лише трьома рядками в списку залежностей `osavul` (`proc-macro2`, `quote`, `syn 3.0.10`); нових пакетів немає: `syn 3.0.10`, `proc-macro2 1.0.107`, `quote 1.0.47`, `unicode-ident 1.0.27` уже в графі як залежності процедурних макросів (`displaydoc`, …) із ширшим набором можливостей (`derive`, `fold`, `visit`, `full`, …); для бінарника вони стають залежностями цільової збірки (виявлено за збільшенням розміру, склад одиниць компіляції не порівнювався). Нова можливість `span-locations` змінює збірку `proc-macro2` для всього графа (вплив на інші макроси не досліджувався; збірка пройшла).

Супровід (crates.io API, 2026-11-30): 363 версії; **19 релізів за 12 місяців** (2025-12-30 … 2026-11-09), 3.0.0 — 2026-07-18 (після 2.0.0 — 2023-03-17, 1.0.0 — 2019-08-13), 3.0.10 — 2026-11-09; `rust-version` 1.71. Стабільність API: між `2.0.119` і `3.0.10` (обидві в `Cargo.lock`) змінився тип guard (`Arm.guard` → `Pat::Guard`), поля замикання (`or1_token` → `inputs_begin`, додано `modifiers`) — мажорний бік змін відчутний уже для обходу метрик. Нові конструкції: `let`-ланцюги, `let-else`, асинхронні замикання, `unsafe extern`, `#[unsafe(..)]`, `use<..>`, `const {}`/`&raw const`, GAT, `try`-блоки розібрано (9 проб `new-*` і 5 нестабільних приймаються); відстає на `gen`-блоках, `do yeet`, `final fn`.

Платформи. `syn`, `proc-macro2`, `quote`, `unicode-ident` — чистий Rust без `cc` і C-компілятора (`syn` і `unicode-ident` без `build.rs`; `build.rs` у `proc-macro2` і `quote` лише перевіряє версію `rustc`) — джерела: `Cargo.toml`/`build.rs` крейтів у кеші реєстру. Висновок для `x86_64-unknown-linux-gnu` — перевірено збіркою й прогонами. Для `x86_64-pc-windows-msvc` і `aarch64-apple-darwin` кросперевірку **заблоковано**: `cargo check --target …` падає з `E0463` (немає стандартної бібліотеки цілі, `rustup` відсутній у VM), нативні запуски — **не проведено**; висновок про них спирається лише на відсутність нативних залежностей.

Обсяг адаптації (написано для проби / оцінка решти, оцінка не вимірювалась): токени й позиції — 35 рядків написано; LOC — 30 написано, у продукті ще Unicode-межі в рядках, `r#"…"#`, модульні атрибути `#![…]` і узгодження зі shebang (≈ 60–80 рядків разом); цикломатична/когнітивна — обхід 66 рядків без правил нарахування, правила й обробка `cfg_attr`, тестових модулів і самовиклику методами ≈ 150–250; дублювання — 10 рядків, фільтр doc-токенів і діапазони декларацій ≈ 40; покриття — 7 рядків, ≈ 20 для інтеграції.

### Підсумок за критеріями (`syn`)

Критерій 1 (прийнятий еталоном файл розбирається; дані для п'яти метрик): дані для всіх п'яти метрик є; на корпусі файлів Осавула й реєстру (773 файли) — **виконано**; на синтетиці — **не виконано до погодження E1–E3** (нестабільний синтаксис), і власна редакція не вибирається (3 приклади 2015). Швидкодія (5 с): виконано (0,159 с). Режим А дає ще й прийняття відхиленого `fn gen(){}` у 2024; режим Б його усуває, але не усуває відмов E1–E3.

<details><summary>Cargo.toml і src/main.rs прототипу syn-probe</summary>

```toml
[package]
name = "syn-probe"
version = "0.0.0"
edition = "2024"
[dependencies]
syn = { version = "=3.0.10", default-features = false, features = ["full", "parsing", "printing", "clone-impls", "extra-traits", "visit"] }
proc-macro2 = { version = "=1.0.107", features = ["span-locations"] }
quote = "=1.0.47"
```

Команди (cwd `/tmp/lab/data`, після `lab.py build|oracle|sample`): `cargo build --release` у `/tmp/lab/syn-probe`; `syn-probe check manifest.tsv > syn.tsv` (звірка з `oracle.tsv` скриптом на Python: порівняння стовпців статусу); `syn-probe time sample.tsv`; `python3 -I bin/combo.py` (`combo.py` викликає `lab.run` для кожного файла вибірки й після accept пише шлях у `syn-probe serve`, 1 прогрів + 5 прогонів); проби — `syn-probe loc|cyc|cog|dup|cov|attr|macro`. Збірка варіанта: копія репозиторію, `mod probe;` у `src/main.rs`, `probe.rs` = `main.rs` прототипу з `fn main` → `pub fn run(a: Vec<String>)`, гілка `--syn-probe` на початку `main`, три рядки залежностей вище в `Cargo.toml`.

```rust
// syn-probe: прототип виміру (тимчасовий, поза репозиторієм).
use proc_macro2::{Delimiter, Span, TokenStream, TokenTree};
use quote::ToTokens;
use std::io::{BufRead, Write};
use std::{env, fs, hint::black_box, str::FromStr, time::Instant};
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{BinOp, Expr, ExprIf, Stmt};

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
fn classify(src: &str) -> Vec<&'static str> {
    let n = lines_of(src); let mut cls = vec!["blank"; n + 1]; let ls = line_starts(src); let (toks, off) = file_tokens(src);
    let line_of = |b: usize| ls.partition_point(|&s| s <= b); // 1-based
    let mut gaps: Vec<(usize, usize)> = vec![]; let mut prev = off; let mut code: Vec<(usize, usize)> = vec![];
    let mut skip_until = 0usize; // токени doc-коментаря (#, [, doc, =, літерал, ]) мають діапазон коментаря
    for t in &toks {
        let (sb, eb) = (byte_of(src, &ls, t.s), byte_of(src, &ls, t.e));
        if sb < skip_until { continue }
        if src[sb..].starts_with("//") || src[sb..].starts_with("/*") {
            let end = if src[sb..].starts_with("//") { src[sb..].find('\n').map_or(src.len(), |x| sb + x) } else { block_end(src, sb) };
            skip_until = end; gaps.push((prev, sb)); prev = end; code.push((usize::MAX, end)); gaps.push((sb, end)); continue;
        }
        gaps.push((prev, sb)); prev = eb.max(prev); code.push((sb, eb));
    }
    gaps.push((prev, src.len()));
    for &(a, b) in &gaps { // у проміжку лише пробіли й коментарі
        let g = &src[a.min(b)..b]; let mut i = 0; let gb = g.as_bytes();
        while i < gb.len() {
            if g[i..].starts_with("//") { let e = g[i..].find('\n').map_or(g.len(), |x| i + x); for l in line_of(a + i)..=line_of(a + e.max(i + 1) - 1) { cls[l] = "comment"; } i = e; }
            else if g[i..].starts_with("/*") { let (mut d, mut j) = (0, i); loop { if g[j..].starts_with("/*") { d += 1; j += 2 } else if g[j..].starts_with("*/") { d -= 1; j += 2; if d == 0 { break } } else { j += 1 } if j >= g.len() { break } } for l in line_of(a + i)..=line_of(a + j - 1) { cls[l] = "comment"; } i = j; }
            else { i += 1 }
        }
    }
    for &(a, b) in &code { if a == usize::MAX { continue } for l in line_of(a)..=line_of(b.max(a + 1) - 1) { cls[l] = "code"; } }
    if off > 0 && src[..off].contains("#!") && src.trim_start_matches('\u{feff}').starts_with("#!") { cls[1] = "shebang"; }
    cls[1..].to_vec()
}

fn find_lit(ts: TokenStream) -> Option<Span> { for t in ts { match t { TokenTree::Group(g) => if let Some(x) = find_lit(g.stream()) { return Some(x) }, TokenTree::Literal(l) if l.to_string().starts_with("\"αβ") => return Some(l.span()), _ => {} } } None }
fn loc_probe() {
    let base = "#!/usr/bin/env x\n// plain\n/// doc\nfn a() -> &'static str { // t\n    \"αβ\nγ\" /* b\nc */\n\n}\n";
    let want = ["shebang", "comment", "comment", "code", "code", "code", "comment", "blank", "code"];
    for (name, s) in [("LF", base.to_string()), ("CRLF", base.replace('\n', "\r\n")), ("BOM+LF", format!("\u{feff}{base}"))] {
        let got = classify(&s); let ok = got == want;
        let (toks, off) = file_tokens(&s); let ls = line_starts(&s);
        let lit = toks.iter().find(|t| t.text.starts_with("\"αβ")).unwrap();
        let (b0, b1) = (byte_of(&s, &ls, lit.s), byte_of(&s, &ls, lit.e));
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
struct Unit { name: String, kind: &'static str, line: usize, ev: Vec<(P, String)>, fname: String }
struct Ev { units: Vec<Unit>, stack: Vec<usize>, nest: usize, macros: Vec<String> }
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
fn logic<'a>(e: &'a Expr, ops: &mut Vec<(&'static str, Span)>, leaves: &mut Vec<&'a Expr>) {
    if let Expr::Binary(b) = e { let k = match b.op { BinOp::And(_) => "and", BinOp::Or(_) => "or", _ => { leaves.push(e); return } };
        logic(&b.left, ops, leaves); ops.push((k, b.op.span())); logic(&b.right, ops, leaves); } else { leaves.push(e) }
}
fn call_form(e: &Expr, me: &str) -> Option<&'static str> {
    match e { Expr::Path(p) if p.qself.is_none() => { let s: Vec<_> = p.path.segments.iter().map(|x| x.ident.to_string()).collect();
        if s.len() == 1 && s[0] == me { Some("path") } else if s.len() == 2 && s[0] == "Self" && s[1] == me { Some("Self::path") } else { None } } _ => None }
}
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
fn run_ev(src: &str) -> Ev { let f = syn::parse_file(src).unwrap(); let mut v = Ev { units: vec![], stack: vec![], nest: 0, macros: vec![] }; v.visit_file(&f); v }
fn show_ev(src: &str, tag: &str) {
    let v = run_ev(src);
    for u in &v.units { let mut e = u.ev.clone(); e.sort_by_key(|x| x.0); println!("{tag} {}:{}@{}: {}", u.kind, u.name, u.line, e.iter().map(|x| x.1.as_str()).collect::<Vec<_>>().join(" ")); }
}
const CYC: &str = "fn f(x: Option<u8>) -> Result<u8, ()> {\n    let Some(a) = x else { return Err(()) };\n    let v = g()?;\n    let c = |y: bool| if y { 1 } else { 2 };\n    if a > 1 && v < 2 || a == 0 { 1 } else if a == 3 { 2 } else { 3 };\n    match v { 1 | 2 if a > 0 => {} 3 => {} _ => {} }\n    for _ in 0..a { while false { loop { break; } } }\n    Ok(c(true))\n}\ntrait T { fn d(&self); fn e(&self) { } }\nextern \"C\" { fn x(); }\nfn g() -> Result<u8, ()> { Ok(1) }\n";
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
fn cov_probe() {
    let src = "fn f(a: u8) -> u8 {\n    let x = a; let y = x;\n    let z = x\n        + y;\n    z\n}\n// tail\n";
    struct S(std::collections::BTreeSet<usize>); impl<'a> Visit<'a> for S { fn visit_stmt(&mut self, s: &'a Stmt) { if !matches!(s, Stmt::Item(_)) { let mut v = vec![]; flat(s.to_token_stream(), &mut v); self.0.insert(v[0].s.0); } visit::visit_stmt(self, s) } }
    let mut s = S(Default::default()); s.visit_file(&syn::parse_file(src).unwrap());
    println!("COV фізичних рядків (LCOV)={} різних рядків початку операторів={:?}", lines_of(src), s.0);
}
// ==== атрибути й макроси
fn attr_probe() {
    let src = "#[test]\nfn a() {}\n#[cfg(test)]\nmod t { #[test] fn b() {} mod n { #[cfg_attr(test, test)] fn c() {} } }\n#[cfg_attr(test, cfg(test))]\nmod u { fn d() {} }\n";
    struct A(Vec<String>); impl A { fn at(&self, a: &[syn::Attribute]) -> String { a.iter().map(|a| a.meta.to_token_stream().to_string()).collect::<Vec<_>>().join(" | ") } }
    impl<'a> Visit<'a> for A {
        fn visit_item_fn(&mut self, f: &'a syn::ItemFn) { let s = format!("fn {} @{} attrs=[{}] body-parsed=true", f.sig.ident, f.sig.fn_token.span.start().line, self.at(&f.attrs)); self.0.push(s) }
        fn visit_item_mod(&mut self, m: &'a syn::ItemMod) { let s = format!("mod {} @{} attrs=[{}] content={}", m.ident, m.mod_token.span.start().line, self.at(&m.attrs), m.content.is_some()); self.0.push(s); visit::visit_item_mod(self, m) }
    }
    let mut a = A(vec![]); a.visit_file(&syn::parse_file(src).unwrap()); for l in a.0 { println!("ATTR {l}") }
}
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
fn serve() { let (si, mut so) = (std::io::stdin(), std::io::stdout());
    for l in si.lock().lines() { let l = l.unwrap(); let ok = fs::read_to_string(&l).map(|s| syn::parse_file(&s).is_ok()).unwrap_or(false); writeln!(so, "{}", if ok { "ok" } else { "err" }).unwrap(); so.flush().unwrap(); } }
fn main() {
    let a: Vec<String> = env::args().collect();
    match a.get(1).map(String::as_str) {
        Some("check") => check(&a[2]), Some("time") => timing(&a[2]), Some("serve") => serve(),
        Some("loc") => loc_probe(),
        Some("cyc") => show_ev(CYC, "CYC"), Some("cog") => show_ev(COG, "COG"),
        Some("dup") => dup_probe(), Some("cov") => cov_probe(), Some("attr") => attr_probe(), Some("macro") => { macro_probe(); type_macro_probe() }
        _ => eprintln!("usage"),
    }
}
```

</details>
