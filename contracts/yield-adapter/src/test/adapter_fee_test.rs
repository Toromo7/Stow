//! Tests for adapter fee collection (#758).

use soroban_sdk::testutils::{Address as _, Events as _, Ledger};
use soroban_sdk::{Address, Env, IntoVal, Val};

use super::{balance_of, funded_user, setup_with_token};
use crate::adapter_fee::{
    AdapterFeeState, MAX_ADAPTER_FEE_BPS, TOPIC_ADAPTER_FEE_COLLECTED, TOPIC_ADAPTER_FEE_SET,
};
use crate::error::Error;

const YEAR: u64 = 365 * 24 * 60 * 60;

#[test]
fn set_adapter_fee_succeeds_for_admin() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(50);
    let (client, admin, _t, _tok) = setup_with_token(&env);
    client.set_adapter_fee(&admin, &100);
    assert_eq!(
        client.get_adapter_fee(),
        Some(AdapterFeeState {
            fee_bps: 100,
            accrued: 0,
            last_accrued_at: 50,
        })
    );
}

#[test]
fn set_adapter_fee_rejects_non_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin, _t, _tok) = setup_with_token(&env);
    let stranger = Address::generate(&env);
    assert_eq!(
        client.try_set_adapter_fee(&stranger, &100),
        Err(Ok(Error::Unauthorized))
    );
    assert_eq!(client.get_adapter_fee(), None);
}

#[test]
fn set_adapter_fee_rejects_fee_above_cap() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    assert_eq!(
        client.try_set_adapter_fee(&admin, &(MAX_ADAPTER_FEE_BPS + 1)),
        Err(Ok(Error::AdapterFeeTooHigh))
    );
    client.set_adapter_fee(&admin, &MAX_ADAPTER_FEE_BPS);
}

#[test]
fn collect_adapter_fee_pays_accrued_fee_to_treasury() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, treasury, token) = setup_with_token(&env);
    let user = funded_user(&env, &token, 1_000_000);
    client.deposit(&user, &1_000_000);

    client.set_adapter_fee(&admin, &100); // 1% / year
    env.ledger().set_timestamp(YEAR);

    let collected = client.collect_adapter_fee(&admin);
    assert_eq!(collected, 10_000);
    assert_eq!(balance_of(&env, &token, &treasury), 10_000);
    assert_eq!(client.total_assets(), 990_000);

    let state = client.get_adapter_fee().unwrap();
    assert_eq!(state.accrued, 0);
    assert_eq!(state.last_accrued_at, YEAR);
}

#[test]
fn fee_change_checkpoints_accrual_at_previous_rate() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _treasury, token) = setup_with_token(&env);
    let user = funded_user(&env, &token, 1_000_000);
    client.deposit(&user, &1_000_000);

    client.set_adapter_fee(&admin, &100);
    env.ledger().set_timestamp(YEAR);
    client.set_adapter_fee(&admin, &0);

    let state = client.get_adapter_fee().unwrap();
    assert_eq!(state.fee_bps, 0);
    assert_eq!(state.accrued, 10_000);
}

#[test]
fn collect_adapter_fee_rejects_non_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let user = funded_user(&env, &token, 1_000_000);
    client.deposit(&user, &1_000_000);
    client.set_adapter_fee(&admin, &100);
    env.ledger().set_timestamp(YEAR);

    let stranger = Address::generate(&env);
    assert_eq!(
        client.try_collect_adapter_fee(&stranger),
        Err(Ok(Error::Unauthorized))
    );
}

#[test]
fn collect_adapter_fee_rejects_when_nothing_accrued() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);

    // Never configured.
    assert_eq!(
        client.try_collect_adapter_fee(&admin),
        Err(Ok(Error::NoFeesAccrued))
    );

    // Configured, but no time has elapsed.
    let user = funded_user(&env, &token, 1_000_000);
    client.deposit(&user, &1_000_000);
    client.set_adapter_fee(&admin, &100);
    assert_eq!(
        client.try_collect_adapter_fee(&admin),
        Err(Ok(Error::NoFeesAccrued))
    );
}

#[test]
fn adapter_fee_set_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(3);
    let (client, admin, _t, _tok) = setup_with_token(&env);
    client.set_adapter_fee(&admin, &150);

    let (cid, topics, data) = env.events().all().last().unwrap().clone();
    let expected: soroban_sdk::Vec<Val> = (TOPIC_ADAPTER_FEE_SET,).into_val(&env);
    let decoded: (Address, u32, u64) = soroban_sdk::TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(cid, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (admin, 150, 3));
}

#[test]
fn adapter_fee_collected_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, treasury, token) = setup_with_token(&env);
    let user = funded_user(&env, &token, 1_000_000);
    client.deposit(&user, &1_000_000);
    client.set_adapter_fee(&admin, &200);
    env.ledger().set_timestamp(YEAR);
    client.collect_adapter_fee(&admin);

    let (cid, topics, data) = env.events().all().last().unwrap().clone();
    let expected: soroban_sdk::Vec<Val> = (TOPIC_ADAPTER_FEE_COLLECTED,).into_val(&env);
    let decoded: (Address, Address, i128, u64) =
        soroban_sdk::TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(cid, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (admin, treasury, 20_000, YEAR));
}
