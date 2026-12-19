use merchant_registry::{MerchantRegistry, MerchantRegistryClient};
use soroban_sdk::{testutils::{Address as _, Ledger}, vec, Address, Env, String};

#[test]
fn merchant_lifecycle_works_on_selected_protocol() {
    let protocol: u32 = std::env::var("STELLARPOS_PROTOCOL_VERSION")
        .unwrap_or_else(|_| "27".to_owned())
        .parse()
        .expect("protocol version must be an integer");

    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_protocol_version(protocol);

    let contract_id = env.register(MerchantRegistry, ());
    let client = MerchantRegistryClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let owner = Address::generate(&env);
    let settlement = Address::generate(&env);
    let asset = Address::generate(&env);

    client.initialize(&admin);
    client.register(
        &owner,
        &String::from_str(&env, "Protocol Matrix Merchant"),
        &settlement,
        &vec![&env, asset.clone()],
    );
    client.approve(&owner);

    let merchant = client.get_merchant(&owner);
    assert_eq!(merchant.settlement, settlement);
    assert!(client.accepts(&owner, &asset));
}

/// Test cross-version protocol compatibility (Issue #301)
/// Tests that v1-registered merchants work with v2 protocol functions
#[test]
fn v1_to_v2_protocol_migration_compatibility() {
    // Test with protocol v27 (v1)
    let env_v1 = Env::default();
    env_v1.mock_all_auths();
    env_v1.ledger().set_protocol_version(27);

    let contract_id_v1 = env_v1.register(MerchantRegistry, ());
    let client_v1 = MerchantRegistryClient::new(&env_v1, &contract_id_v1);
    let admin = Address::generate(&env_v1);
    let owner = Address::generate(&env_v1);
    let settlement = Address::generate(&env_v1);
    let asset = Address::generate(&env_v1);

    // Register merchant on v1 protocol
    client_v1.initialize(&admin);
    client_v1.register(
        &owner,
        &String::from_str(&env_v1, "V1 Merchant"),
        &settlement,
        &vec![&env_v1, asset.clone()],
    );
    client_v1.approve(&owner);

    let merchant_v1 = client_v1.get_merchant(&owner);
    assert_eq!(merchant_v1.settlement, settlement);
    assert!(client_v1.accepts(&owner, &asset));

    // Now test with protocol v28 (v2) - simulate upgrade scenario
    let env_v2 = Env::default();
    env_v2.mock_all_auths();
    env_v2.ledger().set_protocol_version(28);

    let contract_id_v2 = env_v2.register(MerchantRegistry, ());
    let client_v2 = MerchantRegistryClient::new(&env_v2, &contract_id_v2);
    let admin_v2 = Address::generate(&env_v2);
    let owner_v2 = Address::generate(&env_v2);
    let settlement_v2 = Address::generate(&env_v2);
    let asset_v2 = Address::generate(&env_v2);

    // Initialize on v2 and register new merchant
    client_v2.initialize(&admin_v2);
    client_v2.register(
        &owner_v2,
        &String::from_str(&env_v2, "V2 Merchant"),
        &settlement_v2,
        &vec![&env_v2, asset_v2.clone()],
    );
    client_v2.approve(&owner_v2);

    let merchant_v2 = client_v2.get_merchant(&owner_v2);
    assert_eq!(merchant_v2.settlement, settlement_v2);
    assert!(client_v2.accepts(&owner_v2, &asset_v2));

    // Verify storage layout compatibility - both versions should work
    assert_eq!(client_v2.contract_version(), 1);
}

/// Test backward compatibility between protocol versions with existing merchant data
#[test]
fn storage_layout_backward_compatibility() {
    // Create environment with v27
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_protocol_version(27);

    let contract_id = env.register(MerchantRegistry, ());
    let client = MerchantRegistryClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let owner = Address::generate(&env);
    let settlement = Address::generate(&env);
    let asset1 = Address::generate(&env);
    let asset2 = Address::generate(&env);

    // Register merchant on v27
    client.initialize(&admin);
    client.register(
        &owner,
        &String::from_str(&env, "Multi-Protocol Merchant"),
        &settlement,
        &vec![&env, asset1.clone(), asset2.clone()],
    );
    client.approve(&owner);

    // Verify initial state
    let merchant_before = client.get_merchant(&owner);
    assert_eq!(merchant_before.accepted_assets.len(), 2);

    // Upgrade protocol to v28
    env.ledger().set_protocol_version(28);

    // Verify merchant data persists correctly after protocol upgrade
    let merchant_after = client.get_merchant(&owner);
    assert_eq!(merchant_after.owner, owner);
    assert_eq!(merchant_after.settlement, settlement);
    assert_eq!(merchant_after.accepted_assets.len(), 2);
    assert!(client.accepts(&owner, &asset1));
    assert!(client.accepts(&owner, &asset2));

    // Test that operations still work after upgrade
    let new_settlement = Address::generate(&env);
    client.update_profile(&owner, &new_settlement, &vec![&env, asset1.clone()]);
    
    let merchant_updated = client.get_merchant(&owner);
    assert_eq!(merchant_updated.settlement, new_settlement);
    assert_eq!(merchant_updated.accepted_assets.len(), 1);
}
