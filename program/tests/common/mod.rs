//! Loads real SBF programs:
//! - `ore_lst.so` from `ORE_LST_SO` or a fresh `cargo-build-sbf` of this crate
//! - `ore_stake.so` from `ORE_STAKE_SO` or a cached clone+build of
//!   `regolith-labs/ore-stake` under `CARGO_TARGET_TMPDIR`
//!
//! Requires `cargo-build-sbf` on PATH (Agave / Solana CLI, tested with 2.1.21).
//! Init CPIs into `mpl-token-metadata`, which is not a LiteSVM builtin; tests
//! register a no-op host builtin at that program id so Init can run without a
//! mainnet dump. Wrap / Unwrap / Compound only need ore-stake, SPL Token, ATA,
//! and System Program.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use bytemuck::Pod;
use ore_lst_api::consts::{STORE_MINT_ADDRESS, VAULT};
use ore_lst_api::state::Vault;
use ore_mint_api::consts::{MINT_ADDRESS, TOKEN_DECIMALS};
use ore_stake_api::state::{Stake, Treasury, Vesting};
use solana_program::program_option::COption;
use solana_program::program_pack::Pack;
use solana_program_runtime::declare_process_instruction;
use steel::{AccountDeserialize, Discriminator, Numeric};
use steel_fuzz::instruction_error;
use solana_sdk::account::Account;
use solana_sdk::clock::Clock;
use solana_sdk::compute_budget::ComputeBudgetInstruction;
use solana_sdk::instruction::{AccountMeta, Instruction, InstructionError};
use solana_sdk::native_loader;
use solana_sdk::native_token::LAMPORTS_PER_SOL;
use solana_sdk::pubkey::Pubkey;
use solana_sdk::signature::Keypair;
use solana_sdk::signer::Signer;
use steel_fuzz::{FuzzEnv, TxOutcome};

pub const HEAVY_CU: u32 = 1_400_000;

pub const ORE_LST_SO_ENV: &str = "ORE_LST_SO";
pub const ORE_STAKE_SO_ENV: &str = "ORE_STAKE_SO";

static BUILT_LST_SO: OnceLock<Result<PathBuf, String>> = OnceLock::new();
static BUILT_STAKE_SO: OnceLock<Result<PathBuf, String>> = OnceLock::new();

declare_process_instruction!(NoopMetadata, 50_000, |_invoke_context| { Ok(()) });

pub fn deploy_programs(env: &mut FuzzEnv) {
    let lst = resolve_lst_so();
    env.deploy_program_from_file(ore_lst_api::ID, &lst)
        .unwrap_or_else(|err| panic!("load ore-lst .so from {}: {err}", lst.display()));

    let stake = resolve_stake_so();
    env.deploy_program_from_file(ore_stake_api::ID, &stake)
        .unwrap_or_else(|err| panic!("load ore-stake .so from {}: {err}", stake.display()));

    install_noop_metadata(env);
}

fn install_noop_metadata(env: &mut FuzzEnv) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        env.svm_mut()
            .add_builtin(mpl_token_metadata::ID, NoopMetadata::vm);
    }));
    let account = env.get_account(&mpl_token_metadata::ID);
    if account.as_ref().map(|a| a.executable) != Some(true) {
        env.set_account(
            mpl_token_metadata::ID,
            Account {
                lamports: 1,
                data: b"ore-lst-noop-metadata".to_vec(),
                owner: native_loader::id(),
                executable: true,
                rent_epoch: 0,
            },
        );
    }
}

fn resolve_lst_so() -> PathBuf {
    if let Ok(path) = std::env::var(ORE_LST_SO_ENV) {
        let path = PathBuf::from(path);
        assert!(
            path.is_file(),
            "{ORE_LST_SO_ENV}={} is not a file",
            path.display()
        );
        return path;
    }
    BUILT_LST_SO
        .get_or_init(build_lst_so)
        .clone()
        .unwrap_or_else(|err| panic!("{err}"))
}

fn resolve_stake_so() -> PathBuf {
    if let Ok(path) = std::env::var(ORE_STAKE_SO_ENV) {
        let path = PathBuf::from(path);
        assert!(
            path.is_file(),
            "{ORE_STAKE_SO_ENV}={} is not a file",
            path.display()
        );
        return path;
    }
    BUILT_STAKE_SO
        .get_or_init(build_stake_so)
        .clone()
        .unwrap_or_else(|err| panic!("{err}"))
}

fn build_lst_so() -> Result<PathBuf, String> {
    let manifest_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let out_dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("deploy");
    let so_path = out_dir.join("ore_lst.so");
    run_build_sbf(&manifest_path, &out_dir, &so_path, ORE_LST_SO_ENV)
}

fn build_stake_so() -> Result<PathBuf, String> {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("ore-stake-src");
    let out_dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("ore-stake-deploy");
    let so_path = out_dir.join("ore_stake.so");
    if so_path.is_file() {
        return Ok(so_path);
    }

    if !root.join("program/Cargo.toml").is_file() {
        let status = Command::new("git")
            .args([
                "clone",
                "--depth",
                "1",
                "https://github.com/regolith-labs/ore-stake.git",
            ])
            .arg(&root)
            .status()
            .map_err(|err| format!("failed to spawn git clone for ore-stake: {err}"))?;
        if !status.success() {
            return Err(format!(
                "git clone regolith-labs/ore-stake failed with {status}. \
                 Set {ORE_STAKE_SO_ENV}=/path/to/ore_stake.so to skip."
            ));
        }
    }

    let manifest_path = root.join("program/Cargo.toml");
    run_build_sbf(&manifest_path, &out_dir, &so_path, ORE_STAKE_SO_ENV)
}

fn run_build_sbf(
    manifest_path: &Path,
    out_dir: &Path,
    so_path: &Path,
    env_hint: &str,
) -> Result<PathBuf, String> {
    let status = Command::new("cargo-build-sbf")
        .arg("--manifest-path")
        .arg(manifest_path)
        .arg("--sbf-out-dir")
        .arg(out_dir)
        .status();

    match status {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Err(format!(
            "cargo-build-sbf not found on PATH. Install the Solana / Agave CLI \
             (https://docs.solanalabs.com/cli/install), e.g. Agave 2.1.21, or set \
             {env_hint}=/path/to/program.so to skip the build."
        )),
        Err(err) => Err(format!("failed to spawn cargo-build-sbf: {err}")),
        Ok(status) if !status.success() => Err(format!(
            "cargo-build-sbf failed with {status}. \
             Fix the SBF build or set {env_hint}=/path/to/program.so."
        )),
        Ok(_) if !so_path.is_file() => Err(format!(
            "cargo-build-sbf succeeded but {} is missing",
            so_path.display()
        )),
        Ok(_) => Ok(so_path.to_path_buf()),
    }
}

pub fn install_ore_mint(env: &mut FuzzEnv, mint_authority: &Pubkey) {
    install_mint_at(env, MINT_ADDRESS, mint_authority);
}

pub fn install_store_mint(env: &mut FuzzEnv, mint_authority: &Pubkey) {
    install_mint_at(env, STORE_MINT_ADDRESS, mint_authority);
}

fn install_mint_at(env: &mut FuzzEnv, mint: Pubkey, mint_authority: &Pubkey) {
    let rent = env
        .svm()
        .minimum_balance_for_rent_exemption(spl_token::state::Mint::LEN);
    let mut data = vec![0u8; spl_token::state::Mint::LEN];
    spl_token::state::Mint {
        mint_authority: COption::Some(*mint_authority),
        supply: 0,
        decimals: TOKEN_DECIMALS,
        is_initialized: true,
        freeze_authority: COption::None,
    }
    .pack_into_slice(&mut data);
    env.set_account(
        mint,
        Account {
            lamports: rent,
            data,
            owner: spl_token::id(),
            executable: false,
            rent_epoch: 0,
        },
    );
}

pub fn install_dummy_mint(env: &mut FuzzEnv, mint: &Pubkey) {
    let rent = env
        .svm()
        .minimum_balance_for_rent_exemption(spl_token::state::Mint::LEN);
    let mut data = vec![0u8; spl_token::state::Mint::LEN];
    spl_token::state::Mint {
        mint_authority: COption::None,
        supply: 0,
        decimals: TOKEN_DECIMALS,
        is_initialized: true,
        freeze_authority: COption::None,
    }
    .pack_into_slice(&mut data);
    env.set_account(
        *mint,
        Account {
            lamports: rent,
            data,
            owner: spl_token::id(),
            executable: false,
            rent_epoch: 0,
        },
    );
}

pub fn mint_ore_to(env: &mut FuzzEnv, authority: &Keypair, destination: &Pubkey, amount: u64) {
    let ix = spl_token::instruction::mint_to(
        &spl_token::id(),
        &MINT_ADDRESS,
        destination,
        &authority.pubkey(),
        &[],
        amount,
    )
    .expect("mint_to ix");
    let outcome = env.execute_instruction(ix, &[authority]);
    assert!(
        outcome.is_ok(),
        "mint_to failed: {:?}",
        outcome.as_ref().err()
    );
}

pub fn ensure_ata(env: &mut FuzzEnv, owner: &Pubkey, mint: &Pubkey) -> Pubkey {
    let ata = spl_associated_token_account::get_associated_token_address(owner, mint);
    if env.get_account(&ata).is_some() {
        return ata;
    }
    let ix = spl_associated_token_account::instruction::create_associated_token_account(
        &env.payer_pubkey(),
        owner,
        mint,
        &spl_token::id(),
    );
    let outcome = env.execute(&[ix], &[]);
    assert!(
        outcome.is_ok(),
        "create_ata failed: {:?}",
        outcome.as_ref().err()
    );
    ata
}

pub fn ensure_ore_ata(env: &mut FuzzEnv, owner: &Pubkey) -> Pubkey {
    ensure_ata(env, owner, &MINT_ADDRESS)
}

pub fn ensure_store_ata(env: &mut FuzzEnv, owner: &Pubkey) -> Pubkey {
    ensure_ata(env, owner, &STORE_MINT_ADDRESS)
}

pub fn token_amount(env: &FuzzEnv, token_account: &Pubkey) -> u64 {
    let account = env
        .get_account(token_account)
        .unwrap_or_else(|| panic!("missing token account {token_account}"));
    spl_token::state::Account::unpack(&account.data)
        .unwrap_or_else(|err| panic!("unpack token {token_account}: {err}"))
        .amount
}

pub fn mint_supply(env: &FuzzEnv, mint: &Pubkey) -> u64 {
    let account = env
        .get_account(mint)
        .unwrap_or_else(|| panic!("missing mint {mint}"));
    spl_token::state::Mint::unpack(&account.data)
        .unwrap_or_else(|err| panic!("unpack mint {mint}: {err}"))
        .supply
}

pub fn read_account<T: AccountDeserialize + Discriminator + Pod>(
    env: &FuzzEnv,
    address: &Pubkey,
    owner: &Pubkey,
) -> T {
    let account = env
        .get_account(address)
        .unwrap_or_else(|| panic!("missing account {address}"));
    assert_eq!(&account.owner, owner, "owner {address}");
    *T::try_from_bytes(&account.data).unwrap_or_else(|err| {
        panic!("decode account {address}: {err:?}");
    })
}

pub fn try_read_account<T: AccountDeserialize + Discriminator + Pod>(
    env: &FuzzEnv,
    address: &Pubkey,
    owner: &Pubkey,
) -> Option<T> {
    let account = env.get_account(address)?;
    if &account.owner != owner || account.data.is_empty() {
        return None;
    }
    T::try_from_bytes(&account.data).ok().copied()
}

pub fn fund_keypair(env: &mut FuzzEnv) -> Keypair {
    let kp = Keypair::new();
    assert!(env.airdrop(&kp.pubkey(), 10 * LAMPORTS_PER_SOL).is_ok());
    kp
}

pub fn with_cu(ix: Instruction) -> Vec<Instruction> {
    vec![
        ComputeBudgetInstruction::set_compute_unit_limit(HEAVY_CU),
        ix,
    ]
}

pub fn exec_ok(env: &mut FuzzEnv, ix: Instruction, signers: &[&Keypair]) {
    let outcome = env.execute(&with_cu(ix), signers);
    assert!(
        outcome.is_ok(),
        "instruction failed: {:?}",
        outcome.as_ref().err()
    );
}

#[allow(clippy::result_large_err)]
pub fn execute_ix(env: &mut FuzzEnv, ix: Instruction, signers: &[&Keypair]) -> TxOutcome {
    env.execute(&with_cu(ix), signers)
}

pub fn assert_all_rejected_cu(
    env: &mut FuzzEnv,
    mutations: &[steel_fuzz::AdversarialMutation],
    signers: &[&Keypair],
) -> Result<(), String> {
    for mutation in mutations {
        let originals: Vec<_> = mutation
            .account_overrides
            .iter()
            .map(|(pubkey, _)| (*pubkey, env.get_account(pubkey)))
            .collect();
        for (pubkey, account) in &mutation.account_overrides {
            env.set_account(*pubkey, account.clone());
        }
        let mut extra: Vec<&Keypair> = mutation.extra_signers.iter().collect();
        let mut all = signers.to_vec();
        all.append(&mut extra);
        let outcome = execute_ix(env, mutation.instruction.clone(), &all);
        for (pubkey, original) in originals {
            match original {
                Some(account) => env.set_account(pubkey, account),
                None => env.set_account(pubkey, FuzzEnv::closed_account()),
            }
        }
        if outcome.is_ok() {
            return Err(format!(
                "adversarial mutation succeeded (expected reject): {}",
                mutation.label()
            ));
        }
        if let Some(expected) = mutation.kind.expected_error() {
            let actual = instruction_error(&outcome);
            // steel 4.0.9 is_writable returns MissingRequiredSignature, not Immutable.
            let ok = actual.as_ref() == Some(&expected)
                || (expected == InstructionError::Immutable
                    && actual.as_ref() == Some(&InstructionError::MissingRequiredSignature));
            if !ok {
                return Err(format!(
                    "adversarial mutation {} returned {:?}, expected {:?}",
                    mutation.label(),
                    actual,
                    expected
                ));
            }
        }
    }
    Ok(())
}

pub fn vault_address() -> Pubkey {
    ore_lst_api::state::vault_pda().0
}

pub fn vault_tokens_address() -> Pubkey {
    spl_associated_token_account::get_associated_token_address(&vault_address(), &MINT_ADDRESS)
}

pub fn vault_stake_address() -> Pubkey {
    ore_stake_api::state::stake_pda(vault_address()).0
}

pub fn vault_stake_tokens_address() -> Pubkey {
    spl_associated_token_account::get_associated_token_address(&vault_stake_address(), &MINT_ADDRESS)
}

pub fn vault_seeds() -> Vec<Vec<u8>> {
    vec![VAULT.to_vec()]
}

pub struct Harness {
    pub env: FuzzEnv,
    pub mint_authority: Keypair,
    pub distributor: Keypair,
    pub users: Vec<Keypair>,
}

impl Harness {
    pub fn new(user_count: usize, ore_per_user: u64, distributor_ore: u64) -> Self {
        let mut env = FuzzEnv::new();
        deploy_programs(&mut env);

        let mint_authority = env.payer().insecure_clone();
        install_ore_mint(&mut env, &mint_authority.pubkey());
        install_store_mint(&mut env, &vault_address());

        let stake_init = ore_stake_api::sdk::init(mint_authority.pubkey());
        exec_ok(&mut env, stake_init, &[]);

        let lst_init = ore_lst_api::sdk::init(mint_authority.pubkey());
        exec_ok(&mut env, lst_init, &[]);

        let distributor = fund_keypair(&mut env);
        let distributor_ata = ensure_ore_ata(&mut env, &distributor.pubkey());
        if distributor_ore > 0 {
            mint_ore_to(
                &mut env,
                &mint_authority,
                &distributor_ata,
                distributor_ore,
            );
        }

        let mut users = Vec::with_capacity(user_count);
        for _ in 0..user_count {
            let user = fund_keypair(&mut env);
            let ata = ensure_ore_ata(&mut env, &user.pubkey());
            if ore_per_user > 0 {
                mint_ore_to(&mut env, &mint_authority, &ata, ore_per_user);
            }
            users.push(user);
        }

        Self {
            env,
            mint_authority,
            distributor,
            users,
        }
    }

    pub fn for_init_validation() -> Self {
        let mut env = FuzzEnv::new();
        deploy_programs(&mut env);
        let mint_authority = env.payer().insecure_clone();
        install_ore_mint(&mut env, &mint_authority.pubkey());
        install_store_mint(&mut env, &vault_address());
        let stake_init = ore_stake_api::sdk::init(mint_authority.pubkey());
        exec_ok(&mut env, stake_init, &[]);
        Self {
            env,
            mint_authority,
            distributor: Keypair::new(),
            users: vec![],
        }
    }

    pub fn vault(&self) -> Vault {
        read_account(&self.env, &vault_address(), &ore_lst_api::ID)
    }

    pub fn vault_stake(&self) -> Stake {
        read_account(&self.env, &vault_stake_address(), &ore_stake_api::ID)
    }

    pub fn treasury(&self) -> Treasury {
        read_account(
            &self.env,
            &ore_stake_api::state::treasury_pda().0,
            &ore_stake_api::ID,
        )
    }

    pub fn vesting(&self) -> Vesting {
        read_account(
            &self.env,
            &ore_stake_api::state::vesting_pda().0,
            &ore_stake_api::ID,
        )
    }

    pub fn store_supply(&self) -> u64 {
        mint_supply(&self.env, &STORE_MINT_ADDRESS)
    }

    pub fn vault_tokens_balance(&self) -> u64 {
        token_amount(&self.env, &vault_tokens_address())
    }

    pub fn stake_tokens_balance(&self) -> u64 {
        token_amount(&self.env, &vault_stake_tokens_address())
    }

    pub fn exec_ok(&mut self, ix: Instruction, signers: &[&Keypair]) {
        exec_ok(&mut self.env, ix, signers);
    }

    pub fn wrap(&mut self, user: &Keypair, payer: &Keypair, amount: u64) {
        self.exec_ok(
            ore_lst_api::sdk::wrap(user.pubkey(), payer.pubkey(), amount),
            &[user, payer],
        );
    }

    pub fn unwrap(&mut self, user: &Keypair, payer: &Keypair, amount: u64) {
        self.exec_ok(
            ore_lst_api::sdk::unwrap(user.pubkey(), payer.pubkey(), amount),
            &[user, payer],
        );
    }

    pub fn compound(&mut self, signer: &Keypair, payer: &Keypair) {
        self.exec_ok(
            ore_lst_api::sdk::compound(signer.pubkey(), payer.pubkey()),
            &[signer, payer],
        );
    }
}

pub fn check_invariants(
    env: &FuzzEnv,
    user_authorities: &[Pubkey],
    prev_ore_per_store: Numeric,
    tracked_minted: u64,
    tracked_burned: u64,
) -> Result<Numeric, String> {
    let stake = read_account::<Stake>(env, &vault_stake_address(), &ore_stake_api::ID);
    let stake_tokens = token_amount(env, &vault_stake_tokens_address());
    if stake_tokens < stake.balance {
        return Err(format!(
            "stake ATA under-reserved: ata={stake_tokens} balance={}",
            stake.balance
        ));
    }

    let vault_tokens = token_amount(env, &vault_tokens_address());
    let supply = mint_supply(env, &STORE_MINT_ADDRESS);
    let expected_supply = tracked_minted.saturating_sub(tracked_burned);
    if supply != expected_supply {
        return Err(format!(
            "stORE supply mismatch: mint={supply} tracked={expected_supply} \
             (minted={tracked_minted}, burned={tracked_burned})"
        ));
    }

    let mut user_store: u64 = 0;
    for authority in user_authorities {
        let ata = spl_associated_token_account::get_associated_token_address(
            authority,
            &STORE_MINT_ADDRESS,
        );
        if env.get_account(&ata).is_some() {
            user_store = user_store
                .checked_add(token_amount(env, &ata))
                .ok_or_else(|| "user store sum overflow".to_string())?;
        }
    }
    if user_store > supply {
        return Err(format!(
            "user stORE holdings {user_store} exceed mint supply {supply}"
        ));
    }

    let redeemable_cap = stake.balance.saturating_add(vault_tokens);
    if supply > 0 {
        let total_redeemable =
            Vault::calculate_redeem_amount(supply, stake.balance, supply);
        if total_redeemable > redeemable_cap {
            return Err(format!(
                "total redeemable ORE {total_redeemable} > stake+vault {redeemable_cap}"
            ));
        }
    }

    if stake.balance == 0 || supply == 0 {
        return Ok(prev_ore_per_store);
    }
    let ore_per_store = Numeric::from_fraction(stake.balance, supply);
    if ore_per_store < prev_ore_per_store {
        return Err(format!(
            "exchange rate decreased: {prev_ore_per_store:?} -> {ore_per_store:?}"
        ));
    }
    Ok(ore_per_store)
}

pub fn warp_forward(env: &mut FuzzEnv, seconds: i64) {
    let mut clock: Clock = env.clock();
    clock.unix_timestamp = clock.unix_timestamp.saturating_add(seconds);
    clock.slot = clock.slot.saturating_add(1);
    env.set_clock(clock);
}

pub fn replace_account(ix: &Instruction, index: usize, pubkey: Pubkey) -> Instruction {
    let mut ix = ix.clone();
    let meta = &mut ix.accounts[index];
    *meta = if meta.is_writable {
        AccountMeta::new(pubkey, meta.is_signer)
    } else {
        AccountMeta::new_readonly(pubkey, meta.is_signer)
    };
    ix
}

pub fn assert_ix_error(outcome: &TxOutcome, expected: InstructionError, label: &str) {
    assert!(outcome.is_err(), "{label} should reject, got ok");
    let actual = instruction_error(outcome);
    assert_eq!(
        actual.as_ref(),
        Some(&expected),
        "{label} returned {actual:?}, expected {expected:?}"
    );
}

pub fn assert_rejected_exact(
    env: &mut FuzzEnv,
    mutation: &steel_fuzz::AdversarialMutation,
    signers: &[&Keypair],
    expected: InstructionError,
) {
    let originals: Vec<_> = mutation
        .account_overrides
        .iter()
        .map(|(pubkey, _)| (*pubkey, env.get_account(pubkey)))
        .collect();
    for (pubkey, account) in &mutation.account_overrides {
        env.set_account(*pubkey, account.clone());
    }
    let mut extra: Vec<&Keypair> = mutation.extra_signers.iter().collect();
    let mut all = signers.to_vec();
    all.append(&mut extra);
    let outcome = execute_ix(env, mutation.instruction.clone(), &all);
    for (pubkey, original) in originals {
        match original {
            Some(account) => env.set_account(pubkey, account),
            None => env.set_account(pubkey, FuzzEnv::closed_account()),
        }
    }
    assert!(
        outcome.is_err(),
        "{} should reject, got ok",
        mutation.label()
    );
    let actual = instruction_error(&outcome);
    assert_eq!(
        actual.as_ref(),
        Some(&expected),
        "{} returned {:?}, expected {:?}",
        mutation.label(),
        actual,
        expected
    );
}

pub fn assert_has_address_pda_attacks(
    env: &mut FuzzEnv,
    ix: &Instruction,
    account_index: usize,
    seeds_prefix: Vec<Vec<u8>>,
    program_id: Pubkey,
    signers: &[&Keypair],
    missing_writable_error: Option<InstructionError>,
) {
    use steel_fuzz::{AdversarialSuite, PdaTarget};

    let target = PdaTarget {
        account_index,
        program_id,
        seeds_prefix,
    };
    if let Some(on_curve) = AdversarialSuite::on_curve_for_pda(env, ix, account_index) {
        assert_rejected_exact(
            env,
            &on_curve,
            signers,
            InstructionError::InvalidAccountData,
        );
    }
    if let Some(bump) = AdversarialSuite::non_canonical_bump(env, ix, &target) {
        assert_rejected_exact(env, &bump, signers, InstructionError::InvalidAccountData);
    }
    if let Some(owner) = AdversarialSuite::wrong_owner(env, ix, account_index) {
        assert_all_rejected_cu(env, &[owner], signers).unwrap();
    }
    if let Some(uninit) = AdversarialSuite::uninitialized(env, ix, account_index) {
        assert_all_rejected_cu(env, &[uninit], signers).unwrap();
    }
    if ix.accounts[account_index].is_writable {
        if let Some(expected) = missing_writable_error {
            let missing = AdversarialSuite::missing_writable(ix, account_index);
            assert_rejected_exact(env, &missing, signers, expected);
        }
    }
}

pub fn burn_store(env: &mut FuzzEnv, owner: &Keypair, amount: u64) {
    let ata = ensure_store_ata(env, &owner.pubkey());
    let ix = spl_token::instruction::burn(
        &spl_token::id(),
        &ata,
        &STORE_MINT_ADDRESS,
        &owner.pubkey(),
        &[],
        amount,
    )
    .expect("burn ix");
    let outcome = env.execute_instruction(ix, &[owner]);
    assert!(
        outcome.is_ok(),
        "burn failed: {:?}",
        outcome.as_ref().err()
    );
}

pub fn donate_ore_to_vault(env: &mut FuzzEnv, authority: &Keypair, amount: u64) {
    let donor = fund_keypair(env);
    let donor_ata = ensure_ore_ata(env, &donor.pubkey());
    mint_ore_to(env, authority, &donor_ata, amount);
    let ix = spl_token::instruction::transfer(
        &spl_token::id(),
        &donor_ata,
        &vault_tokens_address(),
        &donor.pubkey(),
        &[],
        amount,
    )
    .expect("transfer ix");
    let outcome = env.execute_instruction(ix, &[&donor]);
    assert!(
        outcome.is_ok(),
        "donate failed: {:?}",
        outcome.as_ref().err()
    );
}
