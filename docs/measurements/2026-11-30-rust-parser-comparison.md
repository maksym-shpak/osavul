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
