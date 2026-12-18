import { test } from "node:test";
import assert from "node:assert/strict";
import { parseXlmToStroops, formatStroops, accruedPreview } from "./lib.mjs";

test("parse/format XLM", () => {
  assert.equal(parseXlmToStroops("10"), 100_000_000n);
  assert.equal(parseXlmToStroops("1.5"), 15_000_000n);
  assert.equal(parseXlmToStroops("0.0000001"), 1n);
  assert.throws(() => parseXlmToStroops("0"));
  assert.throws(() => parseXlmToStroops("-1"));
  assert.throws(() => parseXlmToStroops("1.12345678"));
  assert.equal(formatStroops(100_000_000n), "10");
  assert.equal(formatStroops(15_000_000n), "1.5");
  assert.equal(formatStroops(1n), "0.0000001");
});

test("accruedPreview mirrors contract math", () => {
  const s = { total: 100_000_000n, checkpointTime: 1000, end: 2000 };
  assert.equal(accruedPreview(s, 999), 0n);
  assert.equal(accruedPreview(s, 1250), 25_000_000n);
  assert.equal(accruedPreview(s, 2000), 100_000_000n);
  assert.equal(accruedPreview(s, 9999), 100_000_000n);
  // After a top-up checkpoint: 5 earned, total now 20, segment to t=3000.
  const t = { total: 200_000_000n, checkpointAccrued: 50_000_000n, checkpointTime: 1500, end: 3000 };
  assert.equal(accruedPreview(t, 1500), 50_000_000n);
  assert.equal(accruedPreview(t, 2250), 125_000_000n);
});
