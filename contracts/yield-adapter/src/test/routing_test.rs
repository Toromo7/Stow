//! Tests for multi-strategy routing (#759).

use soroban_sdk::testutils::{Address as _, Events as _};
use soroban_sdk::{vec, Address, Env, IntoVal, Symbol, TryFromVal, Val, Vec};

use super::{register_mock_strategy, setup_with_token};
use crate::error::Error;
use crate::routing::{
    RouteAllocation, StrategyRoute, MAX_ROUTES, TOPIC_DEPOSIT_ROUTED, TOPIC_STRATEGY_ADDED,
};

#[test]
fn add_strategy_succeeds_for_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);

    assert_eq!(client.add_strategy(&admin, &id, &6_000), 6_000);
    assert_eq!(
        client.get_routes(),
        vec![
            &env,
            StrategyRoute {
                strategy_id: id,
                weight_bps: 6_000
            }
        ]
    );
}

#[test]
fn add_strategy_updates_existing_weight() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);

    client.add_strategy(&admin, &id, &6_000);
    assert_eq!(client.add_strategy(&admin, &id, &10_000), 10_000);
    assert_eq!(client.get_routes().len(), 1);
}

#[test]
fn add_strategy_rejects_non_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);
    let stranger = Address::generate(&env);

    assert_eq!(
        client.try_add_strategy(&stranger, &id, &5_000),
        Err(Ok(Error::Unauthorized))
    );
    assert_eq!(client.get_routes().len(), 0);
}

#[test]
fn add_strategy_rejects_invalid_weight() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, a) = register_mock_strategy(&env, &client, &admin, &token);
    let (_s2, b) = register_mock_strategy(&env, &client, &admin, &token);

    assert_eq!(
        client.try_add_strategy(&admin, &a, &0),
        Err(Ok(Error::InvalidRouteWeight))
    );
    assert_eq!(
        client.try_add_strategy(&admin, &a, &10_001),
        Err(Ok(Error::InvalidRouteWeight))
    );

    // Total weight may not exceed 100%.
    client.add_strategy(&admin, &a, &7_000);
    assert_eq!(
        client.try_add_strategy(&admin, &b, &3_001),
        Err(Ok(Error::InvalidRouteWeight))
    );
}

#[test]
fn add_strategy_rejects_unknown_and_deregistered_strategy() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    assert_eq!(
        client.try_add_strategy(&admin, &99, &1_000),
        Err(Ok(Error::StrategyNotFound))
    );

    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);
    client.deregister_strategy(&admin, &id);
    assert_eq!(
        client.try_add_strategy(&admin, &id, &1_000),
        Err(Ok(Error::StrategyNotFound))
    );
}

#[test]
fn add_strategy_rejects_strategy_in_emergency_exit() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);
    client.trigger_emergency_exit(&admin, &id);

    assert_eq!(
        client.try_add_strategy(&admin, &id, &1_000),
        Err(Ok(Error::StrategyInEmergencyExit))
    );
}

#[test]
fn add_strategy_enforces_max_routes() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    for _ in 0..MAX_ROUTES {
        let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);
        client.add_strategy(&admin, &id, &1);
    }
    let (_s, extra) = register_mock_strategy(&env, &client, &admin, &token);
    assert_eq!(
        client.try_add_strategy(&admin, &extra, &1),
        Err(Ok(Error::TooManyRoutes))
    );
}

#[test]
fn route_deposit_splits_by_weight() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, a) = register_mock_strategy(&env, &client, &admin, &token);
    let (_s2, b) = register_mock_strategy(&env, &client, &admin, &token);
    client.add_strategy(&admin, &a, &7_000);
    client.add_strategy(&admin, &b, &3_000);

    let allocations = client.route_deposit(&1_000);
    assert_eq!(
        allocations,
        vec![
            &env,
            RouteAllocation {
                strategy_id: a,
                amount: 700
            },
            RouteAllocation {
                strategy_id: b,
                amount: 300
            }
        ]
    );
}

#[test]
fn route_deposit_assigns_rounding_remainder_to_first_route() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, a) = register_mock_strategy(&env, &client, &admin, &token);
    let (_s2, b) = register_mock_strategy(&env, &client, &admin, &token);
    let (_s3, c) = register_mock_strategy(&env, &client, &admin, &token);
    client.add_strategy(&admin, &a, &1_000);
    client.add_strategy(&admin, &b, &1_000);
    client.add_strategy(&admin, &c, &1_000);

    let allocations = client.route_deposit(&100);
    assert_eq!(allocations.get(0).unwrap().amount, 34);
    assert_eq!(allocations.get(1).unwrap().amount, 33);
    assert_eq!(allocations.get(2).unwrap().amount, 33);
}

#[test]
fn route_deposit_skips_strategies_in_emergency_exit() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, a) = register_mock_strategy(&env, &client, &admin, &token);
    let (_s2, b) = register_mock_strategy(&env, &client, &admin, &token);
    client.add_strategy(&admin, &a, &5_000);
    client.add_strategy(&admin, &b, &5_000);
    client.trigger_emergency_exit(&admin, &a);

    let allocations = client.route_deposit(&1_000);
    assert_eq!(
        allocations,
        vec![
            &env,
            RouteAllocation {
                strategy_id: b,
                amount: 1_000
            }
        ]
    );
}

#[test]
fn route_deposit_rejects_invalid_input() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);

    assert_eq!(client.try_route_deposit(&100), Err(Ok(Error::NoRoutes)));

    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);
    client.add_strategy(&admin, &id, &5_000);
    assert_eq!(client.try_route_deposit(&0), Err(Ok(Error::InvalidAmount)));
    assert_eq!(client.try_route_deposit(&-1), Err(Ok(Error::InvalidAmount)));
}

#[test]
fn strategy_added_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);
    client.add_strategy(&admin, &id, &4_000);

    let now = env.ledger().timestamp();
    let (cid, topics, data) = env.events().all().last().unwrap().clone();
    let expected: Vec<Val> = (Symbol::new(&env, TOPIC_STRATEGY_ADDED), id).into_val(&env);
    let decoded: (Address, u32, u32, u64) = TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(cid, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (admin, 4_000, 4_000, now));
}

#[test]
fn deposit_routed_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);
    client.add_strategy(&admin, &id, &10_000);
    let allocations = client.route_deposit(&500);

    let now = env.ledger().timestamp();
    let (cid, topics, data) = env.events().all().last().unwrap().clone();
    let expected: Vec<Val> = (Symbol::new(&env, TOPIC_DEPOSIT_ROUTED),).into_val(&env);
    let decoded: (i128, Vec<RouteAllocation>, u64) =
        TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(cid, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (500, allocations, now));
}
