# OrbitStream — per-second salary streaming on Stellar

**Get paid every second, not every month.** OrbitStream is a Soroban smart
contract plus a demo CLI that streams SEP-41 tokens (XLM by default) from a
sender to a recipient linearly over time. The recipient can withdraw
everything earned so far at any moment — no invoice, no approval step, no
waiting for payday.

Built for **Stellar Hacks: Full Orbit** (Dec 2026). Live on testnet below;
every demo step is a real transaction you can verify on the explorer.

## The problem

Monthly payroll makes remote workers and AI agents float a month of labour
and then trust the payer to actually send. Paying up-front flips the risk.
Lump-sum escrow helps for one-off deliverables, but salaries, retainers,
subscriptions and agent-uptime pay are not deliverables — they are *time*.

## How OrbitStream works

1. **Create.** The sender deposits the full amount into the contract for a
   recipient over `[start, end]`. The recipient can verify on-chain that
   the money is locked before starting work. `start` may be in the future
   (scheduled payroll).
2. **Accrue + withdraw.** Value accrues linearly per second.
   `withdraw()` pays the recipient everything accrued minus prior
   withdrawals, whenever they call it. `accrued()` / `withdrawable()` are
   free view calls (simulate, no fee) so agents/UIs can poll earnings.
3. **Top up.** The sender can `top_up(amount, new_end)` to renew without
   redeploying. Accrual is **checkpointed** at that instant, so
   already-earned seconds are never repriced by the new rate.
4. **Cancel.** Either party can end the stream: the recipient instantly
   receives accrued-but-unwithdrawn funds, the sender reclaims only the
   unstreamed remainder. Earned seconds can't be clawed back; unearned
   seconds are never paid.

No admin, no fee, no upgrade key. Funds only ever move to that stream's
sender or recipient. Every transition emits a typed contract event
(`Created`, `Withdrawn`, `ToppedUp`, `Cancelled`) for indexers/agents.

### Why not escrow?

Escrow releases on a *deliverable* (proof, approval, arbiter). Streaming
releases on *time itself* — the right primitive when what's being bought
is hours, uptime or access. OrbitStream is a separate contract with a
separate mechanism: linear accrual, checkpointed top-ups, and a
cancel-split, none of which exist in a proof-gated escrow.

## Live on Stellar testnet

| | |
|---|---|
| Contract | [`CBYEODKEYTY2I5UDZ3I2OOI7IDA2WMYLKA4HJYETIYFL2QIRDZJ5UIFF`](https://stellar.expert/explorer/testnet/contract/CBYEODKEYTY2I5UDZ3I2OOI7IDA2WMYLKA4HJYETIYFL2QIRDZJ5UIFF) |
| Network | Stellar testnet (Soroban RPC `https://soroban-testnet.stellar.org`) |
| Token in demo | XLM Stellar Asset Contract `CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC` |
| Sender (demo) | `GBU7OYDXLXE6DQXTLBU26UBU4ZJBUD253IFZYQWIXETTA2EGFLFVOHQU` |
| Recipient (demo) | `GAREQ2PTOTHMVWNW26USPGV6NKS2MR4W7AF3SCUIDBA56SYDSJTYYYDY` |
| WASM upload | [`b5159389658a…`](https://stellar.expert/explorer/testnet/tx/b5159389658a75ef119d4b14448e200e538d56b480477dd915bcb4ff4345359c) |
| Deploy | [`a9ed5d8646c7…`](https://stellar.expert/explorer/testnet/tx/a9ed5d8646c781207b89899af48d9e28ff57617764bae2ec41597857b4c4cafa) |

Demo run — one stream, full lifecycle (10 XLM / 180s, withdraw mid-stream,
+5 XLM top-up with extension, then cancel-split). Raw output:
[`demo-output.json`](demo-output.json), deployment record:
[`deployment.json`](deployment.json).

| Step | Result | Transaction |
|---|---|---|
| create 10 XLM / 180s | stream #0 | [`63e8575bb567…`](https://stellar.expert/explorer/testnet/tx/63e8575bb567cf1fd44387c43a41e295d1a2893828171e470e2643c56e4e82b9) |
| withdraw accrued | 2.3333333 XLM to recipient | [`f7ae956efcd3…`](https://stellar.expert/explorer/testnet/tx/f7ae956efcd34794b51cb3c64045ec8fa26d175fc49a06a19314399df9cc588e) |
| top_up +5 XLM, extend +180s | total now 15 XLM | [`4b8c22f1ebb4…`](https://stellar.expert/explorer/testnet/tx/4b8c22f1ebb4e9b1e418e048a7a30699f083c56d2abf133c424f2a6d9c8f474a) |
| cancel (split) | 1.2673056 XLM → recipient, 11.3993611 XLM → sender | [`2647767b3de4…`](https://stellar.expert/explorer/testnet/tx/2647767b3de497ca5314e8f16281de2045708ca47283e2b73de60a81deaae9f9) |

Final state read back from the contract: status `Cancelled`, total
15 XLM, recipient received 3.6006389 XLM in total (2.3333333 + 1.2673056),
sender reclaimed 11.3993611 XLM. 3.6006389 + 11.3993611 = 15 exactly —
no stroop created or lost.

A read-only proof page is in [`docs/index.html`](docs/index.html)
(GitHub Pages).

## Contract interface

```rust
create(sender, recipient, token, total: i128, start: u64, end: u64) -> u64  // stream id
withdraw(id, recipient) -> i128          // pays accrued - withdrawn
top_up(id, sender, amount: i128, new_end: u64)
cancel(id, caller) -> (i128, i128)       // (to_recipient, to_sender)
get(id) -> Stream
accrued(id) -> i128                      // view
withdrawable(id) -> i128                 // view
count() -> u64
version() -> u32                         // 1
```

Guards: positive amounts, sender ≠ recipient, duration 10s–5y, start not
in the past, only the recipient withdraws, only the sender tops up, only a
party cancels, top-up must extend the end. Accrual uses checked integer
math; at/after `end` the exact remainder is payable (no dust locked).

## Quickstart (judges: clone → run)

Prerequisites: Rust + `wasm32v1-none` target, Stellar CLI ≥ 25.2
(build only), Node ≥ 20.

```bash
git clone https://github.com/denyrich/orbit-stream
cd orbit-stream
npm install
export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"

cargo test                 # 7 contract tests
npm test                   # JS helper tests
stellar contract build     # -> target/wasm32v1-none/release/orbit_stream.wasm

node cli/stream.mjs get --id 0        # read the demo stream (testnet)
node cli/stream.mjs accrued --id 0

node scripts/deploy.mjs    # deploy your own instance to testnet
                           # (fresh friendbot-funded deployer if no secret file)
node cli/stream.mjs demo   # full lifecycle on fresh friendbot accounts (~2 min)
```

Demo/deploy secrets are generated locally, written mode-600 under `$HOME`,
and never printed. Testnet only — friendbot XLM is worthless; no mainnet
funds are used anywhere in this repo.

## Layout

```
contracts/orbit-stream/src/lib.rs    Soroban contract (accrual, checkpoint, cancel-split)
contracts/orbit-stream/src/test.rs   7 tests: linearity, cancel split, top-up
                                     checkpoint, validation, future start, isolation
cli/stream.mjs                       demo + read commands (JS SDK)
cli/lib.mjs / lib.test.mjs           amount/accrual helpers + tests
scripts/deploy.mjs                   upload + deploy via JS SDK -> deployment.json
deployment.json / demo-output.json   testnet proof records
docs/index.html                      static proof page
```

## Roadmap

- SEP-41 allowance-based funding so senders don't pre-deposit the full term
- Pause/resume with checkpointing (same segment math as top-up)
- Recipient transfer (assign a stream to another address)
- Mainnet deployment + a small payroll UI on top of the view calls

## License

MIT — see [LICENSE](LICENSE).
