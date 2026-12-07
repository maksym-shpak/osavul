# Runbook: Від прогону TypeScript до перевірюваного артефакту Осавула

Для того, хто збирає артефакт [Доказів про тести](../domain/entities/test-evidence.md) версії 1 для двох тестів `node:test` і одного варіанта одного TypeScript-модуля. Конкретні версії, журнали й результат — у [вимірі 2026-12-04](../measurements/2026-12-04-ts-test-evidence.md). Збір виконується поза тестами Осавула й не змінює пакет. Аналог для Rust — [rust-test-evidence.md](rust-test-evidence.md).

Команди — для Git Bash (Windows) або POSIX-оболонки. У PowerShell відрізняється лише створення каталожного посилання (розділ 1).

## 0. Автоматичний збір для resultCounts (Ubuntu x86_64)

Для двох тестів `resultCounts`, ревізії `a603eeb4fd1dd096df016d3c468213cbd741115b` і варіанта `src/v2/ui/result-counts.ts:13:7: ConditionalExpression replace !list with false` основна процедура — сценарій [`scripts/collect-result-counts.mjs`](../../scripts/collect-result-counts.mjs). Ручні розділи 1–4 лишаються для інших цілей. Результат підтвердження — у [вимірі 2026-12-06](../measurements/2026-12-06-result-counts.md), незалежний еталон — у [вимірі 2026-12-04](../measurements/2026-12-04-ts-test-evidence.md).

Входи (середовище: Ubuntu x86_64, Node 24.21.0, tsx 4.23.15):

| Вхід | Значення |
|---|---|
| `RUNE` | локальна копія репозиторію Руни, що містить Git-об’єкт `a603eeb4fd1dd096df016d3c468213cbd741115b`, з підготовленим `node_modules` |
| `OSAVUL` | шлях до зібраного бінарника `osavul` з командою `test-evidence` |
| `OSAVUL_SHA` | повний SHA ревізії Осавула, з якої зібрано `OSAVUL`; задається в середовищі збору |
| `OUT` | шлях нового каталогу результатів; збирач створює його сам, зайнятий шлях відхиляється |

### Підготовка Руни (з мережею, до збору)

1. Менеджер визначає дерево закріпленої ревізії: `git -C "$RUNE" ls-tree --name-only a603eeb4fd1dd096df016d3c468213cbd741115b` має містити рівно один lock-файл (`package-lock.json`, `pnpm-lock.yaml`, `yarn.lock`, `bun.lock` тощо). Збирач відхиляє дерево з нуля чи кількома lock-файлами.
2. Приведіть робоче дерево `RUNE` до цієї ревізії й встановіть залежності строго за lock-файлом, без його зміни. Точна команда встановлення **ще не перевірена**: дерева Руни з потрібним lock-файлом не було у VM реалізації, тож менеджер і команда (наприклад, `npm ci` для `package-lock.json`) підтверджуються під час приймання, див. розділ «Прогалини» у [вимірі](../measurements/2026-12-06-result-counts.md).
3. Збирач сам звіряє байти lock-файла в `RUNE` із файлом коміту, підключає `RUNE/node_modules` каталожним посиланням до обох копій і запускає з кожної копії `node --import tsx`, щоб перевірити, що завантажено tsx 4.23.15 саме з `RUNE/node_modules`.

### Підготовка читача (з мережею, до збору)

```sh
cd /шлях/до/osavul            # чиста копія відомої ревізії
git status --short            # порожньо
export OSAVUL_SHA=$(git rev-parse HEAD)
cargo build --locked
export OSAVUL=$(pwd)/target/debug/osavul
```

Після цього збір і перевірки працюють без мережі.

### Збір

Із кореня Осавула:

```sh
node scripts/collect-result-counts.mjs --rune "$RUNE" --osavul "$OSAVUL" --out "$OUT"
```

Для повтору потрібен інший `OUT`. Файли в `OUT`:

- `artifact.json` — v1 із фактичних результатів чотирьох процесів;
- `report.json` — байти stdout `osavul test-evidence artifact.json` (є лише за коду читача 0, зокрема для часткового артефакту);
- `run.json` — SHA цілі й читача, платформа, версії, умови, причини пропусків, тривалість у `ms` та ознаки етапів, що входять у відлік.

Пропуск клітинки: якщо немає однозначного завершення очікуваного тесту (немає події з іменем, дубль, skip/todo, скасування, таймаут, збій завантаження, суперечливий підсумок), запис цієї сторони опускається в `artifact.json`, а адреса `side` + `test_id` і причина потрапляють у `skipped` файла `run.json` та в stderr. Читач показує таку клітинку у `validation.missing` і `validation.incomparable`.

### Звірка й перевірки

```sh
"$OSAVUL" test-evidence "$OUT/artifact.json" > "$OUT/reread.json"; echo $?
cmp "$OUT/report.json" "$OUT/reread.json" && echo same
OSAVUL="$OSAVUL" node --test tests/collect-result-counts.test.mjs
```

Факт у `report.json` звіряють з [еталоном](../measurements/2026-12-04-ts-test-evidence-output.json): `detected_by` лише T2, `undetermined` порожній, `detections` — `1`, `sole` — `yes`, `not_measured` містить `witness`. Офлайн-перевірка без `OSAVUL` завершується помилкою з назвою входу.

### Синтетична фікстура (без Руни)

Режим `--synthetic` збирає ті самі докази на двох файлах із репозиторію Осавула: [`tests/fixtures/synthetic-list-length/`](../../tests/fixtures/synthetic-list-length/). `list-length.ts` повертає довжину списку або `null` за виклику без аргументу; `list-length.test.ts` містить T1 (`[1, 2, 3]` дає `3`) і T2 (виклик без списку дає `null`). Варіант — заміна літерала `null` у поверненні на `0`; збирач застосовує її лише в копії варіанта за координатами з фактичного модуля.

Потрібні Node з нативним виконанням TypeScript (ціль приймання — Ubuntu x86_64) і зібраний читач. Руна, Git-історія, `OSAVUL_SHA` та пакети npm не потрібні, збір офлайн.

```sh
cd /шлях/до/osavul
cargo build --locked
export OSAVUL=$(pwd)/target/debug/osavul
OUT=$(mktemp -d)/out              # новий шлях; збирач створює каталог сам
node scripts/collect-result-counts.mjs --synthetic --osavul "$OSAVUL" --out "$OUT"
"$OSAVUL" test-evidence "$OUT/artifact.json" > "$OUT/reread.json"; echo $?
cmp "$OUT/report.json" "$OUT/reread.json" && echo same
OSAVUL="$OSAVUL" node --test tests/collect-result-counts.test.mjs
```

`--synthetic` — прапорець без значення, несумісний з `--rune`. Звірка:

- `scope.base_revision` у `report.json` і `artifact.json` дорівнює `fixture.content_hash` та `target_sha` у `run.json`: `sha256:` від SHA-256 UTF-8 компактного JSON-масиву пар `[шлях, SHA-256 файла]`, відсортованих за шляхом, без кінцевого переносу рядка;
- `run.processes` для кожної клітинки містить копію, команду, подію з репортера, код процесу й допущений результат; для T2 на варіанті `assertion` має `actual: "0"` і `expected: "null"`; `skipped` порожній;
- у факті `detected_by` лише T2, `detections` — `1`, `sole` — `yes`, `validation.missing` містить лише `witness`, `incomparable` і `undetermined` порожні, `not_measured` містить `witness`.

Відлік у `run.json` починається перед перевіркою входів і закінчується після запису першого `report.json`; збірка читача й `cmp` не входять.

Результат двох зборів і файли повтору — у [вимірі 2026-12-07](../measurements/2026-12-07-synthetic-list-length.md).

## 1. Ревізія й копії

Проєкт-ціль — репозиторій з `node:test` + `tsx` і вже встановленими `node_modules`. Повний SHA — `git rev-parse HEAD` у чистій копії. Без SHA процедура лишається непідтвердженою.

```sh
W=$(pwd)                       # робочий каталог для копій A і B
SRC=<шлях до репозиторію-цілі>
git clone -q --local "$SRC" "$W/A"
git clone -q --local "$SRC" "$W/B"
(cd "$W/A" && git rev-parse HEAD && git status --short)   # SHA; порожній статус
node --version
```

`node_modules` не копіюють, а підключають каталожним посиланням (інакше копії порожні):

```sh
# Git Bash на Windows; у PowerShell: New-Item -ItemType Junction -Path "$W\A\node_modules" -Target "$SRC\node_modules"
for D in A B; do cmd //c mklink //J "$(cygpath -w "$W/$D/node_modules")" "$(cygpath -w "$SRC/node_modules")"; done
# POSIX: ln -s "$SRC/node_modules" "$W/$D/node_modules"
```

Мутацію застосовують лише до `B`. Перед цим на `A` обидва тести мають пройти (розділ 3).

## 2. Варіант

Stryker дає лише **ідентифікацію** варіанта: файл, координати, оператор і заміну. Результати тестів він тут не постачає. Його ставлять в окремий каталог, не в ціль:

```sh
mkdir "$W/stryker" && (cd "$W/stryker" && npm init -y >/dev/null && npm install @stryker-mutator/core@10.1.1 typescript@5.9.3)
```

`typescript` потрібен самому Stryker, інакше він завершується з `ERR_MODULE_NOT_FOUND`; версію пінують на 5.9.3, бо найновіша без `parseConfigFileTextToJson` ламає Stryker 10.1.1 (`TypeError: ts.parseConfigFileTextToJson is not a function`). У `B` створіть `stryker.config.json` (його не комітять; це копія):

```json
{
  "mutate": ["<модуль.ts>"],
  "testRunner": "command",
  "commandRunner": { "command": "node --import tsx --test <файл-тестів.ts>" },
  "coverageAnalysis": "off",
  "reporters": ["json"],
  "jsonReporter": { "fileName": "reports/mutation.json" },
  "concurrency": 1,
  "disableTypeChecks": true
}
```

```sh
cd "$W/B" && "$W/stryker/node_modules/.bin/stryker" run
node -e 'const r=require("./reports/mutation.json");for(const [f,v] of Object.entries(r.files))for(const m of v.mutants)console.log(m.id,m.mutatorName,m.location.start.line+":"+m.location.start.column+"-"+m.location.end.line+":"+m.location.end.column,JSON.stringify(m.replacement))'
```

Оберіть один мутант. Його `id` у Stryker — номер у межах прогону, тож **ідентифікатором варіанта** є рядок `<файл>:<рядок>:<стовпець>: <мутатор> replace <оригінал> with <заміна>`. Застосуйте заміну точно за координатами звіту (нумерація від одиниці, кінець виключено) і переконайтеся, що зріз оригіналу збігається з очікуваним; інакше зупиніться:

```sh
cd "$W/B"
node -e '
const fs=require("fs");const [p,line,col,end,orig,repl]=process.argv.slice(1);
const L=fs.readFileSync(p,"utf8").split("\n");const l=L[line-1];
if(l.slice(col-1,end-1)!==orig)throw new Error("зріз: "+l.slice(col-1,end-1));
L[line-1]=l.slice(0,col-1)+repl+l.slice(end-1);fs.writeFileSync(p,L.join("\n"));
' <модуль.ts> <рядок> <початок> <кінець> '<оригінал>' '<заміна>'
git diff --stat
```

## 3. Чотири спостереження

Для кожної пари «копія × тест» окремий точний прогін. Імена тестів беруть із файла тестів дослівно; шаблон — якірний регулярний вираз, тож інший тест із префіксом не потрапляє у відбір:

```sh
cd "$W"
T1='<повне ім'"'"'я першого тесту>'
T2='<повне ім'"'"'я другого тесту>'
for D in A B; do
  for T in "$T1" "$T2"; do
    echo "== $D | $T"
    (cd "$D" && node --import tsx --test --test-name-pattern="^$T\$" <файл-тестів.ts> 2>&1 | grep -E "^(✔|✖)|^ℹ (tests|pass|fail)")
  done
done
```

Результатом є лише завершений рядок `✔` (pass) чи `✖` (fail) із назвою саме цього тесту та `ℹ tests 1`. Якщо `tests` не дорівнює 1 (шаблон не збігся чи зачепив зайве), код завершення, таймаут, помилка завантаження модуля чи скасування результату не дають: позиція лишається порожньою, причину запишіть у вимірі. `node:test` не повторює тести, тож окремого прапора не потрібно.

## 4. Артефакт і звірка

Складіть `artifact.json`: `version` — `1`, `base_revision` — повний SHA, `tests` — обидва ідентифікатори, `original` і `variants[0].results` — записи `{"test_id", "outcome"}`. Ідентифікатор тесту — `<файл-тестів> > <повне ім'я>` (шлях із `/`); це домовленість збору, а не частина контракту. За пропуску опускайте лише запис цієї сторони. `witness` не потрібен.

До читання випишіть із таблиці `detected_by` (`pass` → `fail`), `undetermined` і очікувані `detections`/`sole`: без непорівнюваних тестів `detections` — число детекторів, `sole: yes` лише за одного; інакше `detections: null`, `sole: unknown`.

```sh
cd /шлях/до/osavul && cargo build
O=$(pwd)/target/debug/osavul          # Windows: target/debug/osavul.exe
"$O" test-evidence "$W/artifact.json" > "$W/out1.json"; echo $?
"$O" test-evidence "$W/artifact.json" > "$W/out2.json"; echo $?
cmp "$W/out1.json" "$W/out2.json" && echo same
```

Приймання: обидва коди `0`, `cmp` без виводу, поля факту збігаються з ручним розрахунком. Висновок стосується лише цих двох тестів, цього SHA, цього варіанта й платформи збору.
