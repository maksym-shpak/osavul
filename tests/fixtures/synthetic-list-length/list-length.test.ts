import assert from "node:assert/strict";
import test from "node:test";
import { listLength } from "./list-length.ts";

test("listLength: список [1, 2, 3] дає 3", () => {
  assert.strictEqual(listLength([1, 2, 3]), 3);
});

test("listLength: виклик без списку дає null", () => {
  assert.strictEqual(listLength(), null);
});
