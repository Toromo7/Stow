//! Comprehensive tests for the savings delegation mechanism.
//!
//! Tests cover:
//! - Delegation lifecycle (grant, update, revoke)
//! - Permission levels (ViewOnly, Deposit, Full)
//! - Delegated deposits and withdrawals
//! - Expiry handling
//! - Error conditions and edge cases

#![cfg(test)]

use soroban_sdk::{
    symbol_short, testutils::Address as _, token, Address, Env, String,
};

use crate::{
    error::Error,
    types::{Delegation, FlexibleAccount, PermissionLevel},
    SavingsVaultClient,
};

fn setup_test_env() -> (Env, SavingsVaultClient, Address, Address, Address, Address) {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register_contract(None, crate::SavingsVault);
    let client = SavingsVaultClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token_id = env.register_stellar_asset_contract(token_admin.clone());

    client.initialize(&admin, &token_id);

    let owner = Address::generate(&env);
    let delegate = Address::generate(&env);

    // Fund owner and delegate with tokens
    let token_client = token::Client::new(&env, &token_id);
    token_client.mint(&owner, &100_000_000);
    token_client.mint(&delegate, &100_000_000);

    (env, client, admin, owner, delegate, token_id)
}

// --- Delegation lifecycle tests ---

#[test]
fn test_delegate_savings_view_only() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    let result = client.delegate_savings(
        &owner,
        &delegate,
        &PermissionLevel::ViewOnly,
        &None,
    );
    assert!(result.is_ok());

    let delegation = client.get_delegation(&owner, &delegate).unwrap();
    assert_eq!(delegation.owner, owner);
    assert_eq!(delegation.delegate, delegate);
    assert_eq!(delegation.level, PermissionLevel::ViewOnly);
    assert_eq!(delegation.expires_at, None);
    assert!(delegation.created_at > 0);
    assert_eq!(delegation.created_at, delegation.updated_at);
}

#[test]
fn test_delegate_savings_deposit_level() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    let result = client.delegate_savings(
        &owner,
        &delegate,
        &PermissionLevel::Deposit,
        &None,
    );
    assert!(result.is_ok());

    let delegation = client.get_delegation(&owner, &delegate).unwrap();
    assert_eq!(delegation.level, PermissionLevel::Deposit);
}

#[test]
fn test_delegate_savings_full_level() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    let result = client.delegate_savings(
        &owner,
        &delegate,
        &PermissionLevel::Full,
        &None,
    );
    assert!(result.is_ok());

    let delegation = client.get_delegation(&owner, &delegate).unwrap();
    assert_eq!(delegation.level, PermissionLevel::Full);
}

#[test]
fn test_delegate_savings_with_expiry() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    let now = env.ledger().timestamp();
    let expiry = now + 86400; // 1 day from now

    let result = client.delegate_savings(
        &owner,
        &delegate,
        &PermissionLevel::Full,
        &Some(expiry),
    );
    assert!(result.is_ok());

    let delegation = client.get_delegation(&owner, &delegate).unwrap();
    assert_eq!(delegation.expires_at, Some(expiry));
}

#[test]
fn test_delegate_savings_self_delegation_blocked() {
    let (env, client, _admin, owner, _delegate, _token) = setup_test_env();

    let result = client.delegate_savings(
        &owner,
        &owner, // self-delegation
        &PermissionLevel::Full,
        &None,
    );
    assert_eq!(result, Err(Ok(Error::InvalidAddress)));
}

#[test]
fn test_delegate_savings_duplicate_blocked() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    client
        .delegate_savings(&owner, &delegate, &PermissionLevel::ViewOnly, &None)
        .unwrap();

    let result = client.delegate_savings(
        &owner,
        &delegate,
        &PermissionLevel::Full,
        &None,
    );
    assert_eq!(result, Err(Ok(Error::ConflictingState)));
}

#[test]
fn test_delegate_savings_past_expiry_blocked() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    let now = env.ledger().timestamp();
    let past_expiry = now - 1;

    let result = client.delegate_savings(
        &owner,
        &delegate,
        &PermissionLevel::Full,
        &Some(past_expiry),
    );
    assert_eq!(result, Err(Ok(Error::InvalidTimestamp)));
}

#[test]
fn test_delegate_savings_current_time_expiry_blocked() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    let now = env.ledger().timestamp();

    let result = client.delegate_savings(
        &owner,
        &delegate,
        &PermissionLevel::Full,
        &Some(now),
    );
    assert_eq!(result, Err(Ok(Error::InvalidTimestamp)));
}

// --- Update delegation tests ---

#[test]
fn test_update_delegation_level() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    client
        .delegate_savings(&owner, &delegate, &PermissionLevel::ViewOnly, &None)
        .unwrap();

    env.ledger().with_mut(|li| li.timestamp += 100);

    let result = client.update_delegation(
        &owner,
        &delegate,
        &PermissionLevel::Full,
        &None,
    );
    assert!(result.is_ok());

    let delegation = client.get_delegation(&owner, &delegate).unwrap();
    assert_eq!(delegation.level, PermissionLevel::Full);
    assert!(delegation.updated_at > delegation.created_at);
}

#[test]
fn test_update_delegation_expiry() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    client
        .delegate_savings(&owner, &delegate, &PermissionLevel::Full, &None)
        .unwrap();

    let now = env.ledger().timestamp();
    let expiry = now + 3600;

    let result = client.update_delegation(
        &owner,
        &delegate,
        &PermissionLevel::Full,
        &Some(expiry),
    );
    assert!(result.is_ok());

    let delegation = client.get_delegation(&owner, &delegate).unwrap();
    assert_eq!(delegation.expires_at, Some(expiry));
}

#[test]
fn test_update_delegation_not_found() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    let result = client.update_delegation(
        &owner,
        &delegate,
        &PermissionLevel::Full,
        &None,
    );
    assert_eq!(result, Err(Ok(Error::NotFound)));
}

// --- Revoke delegation tests ---

#[test]
fn test_revoke_delegation() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    client
        .delegate_savings(&owner, &delegate, &PermissionLevel::Full, &None)
        .unwrap();

    let result = client.revoke_delegation(&owner, &delegate);
    assert!(result.is_ok());

    let delegation_result = client.get_delegation(&owner, &delegate);
    assert_eq!(delegation_result, Err(Ok(Error::NotFound)));
}

#[test]
fn test_revoke_delegation_not_found() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    let result = client.revoke_delegation(&owner, &delegate);
    assert_eq!(result, Err(Ok(Error::NotFound)));
}

// --- Delegated deposit tests ---

#[test]
fn test_delegated_deposit_with_deposit_permission() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    client
        .delegate_savings(&owner, &delegate, &PermissionLevel::Deposit, &None)
        .unwrap();

    let amount = 1_000_000;
    let result = client.delegated_deposit(&delegate, &owner, &amount);
    assert!(result.is_ok());

    let account = client.get_account(&owner).unwrap();
    assert_eq!(account.balance, amount);
    assert_eq!(account.owner, owner);
}

#[test]
fn test_delegated_deposit_with_full_permission() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    client
        .delegate_savings(&owner, &delegate, &PermissionLevel::Full, &None)
        .unwrap();

    let amount = 2_000_000;
    let result = client.delegated_deposit(&delegate, &owner, &amount);
    assert!(result.is_ok());

    let account = client.get_account(&owner).unwrap();
    assert_eq!(account.balance, amount);
}

#[test]
fn test_delegated_deposit_view_only_blocked() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    client
        .delegate_savings(&owner, &delegate, &PermissionLevel::ViewOnly, &None)
        .unwrap();

    let amount = 1_000_000;
    let result = client.delegated_deposit(&delegate, &owner, &amount);
    assert_eq!(result, Err(Ok(Error::Unauthorized)));
}

#[test]
fn test_delegated_deposit_no_delegation_blocked() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    let amount = 1_000_000;
    let result = client.delegated_deposit(&delegate, &owner, &amount);
    assert_eq!(result, Err(Ok(Error::NotFound)));
}

#[test]
fn test_delegated_deposit_multiple_deposits() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    client
        .delegate_savings(&owner, &delegate, &PermissionLevel::Deposit, &None)
        .unwrap();

    client.delegated_deposit(&delegate, &owner, &1_000_000).unwrap();
    client.delegated_deposit(&delegate, &owner, &2_000_000).unwrap();

    let account = client.get_account(&owner).unwrap();
    assert_eq!(account.balance, 3_000_000);
}

#[test]
fn test_delegated_deposit_invalid_amount() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    client
        .delegate_savings(&owner, &delegate, &PermissionLevel::Deposit, &None)
        .unwrap();

    let result = client.delegated_deposit(&delegate, &owner, &0);
    assert_eq!(result, Err(Ok(Error::InvalidAmount)));

    let result = client.delegated_deposit(&delegate, &owner, &-100);
    assert_eq!(result, Err(Ok(Error::InvalidAmount)));
}

// --- Delegated withdraw tests ---

#[test]
fn test_delegated_withdraw_with_full_permission() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    // Owner deposits first
    client.deposit(&owner, &5_000_000).unwrap();

    client
        .delegate_savings(&owner, &delegate, &PermissionLevel::Full, &None)
        .unwrap();

    let withdraw_amount = 2_000_000;
    let result = client.delegated_withdraw(&delegate, &owner, &withdraw_amount);
    assert!(result.is_ok());

    let account = client.get_account(&owner).unwrap();
    assert_eq!(account.balance, 3_000_000);
}

#[test]
fn test_delegated_withdraw_deposit_level_blocked() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    client.deposit(&owner, &5_000_000).unwrap();

    client
        .delegate_savings(&owner, &delegate, &PermissionLevel::Deposit, &None)
        .unwrap();

    let result = client.delegated_withdraw(&delegate, &owner, &1_000_000);
    assert_eq!(result, Err(Ok(Error::Unauthorized)));
}

#[test]
fn test_delegated_withdraw_view_only_blocked() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    client.deposit(&owner, &5_000_000).unwrap();

    client
        .delegate_savings(&owner, &delegate, &PermissionLevel::ViewOnly, &None)
        .unwrap();

    let result = client.delegated_withdraw(&delegate, &owner, &1_000_000);
    assert_eq!(result, Err(Ok(Error::Unauthorized)));
}

#[test]
fn test_delegated_withdraw_insufficient_balance() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    client.deposit(&owner, &1_000_000).unwrap();

    client
        .delegate_savings(&owner, &delegate, &PermissionLevel::Full, &None)
        .unwrap();

    let result = client.delegated_withdraw(&delegate, &owner, &2_000_000);
    assert_eq!(result, Err(Ok(Error::InsufficientBalance)));
}

#[test]
fn test_delegated_withdraw_no_account() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    client
        .delegate_savings(&owner, &delegate, &PermissionLevel::Full, &None)
        .unwrap();

    let result = client.delegated_withdraw(&delegate, &owner, &1_000_000);
    assert_eq!(result, Err(Ok(Error::NotFound)));
}

#[test]
fn test_delegated_withdraw_funds_go_to_owner() {
    let (env, client, _admin, owner, delegate, token_id) = setup_test_env();

    let token_client = token::Client::new(&env, &token_id);
    
    // Owner deposits
    client.deposit(&owner, &10_000_000).unwrap();

    client
        .delegate_savings(&owner, &delegate, &PermissionLevel::Full, &None)
        .unwrap();

    let initial_owner_balance = token_client.balance(&owner);
    let initial_delegate_balance = token_client.balance(&delegate);

    // Delegate withdraws
    client.delegated_withdraw(&delegate, &owner, &3_000_000).unwrap();

    let final_owner_balance = token_client.balance(&owner);
    let final_delegate_balance = token_client.balance(&delegate);

    // Owner receives the funds, not the delegate
    assert_eq!(final_owner_balance, initial_owner_balance + 3_000_000);
    assert_eq!(final_delegate_balance, initial_delegate_balance);
}

// --- Expiry tests ---

#[test]
fn test_delegated_deposit_after_expiry_blocked() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    let now = env.ledger().timestamp();
    let expiry = now + 100;

    client
        .delegate_savings(&owner, &delegate, &PermissionLevel::Deposit, &Some(expiry))
        .unwrap();

    // Advance time past expiry
    env.ledger().with_mut(|li| li.timestamp = expiry + 1);

    let result = client.delegated_deposit(&delegate, &owner, &1_000_000);
    assert_eq!(result, Err(Ok(Error::OperationExpired)));
}

#[test]
fn test_delegated_withdraw_after_expiry_blocked() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    client.deposit(&owner, &5_000_000).unwrap();

    let now = env.ledger().timestamp();
    let expiry = now + 100;

    client
        .delegate_savings(&owner, &delegate, &PermissionLevel::Full, &Some(expiry))
        .unwrap();

    // Advance time past expiry
    env.ledger().with_mut(|li| li.timestamp = expiry + 1);

    let result = client.delegated_withdraw(&delegate, &owner, &1_000_000);
    assert_eq!(result, Err(Ok(Error::OperationExpired)));
}

#[test]
fn test_delegation_valid_at_exact_expiry() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    let now = env.ledger().timestamp();
    let expiry = now + 100;

    client
        .delegate_savings(&owner, &delegate, &PermissionLevel::Deposit, &Some(expiry))
        .unwrap();

    // Advance time to exact expiry
    env.ledger().with_mut(|li| li.timestamp = expiry);

    // Should be blocked at exact expiry time
    let result = client.delegated_deposit(&delegate, &owner, &1_000_000);
    assert_eq!(result, Err(Ok(Error::OperationExpired)));
}

#[test]
fn test_delegation_valid_before_expiry() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    let now = env.ledger().timestamp();
    let expiry = now + 100;

    client
        .delegate_savings(&owner, &delegate, &PermissionLevel::Deposit, &Some(expiry))
        .unwrap();

    // Advance time but stay before expiry
    env.ledger().with_mut(|li| li.timestamp = expiry - 1);

    let result = client.delegated_deposit(&delegate, &owner, &1_000_000);
    assert!(result.is_ok());
}

// --- Permission hierarchy tests ---

#[test]
fn test_permission_level_ordering() {
    assert!(PermissionLevel::ViewOnly < PermissionLevel::Deposit);
    assert!(PermissionLevel::Deposit < PermissionLevel::Full);
    assert!(PermissionLevel::ViewOnly < PermissionLevel::Full);
}

// --- Multiple delegates tests ---

#[test]
fn test_multiple_delegates_for_same_owner() {
    let (env, client, _admin, owner, delegate1, _token) = setup_test_env();
    let delegate2 = Address::generate(&env);

    client
        .delegate_savings(&owner, &delegate1, &PermissionLevel::Deposit, &None)
        .unwrap();

    client
        .delegate_savings(&owner, &delegate2, &PermissionLevel::Full, &None)
        .unwrap();

    let del1 = client.get_delegation(&owner, &delegate1).unwrap();
    let del2 = client.get_delegation(&owner, &delegate2).unwrap();

    assert_eq!(del1.level, PermissionLevel::Deposit);
    assert_eq!(del2.level, PermissionLevel::Full);
}

#[test]
fn test_one_delegate_for_multiple_owners() {
    let (env, client, _admin, owner1, delegate, _token) = setup_test_env();
    let owner2 = Address::generate(&env);

    client
        .delegate_savings(&owner1, &delegate, &PermissionLevel::Deposit, &None)
        .unwrap();

    client
        .delegate_savings(&owner2, &delegate, &PermissionLevel::Full, &None)
        .unwrap();

    let del1 = client.get_delegation(&owner1, &delegate).unwrap();
    let del2 = client.get_delegation(&owner2, &delegate).unwrap();

    assert_eq!(del1.owner, owner1);
    assert_eq!(del2.owner, owner2);
    assert_eq!(del1.level, PermissionLevel::Deposit);
    assert_eq!(del2.level, PermissionLevel::Full);
}

// --- Revoke and re-delegate tests ---

#[test]
fn test_revoke_and_redelegate() {
    let (env, client, _admin, owner, delegate, _token) = setup_test_env();

    client
        .delegate_savings(&owner, &delegate, &PermissionLevel::ViewOnly, &None)
        .unwrap();

    client.revoke_delegation(&owner, &delegate).unwrap();

    // After revoking, should be able to create a new delegation
    let result = client.delegate_savings(
        &owner,
        &delegate,
        &PermissionLevel::Full,
        &None,
    );
    assert!(result.is_ok());

    let delegation = client.get_delegation(&owner, &delegate).unwrap();
    assert_eq!(delegation.level, PermissionLevel::Full);
}

// --- Delegation respects admin caps ---

#[test]
fn test_delegated_deposit_respects_cap() {
    let (env, client, admin, owner, delegate, _token) = setup_test_env();

    client.set_deposit_cap(&admin, &5_000_000).unwrap();

    client
        .delegate_savings(&owner, &delegate, &PermissionLevel::Deposit, &None)
        .unwrap();

    // This should succeed
    client.delegated_deposit(&delegate, &owner, &3_000_000).unwrap();

    // This should fail (would exceed cap)
    let result = client.delegated_deposit(&delegate, &owner, &3_000_000);
    assert_eq!(result, Err(Ok(Error::DepositCapExceeded)));
}

#[test]
fn test_delegated_deposit_respects_minimum() {
    let (env, client, admin, owner, delegate, _token) = setup_test_env();

    client.set_min_deposit(&admin, &1_000_000).unwrap();

    client
        .delegate_savings(&owner, &delegate, &PermissionLevel::Deposit, &None)
        .unwrap();

    // This should fail (below minimum)
    let result = client.delegated_deposit(&delegate, &owner, &500_000);
    assert_eq!(result, Err(Ok(Error::DepositBelowMinimum)));

    // This should succeed
    let result = client.delegated_deposit(&delegate, &owner, &1_000_000);
    assert!(result.is_ok());
}
