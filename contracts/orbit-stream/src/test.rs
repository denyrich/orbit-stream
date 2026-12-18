#![cfg(test)]

use super::*;
use soroban_sdk::testutils::{Address as _, Ledger as _};
use soroban_sdk::{token, Address, Env};

const NOW: u64 = 1_700_000_000;
const TOTAL: i128 = 100_000_000; // 10 XLM in stroops

struct Fixture {
    env: Env,
    client: OrbitStreamClient<'static>,
    token: Address,
    sender: Address,
    recipient: Address,
    stranger: Address,
}

fn setup() -> Fixture {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|li| li.timestamp = NOW);
    let contract_id = env.register(OrbitStream, ());
    let client = OrbitStreamClient::new(&env, &contract_id);
    let token_admin = Address::generate(&env);
    let sac = env.register_stellar_asset_contract_v2(token_admin.clone());
    let token = sac.address();
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let stranger = Address::generate(&env);
    token::StellarAssetClient::new(&env, &token).mint(&sender, &(TOTAL * 10));
    Fixture { env, client, token, sender, recipient, stranger }
}

fn balance(f: &Fixture, who: &Address) -> i128 {
    token::Client::new(&f.env, &f.token).balance(who)
}

fn create_default(f: &Fixture) -> u64 {
    // 10 XLM over 1000 seconds starting now.
    f.client.create(&f.sender, &f.recipient, &f.token, &TOTAL, &NOW, &(NOW + 1000))
}

fn set_time(f: &Fixture, t: u64) {
    f.env.ledger().with_mut(|li| li.timestamp = t);
}

#[test]
fn accrual_is_linear_and_withdrawable_anytime() {
    let f = setup();
    let sender_before = balance(&f, &f.sender);
    let id = create_default(&f);
    assert_eq!(id, 0);
    assert_eq!(f.client.count(), 1);
    assert_eq!(balance(&f, &f.sender), sender_before - TOTAL);
    assert_eq!(f.client.accrued(&id), 0);
    assert!(f.client.try_withdraw(&id, &f.recipient).is_err()); // nothing yet

    set_time(&f, NOW + 250); // 25% through
    assert_eq!(f.client.accrued(&id), TOTAL / 4);
    assert_eq!(f.client.withdrawable(&id), TOTAL / 4);
    let paid = f.client.withdraw(&id, &f.recipient);
    assert_eq!(paid, TOTAL / 4);
    assert_eq!(balance(&f, &f.recipient), TOTAL / 4);
    // Second immediate withdraw: nothing new accrued.
    assert!(f.client.try_withdraw(&id, &f.recipient).is_err());

    set_time(&f, NOW + 1000); // fully streamed
    assert_eq!(f.client.accrued(&id), TOTAL);
    let paid = f.client.withdraw(&id, &f.recipient);
    assert_eq!(paid, TOTAL - TOTAL / 4);
    assert_eq!(balance(&f, &f.recipient), TOTAL);
    assert_eq!(f.client.get(&id).status, Status::Completed);
    assert!(f.client.try_withdraw(&id, &f.recipient).is_err());
    assert!(f.client.try_cancel(&id, &f.sender).is_err());
}

#[test]
fn cancel_splits_earned_vs_unstreamed() {
    let f = setup();
    let sender_before = balance(&f, &f.sender);
    let id = create_default(&f);
    set_time(&f, NOW + 400); // 40% earned
    f.client.withdraw(&id, &f.recipient); // takes 40%
    set_time(&f, NOW + 600); // 60% earned total
    let (to_recipient, to_sender) = f.client.cancel(&id, &f.sender);
    assert_eq!(to_recipient, TOTAL * 20 / 100); // 60% - 40% already taken
    assert_eq!(to_sender, TOTAL * 40 / 100); // unstreamed 40% back
    assert_eq!(balance(&f, &f.recipient), TOTAL * 60 / 100);
    assert_eq!(balance(&f, &f.sender), sender_before - TOTAL * 60 / 100);
    assert_eq!(f.client.get(&id).status, Status::Cancelled);
    assert_eq!(f.client.withdrawable(&id), 0);
}

#[test]
fn recipient_can_cancel_too() {
    let f = setup();
    let id = create_default(&f);
    set_time(&f, NOW + 100);
    let (to_recipient, to_sender) = f.client.cancel(&id, &f.recipient);
    assert_eq!(to_recipient, TOTAL / 10);
    assert_eq!(to_sender, TOTAL - TOTAL / 10);
}

#[test]
fn top_up_checkpoints_without_repricing_the_past() {
    let f = setup();
    let id = create_default(&f);
    set_time(&f, NOW + 500); // half: 5 XLM earned at old rate
    assert_eq!(f.client.accrued(&id), TOTAL / 2);
    // Add another 10 XLM, extend end from +1000 to +2000.
    f.client.top_up(&id, &f.sender, &TOTAL, &(NOW + 2000));
    // Immediately after top-up, accrued is unchanged (no repricing).
    assert_eq!(f.client.accrued(&id), TOTAL / 2);
    assert_eq!(f.client.get(&id).total, TOTAL * 2);
    // Segment: remaining 15 XLM over remaining 1500s.
    set_time(&f, NOW + 1250); // 750s into segment -> +7.5 XLM
    assert_eq!(f.client.accrued(&id), TOTAL / 2 + (TOTAL * 3 / 2) / 2);
    set_time(&f, NOW + 2000);
    assert_eq!(f.client.accrued(&id), TOTAL * 2);
    assert_eq!(f.client.withdraw(&id, &f.recipient), TOTAL * 2);
    assert_eq!(f.client.get(&id).status, Status::Completed);
}

#[test]
fn validation_and_wrong_party() {
    let f = setup();
    // Same party, zero amount, bad windows.
    assert!(f.client.try_create(&f.sender, &f.sender, &f.token, &TOTAL, &NOW, &(NOW + 1000)).is_err());
    assert!(f.client.try_create(&f.sender, &f.recipient, &f.token, &0, &NOW, &(NOW + 1000)).is_err());
    assert!(f.client.try_create(&f.sender, &f.recipient, &f.token, &TOTAL, &NOW, &(NOW + 5)).is_err()); // too short
    assert!(f.client.try_create(&f.sender, &f.recipient, &f.token, &TOTAL, &(NOW - 10), &(NOW + 1000)).is_err()); // past start
    assert!(f.client.try_create(&f.sender, &f.recipient, &f.token, &TOTAL, &(NOW + 1000), &NOW).is_err()); // end<=start

    let id = create_default(&f);
    set_time(&f, NOW + 100);
    // Stranger / sender cannot withdraw; stranger cannot cancel/top-up.
    assert!(f.client.try_withdraw(&id, &f.stranger).is_err());
    assert!(f.client.try_withdraw(&id, &f.sender).is_err());
    assert!(f.client.try_cancel(&id, &f.stranger).is_err());
    assert!(f.client.try_top_up(&id, &f.recipient, &TOTAL, &(NOW + 2000)).is_err());
    // Top-up must extend, not shrink.
    assert!(f.client.try_top_up(&id, &f.sender, &TOTAL, &(NOW + 1000)).is_err());
    // Unknown id.
    assert!(f.client.try_get(&99).is_err());
    assert!(f.client.try_accrued(&99).is_err());
}

#[test]
fn future_start_accrues_nothing_until_start() {
    let f = setup();
    let id = f.client.create(&f.sender, &f.recipient, &f.token, &TOTAL, &(NOW + 500), &(NOW + 1500));
    assert_eq!(f.client.accrued(&id), 0);
    set_time(&f, NOW + 500);
    assert_eq!(f.client.accrued(&id), 0);
    set_time(&f, NOW + 1000);
    assert_eq!(f.client.accrued(&id), TOTAL / 2);
}

#[test]
fn multiple_streams_are_independent() {
    let f = setup();
    let a = create_default(&f);
    let b = f.client.create(&f.sender, &f.stranger, &f.token, &(TOTAL / 2), &NOW, &(NOW + 500));
    assert_eq!(f.client.count(), 2);
    set_time(&f, NOW + 500);
    assert_eq!(f.client.accrued(&a), TOTAL / 2);
    assert_eq!(f.client.accrued(&b), TOTAL / 2);
    f.client.cancel(&a, &f.sender);
    assert_eq!(f.client.get(&b).status, Status::Active);
    assert_eq!(f.client.withdraw(&b, &f.stranger), TOTAL / 2);
}
