// Pure helpers for the OrbitStream CLI — no network, unit-tested.
export const STROOPS_PER_XLM = 10_000_000n;

export function parseXlmToStroops(input) {
  if (typeof input !== "string" || !/^\d+(\.\d{1,7})?$/.test(input.trim())) {
    throw new Error(`invalid XLM amount "${input}" (e.g. "5" or "1.5", max 7 decimals)`);
  }
  const [whole, frac = ""] = input.trim().split(".");
  const stroops = BigInt(whole) * STROOPS_PER_XLM + BigInt(frac.padEnd(7, "0") || "0");
  if (stroops <= 0n) throw new Error("amount must be greater than zero");
  return stroops;
}

export function formatStroops(stroops) {
  const value = BigInt(stroops);
  const whole = value / STROOPS_PER_XLM;
  const frac = (value % STROOPS_PER_XLM).toString().padStart(7, "0").replace(/0+$/, "");
  return frac ? `${whole}.${frac}` : `${whole}`;
}

/** Mirror of the contract's linear accrual, for display/preview only. */
export function accruedPreview({ total, checkpointAccrued = 0n, checkpointTime, end }, now) {
  total = BigInt(total); checkpointAccrued = BigInt(checkpointAccrued);
  if (now <= checkpointTime) return checkpointAccrued;
  if (now >= end) return total;
  const segment = total - checkpointAccrued;
  return checkpointAccrued + (segment * BigInt(now - checkpointTime)) / BigInt(end - checkpointTime);
}

export const STATUS_NAMES = ["Active", "Cancelled", "Completed"];

export function normalize(value) {
  if (typeof value === "bigint") return value.toString();
  if (Array.isArray(value)) return value.map(normalize);
  if (value && typeof value === "object") {
    const keys = Object.keys(value);
    if (keys.length === 1 && keys[0] === "tag") return value.tag;
    const out = {};
    for (const [k, v] of Object.entries(value)) {
      out[k] = k === "status" && typeof v === "number" ? (STATUS_NAMES[v] ?? v) : normalize(v);
    }
    return out;
  }
  return value;
}

export const explorerTxUrl = (h) => `https://stellar.expert/explorer/testnet/tx/${h}`;
export const explorerContractUrl = (c) => `https://stellar.expert/explorer/testnet/contract/${c}`;
