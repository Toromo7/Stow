//! Tests for harvest scheduling (#756).

use soroban_sdk::testutils::{Address as _, Events as _, Ledger};
use soroban_sdk::{Address, Env, IntoVal, Val};

use super::{activate_mock_strategy, setup_with_token};
use crate::error::Error;
use crate::harvest_schedule::{
    MAX_HARVEST_SCHEDULE_DELAY, TOPIC_HARVEST_EXECUTED, TOPIC_HARVEST_SCHEDULED,
};

#[test]
fn schedule_harvest_succeeds_for_admin() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(1_000);
    let (client, admin, _t, _tok) = setup_with_token(&env);

    client.schedule_harvest(&admin, &1_500);
    let schedule = client.get_harvest_schedule().unwrap();
    assert_eq!(schedule.scheduled_by, admin);
    assert_eq!(schedule.execute_after, 1_500);
    assert_eq!(schedule.scheduled_at, 1_000);
    assert_eq!(schedule.executed_at, None);
    assert_eq!(schedule.delta, 0);
}

#[test]
fn schedule_harvest_rejects_non_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin, _t, _tok) = setup_with_token(&env);
    let stranger = Address::generate(&env);
    assert_eq!(
        client.try_schedule_harvest(&stranger, &100),
        Err(Ok(Error::Unauthorized))
    );
    assert_eq!(client.get_harvest_schedule(), None);
}

#[test]
fn schedule_harvest_rejects_invalid_times() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(1_000);
    let (client, admin, _t, _tok) = setup_with_token(&env);

    // Not in the future.
    assert_eq!(
        client.try_schedule_harvest(&admin, &1_000),
        Err(Ok(Error::InvalidHarvestSchedule))
    );
    assert_eq!(
        client.try_schedule_harvest(&admin, &500),
        Err(Ok(Error::InvalidHarvestSchedule))
    );
    // Too far ahead.
    assert_eq!(
        client.try_schedule_harvest(&admin, &(1_000 + MAX_HARVEST_SCHEDULE_DELAY + 1)),
        Err(Ok(Error::InvalidHarvestSchedule))
    );
    // Exactly at the horizon is allowed.
    client.schedule_harvest(&admin, &(1_000 + MAX_HARVEST_SCHEDULE_DELAY));
}

#[test]
fn execute_harvest_applies_scheduled_harvest() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (strategy, _id) = activate_mock_strategy(&env, &client, &admin, &token);
    let keeper = Address::generate(&env);

    client.schedule_harvest(&admin, &100);
    strategy.set_reported_balance(&client.address, &500);
    env.ledger().set_timestamp(100);

    let delta = client.execute_harvest(&keeper);
    assert_eq!(delta, 500);

    let schedule = client.get_harvest_schedule().unwrap();
    assert_eq!(schedule.executed_at, Some(100));
    assert_eq!(schedule.delta, 500);
}

#[test]
fn execute_harvest_rejects_before_due_time() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    activate_mock_strategy(&env, &client, &admin, &token);
    let keeper = Address::generate(&env);

    client.schedule_harvest(&admin, &100);
    env.ledger().set_timestamp(99);
    assert_eq!(
        client.try_execute_harvest(&keeper),
        Err(Ok(Error::HarvestNotDue))
    );
}

#[test]
fn execute_harvest_rejects_without_pending_schedule() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    activate_mock_strategy(&env, &client, &admin, &token);
    let keeper = Address::generate(&env);

    assert_eq!(
        client.try_execute_harvest(&keeper),
        Err(Ok(Error::HarvestNotScheduled))
    );

    client.schedule_harvest(&admin, &100);
    env.ledger().set_timestamp(100);
    client.execute_harvest(&keeper);
    // Already executed: cannot run twice.
    assert_eq!(
        client.try_execute_harvest(&keeper),
        Err(Ok(Error::HarvestNotScheduled))
    );
}

#[test]
fn harvest_scheduled_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(10);
    let (client, admin, _t, _tok) = setup_with_token(&env);
    client.schedule_harvest(&admin, &250);

    let (cid, topics, data) = env.events().all().last().unwrap().clone();
    let expected: soroban_sdk::Vec<Val> = (TOPIC_HARVEST_SCHEDULED,).into_val(&env);
    let decoded: (Address, u64, u64) = soroban_sdk::TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(cid, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (admin, 250, 10));
}

#[test]
fn harvest_executed_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (strategy, _id) = activate_mock_strategy(&env, &client, &admin, &token);
    let keeper = Address::generate(&env);

    client.schedule_harvest(&admin, &100);
    strategy.set_reported_balance(&client.address, &42);
    env.ledger().set_timestamp(100);
    client.execute_harvest(&keeper);

    let (cid, topics, data) = env.events().all().last().unwrap().clone();
    let expected: soroban_sdk::Vec<Val> = (TOPIC_HARVEST_EXECUTED,).into_val(&env);
    let decoded: (Address, i128, u64) = soroban_sdk::TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(cid, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (keeper, 42, 100));
}
