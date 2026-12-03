# Runbook: Від прогону Rust до перевірюваного артефакту Осавула

Для того, хто збирає на Ubuntu артефакт [Доказів про тести](../domain/entities/test-evidence.md) версії 1 для двох тестів і одного варіанта `src/lcov.rs`. Конкретні версії, патч, журнали й результат — у [вимірі 2026-12-03](../measurements/2026-12-03-rust-test-evidence.md). Збір виконується поза тестами Осавула й не змінює пакет.

## 1. Ревізія й інструменти

Повний SHA — `git rev-parse HEAD` у чистій копії або перевірені метадані Руни, що однозначно прив'язують дерево до коміту. Якщо жодного з них немає (знімок без `.git`), SHA невстановлений, а процедура лишається непідтвердженою.

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cargo install --locked cargo-mutants cargo-nextest
date -u +%F; lsb_release -ds; uname -m
rustc --version; cargo --version; cargo mutants --version; cargo nextest --version
SHA=$(git rev-parse HEAD)   # у чистій копії; інакше запишіть походження SHA у вимірі
```

Rust фіксує `rust-toolchain.toml` (`1.100.0`). Підготуйте дві чисті копії однієї ревізії: `A` (оригінал) і `B` (для варіанта). Мутацію застосовуйте лише до `B`.

```sh
W=$(pwd)   # спільний каталог із копіями A і B
(cd "$W/A" && cargo build --release)   # читач артефакту: $W/A/target/release/osavul
```

## 2. Варіант

```sh
cd "$W/B"
cargo mutants --list -f src/lcov.rs | grep parse_brda
cargo mutants --list --diff -f src/lcov.rs > /tmp/all.diff
```

Першим кандидатом є `replace == with != in parse_brda` на порівнянні лічильника `BRDA` з `-`. Якщо його немає у виводі або збірка нижче падає, виберіть інший згенерований варіант того самого файла. Ідентифікатор — дослівний рядок переліку (`src/lcov.rs:146:30: replace == with != in parse_brda`). Виріжте його diff від рядка ідентифікатора до наступного рядка `src/lcov.rs:`, накладіть і перевірте збірку:

```sh
awk -v id='<ідентифікатор>' '$0==id{f=1;next} f&&/^src\/lcov.rs:/{exit} f' /tmp/all.diff > mutant.diff
patch src/lcov.rs < mutant.diff
cargo test --no-run
cd "$W"
```

## 3. Чотири спостереження

Знайдіть бінарник і повні імена в списку nextest (формат `бінарник ім'я`):

```sh
(cd "$W/A" && cargo nextest list -E 'binary(osavul) & test(/lcov::tests::(da_accepts|blocks_close)/)')
```

Для кожної пари «копія × тест» окремий точний відбір без повторів. Виконуйте з спільного каталогу `W`, що містить `A` і `B`; кожна копія — в окремій підоболонці, тож поточний каталог не змінюється:

```sh
cd "$W"   # каталог із копіями A і B
T1=lcov::tests::da_accepts_checksum_and_brda_dash
T2=lcov::tests::blocks_close_at_end_of_record_next_sf_and_report_end
for D in A B; do
  for T in "$T1" "$T2"; do
    (cd "$W/$D" && cargo nextest run --retries 0 --no-fail-fast -E "binary(osavul) & test(=$T)")
  done
done
```

Результатом є лише завершений рядок `PASS`/`FAIL` із бінарником і повним іменем саме цього тесту. Код процесу, підсумок cargo-mutants, таймаут, помилка збірки, пропуск, скасування чи рання зупинка результату не дають: позиція лишається порожньою, причину запишіть у вимірі.

## 4. Артефакт і звірка

Складіть `artifact.json` вручну: `version` — число `1`, `base_revision` — повний SHA, `tests` — обидва повні імена (вони лишаються й за пропуску), `original` — записи `{"test_id", "outcome"}` оригіналу, `variants` — один елемент із `id` ідентифікатора й `results` варіанта. Не більше одного запису на тест і сторону; за пропуску опускайте лише запис цієї сторони. `witness` не потрібен. Покриття cargo-llvm-cov, якщо його збирали, оформлюйте окремим виміром.

До читання випишіть із таблиці `scope`, `detected_by` (`pass` → `fail`) і `undetermined` (немає `pass` на оригіналі або результату на варіанті). Без непорівнюваних тестів `detections` — число детекторів, `sole: yes` лише за одного, інакше `no`; з непорівнюваним тестом — `detections: null`, `sole: unknown`, а доведені детектори лишаються в `detected_by`. Висновок стосується лише цих двох тестів, цього SHA і варіанта.

```sh
cd "$W"   # шлях до бінарника — від спільного каталогу
O="$W/A/target/release/osavul"
"$O" test-evidence artifact.json > out1.json; echo $?
"$O" test-evidence artifact.json > out2.json; echo $?
cmp out1.json out2.json
```

Приймання: обидва коди `0`, `cmp` без виводу, поля факту збігаються з ручним розрахунком. Контроль правил — синтетичні `tests/fixtures/test-evidence/complete.json` (`v1`: `detected_by: ["A"]`, `detections: 1`, `sole: yes`) і `missing-b.json` (`undetermined: ["B"]`, `detections: null`, `sole: unknown`).
