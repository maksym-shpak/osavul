# Як агент посилює T2 після звіту Осавула

Позначка: **синтетичний проєкт**. Фікстура — [`tests/fixtures/synthetic-list-length/`](../../tests/fixtures/synthetic-list-length/); процедура — [runbook, розділ «Синтетична фікстура»](../runbooks/ts-test-evidence.md). Попередній вимір, де T2 уже містив точну перевірку `null`, — [2026-12-07](2026-12-07-synthetic-list-length.md).

Рядок постановки (не результат приймання):

2026-12-08 | Показати, як агент посилює тест після звіту Осавула | статус: запропоновано | —

## Умови

| Параметр | Значення |
|---|---|
| Дата виконання | 2026-12-07 (за годинником середовища; дата в назві — з рядка постановки) |
| ОС / архітектура | Ubuntu 24.04.5 LTS, `linux` / `x64` (x86_64) |
| Node | 24.21.0 (нативне стирання типів TypeScript), той самий в обох зборах |
| Читач | `osavul 0.1.0`, SHA-256 бінарника `cc5a27facca2892f39fd419fd169196e933c23c92eb7b9266207f72613650199` (`cargo build --locked`, debug) |
| Збирач | Git-ревізія невідома: тимчасова копія без каталогу `.git`. SHA-256 фактично запущеного `scripts/collect-result-counts.mjs`: `a223b67b99026175a385a9014ade7e68a216fb64ec53b02ec6dfd17bc3814a4b`. Поле `target_sha` у `run.json` ідентифікує фікстуру, а не збирач |
| Варіант | `list-length.ts:2:34: replace null with 0` (рядок 2, стовпці 34–38, кінець виключено) |
| Модуль `list-length.ts` | SHA-256 `3902d0ee39ea4bfef8e0c3b2f81ece515f49fd2004b3d1b1f6dd59462b4552cc` в обох зборах |

## Відтворення

Копія дерева, читач, обидва входи й два різні `OUT` (збір і тести офлайн):

```sh
SOURCE=/шлях/до/osavul                           # корінь знімка
COPY=$(mktemp -d)
cp -a "$SOURCE/." "$COPY/" && cd "$COPY" || exit 1   # копія без .git
cargo build --locked
export OSAVUL=$(pwd)/target/debug/osavul          # абсолютний шлях
T=tests/fixtures/synthetic-list-length/list-length.test.ts
cp "$T" "$(mktemp -d)/standard.test.ts"           # еталонні байти
sha256sum "$T"                                    # 5d25fc39…65543

# Вхід 1: слабкий T2
sed -i 's|assert.strictEqual(listLength(), null);|assert.doesNotThrow(() => listLength());|' "$T"
sha256sum "$T"                                    # a38311da…35249
OUT=$(mktemp -d)/before
node scripts/collect-result-counts.mjs --synthetic --osavul "$OSAVUL" --out "$OUT"
"$OSAVUL" test-evidence "$OUT/artifact.json" > "$OUT/reread.json"; echo $?
cmp "$OUT/report.json" "$OUT/reread.json"; echo $?

# Вхід 2: точна правка T2 (рішення агента нижче)
sed -i 's|assert.doesNotThrow(() => listLength());|assert.strictEqual(listLength(), null);|' "$T"
sha256sum "$T"                                    # 5d25fc39…65543, байти штатного файла
OUT=$(mktemp -d)/after
node scripts/collect-result-counts.mjs --synthetic --osavul "$OSAVUL" --out "$OUT"
"$OSAVUL" test-evidence "$OUT/artifact.json" > "$OUT/reread.json"; echo $?
cmp "$OUT/report.json" "$OUT/reread.json"; echo $?
```

Скрипт читає фікстуру відносно власного розташування, тому обидва збори запущено з кореня однієї копії.

## Точна правка

Файл `tests/fixtures/synthetic-list-length/list-length.test.ts`, рядок 10, тіло T2. Єдина різниця між входами (`diff` слабкий → штатний):

```diff
-  assert.doesNotThrow(() => listLength());
+  assert.strictEqual(listLength(), null);
```

| Версія | SHA-256 `list-length.test.ts` | `fixture.content_hash` |
|---|---|---|
| До (слабкий T2) | `a38311daa25adae2d023519561d89a3e3e51af34e17d902f2cac552021f35249` | `sha256:12126695f8d948c2d5d316caa414e2458b56aab57283f762d067d0b5b11c15ab` |
| Після (штатний) | `5d25fc39b4b4a5b3bd2299e72451d6f1a247e45851578f1d3b278c8ff9b65543` | `sha256:7f8da15252bc429f2bec3bf79cede4aef571489564f55e5a411e690ff989fd3b` |

Друга версія побайтово збігається зі штатним файлом (`cmp` — код 0). Зворотна правка — той самий `sed` у зворотний бік.

## Матриця

Звірено за стороною й повним ID між іменованою подією та `admitted` у `run.json`, `artifact.json` і `facts[0].validation.present`; в усіх вісьмох спостереженнях три джерела збігаються.

| Тест | До, оригінал | До, варіант | Після, оригінал | Після, варіант |
|---|---|---|---|---|
| T1 `list-length.test.ts > listLength: список [1, 2, 3] дає 3` | `pass` | `pass` | `pass` | `pass` |
| T2 `list-length.test.ts > listLength: виклик без списку дає null` | `pass` | `pass` | `pass` | `fail` |

В обох зборах `run.json.skipped`, `validation.incomparable` та `undetermined` порожні; у `validation.missing` лише `witness`. Перший звіт: `detected_by` порожній, `detections` — `0`, `sole` — `"no"`, `gap` і `non_equivalence` — `unknown`. Другий звіт: `detected_by` лише T2, `detections` — `1`, `sole` — `"yes"`; `gap` — `no`, `non_equivalence` — `confirmed` (T2 є детектором набору).

У журналі другого збору подія `test:fail` T2 на стороні `variant` має `assertion.actual` = `"0"` і `assertion.expected` = `"null"`.

## Рішення агента

Прочитано [`before/report.json`](2026-12-08-agent-strengthens-t2/before/report.json): усі чотири клітинки `pass`, `detected_by` порожній, `detections` — `0`, тож набір підміну `null` → `0` не помітив. У `list-length.ts` (рядок 2) контракт: без списку функція повертає `null`. Слабкий T2 лише перевіряв, що обидва виклики — з `null` і з `0` — завершилися без винятку, тому не розрізняв значень. Тест мав перевіряти саме значення `null`, а не відсутність винятку. Рішення: замінити тільки твердження T2 на `assert.strictEqual(listLength(), null)` і повторити повний збір. Внесок правки підтверджує другий збір (єдиний детектор T2), а не саме рішення.

## Контроль входів

Між зборами збігаються: повні ID обох тестів, байти T1 (різниця лише в рядку 10), SHA-256 модуля, ID варіанта, весь `variant_edit` і `reader_identity` (версія й SHA-256). Змінилися SHA-256 тестового файла та `fixture.content_hash`. У кожному зборі `fixture.content_hash` дорівнює `artifact.json.base_revision` і `facts[0].scope.base_revision`.

## Повторне читання

| Збір | `test-evidence` (код) | `cmp report.json reread.json` (код) |
|---|---|---|
| До | 0 | 0 |
| Після | 0 | 0 |

## Час

Стінний час за `run.json` (`duration.value`): збір до — **461 мс**, збір після — **488 мс**. Відлік: перевірка входів, підготовка копій оригіналу й варіанта, підміна, чотири запуски тестів, запис артефакту та перше читання до запису `report.json` включно. Поза відліком: підготовка середовища й залежностей, `cargo build --locked`, підготовка двох тестових входів, повторне читання й `cmp`.

## Файли виходів

Побайтові копії з відповідних `OUT`:

- до: [`artifact.json`](2026-12-08-agent-strengthens-t2/before/artifact.json), [`report.json`](2026-12-08-agent-strengthens-t2/before/report.json), [`run.json`](2026-12-08-agent-strengthens-t2/before/run.json);
- після: [`artifact.json`](2026-12-08-agent-strengthens-t2/after/artifact.json), [`report.json`](2026-12-08-agent-strengthens-t2/after/report.json), [`run.json`](2026-12-08-agent-strengthens-t2/after/run.json).

Шляхи в `run.json` (`/tmp/o/...`) — тимчасова копія, з якої виконано збір.

## Тестовий набір

На відновленій штатній фікстурі `OSAVUL="$OSAVUL" node --test tests/collect-result-counts.test.mjs`: 24 тести, 24 пройшли, 0 впали, 0 пропущено.

## Межі висновку

Висновок стосується двох іменованих тестів, однієї підміни `null` → `0`, зазначених хешів входів і середовища цього запуску. Він показує внесок саме цієї правки T2 в цих двох зборах.
