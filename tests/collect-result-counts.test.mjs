// Охороняє інваріант: результат приписується клітинці лише за однозначного завершення очікуваного тесту
// (docs/domain/entities/test-evidence.md).
import assert from "node:assert/strict";
import test from "node:test";
import { classifyObservation, parseEvents } from "../scripts/collect-result-counts.mjs";

const FILE = "tests/v2-result-counts.test.ts";
const NAME = "resultCounts: порожній список дає нулі, недоступний — null";
const ok = { tests: 1, passed: 1, failed: 0, cancelled: 0, skipped: 0, todo: 0 };
const bad = { ...ok, passed: 0, failed: 1 };
const ev = (type, o = {}) => ({ type, name: NAME, file: `/tmp/x/${FILE}`, ...o });
const summary = (counts) => ({ type: "test:summary", counts });
const run = (o) => ({ exitCode: 0, signal: null, timedOut: false, file: FILE, name: NAME, ...o });

const cases = [
  ["pass", { events: [ev("test:pass"), summary(ok)] }, { outcome: "pass" }],
  [
    "fail з помилкою тесту",
    { events: [ev("test:fail", { failureType: "testCodeFailure" }), summary(bad)], exitCode: 1 },
    { outcome: "fail" },
  ],
  [
    "лише подія файла за tests = 1",
    { events: [ev("test:pass", { name: FILE }), summary(ok)] },
    { reason: "немає завершення очікуваного тесту у файлі" },
  ],
  [
    "чужий файл",
    { events: [ev("test:pass", { file: "/tmp/x/tests/other.test.ts" }), summary(ok)] },
    { reason: "немає завершення очікуваного тесту у файлі" },
  ],
  [
    "дубль",
    { events: [ev("test:pass"), ev("test:pass"), summary(ok)] },
    { reason: "дубль завершення очікуваного тесту" },
  ],
  [
    "skip",
    { events: [ev("test:pass", { skip: true }), summary({ ...ok, skipped: 1 })] },
    { reason: "тест пропущено (skip)" },
  ],
  [
    "todo",
    { events: [ev("test:pass", { todo: true }), summary({ ...ok, todo: 1 })] },
    { reason: "тест позначено todo" },
  ],
  [
    "таймаут тесту",
    { events: [ev("test:fail", { failureType: "testTimeoutFailure" }), summary(bad)], exitCode: 1 },
    { reason: "таймаут тесту" },
  ],
  [
    "скасування",
    {
      events: [
        ev("test:fail", { failureType: "cancelledByParent" }),
        summary({ ...bad, failed: 0, cancelled: 1 }),
      ],
      exitCode: 1,
    },
    { reason: "тест скасовано" },
  ],
  [
    "збій завантаження",
    { events: [ev("test:fail", { failureType: "uncaughtException" }), summary(bad)], exitCode: 1 },
    { reason: "падіння не з коду тесту (uncaughtException)" },
  ],
  [
    "таймаут процесу",
    { events: [ev("test:pass"), summary(ok)], timedOut: true },
    { reason: "таймаут процесу" },
  ],
  ["неповний вихід", { events: parseEvents('{"type":"test:pa') }, { reason: "неповний вихід репортера" }],
  ["без підсумку", { events: [ev("test:pass")] }, { reason: "бракує єдиного підсумку запуску" }],
  [
    "pass із ненульовим кодом",
    { events: [ev("test:pass"), summary(ok)], exitCode: 1 },
    { reason: "підсумок або код завершення суперечать pass" },
  ],
  [
    "pass із підсумком двох тестів",
    { events: [ev("test:pass"), summary({ ...ok, tests: 2, passed: 2 })] },
    { reason: "підсумок або код завершення суперечать pass" },
  ],
  [
    "fail із нульовим кодом",
    { events: [ev("test:fail", { failureType: "testCodeFailure" }), summary(bad)] },
    { reason: "підсумок або код завершення суперечать fail" },
  ],
];

for (const [title, input, expected] of cases) {
  test(`допуск спостереження: ${title}`, () => {
    assert.deepEqual(classifyObservation(run(input)), expected);
  });
}
