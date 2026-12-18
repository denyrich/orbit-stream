#!/usr/bin/env node
// OrbitStream demo CLI (Stellar testnet).
//
//   node cli/stream.mjs demo     full flow: fresh friendbot accounts ->
//                                create stream -> wait -> withdraw accrued
//                                -> top_up -> cancel (split) -> read back.
//                                Writes demo-output.json with every tx hash.
//   node cli/stream.mjs get --id 0
//   node cli/stream.mjs accrued --id 0
//
// Contract id comes from deployment.json (or $ORBIT_STREAM_CONTRACT_ID).
// Demo account secrets are written mode-600 to ~/.orbit-stream-demo.json
// and never printed. Testnet only: friendbot funds are worthless.
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import {
  Address, BASE_FEE, Contract, Keypair, Networks, TransactionBuilder,
  nativeToScVal, rpc, scValToNative,
} from "@stellar/stellar-sdk";
import { explorerContractUrl, explorerTxUrl, formatStroops, normalize, parseXlmToStroops } from "./lib.mjs";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const RPC_URL = process.env.ORBIT_STREAM_RPC_URL ?? "https://soroban-testnet.stellar.org";
const XLM_SAC = "CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC";
const server = new rpc.Server(RPC_URL);

function contractId() {
  if (process.env.ORBIT_STREAM_CONTRACT_ID) return process.env.ORBIT_STREAM_CONTRACT_ID;
  const dep = JSON.parse(readFileSync(join(root, "deployment.json"), "utf8"));
  return dep.contractId;
}

const addr = (g) => new Address(g).toScVal();
const i128 = (n) => nativeToScVal(BigInt(n), { type: "i128" });
const u64 = (n) => nativeToScVal(BigInt(n), { type: "u64" });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function readCall(source, method, args) {
  const account = await server.getAccount(source);
  const tx = new TransactionBuilder(account, { fee: BASE_FEE, networkPassphrase: Networks.TESTNET })
    .addOperation(new Contract(contractId()).call(method, ...args))
    .setTimeout(60).build();
  const sim = await server.simulateTransaction(tx);
  if (rpc.Api.isSimulationError(sim)) throw new Error(`simulate ${method}: ${sim.error}`);
  return scValToNative(sim.result.retval);
}

async function writeCall(keypair, method, args) {
  const account = await server.getAccount(keypair.publicKey());
  const tx = new TransactionBuilder(account, { fee: BASE_FEE, networkPassphrase: Networks.TESTNET })
    .addOperation(new Contract(contractId()).call(method, ...args))
    .setTimeout(120).build();
  const prepared = await server.prepareTransaction(tx);
  prepared.sign(keypair);
  const sent = await server.sendTransaction(prepared);
  if (sent.status === "ERROR") throw new Error(`send ${method}: ${JSON.stringify(sent.errorResult ?? sent)}`);
  for (let i = 0; i < 40; i++) {
    const result = await server.getTransaction(sent.hash);
    if (result.status === "SUCCESS") {
      return {
        hash: sent.hash, explorer: explorerTxUrl(sent.hash), ledger: result.ledger,
        returnValue: result.returnValue ? normalize(scValToNative(result.returnValue)) : null,
      };
    }
    if (result.status === "FAILED") throw new Error(`tx ${sent.hash} failed on-chain (${method})`);
    await sleep(2000);
  }
  throw new Error(`tx ${sent.hash} not confirmed within 80s (${method})`);
}

async function friendbot(address) {
  const res = await fetch(`https://friendbot.stellar.org/?addr=${encodeURIComponent(address)}`);
  const body = await res.json().catch(() => ({}));
  if (!res.ok) throw new Error(`friendbot ${res.status}: ${JSON.stringify(body).slice(0, 200)}`);
  return body.hash ?? null;
}

async function demo() {
  const sender = Keypair.random();
  const recipient = Keypair.random();
  writeFileSync(join(homedir(), ".orbit-stream-demo.json"),
    JSON.stringify({ sender: sender.secret(), recipient: recipient.secret() }, null, 2),
    { mode: 0o600 });
  console.error(`sender    ${sender.publicKey()}`);
  console.error(`recipient ${recipient.publicKey()}`);
  console.error(`contract  ${contractId()}`);
  await friendbot(sender.publicKey());
  await friendbot(recipient.publicKey());
  await sleep(3000);

  const steps = [];
  const now = Math.floor(Date.now() / 1000);
  const start = now + 25; // buffer: ledger time must not pass start before inclusion
  const end = start + 180; // 10 XLM over 3 minutes
  const created = await writeCall(sender, "create", [
    addr(sender.publicKey()), addr(recipient.publicKey()), addr(XLM_SAC),
    i128(parseXlmToStroops("10")), u64(start), u64(end),
  ]);
  const id = Number(created.returnValue);
  steps.push({ step: "create 10 XLM / 180s", ...created });
  console.error(`stream #${id} created ${created.hash}`);

  console.error("waiting 55s for value to accrue...");
  await sleep(55_000);
  const accrued1 = await readCall(recipient.publicKey(), "accrued", [u64(id)]);
  console.error(`accrued so far: ${formatStroops(accrued1)} XLM`);
  const withdrawn = await writeCall(recipient, "withdraw", [u64(id), addr(recipient.publicKey())]);
  steps.push({ step: "withdraw accrued", accruedBeforeWithdrawStroops: String(accrued1), ...withdrawn });
  console.error(`withdrew ${formatStroops(withdrawn.returnValue)} XLM ${withdrawn.hash}`);

  const newEnd = end + 180;
  const topped = await writeCall(sender, "top_up", [
    u64(id), addr(sender.publicKey()), i128(parseXlmToStroops("5")), u64(newEnd),
  ]);
  steps.push({ step: "top_up +5 XLM, extend +180s", ...topped });
  console.error(`topped up ${topped.hash}`);

  console.error("waiting 20s, then cancel (earned -> recipient, rest -> sender)...");
  await sleep(20_000);
  const cancelled = await writeCall(sender, "cancel", [u64(id), addr(sender.publicKey())]);
  steps.push({ step: "cancel (split)", ...cancelled });
  console.error(`cancelled ${cancelled.hash} split=${JSON.stringify(cancelled.returnValue)}`);

  const finalStream = normalize(await readCall(sender.publicKey(), "get", [u64(id)]));
  const out = {
    network: "testnet",
    contractId: contractId(),
    contractExplorer: explorerContractUrl(contractId()),
    token: XLM_SAC,
    sender: sender.publicKey(),
    recipient: recipient.publicKey(),
    streamId: id,
    window: { start, end, extendedEnd: newEnd },
    steps,
    finalStream,
    ranAt: new Date().toISOString(),
  };
  writeFileSync(join(root, "demo-output.json"), JSON.stringify(out, null, 2) + "\n");
  console.log(JSON.stringify(out, null, 2));
}

const [command, ...rest] = process.argv.slice(2);
const idArg = () => {
  const i = rest.indexOf("--id");
  if (i < 0) throw new Error("pass --id <n>");
  return Number(rest[i + 1]);
};

if (command === "demo") {
  await demo();
} else if (command === "get" || command === "accrued" || command === "withdrawable") {
  // Any funded account can be the simulation source; reuse deployment payer.
  const dep = JSON.parse(readFileSync(join(root, "deployment.json"), "utf8"));
  const value = await readCall(dep.deployer, command, [u64(idArg())]);
  console.log(JSON.stringify(normalize(value), null, 2));
} else {
  console.error("usage: stream.mjs demo | get --id N | accrued --id N | withdrawable --id N");
  process.exit(1);
}
