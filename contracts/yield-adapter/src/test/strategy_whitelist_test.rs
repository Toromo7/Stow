//! Tests for the strategy whitelist (#765).

use soroban_sdk::testutils::{Address as _, Events as _};
use soroban_sdk::{Address, Env, IntoVal, Val};

use super::setup_with_token;
use crate::error::Error;
use crate::strategy_whitelist::{
    MAX_WHITELISTED_STRATEGIES, TOPIC_STRATEGY_UNWHITELISTED, TOPIC_STRATEGY_WHITELISTED,
};

#[test]
fn whitelist_strategy_succeeds_for_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    let strategy = Address::generate(&env);
    assert!(!client.is_strategy_whitelisted(&strategy));

    client.whitelist_strategy(&admin, &strategy);

    assert!(client.is_strategy_whitelisted(&strategy));
    assert_eq!(client.whitelisted_strategy_count(), 1);
}

#[test]
fn whitelist_strategy_rejects_non_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    let stranger = Address::generate(&env);
    let strategy = Address::generate(&env);
    assert_eq!(
        client.try_whitelist_strategy(&stranger, &strategy),
        Err(Ok(Error::Unauthorized))
    );

    client.whitelist_strategy(&admin, &strategy);
    assert_eq!(
        client.try_unwhitelist_strategy(&stranger, &strategy),
        Err(Ok(Error::Unauthorized))
    );
    assert!(client.is_strategy_whitelisted(&strategy));
}

#[test]
fn unwhitelist_strategy_removes_entry() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    let a = Address::generate(&env);
    let b = Address::generate(&env);
    client.whitelist_strategy(&admin, &a);
    client.whitelist_strategy(&admin, &b);

    client.unwhitelist_strategy(&admin, &a);

    assert!(!client.is_strategy_whitelisted(&a));
    assert!(client.is_strategy_whitelisted(&b));
    assert_eq!(client.whitelisted_strategy_count(), 1);
}

#[test]
fn whitelist_rejects_invalid_inputs() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    let strategy = Address::generate(&env);

    assert_eq!(
        client.try_whitelist_strategy(&admin, &client.address),
        Err(Ok(Error::InvalidStrategy))
    );
    assert_eq!(
        client.try_unwhitelist_strategy(&admin, &strategy),
        Err(Ok(Error::StrategyNotWhitelisted))
    );
    client.whitelist_strategy(&admin, &strategy);
    assert_eq!(
        client.try_whitelist_strategy(&admin, &strategy),
        Err(Ok(Error::StrategyAlreadyWhitelisted))
    );
}

#[test]
fn whitelist_enforces_max_size() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    for _ in 0..MAX_WHITELISTED_STRATEGIES {
        client.whitelist_strategy(&admin, &Address::generate(&env));
    }
    assert_eq!(
        client.try_whitelist_strategy(&admin, &Address::generate(&env)),
        Err(Ok(Error::WhitelistFull))
    );
}

#[test]
fn strategy_whitelisted_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    let strategy = Address::generate(&env);
    client.whitelist_strategy(&admin, &strategy);

    let now = env.ledger().timestamp();
    let (cid, topics, data) = env.events().all().last().unwrap().clone();
    let expected: soroban_sdk::Vec<Val> =
        (TOPIC_STRATEGY_WHITELISTED, strategy).into_val(&env);
    let decoded: (Address, u64) = soroban_sdk::TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(cid, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (admin, now));
}

#[test]
fn strategy_unwhitelisted_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    let strategy = Address::generate(&env);
    client.whitelist_strategy(&admin, &strategy);
    client.unwhitelist_strategy(&admin, &strategy);

    let now = env.ledger().timestamp();
    let (cid, topics, data) = env.events().all().last().unwrap().clone();
    let expected: soroban_sdk::Vec<Val> =
        (TOPIC_STRATEGY_UNWHITELISTED, strategy).into_val(&env);
    let decoded: (Address, u64) = soroban_sdk::TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(cid, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (admin, now));
}
