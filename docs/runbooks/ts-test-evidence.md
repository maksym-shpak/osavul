# Runbook: Від прогону TypeScript до перевірюваного артефакту Осавула

Для того, хто збирає артефакт [Доказів про тести](../domain/entities/test-evidence.md) версії 1 для двох тестів `node:test` і одного варіанта одного TypeScript-модуля. Конкретні версії, журнали й результат — у [вимірі 2026-12-04](../measurements/2026-12-04-ts-test-evidence.md). Збір виконується поза тестами Осавула й не змінює пакет. Аналог для Rust — [rust-test-evidence.md](rust-test-evidence.md).

Команди — для Git Bash (Windows) або POSIX-оболонки. У PowerShell відрізняється лише створення каталожного посилання (розділ 1).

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
