# Вимір: внесок одного доданого тесту

2026-12-03 | Виміряти внесок одного тесту на підтвердженій ревізії Осавула | статус: запропоновано | —.

Стан: **синтетичний контроль**. Підтвердження реального виміру №33 на конкретному SHA лишається **відкритим**.

## Походження ревізії

Первинний вимір №33 містить у [розділі «Артефакт»](2026-12-03-rust-test-evidence.md#артефакт) заглушку:

```text
"base_revision": "unknown-sha-not-established",
```

Ланцюг `base.commit` і `base.treeSha256` у записі спроби №33 → рівний `treeSha256` у `vm-base.json` → копії A і B → застосування патча до B → журнали nextest не перевірено: у знімку виконання немає запису спроби №33, `vm-base.json`, журналів nextest і `.git` (каталог `fetched` порожній). Повного SHA не встановлено, жодну ланку не підтверджено. Тож чотири рядки нижче — **історичні спостереження №33**, а не підтверджений вимір на SHA.

## Історичні умови №33

- Дата прогону: 2026-12-03; Ubuntu 24.04.5 LTS, x86_64.
- rustc 1.100.0 (0ef1bc386 2026-11-09), cargo 1.100.0 (3acc79c0c 2026-11-05), cargo-mutants 27.1.0, cargo-nextest 0.9.152 (26ebeda79 2026-11-13).
- Варіант: `src/lcov.rs:146:30: replace == with != in parse_brda`. Копія A містила `fields[3] == b"-"`, у копії B патч замінив порівняння на `fields[3] != b"-"`.
- Відбір для кожної клітинки: `cargo nextest run --retries 0 --no-fail-fast -E 'binary(osavul) & test(=<ім'я>)'`.

| Набір | Сторона №33 | Завершений рядок nextest (історичний результат №33) |
|---|---|---|
| База | Оригінал, копія A | `PASS [0.003s] (1/1) osavul::bin/osavul lcov::tests::blocks_close_at_end_of_record_next_sf_and_report_end` |
| База | Варіант, копія B | `PASS [0.003s] (1/1) osavul::bin/osavul lcov::tests::blocks_close_at_end_of_record_next_sf_and_report_end` |
| Додана партія | Оригінал, копія A | `PASS [0.004s] (1/1) osavul::bin/osavul lcov::tests::da_accepts_checksum_and_brda_dash` |
| Додана партія | Варіант, копія B | `FAIL [0.004s] (1/1) osavul::bin/osavul lcov::tests::da_accepts_checksum_and_brda_dash` |

Поділ на базу й додану партію задано для виміру; він не є твердженням про історію додавання тестів у Git.

## Входи

Через неповне походження обидва входи **синтетичні**: взято `tests/fixtures/test-evidence/complete.json` (`base_revision` `rev-1`), лише варіант `v1`, без `witness`. Тест `B` — база, `A` — додана партія (імена тестів фікстури, не Rust-тестів).

- [База](2026-12-03-single-test-contribution-base.json): `B` — `pass`/`pass`.
- [Розширений](2026-12-03-single-test-contribution-extended.json): додає `A` — `pass` на оригіналі, `fail` на варіанті.

## Ручний розрахунок (записано до першого виклику CLI)

| Вхід | `detected_by` | `detections` | `sole` | `gap` |
|---|---|---:|---|---|
| Базовий | `[]` | 0 | `no` | `unknown` |
| Розширений | `["A"]` | 1 | `yes` | `no` |

`undetermined` порожній в обох: усі тести мають результати на обох сторонах. База: `pass` → `pass`, окремого свідка немає. `A`: єдиний перехід `pass` → `fail`. Внесок партії — один варіант, якого база не виявила; для синтетичної пари це стосується лише `v1` фікстури.

## Звірка (синтетичний контроль)

Дата: 2026-12-03. Середовище: Linux 7.0.0-44-generic x86_64, rustc 1.100.0 (0ef1bc386 2026-11-09). `osavul` зібрано командою `cargo build` у копії вихідного дерева цієї реалізації без заміни оператора (до додавання цих документів); читання — `osavul test-evidence <файл>`, двічі на файл.

| Файл | Код читання 1 | Код читання 2 | Порівняння stdout |
|---|---|---|---|
| база | 0 | 0 | побайтово однакові, включно з кінцевим LF |
| розширений | 0 | 0 | побайтово однакові, включно з кінцевим LF |

Факт бази:

```json
{"version":1,"facts":[{"scope":{"base_revision":"rev-1","variant":"v1","tests":["B"]},"criteria":{"detection":"pass_on_original_and_fail_on_variant","sole":"one_detector_and_all_tests_comparable","non_equivalence":"suite_detector_or_witness_pass_to_fail","gap":"all_tests_pass_on_both_and_witness_pass_to_fail"},"detected_by":[],"undetermined":[],"detections":0,"sole":"no","non_equivalence":"unknown","basis":[],"gap":"unknown","not_measured":["witness"],"validation":{"version":1,"status":"valid","present":[{"role":"test","id":"B","side":"original","outcome":"pass"},{"role":"test","id":"B","side":"variant","outcome":"pass"}],"missing":[{"role":"witness","id":null,"side":"variant_field","field":"variants[v1].witness"}],"incomparable":[]}}]}
```

Факт розширеного входу:

```json
{"version":1,"facts":[{"scope":{"base_revision":"rev-1","variant":"v1","tests":["A","B"]},"criteria":{"detection":"pass_on_original_and_fail_on_variant","sole":"one_detector_and_all_tests_comparable","non_equivalence":"suite_detector_or_witness_pass_to_fail","gap":"all_tests_pass_on_both_and_witness_pass_to_fail"},"detected_by":["A"],"undetermined":[],"detections":1,"sole":"yes","non_equivalence":"confirmed","basis":["suite"],"gap":"no","not_measured":["witness"],"validation":{"version":1,"status":"valid","present":[{"role":"test","id":"A","side":"original","outcome":"pass"},{"role":"test","id":"A","side":"variant","outcome":"fail"},{"role":"test","id":"B","side":"original","outcome":"pass"},{"role":"test","id":"B","side":"variant","outcome":"pass"}],"missing":[{"role":"witness","id":null,"side":"variant_field","field":"variants[v1].witness"}],"incomparable":[]}}]}
```

Значення збігаються з ручною таблицею. `scope` містить `rev-1`, `v1` і склад набору, `criteria` — критерії чинного формату, `not_measured` — `witness`, `validation.missing` вказує на `variants[v1].witness`, `validation.present` має два (база) й чотири (розширений) спостереження. Додатково CLI дав `non_equivalence`: `unknown` для бази та `confirmed` (`basis`: `suite`) для розширеного входу.

## Нативні перевірки (дерево без мутації, 2026-12-03)

`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --offline` (без мережі).

| Ціль | Результат |
|---|---|
| `x86_64-unknown-linux-gnu` | усі три команди успішні (код 0); `cargo test`: 275 passed і 117 passed, 0 failed |
| `x86_64-pc-windows-msvc` | недоступно: середовище лише Linux x86_64; результат на цій цілі не перевірено |
| `aarch64-apple-darwin` | недоступно: середовище лише Linux x86_64; результат на цій цілі не перевірено |

Результат стосується лише цього середовища.

## Межі

Висновок — про обраний варіант і обрані тести (синтетичний `v1`). Успішне читання засвідчує лише звірку даних: CLI приймає будь-яку непорожню `base_revision`. Для підтвердження №33 треба звірити `base.commit` і `base.treeSha256` однієї спроби з `treeSha256` у `vm-base.json`, походження копій A і B та журнали nextest.
