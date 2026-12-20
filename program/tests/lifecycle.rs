mod common;

use common::{
    assert_ix_error, execute_ix, fund_keypair, token_amount, vault_address, vault_tokens_address,
    warp_forward, Harness,
};
use ore_lst_api::consts::STORE_MINT_ADDRESS;
use ore_mint_api::consts::MINT_ADDRESS;
use ore_stake_api::consts::ONE_HOUR;
use steel_fuzz::solana_sdk::instruction::InstructionError;
use steel_fuzz::solana_sdk::signer::Signer;

#[test]
fn wrap_creates_store_ata_when_missing() {
    let mut h = Harness::new(1, 500_000, 0);
    let user = h.users[0].insecure_clone();
    let payer = h.env.payer().insecure_clone();
    let store_ata = spl_associated_token_account::get_associated_token_address(
        &user.pubkey(),
        &STORE_MINT_ADDRESS,
    );
    assert!(h.env.get_account(&store_ata).is_none());

    h.wrap(&user, &payer, 50_000);

    assert!(h.env.get_account(&store_ata).is_some());
    assert_eq!(token_amount(&h.env, &store_ata), 50_000);
    assert_eq!(h.store_supply(), 50_000);
    assert_eq!(h.vault_stake().balance, 50_000);
}

#[test]
fn unwrap_creates_ore_ata_when_missing() {
    let mut h = Harness::new(1, 500_000, 0);
    let user = h.users[0].insecure_clone();
    let payer = h.env.payer().insecure_clone();
    h.wrap(&user, &payer, 40_000);

    let recipient = fund_keypair(&mut h.env);
    let recipient_store = common::ensure_store_ata(&mut h.env, &recipient.pubkey());
    let user_store = common::ensure_store_ata(&mut h.env, &user.pubkey());
    let transfer = spl_token::instruction::transfer(
        &spl_token::id(),
        &user_store,
        &recipient_store,
        &user.pubkey(),
        &[],
        20_000,
    )
    .unwrap();
    assert!(execute_ix(&mut h.env, transfer, &[&user]).is_ok());

    let recipient_ore = spl_associated_token_account::get_associated_token_address(
        &recipient.pubkey(),
        &MINT_ADDRESS,
    );
    assert!(h.env.get_account(&recipient_ore).is_none());

    h.unwrap(&recipient, &payer, 20_000);

    assert!(h.env.get_account(&recipient_ore).is_some());
    assert_eq!(token_amount(&h.env, &recipient_ore), 20_000);
}

#[test]
fn distinct_payer_vs_signer_on_wrap_and_unwrap() {
    let mut h = Harness::new(1, 500_000, 0);
    let user = h.users[0].insecure_clone();
    let payer = fund_keypair(&mut h.env);

    h.wrap(&user, &payer, 25_000);
    assert_eq!(h.store_supply(), 25_000);

    h.unwrap(&user, &payer, 10_000);
    let store = common::ensure_store_ata(&mut h.env, &user.pubkey());
    assert_eq!(token_amount(&h.env, &store), 15_000);
}

#[test]
fn permissionless_compound_by_third_party() {
    let mut h = Harness::new(1, 1_000_000, 5_000_000);
    let user = h.users[0].insecure_clone();
    let payer = h.env.payer().insecure_clone();
    h.wrap(&user, &payer, 200_000);

    let distributor = h.distributor.insecure_clone();
    h.exec_ok(
        ore_stake_api::sdk::distribute(distributor.pubkey(), 50_000),
        &[&distributor],
    );
    warp_forward(&mut h.env, ONE_HOUR);

    let stake_before = h.vault_stake().balance;
    let supply_before = h.store_supply();
    let third_party = fund_keypair(&mut h.env);
    let fee_payer = fund_keypair(&mut h.env);
    h.compound(&third_party, &fee_payer);

    assert!(h.vault_stake().balance > stake_before);
    assert_eq!(h.store_supply(), supply_before);
    assert_eq!(h.vault_tokens_balance(), 0);
}

#[test]
fn init_succeeds_and_is_idempotent() {
    let mut h = Harness::for_init_validation();
    let signer = h.mint_authority.insecure_clone();

    assert!(h.env.get_account(&vault_address()).is_none());
    h.exec_ok(ore_lst_api::sdk::init(signer.pubkey()), &[&signer]);
    assert!(h.env.get_account(&vault_address()).is_some());
    assert!(h.env.get_account(&vault_tokens_address()).is_some());
    assert!(h.env.get_account(&common::vault_stake_address()).is_some());
    let _ = h.vault();
    assert_eq!(h.vault_stake().authority, vault_address());
    assert_eq!(h.vault_stake().balance, 0);

    h.exec_ok(ore_lst_api::sdk::init(signer.pubkey()), &[&signer]);
    assert_eq!(h.vault_stake().balance, 0);
}

#[test]
fn init_rejects_wrong_vault_address_before_metadata_cpi() {
    let mut h = Harness::for_init_validation();
    let signer = h.mint_authority.insecure_clone();
    let fake = fund_keypair(&mut h.env);
    let ix = common::replace_account(&ore_lst_api::sdk::init(signer.pubkey()), 7, fake.pubkey());
    assert_ix_error(
        &execute_ix(&mut h.env, ix, &[&signer]),
        InstructionError::InvalidAccountData,
        "init fake vault address",
    );
}
