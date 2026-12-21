//! Tests for the minimum harvest threshold (#764).

use soroban_sdk::testutils::{Address as _, Events as _};
use soroban_sdk::{Address, Env, IntoVal, Val};

use super::setup_with_token;
use crate::error::Error;
use crate::min_harvest::{TOPIC_MIN_HARVEST_CHECKED, TOPIC_MIN_HARVEST_SET};

#[test]
fn set_min_harvest_succeeds_for_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    assert_eq!(client.min_harvest(), 0);
    client.set_min_harvest(&admin, &500);
    assert_eq!(client.min_harvest(), 500);
}

#[test]
fn set_min_harvest_rejects_non_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin, _t, _tok) = setup_with_token(&env);
    let stranger = Address::generate(&env);
    assert_eq!(
        client.try_set_min_harvest(&stranger, &500),
        Err(Ok(Error::Unauthorized))
    );
    assert_eq!(client.min_harvest(), 0);
}

#[test]
fn check_min_harvest_applies_threshold() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);

    // Unset threshold: any non-negative amount qualifies.
    assert!(client.check_min_harvest(&0));

    client.set_min_harvest(&admin, &500);
    assert!(!client.check_min_harvest(&499));
    assert!(client.check_min_harvest(&500));
    assert!(client.check_min_harvest(&10_000));

    // Resetting to 0 disables the check.
    client.set_min_harvest(&admin, &0);
    assert!(client.check_min_harvest(&1));
}

#[test]
fn min_harvest_rejects_negative_inputs() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    assert_eq!(
        client.try_set_min_harvest(&admin, &-1),
        Err(Ok(Error::InvalidAmount))
    );
    assert_eq!(
        client.try_check_min_harvest(&-1),
        Err(Ok(Error::InvalidAmount))
    );
}

#[test]
fn min_harvest_set_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    client.set_min_harvest(&admin, &100);
    client.set_min_harvest(&admin, &250);

    let now = env.ledger().timestamp();
    let (cid, topics, data) = env.events().all().last().unwrap().clone();
    let expected: soroban_sdk::Vec<Val> = (TOPIC_MIN_HARVEST_SET,).into_val(&env);
    let decoded: (Address, i128, i128, u64) =
        soroban_sdk::TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(cid, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (admin, 100, 250, now));
}

#[test]
fn min_harvest_checked_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    client.set_min_harvest(&admin, &300);
    client.check_min_harvest(&200);

    let now = env.ledger().timestamp();
    let (cid, topics, data) = env.events().all().last().unwrap().clone();
    let expected: soroban_sdk::Vec<Val> = (TOPIC_MIN_HARVEST_CHECKED,).into_val(&env);
    let decoded: (i128, i128, bool, u64) =
        soroban_sdk::TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(cid, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (200, 300, false, now));
}
