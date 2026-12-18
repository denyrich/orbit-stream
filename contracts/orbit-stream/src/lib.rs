//! OrbitStream — per-second salary streaming on Stellar (Soroban).
//!
//! Monthly payroll is a bad fit for remote workers and AI agents: the
//! worker floats a month of labour, then hopes the payer actually sends.
//! OrbitStream flips it into a stream the worker can tap any second:
//!
//!   1. The sender deposits SEP-41 tokens (XLM via its Stellar Asset
//!      Contract by default, any SEP-41 token works) for a recipient
//!      over `[start, end]`. Funds sit in this contract, not with the
//!      sender — the recipient can verify the full amount is locked
//!      before starting work.
//!   2. Value accrues linearly per second. The recipient calls
//!      `withdraw` whenever they like and receives everything accrued
//!      minus what they already took. No approval step, no invoice.
//!   3. The sender can `top_up` (add funds + extend the end) to renew
//!      a stream without redeploying. Accrual is checkpointed at the
//!      top-up instant, so past seconds are never repriced.
//!   4. Either party can `cancel`: the recipient instantly receives
//!      everything accrued-but-unwithdrawn, the sender reclaims only
//!      the unstreamed remainder. Nobody can claw back earned seconds,
//!      and nobody is paid for seconds that never happened.
//!
//! Distinct from a lump-sum escrow: there is no deliverable, no proof,
//! no arbiter — time itself is the release condition, which is exactly
//! right for salaries, retainers, subscriptions and agent uptime pay.
//!
//! No admin, no fee, no upgrade key. Funds only ever move to the
//! sender or the recipient of that stream.

#![no_std]

use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, token, Address, Env,
};

/// Longest stream: 5 years.
pub const MAX_DURATION: u64 = 5 * 365 * 24 * 60 * 60;
/// Shortest stream: 10 seconds (demos/tests; production uses days+).
pub const MIN_DURATION: u64 = 10;

const TTL_THRESHOLD: u32 = 100_000;
const TTL_EXTEND_TO: u32 = 200_000;

#[contracterror]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum Error {
    NotFound = 1,
    InvalidAmount = 2,
    InvalidWindow = 3,
    SameParty = 4,
    BadStatus = 5,
    NotParty = 6,
    NothingAccrued = 7,
    Overflow = 8,
}

#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Status {
    Active = 0,
    Cancelled = 1,
    Completed = 2,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Stream {
    pub sender: Address,
    pub recipient: Address,
    /// SEP-41 token contract (e.g. the XLM Stellar Asset Contract).
    pub token: Address,
    /// Total deposited so far (initial + top-ups), smallest unit.
    pub total: i128,
    /// Total already paid out to the recipient via `withdraw`.
    pub withdrawn: i128,
    pub start: u64,
    pub end: u64,
    /// Accrual checkpoint: at `checkpoint_time`, `checkpoint_accrued`
    /// had accrued. Future accrual is linear from the checkpoint to
    /// `total` at `end`, so a top-up never reprices past seconds.
    pub checkpoint_time: u64,
    pub checkpoint_accrued: i128,
    pub status: Status,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
enum DataKey {
    NextId,
    Stream(u64),
}

#[contractevent]
pub struct Created {
    #[topic]
    pub id: u64,
    pub sender: Address,
    pub recipient: Address,
    pub total: i128,
    pub end: u64,
}

#[contractevent]
pub struct Withdrawn {
    #[topic]
    pub id: u64,
    pub amount: i128,
}

#[contractevent]
pub struct ToppedUp {
    #[topic]
    pub id: u64,
    pub amount: i128,
    pub new_end: u64,
}

#[contractevent]
pub struct Cancelled {
    #[topic]
    pub id: u64,
    pub to_recipient: i128,
    pub to_sender: i128,
}

#[contract]
pub struct OrbitStream;

#[contractimpl]
impl OrbitStream {
    /// Deposit `total` of `token`, streaming linearly to `recipient`
    /// over `[start, end]` (unix seconds). Returns the stream id.
    /// `start` may be in the future (scheduled payroll) but not past.
    pub fn create(
        env: Env,
        sender: Address,
        recipient: Address,
        token: Address,
        total: i128,
        start: u64,
        end: u64,
    ) -> Result<u64, Error> {
        sender.require_auth();
        if total <= 0 {
            return Err(Error::InvalidAmount);
        }
        if sender == recipient {
            return Err(Error::SameParty);
        }
        let now = env.ledger().timestamp();
        if end <= start
            || end - start < MIN_DURATION
            || end - start > MAX_DURATION
            || start < now
            || end <= now
        {
            return Err(Error::InvalidWindow);
        }
        let id: u64 = env.storage().instance().get(&DataKey::NextId).unwrap_or(0);
        let stream = Stream {
            sender: sender.clone(),
            recipient: recipient.clone(),
            token: token.clone(),
            total,
            withdrawn: 0,
            start,
            end,
            checkpoint_time: start,
            checkpoint_accrued: 0,
            status: Status::Active,
        };
        save(&env, id, &stream);
        env.storage().instance().set(&DataKey::NextId, &(id + 1));
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        token::Client::new(&env, &token).transfer(&sender, env.current_contract_address(), &total);
        Created {
            id,
            sender,
            recipient,
            total,
            end,
        }
        .publish(&env);
        Ok(id)
    }

    /// Recipient collects everything accrued so far minus prior
    /// withdrawals. Returns the amount paid.
    pub fn withdraw(env: Env, id: u64, recipient: Address) -> Result<i128, Error> {
        recipient.require_auth();
        let mut s = load(&env, id)?;
        if s.recipient != recipient {
            return Err(Error::NotParty);
        }
        if s.status != Status::Active {
            return Err(Error::BadStatus);
        }
        let now = env.ledger().timestamp();
        let due = accrued_at(&s, now)? - s.withdrawn;
        if due <= 0 {
            return Err(Error::NothingAccrued);
        }
        s.withdrawn += due;
        if s.withdrawn == s.total {
            s.status = Status::Completed;
        }
        save(&env, id, &s);
        pay(&env, &s, &recipient, due);
        Withdrawn { id, amount: due }.publish(&env);
        Ok(due)
    }

    /// Sender adds `amount` and extends the end to `new_end`
    /// (must be later than the current end). Accrual to date is
    /// checkpointed first, so already-earned seconds keep their rate.
    pub fn top_up(
        env: Env,
        id: u64,
        sender: Address,
        amount: i128,
        new_end: u64,
    ) -> Result<(), Error> {
        sender.require_auth();
        let mut s = load(&env, id)?;
        if s.sender != sender {
            return Err(Error::NotParty);
        }
        if s.status != Status::Active {
            return Err(Error::BadStatus);
        }
        let now = env.ledger().timestamp();
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        if new_end <= s.end || new_end <= now || new_end - s.start > MAX_DURATION {
            return Err(Error::InvalidWindow);
        }
        // Checkpoint before changing total/end: no repricing the past.
        s.checkpoint_accrued = accrued_at(&s, now)?;
        s.checkpoint_time = now.max(s.start);
        s.total = s.total.checked_add(amount).ok_or(Error::Overflow)?;
        s.end = new_end;
        let token_addr = s.token.clone();
        save(&env, id, &s);
        token::Client::new(&env, &token_addr)
            .transfer(&sender, env.current_contract_address(), &amount);
        ToppedUp {
            id,
            amount,
            new_end,
        }
        .publish(&env);
        Ok(())
    }

    /// Either party ends the stream now: recipient gets accrued-but-
    /// unwithdrawn, sender reclaims the unstreamed remainder.
    /// Returns `(to_recipient, to_sender)`.
    pub fn cancel(env: Env, id: u64, caller: Address) -> Result<(i128, i128), Error> {
        caller.require_auth();
        let mut s = load(&env, id)?;
        if caller != s.sender && caller != s.recipient {
            return Err(Error::NotParty);
        }
        if s.status != Status::Active {
            return Err(Error::BadStatus);
        }
        let now = env.ledger().timestamp();
        let accrued = accrued_at(&s, now)?;
        let to_recipient = accrued - s.withdrawn;
        let to_sender = s.total - accrued;
        s.withdrawn = accrued;
        s.status = Status::Cancelled;
        save(&env, id, &s);
        if to_recipient > 0 {
            pay(&env, &s, &s.recipient.clone(), to_recipient);
        }
        if to_sender > 0 {
            pay(&env, &s, &s.sender.clone(), to_sender);
        }
        Cancelled {
            id,
            to_recipient,
            to_sender,
        }
        .publish(&env);
        Ok((to_recipient, to_sender))
    }

    /// Read one stream.
    pub fn get(env: Env, id: u64) -> Result<Stream, Error> {
        load(&env, id)
    }

    /// Amount accrued (earned) at the current ledger time, including
    /// what was already withdrawn. View only — safe to simulate.
    pub fn accrued(env: Env, id: u64) -> Result<i128, Error> {
        let s = load(&env, id)?;
        accrued_at(&s, env.ledger().timestamp())
    }

    /// Amount the recipient could withdraw right now.
    pub fn withdrawable(env: Env, id: u64) -> Result<i128, Error> {
        let s = load(&env, id)?;
        if s.status != Status::Active {
            return Ok(0);
        }
        Ok(accrued_at(&s, env.ledger().timestamp())? - s.withdrawn)
    }

    pub fn count(env: Env) -> u64 {
        env.storage().instance().get(&DataKey::NextId).unwrap_or(0)
    }

    pub fn version(_env: Env) -> u32 {
        1
    }
}

/// Linear accrual from the checkpoint segment. Integer division
/// truncates toward zero; the final second pays the exact remainder
/// because at `t >= end` the full `total` has accrued.
fn accrued_at(s: &Stream, now: u64) -> Result<i128, Error> {
    if now <= s.checkpoint_time {
        return Ok(s.checkpoint_accrued);
    }
    if now >= s.end {
        return Ok(s.total);
    }
    let segment_total = s.total - s.checkpoint_accrued;
    let segment_len = (s.end - s.checkpoint_time) as i128;
    let elapsed = (now - s.checkpoint_time) as i128;
    let earned = segment_total
        .checked_mul(elapsed)
        .ok_or(Error::Overflow)?
        / segment_len;
    Ok(s.checkpoint_accrued + earned)
}

fn load(env: &Env, id: u64) -> Result<Stream, Error> {
    env.storage()
        .persistent()
        .get(&DataKey::Stream(id))
        .ok_or(Error::NotFound)
}

fn save(env: &Env, id: u64, s: &Stream) {
    let key = DataKey::Stream(id);
    env.storage().persistent().set(&key, s);
    env.storage()
        .persistent()
        .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
}

fn pay(env: &Env, s: &Stream, to: &Address, amount: i128) {
    token::Client::new(env, &s.token).transfer(&env.current_contract_address(), to, &amount);
}

mod test;
