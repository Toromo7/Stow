//! Tests for emergency strategy exit (#760).

use soroban_sdk::testutils::{Address as _, Events as _, Ledger};
use soroban_sdk::{Address, Env, IntoVal, Symbol, TryFromVal, Val, Vec};

use super::{
    activate_mock_strategy, balance_of, funded_user, register_mock_strategy, setup_with_token,
};
use crate::emergency_exit::{TOPIC_EMERGENCY_EXIT_COMPLETED, TOPIC_EMERGENCY_EXIT_TRIGGERED};
use crate::error::Error;

#[test]
fn trigger_emergency_exit_succeeds_for_admin() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(1_000);
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);

    let exit = client.trigger_emergency_exit(&admin, &id);
    assert_eq!(exit.strategy_id, id);
    assert_eq!(exit.triggered_by, admin);
    assert_eq!(exit.triggered_at, 1_000);
    assert_eq!(exit.completed_at, None);
    assert_eq!(exit.recovered, 0);
    assert_eq!(client.get_emergency_exit(&id), exit);
}

#[test]
fn emergency_exit_rejects_non_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);
    let stranger = Address::generate(&env);

    assert_eq!(
        client.try_trigger_emergency_exit(&stranger, &id),
        Err(Ok(Error::Unauthorized))
    );

    client.trigger_emergency_exit(&admin, &id);
    assert_eq!(
        client.try_complete_emergency_exit(&stranger, &id),
        Err(Ok(Error::Unauthorized))
    );
}

#[test]
fn complete_emergency_exit_pulls_funds_from_active_strategy() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(2_000);
    let (client, admin, _t, token) = setup_with_token(&env);
    let (strategy, id) = activate_mock_strategy(&env, &client, &admin, &token);
    let user = funded_user(&env, &token, 1_000);
    client.deposit(&user, &1_000);
    assert_eq!(balance_of(&env, &token, &strategy.address), 1_000);

    client.trigger_emergency_exit(&admin, &id);
    env.ledger().set_timestamp(2_500);
    let exit = client.complete_emergency_exit(&admin, &id);

    assert_eq!(exit.completed_at, Some(2_500));
    assert_eq!(exit.recovered, 1_000);
    assert_eq!(client.get_emergency_exit(&id), exit);
    assert_eq!(balance_of(&env, &token, &client.address), 1_000);
    assert_eq!(balance_of(&env, &token, &strategy.address), 0);
    // The strategy is no longer active but stays registered.
    assert_eq!(client.total_assets(), 1_000);
    assert_eq!(client.get_strategy(&id).deregistered_at, None);
}

#[test]
fn complete_emergency_exit_for_inactive_strategy_recovers_nothing() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);

    client.trigger_emergency_exit(&admin, &id);
    let exit = client.complete_emergency_exit(&admin, &id);
    assert_eq!(exit.recovered, 0);
    assert!(exit.completed_at.is_some());
}

#[test]
fn emergency_exit_rejects_invalid_input() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);

    assert_eq!(
        client.try_trigger_emergency_exit(&admin, &99),
        Err(Ok(Error::StrategyNotFound))
    );

    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);
    // Cannot complete an exit that was never triggered.
    assert_eq!(
        client.try_complete_emergency_exit(&admin, &id),
        Err(Ok(Error::EmergencyExitNotTriggered))
    );
    assert_eq!(
        client.try_get_emergency_exit(&id),
        Err(Ok(Error::EmergencyExitNotTriggered))
    );

    // Cannot trigger twice while pending.
    client.trigger_emergency_exit(&admin, &id);
    assert_eq!(
        client.try_trigger_emergency_exit(&admin, &id),
        Err(Ok(Error::EmergencyExitAlreadyTriggered))
    );

    // Cannot complete twice.
    client.complete_emergency_exit(&admin, &id);
    assert_eq!(
        client.try_complete_emergency_exit(&admin, &id),
        Err(Ok(Error::EmergencyExitNotTriggered))
    );

    // A new exit can be triggered once the previous one completed.
    assert!(client.try_trigger_emergency_exit(&admin, &id).is_ok());
}

#[test]
fn emergency_exit_triggered_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(3_000);
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);
    client.trigger_emergency_exit(&admin, &id);

    let (cid, topics, data) = env.events().all().last().unwrap().clone();
    let expected: Vec<Val> =
        (Symbol::new(&env, TOPIC_EMERGENCY_EXIT_TRIGGERED), id).into_val(&env);
    let decoded: (Address, u64) = TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(cid, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (admin, 3_000));
}

#[test]
fn emergency_exit_completed_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(4_000);
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, id) = activate_mock_strategy(&env, &client, &admin, &token);
    let user = funded_user(&env, &token, 600);
    client.deposit(&user, &600);
    client.trigger_emergency_exit(&admin, &id);
    client.complete_emergency_exit(&admin, &id);

    let (cid, topics, data) = env.events().all().last().unwrap().clone();
    let expected: Vec<Val> =
        (Symbol::new(&env, TOPIC_EMERGENCY_EXIT_COMPLETED), id).into_val(&env);
    let decoded: (Address, i128, u64) = TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(cid, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (admin, 600, 4_000));
}
