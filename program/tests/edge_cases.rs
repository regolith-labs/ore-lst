mod common;

use common::{
    assert_ix_error, burn_store, donate_ore_to_vault, execute_ix, fund_keypair, mint_ore_to,
    token_amount, vault_stake_address, warp_forward, Harness,
};
use ore_lst_api::error::StoreError;
use ore_stake_api::consts::ONE_HOUR;
use ore_stake_api::state::Stake;
use solana_program::program_pack::Pack;
use steel::Discriminator;
use steel_fuzz::solana_sdk::account::Account;
use steel_fuzz::solana_sdk::instruction::InstructionError;
use steel_fuzz::solana_sdk::pubkey::Pubkey;
use steel_fuzz::solana_sdk::signer::Signer;

fn custom(err: StoreError) -> InstructionError {
    InstructionError::Custom(err as u32)
}

#[test]
fn zero_amount_wrap_returns_ok_before_account_checks() {
    let mut env = steel_fuzz::FuzzEnv::new();
    common::deploy_programs(&mut env);
    let signer = fund_keypair(&mut env);
    let payer = fund_keypair(&mut env);
    let outcome = env.execute_instruction(
        ore_lst_api::sdk::wrap(signer.pubkey(), payer.pubkey(), 0),
        &[&signer, &payer],
    );
    assert!(
        outcome.is_ok(),
        "zero wrap should Ok before checks: {:?}",
        outcome.as_ref().err()
    );
}

#[test]
fn zero_amount_unwrap_returns_ok_before_account_checks() {
    let mut env = steel_fuzz::FuzzEnv::new();
    common::deploy_programs(&mut env);
    let signer = fund_keypair(&mut env);
    let payer = fund_keypair(&mut env);
    let outcome = env.execute_instruction(
        ore_lst_api::sdk::unwrap(signer.pubkey(), payer.pubkey(), 0),
        &[&signer, &payer],
    );
    assert!(
        outcome.is_ok(),
        "zero unwrap should Ok before checks: {:?}",
        outcome.as_ref().err()
    );
}

#[test]
fn wrap_amount_clamped_to_sender_balance() {
    let mut h = Harness::new(1, 10_000, 0);
    let user = h.users[0].insecure_clone();
    let payer = h.env.payer().insecure_clone();
    let ore_ata = common::ensure_ore_ata(&mut h.env, &user.pubkey());
    assert_eq!(token_amount(&h.env, &ore_ata), 10_000);

    h.wrap(&user, &payer, u64::MAX);

    assert_eq!(token_amount(&h.env, &ore_ata), 0);
    assert_eq!(h.store_supply(), 10_000);
    assert_eq!(h.vault_stake().balance, 10_000);
}

#[test]
fn unwrap_amount_clamped_to_sender_store_balance() {
    let mut h = Harness::new(1, 50_000, 0);
    let user = h.users[0].insecure_clone();
    let payer = h.env.payer().insecure_clone();
    h.wrap(&user, &payer, 40_000);
    let store = common::ensure_store_ata(&mut h.env, &user.pubkey());
    assert_eq!(token_amount(&h.env, &store), 40_000);

    h.unwrap(&user, &payer, u64::MAX);

    assert_eq!(token_amount(&h.env, &store), 0);
    assert_eq!(h.store_supply(), 0);
    assert_eq!(h.vault_stake().balance, 0);
}

#[test]
fn wrap_output_zero_on_dust_after_yield() {
    let mut h = Harness::new(1, 1_000_000, 5_000_000);
    let user = h.users[0].insecure_clone();
    let payer = h.env.payer().insecure_clone();
    h.wrap(&user, &payer, 100_000);

    let distributor = h.distributor.insecure_clone();
    h.exec_ok(
        ore_stake_api::sdk::distribute(distributor.pubkey(), 100_000),
        &[&distributor],
    );
    warp_forward(&mut h.env, ONE_HOUR);
    h.compound(&payer, &payer);

    assert!(h.vault_stake().balance > h.store_supply());

    let ata = common::ensure_ore_ata(&mut h.env, &user.pubkey());
    let authority = h.mint_authority.insecure_clone();
    mint_ore_to(&mut h.env, &authority, &ata, 1);
    assert_ix_error(
        &execute_ix(
            &mut h.env,
            ore_lst_api::sdk::wrap(user.pubkey(), payer.pubkey(), 1),
            &[&user, &payer],
        ),
        custom(StoreError::OutputZero),
        "dust wrap OutputZero",
    );
}

#[test]
fn first_deposit_is_one_to_one() {
    let mut h = Harness::new(1, 123_456, 0);
    let user = h.users[0].insecure_clone();
    let payer = h.env.payer().insecure_clone();
    assert_eq!(h.store_supply(), 0);
    assert_eq!(h.vault_stake().balance, 0);

    h.wrap(&user, &payer, 123_456);

    assert_eq!(h.store_supply(), 123_456);
    assert_eq!(h.vault_stake().balance, 123_456);
}

#[test]
fn full_exit_and_rewrap() {
    let mut h = Harness::new(1, 200_000, 0);
    let user = h.users[0].insecure_clone();
    let payer = h.env.payer().insecure_clone();
    h.wrap(&user, &payer, 200_000);
    h.unwrap(&user, &payer, u64::MAX);

    assert_eq!(h.store_supply(), 0);
    assert_eq!(h.vault_stake().balance, 0);
    let ore = common::ensure_ore_ata(&mut h.env, &user.pubkey());
    assert_eq!(token_amount(&h.env, &ore), 200_000);

    h.wrap(&user, &payer, 200_000);
    assert_eq!(h.store_supply(), 200_000);
    assert_eq!(h.vault_stake().balance, 200_000);
}

#[test]
fn direct_ore_donation_swept_on_next_wrap() {
    let mut h = Harness::new(1, 100_000, 0);
    let user = h.users[0].insecure_clone();
    let payer = h.env.payer().insecure_clone();
    h.wrap(&user, &payer, 50_000);
    let balance_before = h.vault_stake().balance;
    let supply_before = h.store_supply();

    donate_ore_to_vault(&mut h.env, &h.mint_authority.insecure_clone(), 25_000);
    assert_eq!(h.vault_tokens_balance(), 25_000);

    h.wrap(&user, &payer, u64::MAX);

    assert_eq!(h.vault_tokens_balance(), 0);
    assert_eq!(h.vault_stake().balance, balance_before + 25_000 + 50_000);
    assert!(h.store_supply() > supply_before);
    assert!(h.vault_stake().balance > h.store_supply());
}

#[test]
fn direct_store_burn_improves_remaining_holders() {
    let mut h = Harness::new(2, 100_000, 0);
    let a = h.users[0].insecure_clone();
    let b = h.users[1].insecure_clone();
    let payer = h.env.payer().insecure_clone();
    h.wrap(&a, &payer, 50_000);
    h.wrap(&b, &payer, 50_000);
    assert_eq!(h.store_supply(), 100_000);
    assert_eq!(h.vault_stake().balance, 100_000);

    burn_store(&mut h.env, &a, 50_000);
    assert_eq!(h.store_supply(), 50_000);
    assert_eq!(h.vault_stake().balance, 100_000);

    let b_ore = common::ensure_ore_ata(&mut h.env, &b.pubkey());
    let ore_before = token_amount(&h.env, &b_ore);
    h.unwrap(&b, &payer, u64::MAX);
    let ore_after = token_amount(&h.env, &b_ore);
    assert_eq!(ore_after - ore_before, 100_000);
}

#[test]
fn supply_greater_than_balance_wrap_still_safe() {
    let mut h = Harness::new(1, 100_000, 0);
    let user = h.users[0].insecure_clone();
    let payer = h.env.payer().insecure_clone();
    h.wrap(&user, &payer, 10_000);

    let stake_addr = vault_stake_address();
    let mut stake = h.vault_stake();
    stake.balance = 1_000;
    write_stake(&mut h.env, &stake_addr, &stake);
    set_token_amount(&mut h.env, &common::vault_stake_tokens_address(), 1_000);

    let mut treasury = h.treasury();
    treasury.total_staked = 1_000;
    write_treasury(&mut h.env, &treasury);

    assert!(h.store_supply() > h.vault_stake().balance);

    let ata = common::ensure_ore_ata(&mut h.env, &user.pubkey());
    let authority = h.mint_authority.insecure_clone();
    mint_ore_to(&mut h.env, &authority, &ata, 5_000);
    h.wrap(&user, &payer, 5_000);

    assert!(h.store_supply() >= 10_000);
    assert!(h.vault_stake().balance >= 1_000 + 5_000);
}

fn write_stake(env: &mut steel_fuzz::FuzzEnv, address: &Pubkey, stake: &Stake) {
    let mut data = vec![0u8; 8 + std::mem::size_of::<Stake>()];
    data[0] = Stake::discriminator();
    data[8..].copy_from_slice(bytemuck::bytes_of(stake));
    let lamports = env.get_account(address).unwrap().lamports;
    env.set_account(
        *address,
        Account {
            lamports,
            data,
            owner: ore_stake_api::ID,
            executable: false,
            rent_epoch: 0,
        },
    );
}

fn write_treasury(env: &mut steel_fuzz::FuzzEnv, treasury: &ore_stake_api::state::Treasury) {
    let address = ore_stake_api::state::treasury_pda().0;
    let mut data = vec![0u8; 8 + std::mem::size_of::<ore_stake_api::state::Treasury>()];
    data[0] = ore_stake_api::state::Treasury::discriminator();
    data[8..].copy_from_slice(bytemuck::bytes_of(treasury));
    let lamports = env.get_account(&address).unwrap().lamports;
    env.set_account(
        address,
        Account {
            lamports,
            data,
            owner: ore_stake_api::ID,
            executable: false,
            rent_epoch: 0,
        },
    );
}

fn set_token_amount(env: &mut steel_fuzz::FuzzEnv, address: &Pubkey, amount: u64) {
    let mut account = env.get_account(address).expect("token account");
    let mut token = spl_token::state::Account::unpack(&account.data).unwrap();
    token.amount = amount;
    token.pack_into_slice(&mut account.data);
    env.set_account(*address, account);
}

#[test]
fn round_trip_never_extracts_more_ore_than_deposited_without_yield() {
    let mut h = Harness::new(1, 77_777, 0);
    let user = h.users[0].insecure_clone();
    let payer = h.env.payer().insecure_clone();
    let ore = common::ensure_ore_ata(&mut h.env, &user.pubkey());
    let before = token_amount(&h.env, &ore);

    h.wrap(&user, &payer, 33_333);
    h.unwrap(&user, &payer, u64::MAX);

    let after = token_amount(&h.env, &ore);
    assert_eq!(after, before);
}
