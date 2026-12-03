# Вимір: один варіант Осавула в переглядачі Stryker

2026-12-03 | Перевірити експорт одного варіанта Осавула в переглядачі Stryker | статус: запропоновано | —.

Предмет — передавання **одного наявного факту** в готовий переглядач: заміна `==` → `!=` на рядку 146 `src/lcov.rs` (варіант `parse-brda-fields3-ne`), яку виявив лише `lcov::tests::da_accepts_checksum_and_brda_dash`. Формат звіту — Stryker mutation-testing-report. Контракт v1, CLI й залежності пакета не змінено; мутації повторно не запускали; свого переглядача немає. Експортер для довільних варіантів не будувався: як передавати джерело й координати такого варіанта, лишається відкритим питанням.

Посилання: [еталонний звіт](2026-12-03-osavul-stryker-report.json), [розширений вхід Осавула](2026-12-03-osavul-vs-testiq-lcov-extended.json), [матриця й ручний розрахунок у вимірі №35](2026-12-03-osavul-vs-testiq-lcov.md#4-осавул-матриця-ручний-розрахунок-і-читання).

## Умови

- Дата 2026-12-03, Linux x86_64 (ядро 7.0.0-44-generic); те саме середовище, де виконано всі команди нижче.
- Ревізія з виміру №35: `8500ddf9761834882d5d17ffd0f2fb90841cdcb6` (це `base_revision` входу). У знімку немає об'єкта коміту, тому оригінал підтверджено за Git blob: `git hash-object src/lcov.rs` → `3cdd7dcb9202b56278b85d13d52be2d233c8f05b` (22 785 байтів). Рядок 146 і diff №35 підтверджують оператор.
- Інструменти: rustc/cargo 1.100.0 (`rust-toolchain.toml`), jq 1.7, Node.js v24.21.0, `mutation-testing-report-schema` 3.9.0 (npm), `ajv` 8.20.0 (Draft-07), `mutation-testing-elements` 3.9.0 (npm), Playwright 1.65.2 з Chrome Headless Shell 159.0.8154.6.
- Версія формату звіту — `schemaVersion` = `"2"`; це не версія npm-пакета схеми (`3.9.0`).

## Факт Осавула

Факт вибрано з виходу `osavul test-evidence` за `scope.base_revision` і `scope.variant`. Зі самого факту (не з довжини `killedBy`) взято `sole = yes` і `gap = no`. Код 0 CLI засвідчує лише прийняття входу; повноту доводять чотири клітинки матриці (розділ 4 виміру №35), які рецепт звіряє з `validation.present`:

| Тест | Оригінал | Варіант |
|---|---|---|
| `lcov::tests::blocks_close_at_end_of_record_next_sf_and_report_end` | `pass` | `pass` |
| `lcov::tests::da_accepts_checksum_and_brda_dash` | `pass` | `fail` |

`detected_by` = лише другий тест, `detections` = 1, `undetermined` порожній; у `validation.missing` і `validation.incomparable` немає записів ролі `test`, єдиний пропуск — необов'язковий `witness` (так само в `not_measured`). `unknown` не перетворюється на `Survived`; рекомендацій щодо тестів не робиться.

## Походження полів

| Поле | Значення | Походження |
|---|---|---|
| `schemaVersion` | `"2"` | вибрана версія формату з діапазону офіційної схеми 3.9.0 |
| `thresholds.high`, `thresholds.low` | `80`, `60` | типові пороги таблиці метрик Elements 3.9.0; визначають лише колір оцінки, рекомендацій із них не виводять |
| `files` → ключ | `src/lcov.rs` | відносний шлях оригіналу з diff №35 |
| `language` | `rust` | мова файла й граматика переглядача |
| `source` | повний текст файла | байти `src/lcov.rs` (blob вище), прочитані `jq --rawfile` з усіма кінцями рядків |
| `mutants[].id` | `parse-brda-fields3-ne` | `scope.variant` факту; збігається з `variants[].id` входу (перевіряє рецепт) |
| `mutants[].mutatorName` | `EqualityOperator` | ручна класифікація заміни оператора рівності за прикладом категорії в офіційній схемі |
| `mutants[].location` | початок 146:30, кінець 146:32 | нумерація від одиниці, кінець виключено; початок збігається з `src/lcov.rs:146:30` в ідентифікаторі cargo-mutants (`docs/runbooks/rust-test-evidence.md`); зріз оригіналу — рівно `==` (перевіряє рецепт) |
| `mutants[].replacement` | `!=` | diff єдиної заміни у вимірі №35 |
| `mutants[].status` | `Killed` | підтверджене виявлення: `pass` → `fail` другого тесту |
| `mutants[].killedBy` | `["lcov::tests::da_accepts_checksum_and_brda_dash"]` | копія `detected_by` факту |
| `testFiles` → ключ | `src/lcov.rs` | файл із тестовим модулем |
| `testFiles[].tests[].id`, `.name` | `lcov::tests::da_accepts_checksum_and_brda_dash` | повний ідентифікатор детектора з факту; Elements показує це ім'я в панелі `Killed by`. Склад усіх спостережень — у розширеному вході |

JSON містить лише ці поля; `config`, `projectRoot` та шлях до входу не додавалися (посилання на вхід зберігає цей вимір).

## Відтворення

Команди виконуються з кореня проєкту (потрібні `git`, `cargo`, `jq` 1.7). `build_report` читає вхід чинним CLI, зупиняється з помилкою `jq` за будь-якої розбіжності ідентичності, матриці, детектора чи пропусків і не пише звіту. Ключі впорядковує `jq -S`; вихід — UTF-8 з одним завершальним LF.

```bash
set -euo pipefail
REV=8500ddf9761834882d5d17ffd0f2fb90841cdcb6
VARIANT=parse-brda-fields3-ne
INPUT=docs/measurements/2026-12-03-osavul-vs-testiq-lcov-extended.json
T1='lcov::tests::blocks_close_at_end_of_record_next_sf_and_report_end'
T2='lcov::tests::da_accepts_checksum_and_brda_dash'

# 1. Оригінал: blob і зріз [30, 32) рядка 146.
test "$(git hash-object src/lcov.rs)" = 3cdd7dcb9202b56278b85d13d52be2d233c8f05b
test "$(sed -n 146p src/lcov.rs | LC_ALL=C cut -c30-31)" = '=='

# 2–3. Факт Осавула → звірка → звіт (інакше jq завершується з помилкою).
build_report() {
  cargo run --offline --quiet --bin osavul -- test-evidence "$INPUT" |
    jq -S --rawfile source src/lcov.rs --slurpfile input "$INPUT" \
      --arg rev "$REV" --arg variant "$VARIANT" --arg t1 "$T1" --arg t2 "$T2" '
      def need(c; m): if c then . else error("перевірка не пройшла: " + m) end;
      ([.facts[] | select(.scope.base_revision == $rev and .scope.variant == $variant)]) as $m
      | ($m | length == 1) as $one
      | (null | need($one; "один факт для ревізії й варіанта")) as $_
      | $m[0]
      | need(.scope.tests == [$t1, $t2]; "scope.tests")
      | need($input[0].base_revision == $rev and ([$input[0].variants[].id] | index($variant) != null); "ідентичність входу")
      | need([.validation.present[] | select(.role == "test") | [.id, .side, .outcome]] | sort
          == ([[$t1,"original","pass"],[$t1,"variant","pass"],[$t2,"original","pass"],[$t2,"variant","fail"]] | sort);
          "чотири спостереження тестів")
      | need(.detected_by == [$t2] and .detections == 1 and .undetermined == []; "детектор")
      | need(.sole == "yes" and .gap == "no"; "sole і gap з факту")
      | need([.validation.missing[], .validation.incomparable[] | select(.role == "test")] == []; "немає пропусків тестів")
      | need([.validation.missing[].role] == ["witness"] and .not_measured == ["witness"]; "єдиний пропуск — witness")
      | {
          schemaVersion: "2",
          thresholds: {high: 80, low: 60},
          files: {"src/lcov.rs": {
            language: "rust",
            source: $source,
            mutants: [{
              id: .scope.variant,
              mutatorName: "EqualityOperator",
              location: {start: {line: 146, column: 30}, end: {line: 146, column: 32}},
              replacement: "!=",
              status: "Killed",
              killedBy: .detected_by
            }]
          }},
          testFiles: {"src/lcov.rs": {tests: [{id: .detected_by[0], name: .detected_by[0]}]}}
        }'
}
```

Двічі незалежно, у різні тимчасові файли, і порівняння:

```bash
build_report > /tmp/stryker-1.json
build_report > /tmp/stryker-2.json
cmp /tmp/stryker-1.json /tmp/stryker-2.json
cmp /tmp/stryker-1.json docs/measurements/2026-12-03-osavul-stryker-report.json
cmp /tmp/stryker-2.json docs/measurements/2026-12-03-osavul-stryker-report.json
# декодований source — побайтово оригінал
jq -j '.files["src/lcov.rs"].source' docs/measurements/2026-12-03-osavul-stryker-report.json | cmp - src/lcov.rs
```

Результат (2026-12-03, обидва формування з нуля через `cargo run` + `jq`): коди 0; `cmp` обох тимчасових файлів між собою, кожного зі збереженим еталоном і декодованого `source` з `src/lcov.rs` — без розбіжностей (код 0). Розмір звіту — 24 588 байтів, завершальний байт — LF. Негативна перевірка рецепта: у копії входу з `outcome = fail` для першого тесту на стороні `original` `jq` завершується з помилкою «перевірка не пройшла: чотири спостереження тестів», звіт не формується.

## Перевірка за офіційною схемою

Схему взято з npm-пакета: `npm install mutation-testing-report-schema@3.9.0 ajv@8` у порожньому тимчасовому каталозі (файл `node_modules/mutation-testing-report-schema/dist/src/mutation-testing-report-schema.json`, `$schema` = Draft-07). Валідатор — `ajv` 8.20.0 (за замовчуванням Draft-07); `validateFormats: false`, бо `ajv` без `ajv-formats` не знає формату `uri` поля `framework.branding.homepageUrl`, якого в еталоні немає.

```js
// validate.mjs
import Ajv from 'ajv';
import { readFileSync } from 'node:fs';
const [schemaPath, reportPath] = process.argv.slice(2);
const ajv = new Ajv({ strict: false, allErrors: true, validateFormats: false });
const validate = ajv.compile(JSON.parse(readFileSync(schemaPath, 'utf8')));
const ok = validate(JSON.parse(readFileSync(reportPath, 'utf8')));
console.log(ok ? 'valid' : 'invalid');
if (!ok) console.log(JSON.stringify(validate.errors, null, 2));
process.exit(ok ? 0 : 1);
```

```bash
# З кореня проєкту: абсолютний шлях до еталона зберігаємо до переходу в тимчасовий каталог.
REPORT="$PWD/docs/measurements/2026-12-03-osavul-stryker-report.json"
WORK="$(mktemp -d)"
cd "$WORK"
npm install mutation-testing-report-schema@3.9.0 ajv@8
# збережіть validate.mjs з наведеного вище блоку в $WORK
node validate.mjs node_modules/mutation-testing-report-schema/dist/src/mutation-testing-report-schema.json "$REPORT"
```

Вивід: `valid`, код завершення 0. `schemaVersion` у звіті — `"2"`. Звіт зі зіпсованим `schemaVersion` (`"x"`) ця ж команда відхиляє (`invalid`, код 1).

## Відкриття в Elements 3.9.0

Спосіб: `npm install mutation-testing-elements@3.9.0 playwright`, `npx playwright install chromium` (Chrome Headless Shell 159.0.8154.6). Тимчасовий каталог містить `mutation-test-elements.js` з `node_modules/mutation-testing-elements/dist/`, копію збереженого `report.json` (побайтово збігається з еталоном) і сторінку, яку віддає `python3 -m http.server 8765 --bind 127.0.0.1`:

```html
<!doctype html><meta charset="utf-8">
<script src="mutation-test-elements.js"></script>
<mutation-test-report-app id="app"></mutation-test-report-app>
<script>fetch('report.json').then(r => r.json()).then(j => { document.getElementById('app').report = j; });</script>
```

Сценарій Playwright (`node view.mjs`, `PLAYWRIGHT_BROWSERS_PATH` вказує на каталог із браузером):

```js
import { chromium } from 'playwright';
const b = await chromium.launch();
console.log('browser', b.version());
const p = await b.newPage({ viewport: { width: 1400, height: 1000 } });
await p.goto('http://127.0.0.1:8765/index.html#mutant/lcov.rs'); // Elements ховає спільний префікс `src/`
await p.waitForTimeout(3500);
// Фільтр `Killed` вимкнений за замовчуванням: вмикаємо його.
await p.evaluate(() => {
  const all = []; const walk = n => n.querySelectorAll('*').forEach(e => { all.push(e); e.shadowRoot && walk(e.shadowRoot); }); walk(document);
  all.find(e => e.tagName === 'MTE-STATE-FILTER').shadowRoot.querySelector('input').click();
});
await p.waitForTimeout(1000);
const row = p.locator('tr.line', { has: p.locator('span.mutant', { hasText: '==' }) });
console.log('виділено:', JSON.stringify(await row.locator('span.mutant').first().textContent()));
console.log('номер рядка:', await p.locator('tr.line').evaluateAll(t => t.findIndex(x => x.querySelector('span.mutant')) + 1));
await row.locator('span.mutant', { hasText: '==' }).click();
await p.waitForTimeout(1500);
console.log('діф:', await p.locator('tr.diff-old, tr.diff-new').evaluateAll(t => t.map(x => x.className + ' | ' + x.textContent.replace(/\s+/g, ' ').trim() + ' | focus=' + [...x.querySelectorAll('.diff-focus')].map(f => f.textContent))));
console.log('панель:', await p.evaluate(() => {
  const all = []; const walk = n => n.querySelectorAll('*').forEach(e => { all.push(e); e.shadowRoot && walk(e.shadowRoot); }); walk(document);
  const out = []; const rec = n => { if (n.nodeType === 3 && n.textContent.trim()) out.push(n.textContent.trim()); n.childNodes.forEach(rec); n.shadowRoot && rec(n.shadowRoot); };
  const d = all.find(e => e.tagName === 'MTE-DRAWER-MUTANT'); rec(d); return d.getAttribute('mode') + ': ' + out.join(' | ');
}));
await b.close();
```

Фактичний вивід (браузер 159.0.8154.6):

```text
виділено: "=="
номер рядка: 146
діф: [ 'line diff-old | let count = if fields[3] == b"-" { EqualityOperator Killed | focus=',
       'diff-new | let count = if fields[3] != b"-" { | focus=!' ]
панель: half: ✅ | EqualityOperator | Killed | ( | 146 | : | 30 | ) | 🎯 | Killed by: | lcov::tests::da_accepts_checksum_and_brda_dash | 🎯 | lcov::tests::da_accepts_checksum_and_brda_dash | 🔼 | More
```

Спостереження: файл відкрився; на рядку 146 елемент `span.mutant.Killed` із заголовком `EqualityOperator Killed` обгортає рівно `==` (початок у стовпці 30, панель показує `146:30`); у розгорнутій різниці стара версія `… == b"-" …`, нова `… != b"-" …` (Elements підсвічує в новому рядку лише змінений `!`); статус `Killed`; у `Killed by` — повний ідентифікатор `lcov::tests::da_accepts_checksum_and_brda_dash`, що збігається з `killedBy` збереженого JSON. Звірка з розділом 4 виміру №35: це другий тест — рядок «`T2` / варіант / `fail`» (оригінал `pass`); перший тест (`pass` на обох сторонах) у `Killed by` відсутній. Ширші спостереження (чотири клітинки) переглядач не показує — вони лишаються в розширеному вході. Особливості Elements 3.9.0: у шляху єдиного файла прибрано спільний префікс (маршрут `#mutant/lcov.rs`, у навігації `lcov.rs`), фільтр `Killed` вимкнений за замовчуванням. Огляд виконано вручну-скриптом у headless-браузері, знімок екрана не зберігався.

## Штатні перевірки на дереві з `==`

Виконано в тимчасовій копії дерева (оригінальний `src/lcov.rs`, blob перевірено), окремо від перевірок схеми й переглядача; залежності cargo завантажено заздалегідь, команди — `--offline`.

| Ціль ADR-0003 | Команди | Результат і вид перевірки |
|---|---|---|
| `x86_64-unknown-linux-gnu` | `cargo fmt --check`; `cargo clippy --offline --all-targets -- -D warnings`; `cargo test --offline` | нативне виконання на Linux x86_64: fmt, Clippy — код 0; тести — 275 passed (`src/main.rs`) і 117 passed (`tests/cli.rs`), 0 failed |
| `x86_64-pc-windows-msvc` | `cargo clippy --offline --all-targets --target x86_64-pc-windows-msvc -- -D warnings` | не виконано: помилка E0463 (немає `core` для цілі) — у середовищі встановлено лише `rust-std` для Linux, `rustup` недоступний, тому кросперевірка компіляції з лінтами неможлива; тести на Windows не запускалися |
| `aarch64-apple-darwin` | `cargo clippy --offline --all-targets --target aarch64-apple-darwin -- -D warnings` | не виконано: та сама межа (немає `rust-std` цілі); тести на macOS Apple Silicon не запускалися |

Висновків про Windows і macOS цей вимір не робить: нативного виконання там не було, а кросперевірка недоступна. Факти тестів у звіті належать до двох тестів, одного варіанта, однієї ревізії та платформи збору №35 (Linux x86_64).
