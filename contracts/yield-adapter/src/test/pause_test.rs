//! Tests for the adapter pause switch (#763).

use soroban_sdk::testutils::{Address as _, Events as _};
use soroban_sdk::{Address, Env, IntoVal, Val};

use super::{funded_user, setup_with_token};
use crate::error::Error;
use crate::pause::{TOPIC_ADAPTER_PAUSED, TOPIC_ADAPTER_UNPAUSED};

#[test]
fn pause_adapter_succeeds_for_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    assert!(!client.is_adapter_paused());

    client.pause_adapter(&admin);

    assert!(client.is_adapter_paused());
    assert!(client.is_paused());
    let state = client.adapter_pause_state();
    assert!(state.paused);
    assert_eq!(state.paused_by, Some(admin));
    assert_eq!(state.paused_at, env.ledger().timestamp());
}

#[test]
fn pause_adapter_rejects_non_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin, _t, _tok) = setup_with_token(&env);
    let stranger = Address::generate(&env);
    assert_eq!(
        client.try_pause_adapter(&stranger),
        Err(Ok(Error::Unauthorized))
    );
    assert!(!client.is_adapter_paused());
}

#[test]
fn unpause_adapter_rejects_non_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    client.pause_adapter(&admin);
    let stranger = Address::generate(&env);
    assert_eq!(
        client.try_unpause_adapter(&stranger),
        Err(Ok(Error::Unauthorized))
    );
    assert!(client.is_adapter_paused());
}

#[test]
fn unpause_adapter_clears_pause_state() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    client.pause_adapter(&admin);
    client.unpause_adapter(&admin);

    assert!(!client.is_adapter_paused());
    assert!(!client.is_paused());
    let state = client.adapter_pause_state();
    assert!(!state.paused);
    assert_eq!(state.paused_by, Some(admin));
}

#[test]
fn paused_adapter_blocks_deposits() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let user = funded_user(&env, &token, 1_000);
    client.pause_adapter(&admin);
    assert_eq!(client.try_deposit(&user, &100), Err(Ok(Error::Paused)));

    client.unpause_adapter(&admin);
    client.deposit(&user, &100);
}

#[test]
fn pause_adapter_rejects_double_pause() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    client.pause_adapter(&admin);
    assert_eq!(
        client.try_pause_adapter(&admin),
        Err(Ok(Error::AdapterAlreadyPaused))
    );
}

#[test]
fn unpause_adapter_rejects_when_not_paused() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    assert_eq!(
        client.try_unpause_adapter(&admin),
        Err(Ok(Error::AdapterNotPaused))
    );
}

#[test]
fn adapter_paused_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    client.pause_adapter(&admin);

    let now = env.ledger().timestamp();
    let (cid, topics, data) = env.events().all().last().unwrap().clone();
    let expected: soroban_sdk::Vec<Val> = (TOPIC_ADAPTER_PAUSED,).into_val(&env);
    let decoded: (Address, u64) = soroban_sdk::TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(cid, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (admin, now));
}

#[test]
fn adapter_unpaused_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    client.pause_adapter(&admin);
    let paused_at = env.ledger().timestamp();
    client.unpause_adapter(&admin);

    let now = env.ledger().timestamp();
    let (cid, topics, data) = env.events().all().last().unwrap().clone();
    let expected: soroban_sdk::Vec<Val> = (TOPIC_ADAPTER_UNPAUSED,).into_val(&env);
    let decoded: (Address, u64, u64) =
        soroban_sdk::TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(cid, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (admin, paused_at, now));
}
