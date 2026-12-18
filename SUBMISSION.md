# DoraHacks submission pack — Stellar Hacks: Full Orbit

Deadline: 30 Dec 2026, 03:00 WIB. Submit via DoraHacks (browser, parent).
This is a NEW, distinct entry — not the earlier OrbitEscrow
(dorahacks.io/build/54432, proof-gated bounty escrow). OrbitStream is a
different contract and mechanism: per-second linear streaming with
checkpointed top-ups and a cancel-split. No deliverable/proof/arbiter.

## Title

OrbitStream — per-second salary streaming on Stellar

## One-liner / short description

Get paid every second, not every month: a Soroban contract that streams
SEP-41 tokens (XLM by default) linearly over time, so remote workers and
AI agents can withdraw everything they've earned at any moment.

## Long description (paste-ready)

Monthly payroll makes remote workers and AI agents float a month of
labour and then trust the payer to actually send. Paying up-front flips
the risk. Lump-sum escrow helps for one-off deliverables, but salaries,
retainers, subscriptions and agent-uptime pay are not deliverables —
they are time.

OrbitStream is a Soroban smart contract that streams SEP-41 tokens
(XLM via its Stellar Asset Contract by default, any SEP-41 token works)
from a sender to a recipient linearly per second:

1. Create — the sender deposits the full amount into the contract over
   [start, end]. The recipient can verify on-chain that the money is
   locked before starting work. Start may be in the future (scheduled
   payroll).
2. Accrue + withdraw — value accrues per second; withdraw() pays the
   recipient everything accrued minus prior withdrawals, whenever they
   call it. accrued()/withdrawable() are free view calls so agents and
   UIs can poll earnings without fees.
3. Top up — the sender can add funds and extend the end to renew
   without redeploying. Accrual is checkpointed at that instant, so
   already-earned seconds are never repriced by the new rate.
4. Cancel — either party can end the stream: the recipient instantly
   receives accrued-but-unwithdrawn funds, the sender reclaims only
   the unstreamed remainder. Earned seconds can't be clawed back;
   unearned seconds are never paid.

No admin, no fee, no upgrade key. Funds only ever move to that stream's
sender or recipient. Every transition emits a typed contract event for
indexers/agents. Checked integer math; at/after the end the exact
remainder is payable, so no dust is ever locked.

Live on Stellar testnet with a full verified lifecycle (create →
withdraw → top-up → cancel-split). 7 contract tests + JS helper tests
pass; a one-command demo reproduces the whole flow on fresh
friendbot-funded accounts.

## Links

- GitHub repo: https://github.com/denyrich/orbit-stream
- Proof page (GitHub Pages, docs/): https://denyrich.github.io/orbit-stream/
- Contract (testnet): CBYEODKEYTY2I5UDZ3I2OOI7IDA2WMYLKA4HJYETIYFL2QIRDZJ5UIFF
  https://stellar.expert/explorer/testnet/contract/CBYEODKEYTY2I5UDZ3I2OOI7IDA2WMYLKA4HJYETIYFL2QIRDZJ5UIFF

## Testnet proof (all real txs, verifiable)

| Step | Tx hash |
|---|---|
| WASM upload | b5159389658a75ef119d4b14448e200e538d56b480477dd915bcb4ff4345359c |
| Deploy | a9ed5d8646c781207b89899af48d9e28ff57617764bae2ec41597857b4c4cafa |
| create 10 XLM / 180s (stream #0) | 63e8575bb567cf1fd44387c43a41e295d1a2893828171e470e2643c56e4e82b9 |
| withdraw accrued (2.3333333 XLM) | f7ae956efcd34794b51cb3c64045ec8fa26d175fc49a06a19314399df9cc588e |
| top_up +5 XLM, extend +180s | 4b8c22f1ebb4e9b1e418e048a7a30699f083c56d2abf133c424f2a6d9c8f474a |
| cancel split (1.2673056 → recipient, 11.3993611 → sender) | 2647767b3de497ca5314e8f16281de2045708ca47283e2b73de60a81deaae9f9 |

Explorer base: https://stellar.expert/explorer/testnet/tx/<hash>
Demo sender: GBU7OYDXLXE6DQXTLBU26UBU4ZJBUD253IFZYQWIXETTA2EGFLFVOHQU
Demo recipient: GAREQ2PTOTHMVWNW26USPGV6NKS2MR4W7AF3SCUIDBA56SYDSJTYYYDY
Token: XLM SAC CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC
Accounting check: recipient total 3.6006389 + sender reclaim
11.3993611 = 15 XLM deposited exactly.

## Demo notes (for judges / video script)

- No video recorded yet. Reproducible in ~2 minutes:
  `npm install && node cli/stream.mjs demo` — creates fresh
  friendbot accounts, streams 10 XLM/180s, withdraws accrued value,
  tops up +5 XLM with extension, cancels with split, prints every tx
  hash + explorer link, writes demo-output.json.
- Read-only checks without spending anything:
  `node cli/stream.mjs get --id 0` and `node cli/stream.mjs accrued --id 0`
- Tests: `cargo test` (7 contract tests) and `npm test` (JS helpers).
- Build: `stellar contract build` (WASM 12,194 bytes).
- If DoraHacks asks for a demo video, screen-record the demo command
  above; the tx hashes it prints are the proof. Optional — explorer
  links above already verify the submitted deployment.

## Tech

Rust / soroban-sdk 29, Stellar CLI 30 (build), Node 20+,
@stellar/stellar-sdk 17. Testnet only, friendbot-funded, zero mainnet
funds. MIT license.

## Differentiation note (if asked about OrbitEscrow)

OrbitEscrow (build/54432) releases a lump sum on proof-of-deliverable
with silence-is-approval and an arbiter. OrbitStream releases
continuously on time itself — linear accrual, anytime withdraw,
checkpointed top-up, cancel-split. Different contract, different code,
different use case (payroll/retainers/subscriptions vs bounties).
