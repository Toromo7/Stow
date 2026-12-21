//! Tests for slippage protection (#757).

use soroban_sdk::testutils::{Address as _, Events as _, Ledger};
use soroban_sdk::{Address, Env, IntoVal, Val};

use super::setup_with_token;
use crate::error::Error;
use crate::slippage::{MAX_SLIPPAGE_BPS, TOPIC_MAX_SLIPPAGE_SET, TOPIC_SLIPPAGE_CHECKED};

#[test]
fn set_max_slippage_succeeds_for_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    client.set_max_slippage(&admin, &100);
    // 1% shortfall is exactly at the limit.
    assert_eq!(client.check_slippage(&10_000, &9_900), 100);
}

#[test]
fn set_max_slippage_rejects_non_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin, _t, _tok) = setup_with_token(&env);
    let stranger = Address::generate(&env);
    assert_eq!(
        client.try_set_max_slippage(&stranger, &100),
        Err(Ok(Error::Unauthorized))
    );
}

#[test]
fn set_max_slippage_rejects_value_above_cap() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    assert_eq!(
        client.try_set_max_slippage(&admin, &(MAX_SLIPPAGE_BPS + 1)),
        Err(Ok(Error::SlippageTooHigh))
    );
    client.set_max_slippage(&admin, &MAX_SLIPPAGE_BPS);
}

#[test]
fn check_slippage_returns_expected_bps() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    client.set_max_slippage(&admin, &500);

    // No shortfall, or a surplus, is zero slippage.
    assert_eq!(client.check_slippage(&1_000, &1_000), 0);
    assert_eq!(client.check_slippage(&1_000, &1_200), 0);
    // 2.5% shortfall.
    assert_eq!(client.check_slippage(&1_000, &975), 250);
    // Partial basis points round up: 1/3 bps -> 1 bps.
    assert_eq!(client.check_slippage(&30_000, &29_999), 1);
}

#[test]
fn check_slippage_rejects_excess_slippage() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    client.set_max_slippage(&admin, &100);
    assert_eq!(
        client.try_check_slippage(&10_000, &9_899),
        Err(Ok(Error::SlippageExceeded))
    );
}

#[test]
fn check_slippage_defaults_to_zero_tolerance() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin, _t, _tok) = setup_with_token(&env);
    assert_eq!(client.check_slippage(&1_000, &1_000), 0);
    assert_eq!(
        client.try_check_slippage(&1_000, &999),
        Err(Ok(Error::SlippageExceeded))
    );
}

#[test]
fn check_slippage_rejects_invalid_amounts() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin, _t, _tok) = setup_with_token(&env);
    assert_eq!(
        client.try_check_slippage(&0, &0),
        Err(Ok(Error::InvalidAmount))
    );
    assert_eq!(
        client.try_check_slippage(&-1, &0),
        Err(Ok(Error::InvalidAmount))
    );
    assert_eq!(
        client.try_check_slippage(&1_000, &-1),
        Err(Ok(Error::InvalidAmount))
    );
}

#[test]
fn max_slippage_set_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(7);
    let (client, admin, _t, _tok) = setup_with_token(&env);
    client.set_max_slippage(&admin, &250);

    let (cid, topics, data) = env.events().all().last().unwrap().clone();
    let expected: soroban_sdk::Vec<Val> = (TOPIC_MAX_SLIPPAGE_SET,).into_val(&env);
    let decoded: (Address, u32, u64) = soroban_sdk::TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(cid, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (admin, 250, 7));
}

#[test]
fn slippage_checked_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(9);
    let (client, admin, _t, _tok) = setup_with_token(&env);
    client.set_max_slippage(&admin, &500);
    client.check_slippage(&1_000, &980);

    let (cid, topics, data) = env.events().all().last().unwrap().clone();
    let expected: soroban_sdk::Vec<Val> = (TOPIC_SLIPPAGE_CHECKED,).into_val(&env);
    let decoded: (i128, i128, u32, u64) =
        soroban_sdk::TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(cid, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (1_000, 980, 200, 9));
}
