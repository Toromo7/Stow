//! Tests for the yield withdrawal queue (#774).

use soroban_sdk::testutils::{Address as _, Events as _};
use soroban_sdk::{Address, Env, IntoVal, Val};

use super::{funded_user, setup_with_token};
use crate::error::Error;
use crate::withdraw_queue::{
    MAX_PROCESS_BATCH, TOPIC_WITHDRAWAL_QUEUED, TOPIC_WITHDRAWAL_QUEUE_PROCESSED,
};

#[test]
fn queue_withdrawal_succeeds_for_owner() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin, _t, token) = setup_with_token(&env);
    let user = funded_user(&env, &token, 1_000);
    client.deposit(&user, &1_000);
    let shares_before = client.get_position(&user).shares;

    let id = client.queue_withdrawal(&user, &400);

    assert_eq!(id, 1);
    assert_eq!(client.withdrawal_queue_length(), 1);
    let entry = client.get_queued_withdrawal(&id);
    assert_eq!(entry.owner, user);
    assert_eq!(entry.shares, 400);
    assert_eq!(entry.processed_at, None);
    assert_eq!(entry.request_id, None);
    // Shares are untouched until the queue is processed.
    assert_eq!(client.get_position(&user).shares, shares_before);
}

#[test]
fn queue_withdrawal_requires_owner_auth() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin, _t, token) = setup_with_token(&env);
    let user = funded_user(&env, &token, 1_000);
    client.deposit(&user, &1_000);

    env.mock_auths(&[]);
    assert!(matches!(
        client.try_queue_withdrawal(&user, &100),
        Err(Err(_))
    ));
}

#[test]
fn process_withdrawal_queue_rejects_non_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin, _t, token) = setup_with_token(&env);
    let user = funded_user(&env, &token, 1_000);
    client.deposit(&user, &1_000);
    client.queue_withdrawal(&user, &100);

    let stranger = Address::generate(&env);
    assert_eq!(
        client.try_process_withdrawal_queue(&stranger, &1),
        Err(Ok(Error::Unauthorized))
    );
    assert_eq!(client.withdrawal_queue_length(), 1);
}

#[test]
fn process_withdrawal_queue_creates_requests_in_fifo_order() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let alice = funded_user(&env, &token, 1_000);
    let bob = funded_user(&env, &token, 1_000);
    client.deposit(&alice, &1_000);
    client.deposit(&bob, &1_000);
    let alice_shares = client.get_position(&alice).shares;

    let q1 = client.queue_withdrawal(&alice, &300);
    let q2 = client.queue_withdrawal(&bob, &200);
    let q3 = client.queue_withdrawal(&alice, &100);

    assert_eq!(client.process_withdrawal_queue(&admin, &2), 2);
    assert_eq!(client.withdrawal_queue_length(), 1);

    let e1 = client.get_queued_withdrawal(&q1);
    let e2 = client.get_queued_withdrawal(&q2);
    let e3 = client.get_queued_withdrawal(&q3);
    assert!(e1.processed_at.is_some());
    assert!(e2.processed_at.is_some());
    assert_eq!(e3.processed_at, None);

    let r1 = client.get_withdraw_request(&e1.request_id.unwrap());
    assert_eq!(r1.owner, alice);
    assert_eq!(r1.shares, 300);
    let r2 = client.get_withdraw_request(&e2.request_id.unwrap());
    assert_eq!(r2.owner, bob);
    assert_eq!(r2.shares, 200);
    assert_eq!(client.get_position(&alice).shares, alice_shares - 300);

    assert_eq!(client.process_withdrawal_queue(&admin, &5), 1);
    assert_eq!(client.withdrawal_queue_length(), 0);
    assert_eq!(client.get_position(&alice).shares, alice_shares - 400);
}

#[test]
fn process_withdrawal_queue_skips_uncovered_entries() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let user = funded_user(&env, &token, 1_000);
    client.deposit(&user, &1_000);
    let shares = client.get_position(&user).shares;

    let q = client.queue_withdrawal(&user, &shares);
    // The owner withdraws directly, so the queued entry is no longer covered.
    client.request_withdraw(&user, &shares);

    assert_eq!(client.process_withdrawal_queue(&admin, &1), 1);
    let entry = client.get_queued_withdrawal(&q);
    assert!(entry.processed_at.is_some());
    assert_eq!(entry.request_id, None);
}

#[test]
fn queue_withdrawal_rejects_invalid_inputs() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let user = funded_user(&env, &token, 1_000);
    let nobody = Address::generate(&env);

    assert_eq!(
        client.try_queue_withdrawal(&nobody, &100),
        Err(Ok(Error::NotFound))
    );

    client.deposit(&user, &1_000);
    let shares = client.get_position(&user).shares;
    assert_eq!(
        client.try_queue_withdrawal(&user, &0),
        Err(Ok(Error::InvalidAmount))
    );
    assert_eq!(
        client.try_queue_withdrawal(&user, &(shares + 1)),
        Err(Ok(Error::InsufficientBalance))
    );
    // Already-queued shares count against the position.
    client.queue_withdrawal(&user, &shares);
    assert_eq!(
        client.try_queue_withdrawal(&user, &1),
        Err(Ok(Error::InsufficientBalance))
    );

    assert_eq!(
        client.try_process_withdrawal_queue(&admin, &0),
        Err(Ok(Error::EmptyBatch))
    );
    assert_eq!(
        client.try_process_withdrawal_queue(&admin, &(MAX_PROCESS_BATCH + 1)),
        Err(Ok(Error::BatchTooLarge))
    );
    assert_eq!(
        client.try_get_queued_withdrawal(&99),
        Err(Ok(Error::NotFound))
    );
}

#[test]
fn process_withdrawal_queue_rejects_empty_queue() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    assert_eq!(
        client.try_process_withdrawal_queue(&admin, &1),
        Err(Ok(Error::WithdrawQueueEmpty))
    );
}

#[test]
fn withdrawal_queued_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin, _t, token) = setup_with_token(&env);
    let user = funded_user(&env, &token, 1_000);
    client.deposit(&user, &1_000);
    let id = client.queue_withdrawal(&user, &250);

    let now = env.ledger().timestamp();
    let (cid, topics, data) = env.events().all().last().unwrap().clone();
    let expected: soroban_sdk::Vec<Val> = (TOPIC_WITHDRAWAL_QUEUED, user).into_val(&env);
    let decoded: (u64, i128, u64) = soroban_sdk::TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(cid, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (id, 250, now));
}

#[test]
fn withdrawal_queue_processed_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let user = funded_user(&env, &token, 1_000);
    client.deposit(&user, &1_000);
    client.queue_withdrawal(&user, &100);
    client.queue_withdrawal(&user, &100);
    client.process_withdrawal_queue(&admin, &1);

    let now = env.ledger().timestamp();
    let (cid, topics, data) = env.events().all().last().unwrap().clone();
    let expected: soroban_sdk::Vec<Val> = (TOPIC_WITHDRAWAL_QUEUE_PROCESSED,).into_val(&env);
    let decoded: (Address, u32, u32, u64, u64) =
        soroban_sdk::TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(cid, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (admin, 1, 1, 1, now));
}
