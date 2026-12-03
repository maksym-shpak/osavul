# Вимір: від прогону Rust до артефакту Осавула

2026-12-03 | Від прогону Rust до перевірюваного артефакту Осавула | статус: запропоновано | —.

- Дата прогону: 2026-12-03. Стан: **процедура непідтверджена**.
- Процедура: [Runbook](../runbooks/rust-test-evidence.md). Нові значення поля покриття не збирали.

## Умови

| Параметр | Значення |
|---|---|
| Платформа | Ubuntu 24.04.5 LTS, x86_64 |
| rustc / cargo | 1.100.0 (0ef1bc386 2026-11-09) / 1.100.0 (3acc79c0c 2026-11-05) |
| cargo-mutants | 27.1.0 |
| cargo-nextest | 0.9.152 (26ebeda79 2026-11-13) |
| SHA Осавула | **невстановлено**: у знімку немає `.git`, метаданих Руни з прив'язкою дерева до коміту не було |

Через невстановлений SHA варіант не можна засвідчити як відтворюваний на конкретній ревізії; у `base_revision` стоїть заглушка `unknown-sha-not-established`. Копії `A` і `B` — це копії знімка дерева; збірка `osavul` — з `A`.

## Варіант

Ідентифікатор: `src/lcov.rs:146:30: replace == with != in parse_brda` (кандидат із переліку `cargo mutants --list -f src/lcov.rs`; `patch` застосовано до `B`, `cargo test --no-run` успішний).

```diff
--- src/lcov.rs
+++ replace == with != in parse_brda
@@ -143,7 +143,7 @@
         return None;
     }
     // `-` у лічильнику гілки означає, що гілку не виконано, тобто нуль.
-    let count = if fields[3] == b"-" {
+    let count = if fields[3] != /* ~ changed by cargo-mutants ~ */ b"-" {
         0
     } else {
         parse_count(fields[3])?
```

## Спостереження

Усі відбори: `cargo nextest run --retries 0 --no-fail-fast -E 'binary(osavul) & test(=<ім'я>)'`; бінарник `osavul::bin/osavul`. T1 — `lcov::tests::da_accepts_checksum_and_brda_dash`, T2 — `lcov::tests::blocks_close_at_end_of_record_next_sf_and_report_end`.

| Тест | Сторона (копія) | Результат | Джерело — рядок nextest |
|---|---|---|---|
| T1 | оригінал (`A`) | pass | `PASS [0.004s] (1/1) osavul::bin/osavul lcov::tests::da_accepts_checksum_and_brda_dash` |
| T2 | оригінал (`A`) | pass | `PASS [0.003s] (1/1) osavul::bin/osavul lcov::tests::blocks_close_at_end_of_record_next_sf_and_report_end` |
| T1 | варіант (`B`) | fail | `FAIL [0.004s] (1/1) osavul::bin/osavul lcov::tests::da_accepts_checksum_and_brda_dash` |
| T2 | варіант (`B`) | pass | `PASS [0.003s] (1/1) osavul::bin/osavul lcov::tests::blocks_close_at_end_of_record_next_sf_and_report_end` |

Порожніх позицій немає: усі чотири спостереження завершені. Повного підтвердження немає лише через невстановлений SHA.

## Артефакт

```json
{
  "version": 1,
  "base_revision": "unknown-sha-not-established",
  "tests": [
    "lcov::tests::da_accepts_checksum_and_brda_dash",
    "lcov::tests::blocks_close_at_end_of_record_next_sf_and_report_end"
  ],
  "original": [
    {"test_id": "lcov::tests::da_accepts_checksum_and_brda_dash", "outcome": "pass"},
    {"test_id": "lcov::tests::blocks_close_at_end_of_record_next_sf_and_report_end", "outcome": "pass"}
  ],
  "variants": [
    {
      "id": "src/lcov.rs:146:30: replace == with != in parse_brda",
      "results": [
        {"test_id": "lcov::tests::da_accepts_checksum_and_brda_dash", "outcome": "fail"},
        {"test_id": "lcov::tests::blocks_close_at_end_of_record_next_sf_and_report_end", "outcome": "pass"}
      ]
    }
  ]
}
```

## Звірка

Ручний розрахунок до читання: `scope` — заглушка SHA, цей варіант, обидва тести; T1 `pass` → `fail`, тож `detected_by: [T1]`; T2 `pass` → `pass`, не детектор; обидва порівнювані, `undetermined: []`, `detections: 1`, `sole: yes`.

`osavul test-evidence artifact.json` (збірка `A`), двічі, stdout у `out1.json` і `out2.json`: коди виходу `0` і `0`, `cmp` — байти однакові. Отримано `detected_by: ["lcov::tests::da_accepts_checksum_and_brda_dash"]`, `undetermined: []`, `detections: 1`, **`sole: yes`** (також `witness` у `not_measured`); поля збігаються з розрахунком. Висновок лише для цих двох тестів і цього варіанта; ревізія невстановлена.

Синтетичні контролі (власне походження, не результат Rust-прогону): `complete.json` для `v1` — `detected_by: ["A"]`, `detections: 1`, `sole: yes`; `missing-b.json` — `detected_by: ["A"]`, `undetermined: ["B"]`, `detections: null`, `sole: unknown`. Обидва збігаються з очікуваннями.

## Нативні перевірки Осавула (дерево без мутації)

`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`; окремо від збору nextest.

| Ціль | Результат |
|---|---|
| `x86_64-unknown-linux-gnu` | усі три команди успішні (код 0); `cargo test`: 275 passed і 117 passed, 0 failed |
| `x86_64-pc-windows-msvc` | заблоковано: у середовищі лише Ubuntu x86_64, нативного Windows немає |
| `aarch64-apple-darwin` | заблоковано: у середовищі лише Ubuntu x86_64, нативного macOS немає |

## Межі

Збір засвідчено лише для цього середовища Ubuntu 24.04.5 x86_64. Через невстановлений SHA процедура непідтверджена; для підтвердження треба повторити її на чистій копії з відомим SHA. Первинний JSON пілота недоступний, пілот цим виміром не повторювався.
