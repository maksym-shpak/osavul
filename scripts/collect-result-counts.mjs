// Зовнішній збирач спостережень resultCounts (ADR-0001, ADR-0009): виконання коду Руни належить сценарію, а не Осавулу.
// Модуль працює як CLI, як репортер `node --test-reporter` і як бібліотека з правилом допуску спостереження.

import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { performance } from "node:perf_hooks";
import { fileURLToPath, pathToFileURL } from "node:url";

export const BASE_REVISION = "a603eeb4fd1dd096df016d3c468213cbd741115b";
export const TEST_FILE = "tests/v2-result-counts.test.ts";
export const TEST_NAMES = [
  "resultCounts: числа повного списку, відкриті зауваження й файлові коментарі поточного запуску",
  "resultCounts: порожній список дає нулі, недоступний — null",
];
export const VARIANT_ID = "src/v2/ui/result-counts.ts:13:7: ConditionalExpression replace !list with false";
export const VARIANT_EDIT = {
  path: "src/v2/ui/result-counts.ts",
  line: 13,
  start: 7,
  end: 12,
  expected: "!list",
  replacement: "false",
};
const EXPECTED = { node: "24.21.0", tsx: "4.23.15" };
const TEST_TIMEOUT_MS = 120_000;
const LOCKFILES = ["package-lock.json", "npm-shrinkwrap.json", "pnpm-lock.yaml", "yarn.lock", "bun.lock", "bun.lockb"];

const testId = (name) => `${TEST_FILE} > ${name}`;

const RELEVANT = new Set(["test:pass", "test:fail", "test:summary"]);

/** Репортер node:test: пише по одному JSON на рядок лише для подій, потрібних для допуску. */
export default async function* reporter(source) {
  for await (const { type, data } of source) {
    if (!RELEVANT.has(type)) continue;
    const error = data.details?.error;
    yield `${JSON.stringify({
      type,
      name: data.name,
      file: data.file,
      nesting: data.nesting,
      skip: data.skip,
      todo: data.todo,
      failureType: error?.failureType ?? error?.cause?.failureType,
      counts: data.counts,
    })}\n`;
  }
}

/** Розбирає вивід репортера; повертає null, якщо рядок не є повною подією (обірваний вивід). */
export function parseEvents(text) {
  const events = [];
  for (const line of text.split("\n")) {
    if (line === "") continue;
    try {
      events.push(JSON.parse(line));
    } catch {
      return null;
    }
  }
  return events;
}

const sameFile = (actual, expected) =>
  typeof actual === "string" && actual.replaceAll("\\", "/").endsWith(expected);

/**
 * Рішення для однієї клітинки «копія × тест». Повертає `{ outcome }` лише за однозначного
 * завершення очікуваного тесту; інакше `{ reason }`.
 * Подія з іменем файла приходить від оболонки файла й може мати tests = 1 навіть без збігу,
 * тому самих лічильників для допуску замало.
 */
export function classifyObservation({ events, exitCode, signal, timedOut, file, name }) {
  if (timedOut) return { reason: "таймаут процесу" };
  if (signal) return { reason: `процес завершено сигналом ${signal}` };
  if (!Array.isArray(events)) return { reason: "неповний вихід репортера" };

  const summaries = events.filter((e) => e.type === "test:summary" && e.file === undefined);
  if (summaries.length !== 1) return { reason: "бракує єдиного підсумку запуску" };
  const counts = summaries[0].counts ?? {};

  const own = events.filter(
    (e) => e.type !== "test:summary" && e.name === name && sameFile(e.file, file),
  );
  if (own.length === 0) return { reason: "немає завершення очікуваного тесту у файлі" };
  if (own.length > 1) return { reason: "дубль завершення очікуваного тесту" };
  const [event] = own;

  if (event.skip) return { reason: "тест пропущено (skip)" };
  if (event.todo) return { reason: "тест позначено todo" };
  if (counts.cancelled > 0 || event.failureType === "cancelledByParent") {
    return { reason: "тест скасовано" };
  }
  if (event.failureType === "testTimeoutFailure") return { reason: "таймаут тесту" };

  const single = counts.tests === 1 && counts.skipped === 0 && counts.todo === 0;
  if (event.type === "test:pass") {
    if (!(single && counts.passed === 1 && counts.failed === 0 && exitCode === 0)) {
      return { reason: "підсумок або код завершення суперечать pass" };
    }
    return { outcome: "pass" };
  }
  if (event.failureType !== "testCodeFailure") {
    return { reason: `падіння не з коду тесту (${event.failureType ?? "невідомо"})` };
  }
  if (!(single && counts.failed === 1 && counts.passed === 0 && exitCode === 1)) {
    return { reason: "підсумок або код завершення суперечать fail" };
  }
  return { outcome: "fail" };
}

/**
 * Замінює зріз `[start, end)` рядка `line` (нумерація від одиниці) у байтах файла. Усе поза зрізом,
 * зокрема `\r\n`, лишається побайтово тим самим. За розбіжності кидає помилку з усіма координатами.
 */
export function applyVariant(bytes, { path: file, line, start, end, expected, replacement }) {
  const coords = `${file}:${line}:${start}-${end}`;
  const fail = (actual) => {
    throw new Error(
      `розбіжність зрізу варіанта: ${coords}; очікувано ${JSON.stringify(expected)}, фактично ${JSON.stringify(actual)}`,
    );
  };
  let offset = 0;
  for (let n = 1; n < line; n++) {
    const nl = bytes.indexOf(0x0a, offset);
    if (nl < 0) return fail("<рядка немає>");
    offset = nl + 1;
  }
  if (offset > bytes.length) return fail("<рядка немає>");
  let lineEnd = bytes.indexOf(0x0a, offset);
  if (lineEnd < 0) lineEnd = bytes.length;
  // \r належить закінченню рядка, а не стовпцям.
  const contentEnd = lineEnd > offset && bytes[lineEnd - 1] === 0x0d ? lineEnd - 1 : lineEnd;
  const text = bytes.subarray(offset, contentEnd).toString("utf8");
  const actual = text.slice(start - 1, end - 1);
  if (actual !== expected) return fail(actual);
  const before = Buffer.from(text.slice(0, start - 1), "utf8");
  const after = Buffer.from(text.slice(end - 1), "utf8");
  if (before.length + Buffer.byteLength(actual) + after.length !== contentEnd - offset) {
    return fail("<рядок не є коректним UTF-8>");
  }
  return Buffer.concat([
    bytes.subarray(0, offset),
    before,
    Buffer.from(replacement, "utf8"),
    after,
    bytes.subarray(contentEnd),
  ]);
}

/**
 * Перетворює чотири адресовані виходи процесів на v1-артефакт і список пропусків. Єдина точка, через яку
 * проходять і реальні прогони, і локальні приклади в перевірках.
 */
export function assembleEvidence(outputs) {
  const original = [];
  const results = [];
  const skipped = [];
  for (const out of outputs) {
    const name = TEST_NAMES[out.test];
    const verdict = classifyObservation({ ...out, file: TEST_FILE, name });
    if (verdict.outcome === undefined) {
      skipped.push({ side: out.side, test_id: testId(name), reason: verdict.reason });
      continue;
    }
    (out.side === "original" ? original : results).push({ test_id: testId(name), outcome: verdict.outcome });
  }
  const artifact = {
    version: 1,
    base_revision: BASE_REVISION,
    tests: TEST_NAMES.map(testId),
    original,
    variants: [{ id: VARIANT_ID, results }],
  };
  return { artifact, skipped };
}

const MEASURED_PHASES = {
  input_checks: true,
  copies_preparation: true,
  variant_processing: true,
  test_runs: true,
  first_read_and_report_write: true,
  environment_preparation: false,
  dependency_install: false,
  reader_build: false,
  cmp_reread: false,
};

/**
 * Пише artifact.json, викликає читач і зберігає його stdout побайтово як report.json. За помилки читача
 * артефакт і діагностика (у run.json) лишаються, report.json не створюється, кидається помилка.
 */
export function writeEvidence({ out, osavul, outputs, startedAt, readerSha, environment }) {
  const { artifact, skipped } = assembleEvidence(outputs);
  const artifactPath = path.join(out, "artifact.json");
  writeFileSync(artifactPath, `${JSON.stringify(artifact, null, 2)}\n`);

  const read = spawnSync(osavul, ["test-evidence", artifactPath], { maxBuffer: 64 * 1024 * 1024 });
  const readerOk = !read.error && read.status === 0;
  if (readerOk) writeFileSync(path.join(out, "report.json"), read.stdout);
  const durationMs = Math.round(performance.now() - startedAt);

  const run = {
    target_sha: BASE_REVISION,
    reader_sha: readerSha,
    platform: process.platform,
    arch: process.arch,
    ...environment,
    execution: {
      runner: "node --import tsx --test",
      timeout_ms: TEST_TIMEOUT_MS,
      processes: "по одному на пару «копія × тест»",
      network: "не потрібна після підготовки",
    },
    skipped,
    measured_phases: MEASURED_PHASES,
    duration: { value: durationMs, unit: "ms" },
    reader: readerOk
      ? { exit_code: 0 }
      : {
          exit_code: read.status,
          signal: read.signal,
          error: read.error?.message ?? null,
          stderr: read.stderr?.toString("utf8") ?? "",
        },
  };
  writeFileSync(path.join(out, "run.json"), `${JSON.stringify(run, null, 2)}\n`);
  if (!readerOk) {
    throw new Error(
      `читач OSAVUL завершився невдало (код ${read.status ?? read.error?.code}): ${run.reader.stderr.trim()}`,
    );
  }
  return { artifact, skipped, run };
}

const escapeRegex = (text) => text.replace(/[.*+?^${}()|[\]\\/-]/g, "\\$&");

function git(cwd, args) {
  return execFileSync("git", args, { cwd, stdio: ["ignore", "pipe", "pipe"], maxBuffer: 64 * 1024 * 1024 });
}

class InputError extends Error {
  constructor(input, message) {
    super(`вхід ${input}: ${message}`);
  }
}

function parseArgs(argv) {
  const args = {};
  for (let i = 0; i < argv.length; i += 2) {
    const key = argv[i];
    if (!["--rune", "--osavul", "--out"].includes(key) || argv[i + 1] === undefined) {
      throw new InputError("аргументи", "очікується --rune <шлях> --osavul <шлях> --out <новий каталог>");
    }
    args[key.slice(2)] = path.resolve(argv[i + 1]);
  }
  for (const k of ["rune", "osavul", "out"]) {
    if (!args[k]) throw new InputError(k.toUpperCase(), `не задано --${k}`);
  }
  return args;
}

/** Перевірки до першого запуску; кожна розбіжність називає вхід. Повертає відомості для run.json. */
function checkInputs({ rune, osavul, out }) {
  if (existsSync(out)) throw new InputError("OUT", `${out} уже існує; потрібен новий шлях`);
  if (!existsSync(rune)) throw new InputError("RUNE", `${rune} не існує`);
  try {
    git(rune, ["cat-file", "-e", `${BASE_REVISION}^{commit}`]);
  } catch {
    throw new InputError("RUNE", `у ${rune} немає Git-об’єкта ${BASE_REVISION}`);
  }
  if (!existsSync(osavul)) throw new InputError("OSAVUL", `${osavul} не існує; зберіть читач за runbook`);
  const readerSha = process.env.OSAVUL_SHA ?? "";
  if (!/^[0-9a-f]{40}$/.test(readerSha)) {
    throw new InputError("OSAVUL_SHA", "потрібен повний SHA збірки читача, зафіксований під час збірки");
  }
  if (process.platform !== "linux" || process.arch !== "x64") {
    throw new InputError("платформа", `потрібні Linux x86_64, фактично ${process.platform} ${process.arch}`);
  }
  if (process.versions.node !== EXPECTED.node) {
    throw new InputError("Node", `потрібна ${EXPECTED.node}, фактично ${process.versions.node}`);
  }

  const tree = git(rune, ["ls-tree", "--name-only", BASE_REVISION]).toString("utf8").split("\n");
  const locks = LOCKFILES.filter((f) => tree.includes(f));
  if (locks.length !== 1) {
    throw new InputError("RUNE", `у дереві ${BASE_REVISION} має бути один lock-файл, знайдено: ${locks.join(", ") || "жодного"}`);
  }
  const lock = locks[0];
  const lockPath = path.join(rune, lock);
  if (!existsSync(lockPath) || !readFileSync(lockPath).equals(git(rune, ["show", `${BASE_REVISION}:${lock}`]))) {
    throw new InputError("RUNE", `${lock} підготовленої копії відрізняється від lock-файла коміту ${BASE_REVISION}`);
  }
  const modules = path.join(rune, "node_modules");
  if (!existsSync(modules)) throw new InputError("RUNE", `немає підготовлених залежностей ${modules}`);
  return { readerSha, lock, modules: realpathSync(modules) };
}

/** Версія й розташування tsx, які справді завантажує `--import tsx` з каталогу копії. */
export function loadedTsx(copy, modules) {
  const probe = spawnSync(
    process.execPath,
    // `import.meta` змушує Node трактувати вираз як ESM, а `-p` для ESM відхиляється (ERR_EVAL_ESM_CANNOT_PRINT).
    ["--import", "tsx", "--input-type=module", "-e", "console.log(import.meta.resolve('tsx'))"],
    { cwd: copy, encoding: "utf8" },
  );
  const entry = probe.status === 0 ? probe.stdout.trim() : "";
  if (!entry.startsWith("file:")) {
    throw new InputError("tsx", `не вдалося завантажити tsx з ${copy}: ${probe.stderr.trim()}`);
  }
  let dir = path.dirname(realpathSync(fileURLToPath(entry)));
  for (; dir !== path.dirname(dir); dir = path.dirname(dir)) {
    const pkg = path.join(dir, "package.json");
    if (existsSync(pkg) && JSON.parse(readFileSync(pkg, "utf8")).name === "tsx") {
      const version = JSON.parse(readFileSync(pkg, "utf8")).version;
      if (version !== EXPECTED.tsx) throw new InputError("tsx", `потрібна ${EXPECTED.tsx}, завантажено ${version} (${dir})`);
      if (!dir.startsWith(modules + path.sep)) throw new InputError("tsx", `завантажено ${dir} поза ${modules}`);
      return version;
    }
  }
  throw new InputError("tsx", `не знайдено package.json пакета tsx для ${entry}`);
}

function prepareCopy(tmp, label, rune, modules) {
  const dir = path.join(tmp, label);
  git(tmp, ["clone", "-q", "--local", "--no-checkout", rune, dir]);
  git(dir, ["checkout", "-q", "--detach", BASE_REVISION]);
  const sha = git(dir, ["rev-parse", "HEAD"]).toString("utf8").trim();
  if (sha !== BASE_REVISION) throw new InputError("RUNE", `копія ${label} на ${sha}, очікувано ${BASE_REVISION}`);
  symlinkSync(modules, path.join(dir, "node_modules"), "dir");
  return dir;
}

function runTest(copy, side, test) {
  const pattern = `/^${escapeRegex(TEST_NAMES[test])}$/`;
  const r = spawnSync(
    process.execPath,
    [
      "--import", "tsx",
      "--test",
      "--test-reporter", fileURLToPath(import.meta.url),
      "--test-reporter-destination", "stdout",
      "--test-name-pattern", pattern,
      TEST_FILE,
    ],
    { cwd: copy, encoding: "utf8", timeout: TEST_TIMEOUT_MS, maxBuffer: 64 * 1024 * 1024 },
  );
  const timedOut = r.error?.code === "ETIMEDOUT";
  if (r.error && !timedOut) throw new Error(`не вдалося запустити тест ${side}/${test}: ${r.error.message}`);
  return { side, test, events: parseEvents(r.stdout ?? ""), exitCode: r.status, signal: r.signal, timedOut };
}

/** Повний збір: перевірки, копії, варіант, чотири запуски, запис OUT. Відлік іде від входу. */
export function collect(args) {
  const startedAt = performance.now();
  const info = checkInputs(args);
  mkdirSync(args.out);
  const tmp = mkdtempSync(path.join(tmpdir(), "collect-result-counts-"));
  try {
    const copies = { original: prepareCopy(tmp, "A", args.rune, info.modules), variant: prepareCopy(tmp, "B", args.rune, info.modules) };
    const tsx = [loadedTsx(copies.original, info.modules), loadedTsx(copies.variant, info.modules)];
    const target = path.join(copies.variant, VARIANT_EDIT.path);
    writeFileSync(target, applyVariant(readFileSync(target), VARIANT_EDIT));

    const outputs = [];
    for (const side of ["original", "variant"]) {
      for (const test of [0, 1]) outputs.push(runTest(copies[side], side, test));
    }
    return writeEvidence({
      out: args.out,
      osavul: args.osavul,
      outputs,
      startedAt,
      readerSha: info.readerSha,
      environment: {
        versions: {
          node: process.versions.node,
          tsx: tsx[0],
          git: git(tmp, ["--version"]).toString("utf8").trim(),
        },
        preparation: {
          lockfile: info.lock,
          dependencies: "node_modules підготовленої Руни підключено каталожним посиланням до обох копій",
          copies: "git clone --local --no-checkout + checkout --detach",
          variant: VARIANT_ID,
        },
      },
    });
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
}

const isMain = (() => {
  try {
    return realpathSync(process.argv[1]) === realpathSync(fileURLToPath(import.meta.url));
  } catch {
    return false;
  }
})();
if (isMain) {
  try {
    const { skipped } = collect(parseArgs(process.argv.slice(2)));
    for (const s of skipped) console.error(`пропуск ${s.side} | ${s.test_id}: ${s.reason}`);
  } catch (e) {
    console.error(`помилка: ${e.message}`);
    process.exit(1);
  }
}
