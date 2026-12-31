use ore_lst_api::prelude::*;
use ore_mint_api::consts::MINT_ADDRESS;
use ore_stake_api::state::{Stake, Treasury};
use steel::*;

/// Withdraws ORE from the stake account and burns stORE.
pub fn process_unwrap(accounts: &[AccountInfo<'_>], data: &[u8]) -> ProgramResult {
    // Parse data.
    let args = Unwrap::try_from_bytes(data)?;
    let amount = u64::from_le_bytes(args.amount);
    if amount == 0 {
        return Ok(());
    }

    // Load accounts.
    let [signer_info, payer_info, sender_ore_info, sender_store_info, ore_mint_info, store_mint_info, stake_info, stake_tokens_info, treasury_info, treasury_tokens_info, vault_info, vault_tokens_info, vesting_info, system_program, token_program, associated_token_program, ore_stake_program] =
        accounts
    else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };
    signer_info.is_signer()?;
    payer_info.is_signer()?;
    let sender_store =
        sender_store_info.as_associated_token_account(signer_info.key, &STORE_MINT_ADDRESS)?;
    ore_mint_info.has_address(&MINT_ADDRESS)?.as_mint()?;
    let store_mint = store_mint_info
        .has_address(&STORE_MINT_ADDRESS)?
        .as_mint()?;
    stake_info
        .as_account::<Stake>(&ore_stake_api::ID)?
        .assert(|s| s.authority == *vault_info.key)?;
    stake_tokens_info.as_associated_token_account(stake_info.key, &MINT_ADDRESS)?;
    treasury_info.as_account::<Treasury>(&ore_stake_api::ID)?;
    treasury_tokens_info.as_associated_token_account(treasury_info.key, &MINT_ADDRESS)?;
    vault_info
        .has_address(&vault_pda().0)?
        .as_account::<Vault>(&ore_lst_api::ID)?;
    vault_tokens_info.as_associated_token_account(vault_info.key, &MINT_ADDRESS)?;
    system_program.is_program(&system_program::ID)?;
    token_program.is_program(&spl_token::ID)?;
    associated_token_program.is_program(&spl_associated_token_account::ID)?;
    ore_stake_program.is_program(&ore_stake_api::ID)?;

    // Open sender ORE token account.
    if sender_ore_info.data_is_empty() {
        create_associated_token_account(
            payer_info,
            signer_info,
            sender_ore_info,
            ore_mint_info,
            system_program,
            token_program,
            associated_token_program,
        )?;
    } else {
        sender_ore_info.as_associated_token_account(signer_info.key, &MINT_ADDRESS)?;
    }

    // Claim yield.
    invoke_signed(
        &ore_stake_api::sdk::claim(*vault_info.key, u64::MAX),
        &[
            vault_info.clone(),
            ore_mint_info.clone(),
            vault_tokens_info.clone(),
            stake_info.clone(),
            treasury_info.clone(),
            treasury_tokens_info.clone(),
            vesting_info.clone(),
            system_program.clone(),
            token_program.clone(),
            associated_token_program.clone(),
            ore_stake_program.clone(),
        ],
        &ore_lst_api::ID,
        &[VAULT],
    )?;

    // Compound yield into vault.
    invoke_signed(
        &ore_stake_api::sdk::deposit(*vault_info.key, *payer_info.key, u64::MAX, 0, 0),
        &[
            vault_info.clone(),
            payer_info.clone(),
            ore_mint_info.clone(),
            vault_tokens_info.clone(),
            stake_info.clone(),
            stake_tokens_info.clone(),
            treasury_info.clone(),
            vesting_info.clone(),
            system_program.clone(),
            token_program.clone(),
            associated_token_program.clone(),
            ore_stake_program.clone(),
        ],
        &ore_lst_api::ID,
        &[VAULT],
    )?;

    // Reload stake account after compounding.
    let stake = stake_info
        .as_account::<Stake>(&ore_stake_api::ID)?
        .assert(|s| s.authority == *vault_info.key)?;

    // Calculate ORE to redeem.
    let amount = sender_store.amount().min(amount);
    let redeem_amount = Vault::calculate_redeem_amount(amount, stake.balance, store_mint.supply());
    if amount > 0 && redeem_amount == 0 {
        return Err(StoreError::OutputZero.into());
    }

    // Burn stORE.
    burn(
        sender_store_info,
        store_mint_info,
        signer_info,
        token_program,
        amount,
    )?;

    // Withdraw ORE tokens from stake account.
    invoke_signed(
        &ore_stake_api::sdk::withdraw(*vault_info.key, redeem_amount),
        &[
            vault_info.clone(),
            ore_mint_info.clone(),
            vault_tokens_info.clone(),
            stake_info.clone(),
            stake_tokens_info.clone(),
            treasury_info.clone(),
            vesting_info.clone(),
            system_program.clone(),
            token_program.clone(),
            associated_token_program.clone(),
            ore_stake_program.clone(),
        ],
        &ore_lst_api::ID,
        &[VAULT],
    )?;

    // Transfer ORE tokens to redeemer.
    transfer_signed(
        vault_info,
        vault_tokens_info,
        sender_ore_info,
        token_program,
        redeem_amount,
        &[VAULT],
    )?;

    Ok(())
}
