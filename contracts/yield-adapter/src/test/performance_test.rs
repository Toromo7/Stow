//! Tests for strategy performance tracking (#762).

use soroban_sdk::testutils::{Address as _, Events as _, Ledger};
use soroban_sdk::{Address, Env, IntoVal, Symbol, TryFromVal, Val, Vec};

use super::{register_mock_strategy, setup_with_token};
use crate::error::Error;
use crate::performance::{TOPIC_PERFORMANCE_QUERIED, TOPIC_PERFORMANCE_RECORDED};

#[test]
fn record_performance_succeeds_for_admin() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(1_000);
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);

    let record = client.record_performance(&admin, &id, &10_000, &250);
    assert_eq!(record.strategy_id, id);
    assert_eq!(record.cumulative_yield, 250);
    assert_eq!(record.last_yield, 250);
    assert_eq!(record.last_principal, 10_000);
    assert_eq!(record.last_return_bps, 250);
    assert_eq!(record.samples, 1);
    assert_eq!(record.first_recorded_at, 1_000);
    assert_eq!(record.last_recorded_at, 1_000);
}

#[test]
fn get_performance_accumulates_reports() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(1_000);
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);

    client.record_performance(&admin, &id, &10_000, &500);
    env.ledger().set_timestamp(2_000);
    client.record_performance(&admin, &id, &20_000, &-100);

    let record = client.get_performance(&id);
    assert_eq!(record.cumulative_yield, 400);
    assert_eq!(record.last_yield, -100);
    assert_eq!(record.last_principal, 20_000);
    assert_eq!(record.last_return_bps, -50);
    assert_eq!(record.samples, 2);
    assert_eq!(record.first_recorded_at, 1_000);
    assert_eq!(record.last_recorded_at, 2_000);
}

#[test]
fn record_performance_rejects_non_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);
    let stranger = Address::generate(&env);

    assert_eq!(
        client.try_record_performance(&stranger, &id, &1_000, &10),
        Err(Ok(Error::Unauthorized))
    );
    assert_eq!(
        client.try_get_performance(&id),
        Err(Ok(Error::PerformanceNotFound))
    );
}

#[test]
fn performance_rejects_invalid_input() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);

    assert_eq!(
        client.try_record_performance(&admin, &99, &1_000, &10),
        Err(Ok(Error::StrategyNotFound))
    );
    assert_eq!(
        client.try_get_performance(&99),
        Err(Ok(Error::StrategyNotFound))
    );

    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);
    assert_eq!(
        client.try_record_performance(&admin, &id, &0, &10),
        Err(Ok(Error::InvalidPerformance))
    );
    assert_eq!(
        client.try_record_performance(&admin, &id, &-5, &10),
        Err(Ok(Error::InvalidPerformance))
    );
    // A loss larger than the principal is impossible.
    assert_eq!(
        client.try_record_performance(&admin, &id, &1_000, &-1_001),
        Err(Ok(Error::InvalidPerformance))
    );
    // A total loss is allowed.
    assert_eq!(
        client.record_performance(&admin, &id, &1_000, &-1_000).last_return_bps,
        -10_000
    );
}

#[test]
fn performance_recorded_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(5_000);
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);
    client.record_performance(&admin, &id, &4_000, &100);

    let (cid, topics, data) = env.events().all().last().unwrap().clone();
    let expected: Vec<Val> = (Symbol::new(&env, TOPIC_PERFORMANCE_RECORDED), id).into_val(&env);
    let decoded: (Address, i128, i128, u64) = TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(cid, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (admin, 100, 250, 5_000));
}

#[test]
fn performance_queried_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(6_000);
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);
    client.record_performance(&admin, &id, &4_000, &100);
    client.get_performance(&id);

    let (cid, topics, data) = env.events().all().last().unwrap().clone();
    let expected: Vec<Val> = (Symbol::new(&env, TOPIC_PERFORMANCE_QUERIED), id).into_val(&env);
    let decoded: (i128, u32, u64) = TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(cid, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (100, 1, 6_000));
}
