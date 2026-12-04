# Вимір: від прогону TypeScript до артефакту Осавула

2026-12-04 | Від прогону TypeScript до перевірюваного артефакту Осавула | статус: запропоновано | —.

- Дата прогону: 2026-12-04. Стан: **процедура підтверджена** на одному прикладі: два тести, один варіант, одна ревізія, Windows x86_64.
- Процедура: [Runbook](../runbooks/ts-test-evidence.md). Покриття не збирали.
- Файли: [артефакт](2026-12-04-ts-test-evidence-artifact.json), [вихід `osavul test-evidence`](2026-12-04-ts-test-evidence-output.json).

## Умови

| Параметр | Значення |
|---|---|
| Платформа | Windows 11 Pro 10.0.26300, x86_64, Git Bash |
| Node.js | v24.21.0 |
| Раннер | `node:test` через `tsx` (`node --import tsx --test`) |
| Stryker | `@stryker-mutator/core` 10.1.1, `typescript` 5.9.3 (лише в окремому каталозі, не в цілі) |
| Ціль | репозиторій Rune, чиста локальна копія `git clone --local`, `node_modules` — каталожне посилання |
| SHA цілі | `a603eeb4fd1dd096df016d3c468213cbd741115b` (`git rev-parse HEAD` у копії `A`, `git status` порожній) |
| Читач | `osavul test-evidence`, збірка `cargo build` з коміту Осавула `051fdb0` |

Збір повторено двічі: перший прогін — розвідувальний, другий — з нуля за runbook у нових копіях `A` і `B` та новій установці Stryker. Артефакт і вихід обох прогонів побайтово збігаються.

## Тести

Файл `tests/v2-result-counts.test.ts`, модуль `src/v2/ui/result-counts.ts`. Ідентифікатор тесту в артефакті — `файл > повне ім'я` (домовленість збору):

- `T1` — `resultCounts: числа повного списку, відкриті зауваження й файлові коментарі поточного запуску`;
- `T2` — `resultCounts: порожній список дає нулі, недоступний — null`.

## Варіант

Stryker згенерував 35 мутантів модуля. Вибрано `ConditionalExpression` на `13:7–13:12`: заміна `!list` на `false`. Ідентифікатор у артефакті: `src/v2/ui/result-counts.ts:13:7: ConditionalExpression replace !list with false`. Номер мутанта в прогоні Stryker (`3`) не є ідентифікатором: він змінюється між запусками. Заміну застосовано до `B` за координатами звіту з перевіркою зрізу (`!list`).

```diff
--- a/src/v2/ui/result-counts.ts
+++ b/src/v2/ui/result-counts.ts
@@ -10,7 +10,7 @@ export type ResultCounts = { ... }
 export function resultCounts(implementation: ImplementationProjection, run: ImplementationRunView, artifact: ResultArtifact | null): ResultCounts | null {
   const list = implementation.files;
-  if (!list) return null;
+  if (false) return null;
   const changed = list.files.filter((f) => f.status !== null);
```

## Чотири спостереження

Окремі прогони `node --import tsx --test --test-name-pattern="^<ім'я>$"`; кожен дав `ℹ tests 1`.

| Тест | Оригінал (`A`) | Варіант (`B`) |
|---|---|---|
| `T1` | pass | pass |
| `T2` | pass | **fail** |

## Ручний розрахунок і читання

Очікування до читання: `detected_by` = `[T2]` (єдиний `pass` → `fail`), `undetermined` порожній, `detections` 1, `sole` `yes`. Пояснення збігу: `T1` має непорожній список файлів, тож гілка `null` недосяжна, а `if (false)` її не змінює; `T2` перевіряє `files: null` і на варіанті звертається до `list.files` у `null`.

`osavul test-evidence` на артефакті: код 0 двічі, `cmp` виходів без розбіжностей. Вихід збігається з очікуванням: `detected_by` = `[T2]`, `undetermined` `[]`, `detections` 1, `sole` `yes`, `non_equivalence` `confirmed` (підстава `suite`), `gap` `no`. `not_measured` = `["witness"]`: свідка не вимірювали, а `validation.missing` містить лише поле `witness`. Усі чотири клітинки є в `validation.present`.

## Знахідки процедури

- Stryker 10.1.1 із найновішою `typescript` завершується `TypeError: ts.parseConfigFileTextToJson is not a function`; з `typescript` 5.9.3 працює. Версії пінують у runbook.
- Без `typescript` поряд зі Stryker він завершується `ERR_MODULE_NOT_FOUND`.
- Stryker із `command`-раннером не дає результатів окремих тестів, тому служить лише джерелом ідентичності варіанта; результати беруться з прямих прогонів. Те, чи дає `killedBy` повну відповідь за іншими раннерами та `disableBail`, цим виміром не перевірялося.
- Каталог `node_modules` у копіях — каталожне посилання на ціль. Копії не мають власних залежностей, тож ізоляція стосується лише вихідного коду.

## Межі висновку

Висновок про єдиного детектора стосується двох названих тестів, одного варіанта, ревізії `a603eeb4…` і Windows x86_64 із Node 24.21.0. Він не поширюється на інші тести файла чи проєкту, інші варіанти, інші раннери, платформи й мови. Покриття не вимірювали. Первинний артефакт зібрано вручну за контрактом v1; адаптера чи CLI збору немає.
