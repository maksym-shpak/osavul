# Вимір: Осавул і TestIQ на двох тестах `src/lcov.rs`

2026-12-03 | Порівняти Осавул і TestIQ на двох тестах `src/lcov.rs` | статус: запропоновано | —.

Стан: **реальний вимір** на одній ревізії й одній платформі збору (синтетичний контроль не потрібен).

- Базовий тест `T1`: `lcov::tests::blocks_close_at_end_of_record_next_sf_and_report_end`.
- Доданий тест `T2`: `lcov::tests::da_accepts_checksum_and_brda_dash`.
- Варіант `parse-brda-fields3-ne`: `src/lcov.rs:146` у `parse_brda`, `fields[3] == b"-"` → `fields[3] != b"-"`.

## 1. Ревізія і походження

Знімок без `.git`: у чистій копії `git init`, `git add -A`, `git write-tree` (до будь-яких змін). Очікуваний хеш дерева `7b736bebee0236b146973d764921510eebfc3d5d`, отриманий `7b736bebee0236b146973d764921510eebfc3d5d` — збіг. Зв'язок дерева з повним SHA `8500ddf9761834882d5d17ffd0f2fb90841cdcb6` задано постановкою; об'єкта коміту у знімку немає. Усі дані нижче зібрано заново для цього SHA; результати №33 (`unknown-sha-not-established`) не використано.

Збір 2026-12-03, Linux 6.8.0-146-generic x86_64 (Ubuntu 24.04), rustc 1.100.0 (0ef1bc386 2026-11-09), cargo 1.100.0 (3acc79c0c 2026-11-05), cargo-llvm-cov 0.9.2, LLVM 23.1.5-rust-1.100.0-stable (`llvm-cov`/`llvm-profdata` із компонента `llvm-tools` 1.100.0, передані через `LLVM_COV` і `LLVM_PROFDATA`), Python 3.12.3, TestIQ 0.2.2. Засіб запуску тестів — `cargo test` (nextest у середовищі немає; точний відбір `--exact`).

Копії: `A` — чиста копія знімка (оригінал); `B` — копія `A` із єдиною заміною:

```diff
@@ -143,7 +143,7 @@ src/lcov.rs
-    let count = if fields[3] == b"-" {
+    let count = if fields[3] != b"-" {
```

Збірка `B` (`cargo test --bin osavul --no-run`) успішна. `osavul` для читання входів зібрано `cargo build` у `A`.

## 2. Покриття оригіналу

Перед кожним прогоном у `A`: `cargo llvm-cov clean --workspace`, далі `cargo llvm-cov --bin osavul --lcov --output-path /tmp/cov/<файл> -- --exact <повне ім'я>`.

| Тест | Файл LCOV | Результат прогону |
|---|---|---|
| `T1` | `t1.lcov` | `running 1 test` … `1 passed; 0 failed; 274 filtered out` |
| `T2` | `t2.lcov` | `running 1 test` … `1 passed; 0 failed; 274 filtered out` |

Отже кожен прогін виконав рівно один названий тест бінарника `osavul`. Правило відбору рядків: запис `SF`, що закінчується `/src/lcov.rs` (шлях у `A`), унікальні номери з `DA` із лічильником > 0 і номером ≤ 267; `BRDA` і тестовий модуль (`#[cfg(test)]` на рядку 268) виключено. Результат — [вхід TestIQ](2026-12-03-osavul-vs-testiq-lcov-coverage.json).

## 3. TestIQ: ручний розрахунок і результат

Ручний розрахунок за збереженими списками (до запуску): |T1| = 47, |T2| = 135, перетин 47, об'єднання 135, Жаккар J = 47/135 ≈ 0,348148. Рівність: ні. T1 ⊂ T2 строго: так (усі 47 рядків T1 є в T2; у T2 додатково 88). T2 ⊂ T1: ні.

Прогноз за порога 0,3: `exact_duplicates` — пари немає; `subset_duplicates` — пара є (`subset` = T1, `superset` = T2), відношення 47/135 ≈ 0,348148; `similar_tests` — пара є, бо 0,3 ≤ J < 1, значення ≈ 0,348148.

Запуск у чистому каталозі, вхід під іменем `coverage.json`: `testiq analyze coverage.json --format json --threshold 0.3 --output analysis.json`. Код виходу 0, ефективний поріг 0,3 («tests with ≥30.0% overlap are flagged»).

| Розділ | Очікування | Фактично | Збіг |
|---|---|---|---|
| `exact_duplicates` | пари немає | `[]`, пари немає | так |
| `subset_duplicates` | T1 ⊂ T2, 47/135 | `subset` T1, `superset` T2, `ratio` 0.34814814814814815 | так |
| `similar_tests` | пара, J ≈ 0,348148 | `test1` T1, `test2` T2, `similarity` 0.34814814814814815 | так |

Непоясненої розбіжності немає. TestIQ додатково вивів `total_removable_duplicates: 1`; це власний підсумок інструмента, цей вимір його не оцінює й не радить видаляти тести.

## 4. Осавул: матриця, ручний розрахунок і читання

Команда клітинки: `cd <копія> && cargo test --bin osavul -- --exact <повне ім'я>`; кожна клітинка виконала `1 passed|failed; 274 filtered out` (один тест).

| Тест | Сторона (копія) | Результат | Первинний рядок |
|---|---|---|---|
| `T1` | оригінал (`A`) | `pass` | `test lcov::tests::blocks_close_at_end_of_record_next_sf_and_report_end ... ok` |
| `T1` | варіант (`B`) | `pass` | `test lcov::tests::blocks_close_at_end_of_record_next_sf_and_report_end ... ok` |
| `T2` | оригінал (`A`) | `pass` | `test lcov::tests::da_accepts_checksum_and_brda_dash ... ok` |
| `T2` | варіант (`B`) | `fail` | `test lcov::tests::da_accepts_checksum_and_brda_dash ... FAILED` |

Матриця повна: пропущених спостережень немає. Входи v1 мають однакові `base_revision` `8500ddf9761834882d5d17ffd0f2fb90841cdcb6` і ідентифікатор варіанта `parse-brda-fields3-ne`, без `witness`: [базовий](2026-12-03-osavul-vs-testiq-lcov-base.json) (лише `T1`) і [розширений](2026-12-03-osavul-vs-testiq-lcov-extended.json) (`T1` із тими самими спостереженнями та `T2`).

Ручний розрахунок (до читання) і факти `osavul test-evidence <файл>` (двічі кожен файл; обидва коди 0; stdout двох читань побайтово однаковий — `cmp` без розбіжностей, 1012 і 1323 байти):

| Вхід | Поле | Вручну | Фактично |
|---|---|---|---|
| Базовий | `detected_by` | `[]` | `[]` |
| Базовий | `detections` | 0 | 0 |
| Базовий | `sole` | `no` | `no` |
| Базовий | `gap` | `unknown` | `unknown` |
| Розширений | `detected_by` | `[T2]` | `["lcov::tests::da_accepts_checksum_and_brda_dash"]` |
| Розширений | `detections` | 1 | 1 |
| Розширений | `sole` | `yes` | `yes` |
| Розширений | `gap` | `no` | `no` |

`undetermined` порожній в обох. Код 0 засвідчує лише успішне читання; повноту засвідчує матриця вище.

## 5. Підсумок

| Інструмент | Що встановив для пари | Межа результату |
|---|---|---|
| TestIQ 0.2.2 (поріг 0,3) | T1 ⊂ T2 строго (47 з 135 рядків), J ≈ 0,348; пару віднесено до `subset_duplicates` і `similar_tests`, не до `exact_duplicates` | лише рядкове покриття оригіналу (виконані виробничі рядки `src/lcov.rs`); про виявлення дефектів не знає |
| Осавул `test-evidence` | базовий набір варіант не виявив (`detections` 0, `gap` `unknown`); розширений виявив (`detected_by` = T2, `sole` `yes`, `gap` `no`) | лише результати тестів на оригіналі й варіанті; рядкового покриття не бачить |

Висновок обмежено парою T1/T2, варіантом `parse-brda-fields3-ne`, SHA `8500ddf9761834882d5d17ffd0f2fb90841cdcb6` і платформою збору (Linux x86_64). Покриття рядків у T1 не залежить від того, що T2 виявляє варіант: T2 виконує всі рядки T1 і ще 88, а виявлення дає лише T2. Це не рейтинг інструментів і не порада щодо тестів.

## 6. Штатні перевірки на дереві без варіанта

`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --offline` (мережі в тестах немає) у `A`.

| Ціль ADR-0003 | Результат |
|---|---|
| `x86_64-unknown-linux-gnu` (Ubuntu) | усі три команди успішні; `cargo test`: 275 passed і 117 passed, 0 failed |
| `x86_64-pc-windows-msvc` | недоступно: середовище лише Linux x86_64; нативний прогін не виконано |
| `aarch64-apple-darwin` | недоступно: середовище лише Linux x86_64; нативний прогін не виконано |

Збір покриття й порівняння інструментів проведено окремо від тестового набору проєкту. Профілі, `analysis.json` і копії `A`/`B` — лише у середовищі збору, у репозиторій не входять.
