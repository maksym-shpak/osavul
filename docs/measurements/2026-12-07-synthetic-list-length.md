# Повний збір на синтетичній TypeScript-фікстурі

Позначка: **синтетичний проєкт**. Фікстура — два файли в [`tests/fixtures/synthetic-list-length/`](../../tests/fixtures/synthetic-list-length/); процедура — [runbook, розділ «Синтетична фікстура»](../runbooks/ts-test-evidence.md).

Рядок постановки (не результат приймання):

2026-12-07 | Підтвердити внесок одного тесту повним збором на синтетичній TypeScript-фікстурі | статус: запропоновано | —

## Умови

| Параметр | Значення |
|---|---|
| ОС / архітектура | Ubuntu 24.04.5 LTS, `linux` / `x64` (x86_64) |
| Node | 24.21.0 (нативне стирання типів TypeScript) |
| Читач | `osavul 0.1.0`, SHA-256 бінарника `cc5a27facca2892f39fd419fd169196e933c23c92eb7b9266207f72613650199` (`cargo build --locked`, debug) |
| Хеш входів фікстури | `sha256:7f8da15252bc429f2bec3bf79cede4aef571489564f55e5a411e690ff989fd3b` (`list-length.test.ts` `5d25fc39…65543`, `list-length.ts` `3902d0ee…552cc`) |
| Варіант | `list-length.ts:2:34: replace null with 0` (рядок 2, стовпці 34–38, кінець виключено) |

Команда збору (із кореня Осавула, `OSAVUL` — абсолютний шлях до бінарника, `OUT` — новий шлях; `OSAVUL_SHA` не задано):

```sh
node scripts/collect-result-counts.mjs --synthetic --osavul "$OSAVUL" --out "$OUT"
```

## Результат

Виконано два збори в різні нові `OUT`; обидва завершилися з кодом 0 і дали однакову матрицю.

| Клітинка | Оригінал | Варіант |
|---|---|---|
| T1 `list-length.test.ts > listLength: список [1, 2, 3] дає 3` | `pass` | `pass` |
| T2 `list-length.test.ts > listLength: виклик без списку дає null` | `pass` | `fail` (`actual: "0"`, `expected: "null"`) |

Звірено за стороною й ID між `run.json`, `artifact.json` і `validation.present`: чотири записи збігаються; `skipped: []`. У факті: `criteria.detection` — `pass_on_original_and_fail_on_variant`, `detected_by` лише T2, `detections` — `1`, `sole` — `"yes"`, `incomparable` і `undetermined` порожні, у `validation.missing` лише `witness` варіанта, `not_measured` містить `witness`.

Повторне читання першого збору: `osavul test-evidence "$OUT/artifact.json" > "$OUT/reread.json"` — код 0, `cmp "$OUT/report.json" "$OUT/reread.json"` — код 0.

## Час повтору

Стінний час повтору з `run.json`: **439 мс** (перший збір — 458 мс). Відлік: перевірка входів, копії, заміна, чотири запуски, запис артефакту, перше читання й запис `report.json`. Поза відліком: підготовка середовища й завантаження залежностей Cargo, `cargo build --locked` (≈25 с разом із завантаженням і компіляцією залежностей), повторне читання для `cmp`.

## Файли повтору

Побайтові копії виходів другого збору:

- [`artifact.json`](2026-12-07-synthetic-list-length/artifact.json)
- [`report.json`](2026-12-07-synthetic-list-length/report.json)
- [`run.json`](2026-12-07-synthetic-list-length/run.json)

Шляхи в `run.json` (`/tmp/o/...`) — тимчасова копія репозиторію, з якої виконано збір.

## Тестовий набір

`OSAVUL="$OSAVUL" node --test tests/collect-result-counts.test.mjs`: 24 тести, 24 пройшли, 0 впали, 0 пропущено.

## Межі висновку

Висновок про внесок T2 стосується лише зазначеного хеша фікстури, двох іменованих тестів, однієї заміни та середовища цього запуску. Повтор у свіжому каталозі перевіряє відтворюваність збору, `cmp` — побайтову відтворюваність читання того самого артефакту.
