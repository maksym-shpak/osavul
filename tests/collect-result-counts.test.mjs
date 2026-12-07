// Охороняє інваріант: результат приписується клітинці лише за однозначного завершення очікуваного тесту
// (docs/domain/entities/test-evidence.md).
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { chmodSync, existsSync, realpathSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { performance } from "node:perf_hooks";
import test from "node:test";
import { fileURLToPath } from "node:url";
import {
  applyVariant,
  classifyObservation,
  loadedTsx,
  parseEvents,
  TEST_FILE,
  TEST_NAMES,
  VARIANT_EDIT,
  writeEvidence,
} from "../scripts/collect-result-counts.mjs";

const SCRIPT = fileURLToPath(new URL("../scripts/collect-result-counts.mjs", import.meta.url));
const SHA = "a".repeat(40);
const tmp = () => mkdtempSync(path.join(tmpdir(), "collect-test-"));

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


const SOURCE = `l1\r\nl2\nl3\n${"\n".repeat(9)}  if (!list) return; // ж\r\nкінець\r\n`;
const edit = { ...VARIANT_EDIT, line: 13, start: 7, end: 12 };

test("заміна зрізу змінює лише п’ять байтів і зберігає закінчення рядків", () => {
  const bytes = Buffer.from(SOURCE);
  const out = applyVariant(bytes, edit);
  assert.equal(out.toString(), SOURCE.replace("!list", "false"));
  assert.equal(out.length, bytes.length);
});

test("розбіжність зрізу називає шлях, координати та обидва зрізи", () => {
  const changed = Buffer.from(SOURCE.replace("!list", "list!"));
  assert.throws(
    () => applyVariant(changed, edit),
    (e) => [edit.path, "13:7-12", '"!list"', '"list!"'].every((part) => e.message.includes(part)),
  );
  assert.throws(() => applyVariant(Buffer.from("один\n"), edit), /рядка немає/);
});


const passOutput = (side, index) => ({
  side,
  test: index,
  events: [
    { type: "test:pass", name: TEST_NAMES[index], file: `/tmp/x/${TEST_FILE}` },
    summary(ok),
  ],
  exitCode: 0,
  signal: null,
  timedOut: false,
});
const failOutput = (side, index) => ({
  side,
  test: index,
  events: [
    { type: "test:fail", name: TEST_NAMES[index], file: `/tmp/x/${TEST_FILE}`, failureType: "testCodeFailure" },
    summary({ ...ok, passed: 0, failed: 1 }),
  ],
  exitCode: 1,
  signal: null,
  timedOut: false,
});
const environment = { versions: {}, preparation: {} };
const json = (file) => JSON.parse(readFileSync(file, "utf8"));

test("відсутній T1 на варіанті: пропуск має адресу, решта спостережень доходить до звіту", () => {
  const osavul = process.env.OSAVUL;
  assert.ok(osavul, "відсутній вхід OSAVUL: зберіть читач за runbook і задайте шлях до бінарника");
  const out = tmp();
  const emptyT1 = { ...passOutput("variant", 0), events: [{ type: "test:pass", name: TEST_FILE, file: `/tmp/x/${TEST_FILE}` }, summary(ok)] };
  writeEvidence({
    out,
    osavul,
    startedAt: performance.now(),
    readerSha: SHA,
    environment,
    outputs: [passOutput("original", 0), passOutput("original", 1), emptyT1, failOutput("variant", 1)],
  });

  const run = json(path.join(out, "run.json"));
  assert.deepEqual(run.skipped, [
    { side: "variant", test_id: `${TEST_FILE} > ${TEST_NAMES[0]}`, reason: "немає завершення очікуваного тесту у файлі" },
  ]);
  assert.equal(run.duration.unit, "ms");

  const artifact = json(path.join(out, "artifact.json"));
  assert.equal(artifact.tests.length, 2);
  assert.deepEqual(artifact.original.map((r) => r.outcome), ["pass", "pass"]);
  assert.deepEqual(artifact.variants[0].results.map((r) => r.outcome), ["fail"]);

  const fact = json(path.join(out, "report.json")).facts[0];
  const t1 = `${TEST_FILE} > ${TEST_NAMES[0]}`;
  const t2 = `${TEST_FILE} > ${TEST_NAMES[1]}`;
  assert.deepEqual(fact.detected_by, [t2]);
  assert.deepEqual(fact.undetermined, [t1]);
  assert.equal(fact.detections, null);
  assert.equal(fact.sole, "unknown");
  const addr = (m) => m.role === "test" && m.id === t1 && m.side === "variant";
  assert.ok(fact.validation.missing.some(addr));
  assert.ok(fact.validation.missing.some((m) => m.role === "witness"));
  assert.ok(fact.validation.incomparable.some(addr));
});

test("помилка читача: артефакт і діагностика збережені, report.json немає", () => {
  const out = tmp();
  const fake = path.join(tmp(), "reader.sh");
  writeFileSync(fake, "#!/bin/sh\necho діагностика читача >&2\nexit 3\n");
  chmodSync(fake, 0o755);
  assert.throws(
    () =>
      writeEvidence({
        out,
        osavul: fake,
        startedAt: performance.now(),
        readerSha: SHA,
        environment,
        outputs: [passOutput("original", 0), passOutput("original", 1), passOutput("variant", 0), failOutput("variant", 1)],
      }),
    /діагностика читача/,
  );
  assert.ok(existsSync(path.join(out, "artifact.json")));
  assert.ok(!existsSync(path.join(out, "report.json")));
  const run = json(path.join(out, "run.json"));
  assert.equal(run.reader.exit_code, 3);
  assert.match(run.reader.stderr, /діагностика читача/);
});


const cli = (args, env = { OSAVUL_SHA: SHA }) => {
  const { OSAVUL_SHA: _inherited, ...base } = process.env;
  return spawnSync(process.execPath, [SCRIPT, ...args], { encoding: "utf8", env: { ...base, ...env } });
};

test("CLI: зайнятий OUT і RUNE без потрібного об’єкта зупиняють збір з назвою входу", () => {
  const base = tmp();
  const out = path.join(base, "out");
  mkdirSync(out);
  writeFileSync(path.join(out, "keep.txt"), "x");
  const busy = cli(["--rune", base, "--osavul", process.execPath, "--out", out]);
  assert.equal(busy.status, 1);
  assert.match(busy.stderr, /вхід OUT/);
  assert.equal(readFileSync(path.join(out, "keep.txt"), "utf8"), "x");

  const rune = path.join(base, "rune");
  mkdirSync(rune);
  spawnSync("git", ["init", "-q", rune]);
  const missing = cli(["--rune", rune, "--osavul", process.execPath, "--out", path.join(base, "new")]);
  assert.equal(missing.status, 1);
  assert.match(missing.stderr, /вхід RUNE/);
  assert.ok(!existsSync(path.join(base, "new")));
});

test("перевірка tsx: процес Node друкує шлях підключеного пакета й приймає потрібну версію", () => {
  const copy = tmp();
  const pkg = path.join(copy, "node_modules", "tsx");
  mkdirSync(pkg, { recursive: true });
  writeFileSync(path.join(pkg, "package.json"), JSON.stringify({ name: "tsx", version: "4.23.15", exports: "./index.mjs" }));
  writeFileSync(path.join(pkg, "index.mjs"), "export {};\n");
  assert.equal(loadedTsx(copy, realpathSync(path.join(copy, "node_modules"))), "4.23.15");
});

test("CLI: --synthetic несумісний з --rune і не приймає значення", () => {
  const base = tmp();
  const out = path.join(base, "new");
  const conflict = cli(["--synthetic", "--rune", base, "--osavul", process.execPath, "--out", out]);
  assert.equal(conflict.status, 1);
  assert.match(conflict.stderr, /вхід аргументи.*--synthetic несумісний з --rune/);
  const withValue = cli(["--synthetic", "x", "--osavul", process.execPath, "--out", out]);
  assert.equal(withValue.status, 1);
  assert.match(withValue.stderr, /вхід аргументи/);
  const noReader = cli(["--synthetic", "--out", out], {});
  assert.match(noReader.stderr, /вхід OSAVUL/);
  assert.ok(!existsSync(out));
});

test("CLI: синтетичний збір дає чотири завершення, ідентичність входів і єдиного детектора", () => {
  const osavul = process.env.OSAVUL;
  assert.ok(osavul, "відсутній вхід OSAVUL: зберіть читач за runbook і задайте шлях до бінарника");
  const out = path.join(tmp(), "out");
  // TMPDIR усередині проєкту CommonJS: копії не повинні успадковувати його область пакета.
  const project = tmp();
  writeFileSync(path.join(project, "package.json"), '{"type":"commonjs"}\n');
  const scratch = path.join(project, "scratch");
  mkdirSync(scratch);
  const r = cli(["--synthetic", "--osavul", osavul, "--out", out], { TMPDIR: scratch });
  assert.equal(r.status, 0, r.stderr);

  const fixtureDir = fileURLToPath(new URL("./fixtures/synthetic-list-length/", import.meta.url));
  const files = ["list-length.test.ts", "list-length.ts"];
  const pairs = files.map((f) => [f, createHash("sha256").update(readFileSync(path.join(fixtureDir, f))).digest("hex")]);
  const hash = `sha256:${createHash("sha256").update(JSON.stringify(pairs)).digest("hex")}`;
  const t1 = "list-length.test.ts > listLength: список [1, 2, 3] дає 3";
  const t2 = "list-length.test.ts > listLength: виклик без списку дає null";
  const variant = "list-length.ts:2:34: replace null with 0";

  const artifact = json(path.join(out, "artifact.json"));
  assert.equal(artifact.base_revision, hash);
  assert.deepEqual(artifact.tests, [t1, t2]);
  assert.equal(artifact.variants[0].id, variant);
  const outcomes = (rs) => rs.map((x) => [x.test_id, x.outcome]);
  assert.deepEqual(outcomes(artifact.original), [[t1, "pass"], [t2, "pass"]]);
  assert.deepEqual(outcomes(artifact.variants[0].results), [[t1, "pass"], [t2, "fail"]]);

  const run = json(path.join(out, "run.json"));
  assert.equal(run.target_sha, hash);
  assert.equal(run.fixture.content_hash, hash);
  assert.deepEqual(run.skipped, []);
  assert.deepEqual(run.variant_edit, { path: "list-length.ts", line: 2, start: 34, end: 38, expected: "null", replacement: "0" });
  assert.equal(run.duration.unit, "ms");
  const cells = run.processes.map((p) => [p.side, p.test_id, p.admitted, p.exit_code, p.copy]);
  assert.deepEqual(cells, [
    ["original", t1, "pass", 0, "A"],
    ["original", t2, "pass", 0, "A"],
    ["variant", t1, "pass", 0, "B"],
    ["variant", t2, "fail", 1, "B"],
  ]);
  assert.deepEqual(run.processes[3].events[0].assertion, { actual: "0", expected: "null" });

  const fact = json(path.join(out, "report.json")).facts[0];
  assert.equal(fact.scope.base_revision, hash);
  assert.equal(fact.scope.variant, variant);
  assert.deepEqual(fact.scope.tests, [t2, t1]);
  assert.equal(fact.criteria.detection, "pass_on_original_and_fail_on_variant");
  const present = fact.validation.present.map((m) => [m.id, m.side, m.outcome]);
  for (const cell of [[t1, "original", "pass"], [t1, "variant", "pass"], [t2, "original", "pass"], [t2, "variant", "fail"]]) {
    assert.ok(present.some((p) => p.join() === cell.join()), cell.join());
  }
  assert.ok(fact.validation.missing.every((m) => m.role === "witness"));
  assert.deepEqual(fact.validation.incomparable, []);
  assert.deepEqual(fact.undetermined, []);
  assert.deepEqual(fact.detected_by, [t2]);
  assert.equal(fact.detections, 1);
  assert.equal(fact.sole, "yes");
  assert.ok(fact.not_measured.includes("witness"));
});
