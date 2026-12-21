//! Tests for the yield reinvestment toggle (#761).

use soroban_sdk::testutils::{Address as _, Events as _, Ledger};
use soroban_sdk::{Address, Env, IntoVal, Symbol, TryFromVal, Val, Vec};

use super::{balance_of, funded_user, register_mock_strategy, setup_with_token};
use crate::error::Error;
use crate::reinvest::{TOPIC_REINVEST_TOGGLED, TOPIC_YIELD_REINVESTED};

#[test]
fn set_reinvest_succeeds_for_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);

    assert!(!client.is_reinvest_enabled());
    client.set_reinvest(&admin, &true);
    assert!(client.is_reinvest_enabled());
    client.set_reinvest(&admin, &false);
    assert!(!client.is_reinvest_enabled());
}

#[test]
fn reinvest_rejects_non_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    let stranger = Address::generate(&env);

    assert_eq!(
        client.try_set_reinvest(&stranger, &true),
        Err(Ok(Error::Unauthorized))
    );
    assert!(!client.is_reinvest_enabled());

    client.set_reinvest(&admin, &true);
    assert_eq!(
        client.try_reinvest_yield(&stranger, &10),
        Err(Ok(Error::Unauthorized))
    );
}

#[test]
fn reinvest_yield_moves_idle_funds_into_active_strategy() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    // Deposit while no strategy is active: funds sit idle in the adapter.
    let user = funded_user(&env, &token, 1_000);
    client.deposit(&user, &1_000);
    let (strategy, id) = register_mock_strategy(&env, &client, &admin, &token);
    client.set_active_strategy(&admin, &id);

    client.set_reinvest(&admin, &true);
    assert_eq!(client.reinvest_yield(&admin, &400), 400);
    assert_eq!(client.reinvest_yield(&admin, &100), 500);
    assert_eq!(client.total_reinvested(), 500);
    assert_eq!(balance_of(&env, &token, &client.address), 500);
    assert_eq!(balance_of(&env, &token, &strategy.address), 500);
    assert_eq!(client.total_assets(), 1_000);
}

#[test]
fn reinvest_rejects_invalid_input() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);

    // No-op toggle.
    assert_eq!(
        client.try_set_reinvest(&admin, &false),
        Err(Ok(Error::ReinvestUnchanged))
    );

    // Disabled.
    assert_eq!(
        client.try_reinvest_yield(&admin, &10),
        Err(Ok(Error::ReinvestDisabled))
    );

    client.set_reinvest(&admin, &true);
    assert_eq!(
        client.try_set_reinvest(&admin, &true),
        Err(Ok(Error::ReinvestUnchanged))
    );

    // Non-positive amount.
    assert_eq!(
        client.try_reinvest_yield(&admin, &0),
        Err(Ok(Error::InvalidAmount))
    );

    // No active strategy.
    assert_eq!(
        client.try_reinvest_yield(&admin, &10),
        Err(Ok(Error::StrategyNotFound))
    );

    // More than the free idle balance.
    let user = funded_user(&env, &token, 100);
    client.deposit(&user, &100);
    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);
    client.set_active_strategy(&admin, &id);
    assert_eq!(
        client.try_reinvest_yield(&admin, &101),
        Err(Ok(Error::InsufficientBalance))
    );

    // Deposit cap is respected.
    client.set_strategy_deposit_cap(&admin, &id, &50);
    assert_eq!(
        client.try_reinvest_yield(&admin, &60),
        Err(Ok(Error::StrategyCapExceeded))
    );

    // Paused.
    client.set_paused(&admin, &true);
    assert_eq!(
        client.try_reinvest_yield(&admin, &10),
        Err(Ok(Error::Paused))
    );
}

#[test]
fn reinvest_toggled_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(1_500);
    let (client, admin, _t, _tok) = setup_with_token(&env);
    client.set_reinvest(&admin, &true);

    let (cid, topics, data) = env.events().all().last().unwrap().clone();
    let expected: Vec<Val> = (Symbol::new(&env, TOPIC_REINVEST_TOGGLED),).into_val(&env);
    let decoded: (Address, bool, u64) = TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(cid, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (admin, true, 1_500));
}

#[test]
fn yield_reinvested_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(2_500);
    let (client, admin, _t, token) = setup_with_token(&env);
    let user = funded_user(&env, &token, 300);
    client.deposit(&user, &300);
    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);
    client.set_active_strategy(&admin, &id);
    client.set_reinvest(&admin, &true);
    client.reinvest_yield(&admin, &300);

    let (cid, topics, data) = env.events().all().last().unwrap().clone();
    let expected: Vec<Val> = (Symbol::new(&env, TOPIC_YIELD_REINVESTED), id).into_val(&env);
    let decoded: (Address, i128, i128, u64) = TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(cid, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (admin, 300, 300, 2_500));
}
