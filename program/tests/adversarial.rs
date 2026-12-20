//! Init calls `is_writable` on the vault; steel 4.0.9 returns
//! `MissingRequiredSignature` (not `Immutable`).

mod common;

use common::{
    assert_all_rejected_cu, assert_has_address_pda_attacks, assert_ix_error, assert_rejected_exact,
    execute_ix, fund_keypair, replace_account, vault_seeds, Harness,
};
use steel_fuzz::solana_sdk::instruction::InstructionError;
use steel_fuzz::solana_sdk::signature::Keypair;
use steel_fuzz::solana_sdk::signer::Signer;
use steel_fuzz::AdversarialSuite;

fn setup_wrapped() -> (Harness, Keypair) {
    let mut h = Harness::new(1, 1_000_000, 0);
    let user = h.users[0].insecure_clone();
    let payer = h.env.payer().insecure_clone();
    h.wrap(&user, &payer, 100_000);
    (h, user)
}

#[test]
fn loads_real_programs_and_accepts_valid_wrap() {
    let (h, user) = setup_wrapped();
    assert_eq!(h.vault_stake().balance, 100_000);
    assert_eq!(h.store_supply(), 100_000);
    let ata = spl_associated_token_account::get_associated_token_address(
        &user.pubkey(),
        &ore_lst_api::consts::STORE_MINT_ADDRESS,
    );
    assert_eq!(common::token_amount(&h.env, &ata), 100_000);
}

#[test]
fn init_adversarial_account_validation() {
    let mut h = Harness::for_init_validation();
    let signer = h.mint_authority.insecure_clone();
    let ix = ore_lst_api::sdk::init(signer.pubkey());

    // Missing-signer against the fee payer is ineffective (Solana still marks it).
    let other = fund_keypair(&mut h.env);
    let init_other = ore_lst_api::sdk::init(other.pubkey());
    assert_all_rejected_cu(
        &mut h.env,
        &[AdversarialSuite::missing_signer(&init_other, 0)],
        &[&other],
    )
    .unwrap();

    let vault = common::vault_address();
    let rent = h
        .env
        .svm()
        .minimum_balance_for_rent_exemption(ore_lst_api::state::Vault::SIZE);
    h.env.set_account(
        vault,
        steel_fuzz::solana_sdk::account::Account {
            lamports: rent,
            data: vec![
                ore_lst_api::state::OreLstAccount::Vault as u8;
                ore_lst_api::state::Vault::SIZE
            ],
            owner: ore_lst_api::ID,
            executable: false,
            rent_epoch: 0,
        },
    );

    assert_has_address_pda_attacks(
        &mut h.env,
        &ix,
        7,
        vault_seeds(),
        ore_lst_api::ID,
        &[&signer],
        Some(InstructionError::MissingRequiredSignature),
    );
}

#[test]
fn wrap_adversarial_account_validation() {
    let (mut h, user) = setup_wrapped();
    let payer = fund_keypair(&mut h.env);
    let ix = ore_lst_api::sdk::wrap(user.pubkey(), payer.pubkey(), 1_000);

    assert_all_rejected_cu(
        &mut h.env,
        &[
            AdversarialSuite::missing_signer(&ix, 0),
            AdversarialSuite::missing_signer(&ix, 1),
        ],
        &[&user, &payer],
    )
    .unwrap();

    assert_has_address_pda_attacks(
        &mut h.env,
        &ix,
        10,
        vault_seeds(),
        ore_lst_api::ID,
        &[&user, &payer],
        None,
    );
}

#[test]
fn unwrap_adversarial_account_validation() {
    let (mut h, user) = setup_wrapped();
    let payer = fund_keypair(&mut h.env);
    let ix = ore_lst_api::sdk::unwrap(user.pubkey(), payer.pubkey(), 1_000);

    assert_all_rejected_cu(
        &mut h.env,
        &[
            AdversarialSuite::missing_signer(&ix, 0),
            AdversarialSuite::missing_signer(&ix, 1),
        ],
        &[&user, &payer],
    )
    .unwrap();

    assert_has_address_pda_attacks(
        &mut h.env,
        &ix,
        10,
        vault_seeds(),
        ore_lst_api::ID,
        &[&user, &payer],
        None,
    );
}

#[test]
fn compound_adversarial_account_validation() {
    let (mut h, _user) = setup_wrapped();
    let compounder = fund_keypair(&mut h.env);
    let payer = fund_keypair(&mut h.env);
    let ix = ore_lst_api::sdk::compound(compounder.pubkey(), payer.pubkey());

    assert_all_rejected_cu(
        &mut h.env,
        &[
            AdversarialSuite::missing_signer(&ix, 0),
            AdversarialSuite::missing_signer(&ix, 1),
        ],
        &[&compounder, &payer],
    )
    .unwrap();

    assert_has_address_pda_attacks(
        &mut h.env,
        &ix,
        7,
        vault_seeds(),
        ore_lst_api::ID,
        &[&compounder, &payer],
        None,
    );
}

#[test]
fn fake_vault_keypair_rejects_across_instructions() {
    let (mut h, user) = setup_wrapped();
    let payer = h.env.payer().insecure_clone();
    let fake = Keypair::new();
    let rent = h
        .env
        .svm()
        .minimum_balance_for_rent_exemption(ore_lst_api::state::Vault::SIZE);
    let mut data = vec![0u8; ore_lst_api::state::Vault::SIZE];
    data[0] = ore_lst_api::state::OreLstAccount::Vault as u8;
    h.env.set_account(
        fake.pubkey(),
        steel_fuzz::solana_sdk::account::Account {
            lamports: rent,
            data,
            owner: ore_lst_api::ID,
            executable: false,
            rent_epoch: 0,
        },
    );

    let wrap = replace_account(
        &ore_lst_api::sdk::wrap(user.pubkey(), payer.pubkey(), 1_000),
        10,
        fake.pubkey(),
    );
    assert_ix_error(
        &execute_ix(&mut h.env, wrap, &[&user, &payer]),
        InstructionError::InvalidAccountData,
        "wrap fake vault",
    );

    let unwrap = replace_account(
        &ore_lst_api::sdk::unwrap(user.pubkey(), payer.pubkey(), 1_000),
        10,
        fake.pubkey(),
    );
    assert_ix_error(
        &execute_ix(&mut h.env, unwrap, &[&user, &payer]),
        InstructionError::InvalidAccountData,
        "unwrap fake vault",
    );

    let compounder = fund_keypair(&mut h.env);
    let compound = replace_account(
        &ore_lst_api::sdk::compound(compounder.pubkey(), payer.pubkey()),
        7,
        fake.pubkey(),
    );
    assert_ix_error(
        &execute_ix(&mut h.env, compound, &[&compounder, &payer]),
        InstructionError::InvalidAccountData,
        "compound fake vault",
    );
}

#[test]
fn init_missing_writable_vault_matches_steel_4_0_9() {
    let mut h = Harness::for_init_validation();
    let signer = h.mint_authority.insecure_clone();
    let vault = common::vault_address();
    let rent = h
        .env
        .svm()
        .minimum_balance_for_rent_exemption(ore_lst_api::state::Vault::SIZE);
    let mut data = vec![0u8; ore_lst_api::state::Vault::SIZE];
    data[0] = ore_lst_api::state::OreLstAccount::Vault as u8;
    h.env.set_account(
        vault,
        steel_fuzz::solana_sdk::account::Account {
            lamports: rent,
            data,
            owner: ore_lst_api::ID,
            executable: false,
            rent_epoch: 0,
        },
    );

    let ix = ore_lst_api::sdk::init(signer.pubkey());
    let mutation = AdversarialSuite::missing_writable(&ix, 7);
    assert_rejected_exact(
        &mut h.env,
        &mutation,
        &[&signer],
        InstructionError::MissingRequiredSignature,
    );
}
