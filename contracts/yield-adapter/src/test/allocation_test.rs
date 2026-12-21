//! Tests for strategy allocation weights (#755).

use soroban_sdk::testutils::{Address as _, Events as _};
use soroban_sdk::{vec, Address, Env, IntoVal, Val, Vec};

use super::{register_mock_strategy, setup_with_token};
use crate::allocation::{StrategyAllocation, TOPIC_ALLOCATION_QUERIED, TOPIC_ALLOCATION_SET};
use crate::error::Error;

fn entry(strategy_id: u64, weight_bps: u32) -> StrategyAllocation {
    StrategyAllocation {
        strategy_id,
        weight_bps,
    }
}

#[test]
fn set_allocation_succeeds_for_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s1, a) = register_mock_strategy(&env, &client, &admin, &token);
    let (_s2, b) = register_mock_strategy(&env, &client, &admin, &token);

    let allocations = vec![&env, entry(a, 6_000), entry(b, 4_000)];
    client.set_allocation(&admin, &allocations);
    assert_eq!(client.get_allocation(), allocations);
}

#[test]
fn set_allocation_replaces_previous_allocation() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s1, a) = register_mock_strategy(&env, &client, &admin, &token);
    let (_s2, b) = register_mock_strategy(&env, &client, &admin, &token);

    client.set_allocation(&admin, &vec![&env, entry(a, 5_000), entry(b, 5_000)]);
    let updated = vec![&env, entry(b, 10_000)];
    client.set_allocation(&admin, &updated);
    assert_eq!(client.get_allocation(), updated);
}

#[test]
fn get_allocation_defaults_to_empty() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin, _t, _tok) = setup_with_token(&env);
    assert_eq!(client.get_allocation().len(), 0);
}

#[test]
fn set_allocation_rejects_non_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, a) = register_mock_strategy(&env, &client, &admin, &token);
    let stranger = Address::generate(&env);
    assert_eq!(
        client.try_set_allocation(&stranger, &vec![&env, entry(a, 10_000)]),
        Err(Ok(Error::Unauthorized))
    );
    assert_eq!(client.get_allocation().len(), 0);
}

#[test]
fn set_allocation_rejects_invalid_inputs() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s1, a) = register_mock_strategy(&env, &client, &admin, &token);
    let (_s2, b) = register_mock_strategy(&env, &client, &admin, &token);

    // Empty.
    let empty: Vec<StrategyAllocation> = Vec::new(&env);
    assert_eq!(
        client.try_set_allocation(&admin, &empty),
        Err(Ok(Error::InvalidAllocation))
    );
    // Zero weight.
    assert_eq!(
        client.try_set_allocation(&admin, &vec![&env, entry(a, 10_000), entry(b, 0)]),
        Err(Ok(Error::InvalidAllocation))
    );
    // Duplicate strategy.
    assert_eq!(
        client.try_set_allocation(&admin, &vec![&env, entry(a, 5_000), entry(a, 5_000)]),
        Err(Ok(Error::InvalidAllocation))
    );
    // Weights do not sum to 100%.
    assert_eq!(
        client.try_set_allocation(&admin, &vec![&env, entry(a, 5_000), entry(b, 4_000)]),
        Err(Ok(Error::AllocationWeightsMismatch))
    );
    assert_eq!(
        client.try_set_allocation(&admin, &vec![&env, entry(a, 6_000), entry(b, 5_000)]),
        Err(Ok(Error::AllocationWeightsMismatch))
    );
    // Unknown strategy.
    assert_eq!(
        client.try_set_allocation(&admin, &vec![&env, entry(99, 10_000)]),
        Err(Ok(Error::StrategyNotFound))
    );
}

#[test]
fn set_allocation_rejects_deregistered_strategy() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, a) = register_mock_strategy(&env, &client, &admin, &token);
    client.deregister_strategy(&admin, &a);
    assert_eq!(
        client.try_set_allocation(&admin, &vec![&env, entry(a, 10_000)]),
        Err(Ok(Error::InvalidAllocation))
    );
}

#[test]
fn allocation_set_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, a) = register_mock_strategy(&env, &client, &admin, &token);
    let allocations = vec![&env, entry(a, 10_000)];
    client.set_allocation(&admin, &allocations);

    let now = env.ledger().timestamp();
    let (cid, topics, data) = env.events().all().last().unwrap().clone();
    let expected: Vec<Val> = (TOPIC_ALLOCATION_SET,).into_val(&env);
    let decoded: (Address, Vec<StrategyAllocation>, u64) =
        soroban_sdk::TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(cid, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (admin, allocations, now));
}

#[test]
fn allocation_queried_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, a) = register_mock_strategy(&env, &client, &admin, &token);
    let allocations = vec![&env, entry(a, 10_000)];
    client.set_allocation(&admin, &allocations);
    client.get_allocation();

    let now = env.ledger().timestamp();
    let (cid, topics, data) = env.events().all().last().unwrap().clone();
    let expected: Vec<Val> = (TOPIC_ALLOCATION_QUERIED,).into_val(&env);
    let decoded: (Vec<StrategyAllocation>, u64) =
        soroban_sdk::TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(cid, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (allocations, now));
}
