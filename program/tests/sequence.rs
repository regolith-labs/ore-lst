mod common;

use std::cell::Cell;

use common::{
    check_invariants, fund_keypair, mint_supply, token_amount, vault_stake_address, warp_forward,
    with_cu, Harness,
};
use ore_lst_api::consts::STORE_MINT_ADDRESS;
use ore_lst_api::state::Vault;
use ore_stake_api::consts::ONE_HOUR;
use steel::Numeric;
use steel_fuzz::rand::Rng;
use steel_fuzz::solana_sdk::clock::Clock;
use steel_fuzz::solana_sdk::compute_budget::ComputeBudgetInstruction;
use steel_fuzz::solana_sdk::pubkey::Pubkey;
use steel_fuzz::solana_sdk::signature::Keypair;
use steel_fuzz::solana_sdk::signer::Signer;
use steel_fuzz::{FuzzEnv, GeneratedStep, SequenceFuzzer};

#[derive(Clone, Copy)]
enum Action {
    Wrap,
    Unwrap,
    UnwrapAll,
    Compound,
    Distribute,
    AdvanceClock,
}

struct FuzzState {
    users: Vec<Keypair>,
    distributor: Keypair,
    compounder: Keypair,
    payer: Keypair,
    mint_authority: Keypair,
    ore_per_store: Cell<Numeric>,
    minted: Cell<u64>,
    burned: Cell<u64>,
}

impl FuzzState {
    fn authorities(&self) -> Vec<Pubkey> {
        self.users.iter().map(|u| u.pubkey()).collect()
    }
}

fn pick_action(rng: &mut impl Rng, step: usize) -> Action {
    if step < 3 {
        return match rng.gen_range(0..3) {
            0 => Action::Wrap,
            1 => Action::Distribute,
            _ => Action::AdvanceClock,
        };
    }
    match rng.gen_range(0..10) {
        0 | 1 => Action::Wrap,
        2 => Action::Unwrap,
        3 => Action::UnwrapAll,
        4 => Action::Compound,
        5 | 6 => Action::Distribute,
        _ => Action::AdvanceClock,
    }
}

fn advance_clock_step(env: &mut FuzzEnv, rng: &mut impl Rng) -> GeneratedStep {
    let mut clock: Clock = env.clock();
    let delta = rng.gen_range(1..=ONE_HOUR);
    clock.unix_timestamp = clock.unix_timestamp.saturating_add(delta);
    clock.slot = clock.slot.saturating_add(rng.gen_range(1..64));
    let ts = clock.unix_timestamp;
    env.set_clock(clock);
    GeneratedStep {
        label: format!("warp-ts{ts}"),
        instructions: vec![ComputeBudgetInstruction::set_compute_unit_limit(200_000)],
        signers: vec![],
    }
}

fn generate_step(
    state: &mut FuzzState,
    env: &mut FuzzEnv,
    rng: &mut impl Rng,
    step: usize,
) -> Option<GeneratedStep> {
    for _ in 0..16 {
        let action = pick_action(rng, step);
        let user_idx = rng.gen_range(0..state.users.len());
        let user = state.users[user_idx].insecure_clone();
        let payer = state.payer.insecure_clone();

        match action {
            Action::Wrap => {
                // Wrap compounds yield before minting; tiny amounts can OutputZero.
                let amount = match rng.gen_range(0..5) {
                    0 => u64::MAX,
                    _ => rng.gen_range(10_000..80_000u64),
                };
                let ata = common::ensure_ore_ata(env, &user.pubkey());
                let bal = token_amount(env, &ata);
                let fund_target = amount.clamp(10_000, 100_000);
                if bal < fund_target {
                    common::mint_ore_to(
                        env,
                        &state.mint_authority,
                        &ata,
                        fund_target - bal + 10_000,
                    );
                }
                let bal = token_amount(env, &ata);
                let clamped = amount.min(bal);
                let stake = common::read_account::<ore_stake_api::state::Stake>(
                    env,
                    &vault_stake_address(),
                    &ore_stake_api::ID,
                );
                let supply = mint_supply(env, &STORE_MINT_ADDRESS);
                let effective = stake.balance.saturating_add(stake.rewards);
                let minted = Vault::calculate_mint_amount(clamped, effective, supply);
                if clamped < 10_000 || minted == 0 {
                    continue;
                }
                return Some(GeneratedStep {
                    label: format!("wrap-u{user_idx}-amt{amount}"),
                    instructions: with_cu(ore_lst_api::sdk::wrap(
                        user.pubkey(),
                        payer.pubkey(),
                        amount,
                    )),
                    signers: vec![user, payer],
                });
            }
            Action::Unwrap | Action::UnwrapAll => {
                let store = common::ensure_store_ata(env, &user.pubkey());
                let bal = token_amount(env, &store);
                if bal == 0 {
                    continue;
                }
                let amount = if matches!(action, Action::UnwrapAll) || rng.gen_bool(0.25) {
                    u64::MAX
                } else {
                    rng.gen_range(1..=bal)
                };
                let clamped = amount.min(bal);
                let stake = common::read_account::<ore_stake_api::state::Stake>(
                    env,
                    &vault_stake_address(),
                    &ore_stake_api::ID,
                );
                let supply = mint_supply(env, &STORE_MINT_ADDRESS);
                let redeemed = Vault::calculate_redeem_amount(clamped, stake.balance, supply);
                if clamped == 0 || redeemed == 0 {
                    continue;
                }
                return Some(GeneratedStep {
                    label: format!("unwrap-u{user_idx}-amt{amount}"),
                    instructions: with_cu(ore_lst_api::sdk::unwrap(
                        user.pubkey(),
                        payer.pubkey(),
                        amount,
                    )),
                    signers: vec![user, payer],
                });
            }
            Action::Compound => {
                let compounder = state.compounder.insecure_clone();
                return Some(GeneratedStep {
                    label: "compound".into(),
                    instructions: with_cu(ore_lst_api::sdk::compound(
                        compounder.pubkey(),
                        payer.pubkey(),
                    )),
                    signers: vec![compounder, payer],
                });
            }
            Action::Distribute => {
                let stake = common::read_account::<ore_stake_api::state::Stake>(
                    env,
                    &common::vault_stake_address(),
                    &ore_stake_api::ID,
                );
                if stake.balance == 0 {
                    continue;
                }
                let amount = match rng.gen_range(0..5) {
                    0 => 1,
                    _ => rng.gen_range(1..20_000u64),
                };
                let ata = common::ensure_ore_ata(env, &state.distributor.pubkey());
                let bal = token_amount(env, &ata);
                if bal < amount {
                    common::mint_ore_to(
                        env,
                        &state.mint_authority,
                        &ata,
                        amount - bal + 5_000,
                    );
                }
                let distributor = state.distributor.insecure_clone();
                return Some(GeneratedStep {
                    label: format!("distribute-amt{amount}"),
                    instructions: with_cu(ore_stake_api::sdk::distribute(
                        distributor.pubkey(),
                        amount,
                    )),
                    signers: vec![distributor],
                });
            }
            Action::AdvanceClock => return Some(advance_clock_step(env, rng)),
        }
    }
    Some(advance_clock_step(env, rng))
}

#[test]
fn sequence_fuzz_invariants_seed_42() {
    run_sequence(42, 40);
}

#[test]
fn sequence_fuzz_invariants_seed_7() {
    run_sequence(7, 32);
}

#[test]
fn sequence_fuzz_invariants_seed_99() {
    run_sequence(99, 48);
}

#[test]
fn sequence_fuzz_invariants_seed_123_longer() {
    run_sequence(123, 64);
}

#[test]
fn sequence_fuzz_invariants_seed_777_pool_churn() {
    run_sequence(777, 56);
}

fn run_sequence(seed: u64, max_steps: usize) {
    let mut harness = Harness::new(3, 2_000_000, 10_000_000);
    let compounder = fund_keypair(&mut harness.env);
    let payer = harness.env.payer().insecure_clone();

    let state = FuzzState {
        users: harness.users.iter().map(|u| u.insecure_clone()).collect(),
        distributor: harness.distributor.insecure_clone(),
        compounder,
        payer: payer.insecure_clone(),
        mint_authority: harness.mint_authority.insecure_clone(),
        ore_per_store: Cell::new(Numeric::from_u64(1)),
        minted: Cell::new(0),
        burned: Cell::new(0),
    };

    let boot = state.users[0].insecure_clone();
    let supply_before = harness.store_supply();
    harness.wrap(&boot, &payer, 100_000);
    state.minted.set(harness.store_supply() - supply_before);

    let rf = check_invariants(
        &harness.env,
        &state.authorities(),
        Numeric::from_u64(1),
        state.minted.get(),
        state.burned.get(),
    )
    .expect("bootstrap invariants");
    state.ore_per_store.set(rf);

    let fuzzer = SequenceFuzzer::new(seed, max_steps);
    fuzzer
        .run_stateful(
            &mut harness.env,
            state,
            generate_step,
            |state, env, _step| {
                let supply = common::mint_supply(env, &STORE_MINT_ADDRESS);
                let tracked = state.minted.get().saturating_sub(state.burned.get());
                if supply > tracked {
                    state.minted.set(state.minted.get() + (supply - tracked));
                } else if supply < tracked {
                    state.burned.set(state.burned.get() + (tracked - supply));
                }

                let next = check_invariants(
                    env,
                    &state.authorities(),
                    state.ore_per_store.get(),
                    state.minted.get(),
                    state.burned.get(),
                )?;
                state.ore_per_store.set(next);
                Ok(())
            },
        )
        .unwrap_or_else(|fail| panic!("{fail}"));
}

#[test]
fn happy_path_wrap_distribute_compound_unwrap() {
    let mut h = Harness::new(2, 1_000_000, 5_000_000);
    let a = h.users[0].insecure_clone();
    let b = h.users[1].insecure_clone();
    let payer = h.env.payer().insecure_clone();
    let distributor = h.distributor.insecure_clone();
    let authorities = vec![a.pubkey(), b.pubkey()];

    let mut minted = 0u64;
    let mut burned = 0u64;
    let mut rf = Numeric::from_u64(1);

    for (user, amt) in [(&a, 200_000u64), (&b, 300_000u64)] {
        let before = h.store_supply();
        h.wrap(user, &payer, amt);
        minted += h.store_supply() - before;
        rf = check_invariants(&h.env, &authorities, rf, minted, burned).unwrap();
    }

    h.exec_ok(
        ore_stake_api::sdk::distribute(distributor.pubkey(), 100_000),
        &[&distributor],
    );
    warp_forward(&mut h.env, ONE_HOUR);
    rf = check_invariants(&h.env, &authorities, rf, minted, burned).unwrap();

    let stake_before = h.vault_stake().balance;
    h.compound(&payer, &payer);
    assert!(h.vault_stake().balance > stake_before);
    rf = check_invariants(&h.env, &authorities, rf, minted, burned).unwrap();

    for user in [&a, &b] {
        let before = h.store_supply();
        h.unwrap(user, &payer, u64::MAX);
        burned += before - h.store_supply();
        rf = check_invariants(&h.env, &authorities, rf, minted, burned).unwrap();
    }

    assert_eq!(h.store_supply(), 0);
    assert!(
        h.vault_stake().balance <= 1,
        "expected empty-or-dust stake, got {}",
        h.vault_stake().balance
    );
    assert_eq!(
        rf,
        check_invariants(&h.env, &authorities, rf, minted, burned).unwrap()
    );
}
