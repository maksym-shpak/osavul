// Зовнішній збирач спостережень resultCounts (ADR-0001, ADR-0009): виконання коду Руни належить сценарію, а не Осавулу.
// Цей модуль працює і як репортер `node --test-reporter`, і як бібліотека з правилом допуску спостереження.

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
