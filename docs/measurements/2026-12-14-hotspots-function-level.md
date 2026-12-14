# Вимір: час `osavul hotspots` для рівнів `file` і `function`

Парний вимір фактичного стінного часу двох рівнів історії на одному повністю відтворюваному вході. Поріг прийнятної швидкодії постановкою не задано, тому документ лише фіксує результат.

## Вхід (зафіксовано до першого прогону)

- Репозиторій: локальний повний Git-репозиторій із синтетичною історією, побудований скриптом `build_repo.sh` нижче в порожньому каталозі.
- Повний SHA цілі: `806c8669789fb8c5341b1ab50526ded73c08aa52` (`HEAD` гілки `main`).
- Параметри: `--days 30`, `--limit 20`.
- Склад: 101 коміт (по одному предку, без злиттів), два файли — `src/lib.rs` (10 функцій Rust) і `src/app.ts` (10 функцій TypeScript), разом 20 аналізованих функцій зі складністю `cognitive` > 0. Коміт 1 створює всі функції. Кожен коміт 2–101 змінює власний текст функції `rs_fn_<c mod 10>`, а кожен третій коміт — ще й `tsFn<c mod 10>`. Усі коміти лежать у вікні (дати від 2026-10-01T00:00:00Z з кроком 3600 с, вікно 30 діб).
- Очікуваний лічильник для `rs_fn_0` — 11 на рівні `function` (створення й 10 правок) і 101 на рівні `file`.

### Побудова

Скрипт детермінований: байти файлів породжує `printf`, дати комітів задано змінними, налаштування Git ізольовано (`GIT_CONFIG_GLOBAL=/dev/null`, `GIT_CONFIG_NOSYSTEM=1`), підписів і хуків немає, формат об'єктів SHA-1, часовий пояс UTC (`+0000`), автор і комітер однакові, повідомлення — `c001`…`c101` з кінцевим LF.

```bash
#!/usr/bin/env bash
# Використання: build_repo.sh <порожній-каталог>
set -euo pipefail
dir=$1
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 LC_ALL=C TZ=UTC
export GIT_AUTHOR_NAME=Fixture GIT_AUTHOR_EMAIL=fixture@example.invalid
export GIT_COMMITTER_NAME=Fixture GIT_COMMITTER_EMAIL=fixture@example.invalid
base=1790812800   # 2026-10-01T00:00:00Z
mkdir -p "$dir"; cd "$dir"
git init -q --object-format=sha1 -b main .
declare -a rs ts
for k in 0 1 2 3 4 5 6 7 8 9; do rs[$k]=0; ts[$k]=0; done
write() {
  mkdir -p src
  : > src/lib.rs; : > src/app.ts
  for k in 0 1 2 3 4 5 6 7 8 9; do
    printf 'pub fn rs_fn_%s(items: &[i64]) -> i64 {\n    let mut total = %s;\n    for item in items {\n        if *item > %s {\n            total += item;\n        } else if *item < 0 {\n            total -= 1;\n        }\n        while total > 1000 {\n            total /= 2;\n        }\n    }\n    total\n}\n\n' "$k" "${rs[$k]}" "$k" >> src/lib.rs
    printf 'export function tsFn%s(items: number[]): number {\n  let total = %s;\n  for (const item of items) {\n    if (item > %s) {\n      total += item;\n    } else if (item < 0) {\n      total -= 1;\n    }\n    while (total > 1000) {\n      total /= 2;\n    }\n  }\n  return total;\n}\n\n' "$k" "${ts[$k]}" "$k" >> src/app.ts
  done
}
commit() {
  local n=$1 d; d="$((base + n * 3600)) +0000"
  git add -A
  GIT_AUTHOR_DATE="$d" GIT_COMMITTER_DATE="$d" \
    git -c commit.gpgsign=false -c core.hooksPath=/dev/null commit -q --no-verify -m "$(printf 'c%03d' "$n")"
}
write; commit 1
for c in $(seq 2 101); do
  k=$((c % 10)); rs[$k]=$c
  if (( c % 3 == 0 )); then ts[$k]=$c; fi
  write; commit "$c"
done
git rev-parse HEAD
```

Перевірка відтворюваності: побудову виконано двічі в різних порожніх каталогах (`/tmp/bench/r1`, `/tmp/bench/r2`); обидва рази скрипт вивів `806c8669789fb8c5341b1ab50526ded73c08aa52`, `git log --oneline | wc -l` дає 101, `git fsck` без помилок.

## Умови

- Дата прогону: 2026-12-14.
- Середовище: віртуальна машина спроби, Linux 6.8.0-146-generic x86_64, Intel Core Ultra 7 265 (4 доступні ядра), 5,9 ГіБ пам'яті, середнє навантаження після пробних запусків 1,20 / 0,39 / 0,14 (1 / 5 / 15 хв); репозиторій і вивід лежать у `/tmp`.
- Версії: `git 2.43.0`, `rustc 1.100.0 (0ef1bc386 2026-11-09)`, `cargo 1.100.0`, `osavul 0.1.0` зі знімка цієї частини (збірка `cargo build --release` у копії дерева).
- Ідентифікатор бінарника: `target/release/osavul`, SHA-256 `da6c8dfb219d223f70afba777cd9a8bc4ac7cb85829f7ebb5d95d2c01921e114`.
- Той самий бінарник, той самий репозиторій і однакові параметри для обох рівнів; відрізняється лише `--changes-level`.
- Приймач stdout — звичайний файл у `/tmp` (`> файл`), stderr порожній. Відлік — від запуску процесу CLI до його завершення, коли запис звіту завершено (`$EPOCHREALTIME` до і після команди, роздільність мікросекунди, у таблиці — мілісекунди).
- Прогрів: 3 прогони кожного рівня до вимірюваних. Повторів: 11 на рівень; спершу всі 11 прогонів `file`, потім 11 прогонів `function`.

## Команди

```bash
./build_repo.sh /tmp/bench/r1
cd /tmp/bench/r1
osavul hotspots 806c8669789fb8c5341b1ab50526ded73c08aa52 --days 30 --limit 20 --changes-level file     > файл
osavul hotspots 806c8669789fb8c5341b1ab50526ded73c08aa52 --days 30 --limit 20 --changes-level function > файл
```

Прогін виконує скрипт `bench.sh <osavul> <репозиторій> <sha>`:

```bash
#!/usr/bin/env bash
set -euo pipefail
bin=$1; repo=$2; sha=$3; out=$(mktemp -d)
cd "$repo"
for level in file function; do   # прогрів: 3 прогони кожного рівня
  for i in 1 2 3; do "$bin" hotspots "$sha" --days 30 --limit 20 --changes-level "$level" > "$out/warm.json"; done
done
for level in file function; do
  for i in $(seq 1 11); do
    t0=$EPOCHREALTIME
    set +e; "$bin" hotspots "$sha" --days 30 --limit 20 --changes-level "$level" > "$out/$level.$i.json"; rc=$?; set -e
    t1=$EPOCHREALTIME
    ms=$(( (${t1/./} - ${t0/./}) ))
    printf '%s %s %s.%03d ms rc=%s sha256=%s\n' "$level" "$i" $((ms/1000)) $((ms%1000)) "$rc" "$(sha256sum < "$out/$level.$i.json" | cut -c1-16)"
  done
done
```

## Результати

Усі прогони завершилися з кодом 0, звіти повні (`complete: true`, `unparsed` порожній, для `function` порожній і `historyIssues`), `window.commits` = 101, `ranked` = 20 в обох рівнях.

| Прогін | `file`, мс | `function`, мс |
| ---: | ---: | ---: |
| 1 | 80,149 | 195,970 |
| 2 | 77,645 | 199,027 |
| 3 | 83,876 | 197,844 |
| 4 | 83,734 | 191,876 |
| 5 | 84,788 | 196,982 |
| 6 | 83,251 | 199,808 |
| 7 | 83,599 | 195,495 |
| 8 | 81,765 | 205,128 |
| 9 | 78,568 | 199,490 |
| 10 | 86,862 | 206,249 |
| 11 | 81,938 | 196,037 |
| **Медіана** | **83,251** | **197,844** |
| Мінімум–максимум | 77,645–86,862 | 191,876–206,249 |
| Код виходу | 0 (усі 11) | 0 (усі 11) |

Медіана `function` приблизно в 2,4 раза більша за медіану `file` на цьому вході. Це спостереження одного входу й середовища, а не оцінка для інших репозиторіїв.

## Відтворюваність байтів

У кожному рівні всі 11 вихідних файлів мають однаковий SHA-256 (скрипт друкує перші 16 hex-символів): `file` — `bdf3c665c0705c03`, `function` — `14d8b9b7f08388fa`. Окремий прогін поза таблицею дав ті самі значення повних SHA-256 (`bdf3c665c0705c03…`, `14d8b9b7f08388fa…`). Лічильники для `rs_fn_0`: `file` — `changes` 101, `score` 606; `function` — `changes` 11, `score` 66 (`cognitive` 6).

## Обмеження

Вхід синтетичний: прості функції без вкладених записів, лінійна історія без злиттів і перейменувань. Час залежить від машини; обидва виміри зроблено в одному середовищі, тому їх можна порівнювати лише між собою.
