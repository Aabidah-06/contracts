//! Full cross-contract POS lifecycle integration test.

use escrow_service::{EscrowService, EscrowServiceClient, EscrowStatus};
use loyalty_program::{LoyaltyProgram, LoyaltyProgramClient, Tier};
use merchant_registry::{MerchantRegistry, MerchantRegistryClient, MerchantStatus};
use payment_processor::{PaymentProcessor, PaymentProcessorClient, PaymentStatus};
use soroban_sdk::{
    testutils::{Address as _, Ledger},
    token::{self, StellarAssetClient},
    vec, Address, Bytes, Env, String,
};
use treasury::{Action, ProposalStatus, Treasury, TreasuryClient, FUND_MOVEMENT_TIMELOCK_SECS};

const UNIT: i128 = 10_000_000;

#[test]
fn full_pos_lifecycle() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.timestamp = 1_000_000);

    let admin = Address::generate(&env);
    let signer_a = Address::generate(&env);
    let signer_b = Address::generate(&env);
    let merchant = Address::generate(&env);
    let settlement = Address::generate(&env);
    let customer = Address::generate(&env);
    let treasury_payout = Address::generate(&env);

    // 1. Deploy and mint SAC payment token.
    let asset = env
        .register_stellar_asset_contract_v2(admin.clone())
        .address();
    let token_client = token::Client::new(&env, &asset);
    StellarAssetClient::new(&env, &asset).mint(&customer, &(500 * UNIT));

    // 2. Register and approve merchant in MerchantRegistry.
    let registry_id = env.register(MerchantRegistry, ());
    let registry = MerchantRegistryClient::new(&env, &registry_id);
    registry.initialize(&admin);
    registry.register(
        &merchant,
        &String::from_str(&env, "Stellar Coffee"),
        &settlement,
        &vec![&env, asset.clone()],
    );
    registry.approve(&merchant);
    assert_eq!(
        registry.get_merchant(&merchant).status,
        MerchantStatus::Active
    );

    // 3. Deploy 2-of-2 Treasury to receive protocol fees.
    let treasury_id = env.register(Treasury, ());
    let treasury = TreasuryClient::new(&env, &treasury_id);
    treasury.initialize(&vec![&env, signer_a.clone(), signer_b.clone()], &2);

    // 4. Deploy PaymentProcessor (2.5% fee = 250 bps) and LoyaltyProgram.
    let pp_id = env.register(PaymentProcessor, ());
    let pp = PaymentProcessorClient::new(&env, &pp_id);
    pp.initialize(&admin, &registry_id, &treasury_id, &250);

    let loyalty_id = env.register(LoyaltyProgram, ());
    let loyalty = LoyaltyProgramClient::new(&env, &loyalty_id);
    loyalty.initialize(&admin);
    loyalty.set_processor(&pp_id);
    loyalty.enroll(&merchant, &10, &7);
    pp.set_loyalty(&Some(loyalty_id));

    // 5. Process checkout with receipt memo -> accrues loyalty & settles fee/net.
    let receipt_memo = Bytes::from_slice(&env, b"POS-ORDER-1001");
    let order_ref = String::from_str(&env, "ORD-1001");
    let payment_id = pp.pay_with_memo(
        &customer,
        &merchant,
        &asset,
        &(100 * UNIT),
        &order_ref,
        &Some(receipt_memo.clone()),
    );

    let payment = pp.get_payment(&payment_id);
    assert_eq!(payment.status, PaymentStatus::Completed);
    assert_eq!(payment.fee, 25 * UNIT / 10);
    assert_eq!(payment.memo, Some(receipt_memo.clone()));
    assert_eq!(payment.loyalty_points, 1_000);
    assert_eq!(pp.payment_for_order(&merchant, &order_ref).id, payment_id);
    assert_eq!(pp.payments_by_memo(&receipt_memo).len(), 1);

    // Net proceeds land at merchant settlement, protocol fee lands in Treasury.
    assert_eq!(token_client.balance(&settlement), 975 * UNIT / 10);
    assert_eq!(treasury.balance(&asset), 25 * UNIT / 10);

    // Loyalty account upgraded to Silver from purchase; redeem 100 points.
    let view = loyalty.get_account(&merchant, &customer);
    assert_eq!(view.tier, Tier::Silver);
    assert_eq!(view.points, 1_000);
    assert_eq!(loyalty.redeem(&merchant, &customer, &100), 900);
    assert_eq!(loyalty.get_account(&merchant, &customer).tier, Tier::Silver);

    // 6. Treasury multisig withdraws collected protocol fees after timelock.
    let prop_id = treasury.propose(
        &signer_a,
        &Action::Withdraw(asset.clone(), treasury_payout.clone(), 25 * UNIT / 10),
        &String::from_str(&env, "fee sweep"),
    );
    treasury.approve(&signer_b, &prop_id);
    env.ledger()
        .with_mut(|l| l.timestamp += FUND_MOVEMENT_TIMELOCK_SECS);
    treasury.execute(&prop_id);
    assert_eq!(
        treasury.get_proposal(&prop_id).status,
        ProposalStatus::Executed
    );
    assert_eq!(token_client.balance(&treasury_payout), 25 * UNIT / 10);

    // 7. Escrow order alongside POS checkout supports partial release settlement.
    let escrow_id = env.register(EscrowService, ());
    let escrow = EscrowServiceClient::new(&env, &escrow_id);
    escrow.initialize(&admin);
    let arbiter = Address::generate(&env);
    let now = env.ledger().timestamp();
    let eid = escrow.create(
        &customer,
        &merchant,
        &arbiter,
        &asset,
        &(50 * UNIT),
        &(now + 86_400),
        &3_600,
        &(now + 10 * 86_400),
    );
    env.ledger().with_mut(|l| l.timestamp += 3_600);
    escrow.partial_release(&eid, &(20 * UNIT));
    assert_eq!(
        escrow.get_escrow(&eid).status,
        EscrowStatus::PartiallyReleased
    );
    assert_eq!(escrow.partial_refund(&eid, &(10 * UNIT)), 20 * UNIT);
    assert_eq!(
        escrow.get_escrow(&eid).status,
        EscrowStatus::PartiallyReleased
    );
    escrow.release(&eid);
    assert_eq!(escrow.get_escrow(&eid).status, EscrowStatus::Released);
}
