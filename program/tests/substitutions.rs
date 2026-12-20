mod common;

use common::{
    assert_ix_error, execute_ix, fund_keypair, install_dummy_mint, replace_account,
    vault_stake_address, vault_tokens_address, Harness,
};
use steel_fuzz::solana_sdk::instruction::InstructionError;
use steel_fuzz::solana_sdk::pubkey::Pubkey;
use steel_fuzz::solana_sdk::signer::Signer;
use steel_fuzz::solana_sdk::system_program;

fn setup_wrapped() -> (Harness, steel_fuzz::solana_sdk::signature::Keypair) {
    let mut h = Harness::new(2, 1_000_000, 5_000_000);
    let user = h.users[0].insecure_clone();
    let payer = h.env.payer().insecure_clone();
    h.wrap(&user, &payer, 100_000);
    (h, user)
}

#[test]
fn wrong_ore_mint_rejected() {
    let (mut h, user) = setup_wrapped();
    let payer = h.env.payer().insecure_clone();
    let compounder = fund_keypair(&mut h.env);
    let fake = Pubkey::new_unique();
    install_dummy_mint(&mut h.env, &fake);

    let wrap = replace_account(
        &ore_lst_api::sdk::wrap(user.pubkey(), payer.pubkey(), 1_000),
        4,
        fake,
    );
    assert_ix_error(
        &execute_ix(&mut h.env, wrap, &[&user, &payer]),
        InstructionError::InvalidAccountData,
        "wrap wrong ORE mint",
    );

    let unwrap = replace_account(
        &ore_lst_api::sdk::unwrap(user.pubkey(), payer.pubkey(), 1_000),
        4,
        fake,
    );
    assert_ix_error(
        &execute_ix(&mut h.env, unwrap, &[&user, &payer]),
        InstructionError::InvalidAccountData,
        "unwrap wrong ORE mint",
    );

    let compound = replace_account(
        &ore_lst_api::sdk::compound(compounder.pubkey(), payer.pubkey()),
        2,
        fake,
    );
    assert_ix_error(
        &execute_ix(&mut h.env, compound, &[&compounder, &payer]),
        InstructionError::InvalidAccountData,
        "compound wrong ORE mint",
    );
}

#[test]
fn wrong_store_mint_rejected() {
    let (mut h, user) = setup_wrapped();
    let payer = h.env.payer().insecure_clone();
    let fake = Pubkey::new_unique();
    install_dummy_mint(&mut h.env, &fake);

    let wrap = replace_account(
        &ore_lst_api::sdk::wrap(user.pubkey(), payer.pubkey(), 1_000),
        5,
        fake,
    );
    assert_ix_error(
        &execute_ix(&mut h.env, wrap, &[&user, &payer]),
        InstructionError::InvalidAccountData,
        "wrap wrong stORE mint",
    );

    let unwrap = replace_account(
        &ore_lst_api::sdk::unwrap(user.pubkey(), payer.pubkey(), 1_000),
        5,
        fake,
    );
    assert_ix_error(
        &execute_ix(&mut h.env, unwrap, &[&user, &payer]),
        InstructionError::InvalidAccountData,
        "unwrap wrong stORE mint",
    );
}

#[test]
fn foreign_user_token_accounts_rejected() {
    let (mut h, user) = setup_wrapped();
    let other = h.users[1].insecure_clone();
    let payer = h.env.payer().insecure_clone();
    let other_ore = common::ensure_ore_ata(&mut h.env, &other.pubkey());
    let other_store = common::ensure_store_ata(&mut h.env, &other.pubkey());

    let wrap = replace_account(
        &ore_lst_api::sdk::wrap(user.pubkey(), payer.pubkey(), 1_000),
        2,
        other_ore,
    );
    assert_ix_error(
        &execute_ix(&mut h.env, wrap, &[&user, &payer]),
        InstructionError::InvalidAccountData,
        "wrap foreign ORE ATA",
    );

    let wrap_store = replace_account(
        &ore_lst_api::sdk::wrap(user.pubkey(), payer.pubkey(), 1_000),
        3,
        other_store,
    );
    assert_ix_error(
        &execute_ix(&mut h.env, wrap_store, &[&user, &payer]),
        InstructionError::InvalidAccountData,
        "wrap foreign stORE ATA",
    );

    let unwrap = replace_account(
        &ore_lst_api::sdk::unwrap(user.pubkey(), payer.pubkey(), 1_000),
        3,
        other_store,
    );
    assert_ix_error(
        &execute_ix(&mut h.env, unwrap, &[&user, &payer]),
        InstructionError::InvalidAccountData,
        "unwrap foreign stORE ATA",
    );
}

#[test]
fn foreign_stake_account_rejected() {
    let (mut h, user) = setup_wrapped();
    let other = h.users[1].insecure_clone();
    let payer = h.env.payer().insecure_clone();

    h.exec_ok(
        ore_stake_api::sdk::deposit(other.pubkey(), payer.pubkey(), 10_000, 0, 0),
        &[&other],
    );
    let foreign_stake = ore_stake_api::state::stake_pda(other.pubkey()).0;
    assert_ne!(foreign_stake, vault_stake_address());

    let wrap = replace_account(
        &ore_lst_api::sdk::wrap(user.pubkey(), payer.pubkey(), 1_000),
        6,
        foreign_stake,
    );
    assert_ix_error(
        &execute_ix(&mut h.env, wrap, &[&user, &payer]),
        InstructionError::InvalidAccountData,
        "wrap foreign stake",
    );

    let unwrap = replace_account(
        &ore_lst_api::sdk::unwrap(user.pubkey(), payer.pubkey(), 1_000),
        6,
        foreign_stake,
    );
    assert_ix_error(
        &execute_ix(&mut h.env, unwrap, &[&user, &payer]),
        InstructionError::InvalidAccountData,
        "unwrap foreign stake",
    );

    let compounder = fund_keypair(&mut h.env);
    let compound = replace_account(
        &ore_lst_api::sdk::compound(compounder.pubkey(), payer.pubkey()),
        3,
        foreign_stake,
    );
    assert_ix_error(
        &execute_ix(&mut h.env, compound, &[&compounder, &payer]),
        InstructionError::InvalidAccountData,
        "compound foreign stake",
    );
}

#[test]
fn wrong_treasury_and_token_accounts_rejected() {
    let (mut h, user) = setup_wrapped();
    let payer = h.env.payer().insecure_clone();
    let user_ore = common::ensure_ore_ata(&mut h.env, &user.pubkey());
    let stake_tokens = common::vault_stake_tokens_address();
    let vault_tokens = vault_tokens_address();

    let wrap_treasury_tokens = replace_account(
        &ore_lst_api::sdk::wrap(user.pubkey(), payer.pubkey(), 1_000),
        9,
        vault_tokens,
    );
    assert_ix_error(
        &execute_ix(&mut h.env, wrap_treasury_tokens, &[&user, &payer]),
        InstructionError::InvalidAccountData,
        "wrap wrong treasury tokens",
    );

    let wrap_stake_tokens = replace_account(
        &ore_lst_api::sdk::wrap(user.pubkey(), payer.pubkey(), 1_000),
        7,
        user_ore,
    );
    assert_ix_error(
        &execute_ix(&mut h.env, wrap_stake_tokens, &[&user, &payer]),
        InstructionError::InvalidAccountData,
        "wrap wrong stake tokens",
    );

    let wrap_vault_tokens = replace_account(
        &ore_lst_api::sdk::wrap(user.pubkey(), payer.pubkey(), 1_000),
        11,
        stake_tokens,
    );
    assert_ix_error(
        &execute_ix(&mut h.env, wrap_vault_tokens, &[&user, &payer]),
        InstructionError::InvalidAccountData,
        "wrap wrong vault tokens",
    );

    let impostor = fund_keypair(&mut h.env);
    let wrap_treasury = replace_account(
        &ore_lst_api::sdk::wrap(user.pubkey(), payer.pubkey(), 1_000),
        8,
        impostor.pubkey(),
    );
    assert_ix_error(
        &execute_ix(&mut h.env, wrap_treasury, &[&user, &payer]),
        InstructionError::InvalidAccountOwner,
        "wrap wrong treasury",
    );

    let wrap_vesting = replace_account(
        &ore_lst_api::sdk::wrap(user.pubkey(), payer.pubkey(), 1_000),
        12,
        impostor.pubkey(),
    );
    assert!(
        execute_ix(&mut h.env, wrap_vesting, &[&user, &payer]).is_err(),
        "wrap wrong vesting should fail"
    );
}

#[test]
fn wrong_token_and_stake_programs_rejected() {
    let (mut h, user) = setup_wrapped();
    let payer = h.env.payer().insecure_clone();
    let compounder = fund_keypair(&mut h.env);
    let wrong = system_program::id();

    let wrap_token = replace_account(
        &ore_lst_api::sdk::wrap(user.pubkey(), payer.pubkey(), 1_000),
        14,
        wrong,
    );
    assert_ix_error(
        &execute_ix(&mut h.env, wrap_token, &[&user, &payer]),
        InstructionError::InvalidAccountData,
        "wrap wrong token program",
    );

    let wrap_stake = replace_account(
        &ore_lst_api::sdk::wrap(user.pubkey(), payer.pubkey(), 1_000),
        16,
        wrong,
    );
    assert_ix_error(
        &execute_ix(&mut h.env, wrap_stake, &[&user, &payer]),
        InstructionError::InvalidAccountData,
        "wrap wrong stake program",
    );

    let unwrap_token = replace_account(
        &ore_lst_api::sdk::unwrap(user.pubkey(), payer.pubkey(), 1_000),
        14,
        wrong,
    );
    assert_ix_error(
        &execute_ix(&mut h.env, unwrap_token, &[&user, &payer]),
        InstructionError::InvalidAccountData,
        "unwrap wrong token program",
    );

    let compound_token = replace_account(
        &ore_lst_api::sdk::compound(compounder.pubkey(), payer.pubkey()),
        11,
        wrong,
    );
    assert_ix_error(
        &execute_ix(&mut h.env, compound_token, &[&compounder, &payer]),
        InstructionError::InvalidAccountData,
        "compound wrong token program",
    );

    let compound_stake = replace_account(
        &ore_lst_api::sdk::compound(compounder.pubkey(), payer.pubkey()),
        13,
        wrong,
    );
    assert_ix_error(
        &execute_ix(&mut h.env, compound_stake, &[&compounder, &payer]),
        InstructionError::InvalidAccountData,
        "compound wrong stake program",
    );
}

#[test]
fn init_wrong_metadata_program_rejected() {
    let mut h = Harness::for_init_validation();
    let signer = h.mint_authority.insecure_clone();
    let wrong = system_program::id();
    let ix = replace_account(&ore_lst_api::sdk::init(signer.pubkey()), 13, wrong);
    assert_ix_error(
        &execute_ix(&mut h.env, ix, &[&signer]),
        InstructionError::InvalidAccountData,
        "init wrong metadata program",
    );
}

#[test]
fn init_wrong_mints_rejected() {
    let mut h = Harness::for_init_validation();
    let signer = h.mint_authority.insecure_clone();
    let fake = Pubkey::new_unique();
    install_dummy_mint(&mut h.env, &fake);

    let wrong_ore = replace_account(&ore_lst_api::sdk::init(signer.pubkey()), 1, fake);
    assert_ix_error(
        &execute_ix(&mut h.env, wrong_ore, &[&signer]),
        InstructionError::InvalidAccountData,
        "init wrong ORE mint",
    );

    let wrong_store = replace_account(&ore_lst_api::sdk::init(signer.pubkey()), 2, fake);
    assert_ix_error(
        &execute_ix(&mut h.env, wrong_store, &[&signer]),
        InstructionError::InvalidAccountData,
        "init wrong stORE mint",
    );
}
