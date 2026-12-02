# Корпус «Докази про тести»

Синтетичний артефакт `test-evidence` 1 з тестами A і B. Очікування задано вручну, незалежно від реалізації.

## Файли

- `complete.json` — A і B проходять на оригіналі.
  - `v1`: A падає, B проходить; окремий свідок `w1` проходить на обох версіях. Єдиний детектор A: `detections` 1, `sole` `yes`, підстава `suite`, `gap` `no`. Свідок виміряний, але нічого не підтверджує, тому лишається в `validation.present`, а не в `not_measured`.
  - `v2`: A і B проходять, свідок `w2` проходить на оригіналі й падає на варіанті. `detections` 0, `sole` `no`, підстава `witness`, `gap` `confirmed` лише для набору A і B.
- `complete.expected.json` — повний золотий вихід для обох варіантів.
- `conflicting-pair.json` — те саме з додатковим протилежним результатом A на `v1`; весь артефакт відхиляється.
- `expected.tsv` — UTF-8, поля через табуляцію, перший рядок — заголовок. Колонки: `input` (файл входу), `golden` (золотий файл або `-`), `error` (категорія помилки або `-`), `test`, `side` (`original` чи `variant`), `variant` — адреса повтореної пари для помилки.
- `missing-b.json` — як `complete.json`, але з `v1` вилучено лише результат B. A лишається детектором (`detected_by` `["A"]`, підстава `suite`, `gap` `no`), B у `scope` і `undetermined`, тому `detections` `null`, `sole` `unknown`. У `validation.missing` та `incomparable` — B на стороні `variant`; `not_measured` порожній, бо групу результатів виміряно частково.
- `no-witness.json` — як `complete.json`, але з `v2` вилучено лише свідка. `detections` 0, `sole` `no`, `basis` порожній, `non_equivalence` і `gap` `unknown`. `not_measured` називає `witness`, а `validation.missing` вказує на поле `variants[v2].witness`.
- `*.expected.json` для цих пар повні; `v2` у `missing-b` і `v1` у `no-witness` збігаються з `complete.expected.json`.
