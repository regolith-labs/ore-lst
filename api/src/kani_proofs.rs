//! Kani proof harnesses for `ore-lst-api` vault pricing math.
//!
//! Compiled only under `cfg(kani)` (`cargo kani -p ore-lst-api`). See `api/KANI.md`.

use crate::state::Vault;

/// Solver-friendly bound for harnesses that exercise `Numeric` / I80F48
/// (`from_fraction`, mul, `to_u64`). Keep small so CBMC finishes cleanly.
const NUMERIC_AMOUNT_MAX: u64 = 64;

/// Tighter bound for harnesses that call vault math more than once
/// (monotonicity, round-trip).
const MULTI_CALL_AMOUNT_MAX: u64 = 32;

/// Exact `u128` floor oracle for mint: `floor(amount * supply / balance)`.
fn exact_mint(amount: u64, balance: u64, supply: u64) -> u64 {
    ((amount as u128) * (supply as u128) / (balance as u128)) as u64
}

/// Exact `u128` floor oracle for redeem: `floor(amount * balance / supply)`.
fn exact_redeem(amount: u64, balance: u64, supply: u64) -> u64 {
    ((amount as u128) * (balance as u128) / (supply as u128)) as u64
}

fn assume_in_domain(amount: u64, balance: u64, supply: u64, max: u64) {
    kani::assume(amount <= max);
    kani::assume(balance <= max);
    kani::assume(supply <= max);
}

/// Extreme mint ratio `supply/balance = u64::MAX`, `amount == 1` → `u64::MAX`.
#[kani::proof]
fn proof_mint_ok_at_u64_product_boundary() {
    assert!(Vault::calculate_mint_amount(1, 1, u64::MAX) == u64::MAX);
}

/// One past that boundary panics in `Numeric::to_u64` (`fixed` overflow).
/// Debug assertions only: release (SBF) builds wrap instead.
#[kani::proof]
#[kani::should_panic]
fn proof_mint_panics_above_u64_product_boundary() {
    let _ = Vault::calculate_mint_amount(2, 1, u64::MAX);
}

/// Extreme redeem ratio `balance/supply = u64::MAX`, `amount == 1` → `u64::MAX`.
#[kani::proof]
fn proof_redeem_ok_at_u64_product_boundary() {
    assert!(Vault::calculate_redeem_amount(1, u64::MAX, 1) == u64::MAX);
}

/// One past the redeem boundary panics (debug assertions only).
#[kani::proof]
#[kani::should_panic]
fn proof_redeem_panics_above_u64_product_boundary() {
    let _ = Vault::calculate_redeem_amount(2, u64::MAX, 1);
}

/// `stake_balance == 0 || store_supply == 0` ⇒ mint is 1:1 (`== amount`).
#[kani::proof]
fn proof_mint_fallback_one_to_one() {
    let amount: u64 = kani::any();
    let balance: u64 = kani::any();
    let supply: u64 = kani::any();
    kani::assume(balance == 0 || supply == 0);
    assert!(Vault::calculate_mint_amount(amount, balance, supply) == amount);
}

/// `stake_balance == 0 || store_supply == 0` ⇒ redeem is 1:1 (`== amount`).
#[kani::proof]
fn proof_redeem_fallback_one_to_one() {
    let amount: u64 = kani::any();
    let balance: u64 = kani::any();
    let supply: u64 = kani::any();
    kani::assume(balance == 0 || supply == 0);
    assert!(Vault::calculate_redeem_amount(amount, balance, supply) == amount);
}

/// Mint never exceeds the exact floor oracle (pool-favoring); shortfall
/// from ratio truncation is at most 1.
#[kani::proof]
fn proof_mint_leq_exact_floor() {
    let amount: u64 = kani::any();
    let balance: u64 = kani::any();
    let supply: u64 = kani::any();
    assume_in_domain(amount, balance, supply, NUMERIC_AMOUNT_MAX);
    kani::assume(balance > 0);
    kani::assume(supply > 0);

    let got = Vault::calculate_mint_amount(amount, balance, supply);
    let exact = exact_mint(amount, balance, supply);
    assert!(got <= exact);
    assert!(exact - got <= 1);
}

/// Redeem never exceeds the exact floor oracle (pool-favoring); shortfall
/// from ratio truncation is at most 1.
#[kani::proof]
fn proof_redeem_leq_exact_floor() {
    let amount: u64 = kani::any();
    let balance: u64 = kani::any();
    let supply: u64 = kani::any();
    assume_in_domain(amount, balance, supply, NUMERIC_AMOUNT_MAX);
    kani::assume(balance > 0);
    kani::assume(supply > 0);

    let got = Vault::calculate_redeem_amount(amount, balance, supply);
    let exact = exact_redeem(amount, balance, supply);
    assert!(got <= exact);
    assert!(exact - got <= 1);
}

/// Redeeming what a deposit minted never extracts more ORE than deposited.
///
/// Excludes `balance > 0 && supply == 0`, where the 1:1 mint fallback would
/// credit stake that already holds ORE and round-trip can return more than
/// deposited (concrete CE: amount=1, balance=1, supply=0 → redeemed=2). That
/// state is reachable: the last unwrap can leave rounding dust, and anyone can
/// donate ORE and call Compound. With no stORE holders, the excess is orphaned
/// stake, not another holder's ORE.
#[kani::proof]
fn proof_roundtrip_never_profits() {
    let amount: u64 = kani::any();
    let balance: u64 = kani::any();
    let supply: u64 = kani::any();
    assume_in_domain(amount, balance, supply, MULTI_CALL_AMOUNT_MAX);
    kani::assume(amount <= MULTI_CALL_AMOUNT_MAX.saturating_sub(balance));
    kani::assume(amount <= MULTI_CALL_AMOUNT_MAX.saturating_sub(supply));
    kani::assume((balance == 0 && supply == 0) || (balance > 0 && supply > 0));

    let minted = Vault::calculate_mint_amount(amount, balance, supply);
    let new_balance = balance + amount;
    let new_supply = supply + minted;
    let redeemed = Vault::calculate_redeem_amount(minted, new_balance, new_supply);
    assert!(redeemed <= amount);
}

/// Mint is non-decreasing in `amount` (fixed pool).
#[kani::proof]
fn proof_mint_mono_in_amount() {
    let amount1: u64 = kani::any();
    let amount2: u64 = kani::any();
    let balance: u64 = kani::any();
    let supply: u64 = kani::any();
    assume_in_domain(amount2, balance, supply, MULTI_CALL_AMOUNT_MAX);
    kani::assume(amount1 <= amount2);
    kani::assume(balance > 0);
    kani::assume(supply > 0);

    let m1 = Vault::calculate_mint_amount(amount1, balance, supply);
    let m2 = Vault::calculate_mint_amount(amount2, balance, supply);
    assert!(m1 <= m2);
}

/// Redeem is non-decreasing in `amount` (fixed pool).
#[kani::proof]
fn proof_redeem_mono_in_amount() {
    let amount1: u64 = kani::any();
    let amount2: u64 = kani::any();
    let balance: u64 = kani::any();
    let supply: u64 = kani::any();
    assume_in_domain(amount2, balance, supply, MULTI_CALL_AMOUNT_MAX);
    kani::assume(amount1 <= amount2);
    kani::assume(balance > 0);
    kani::assume(supply > 0);

    let r1 = Vault::calculate_redeem_amount(amount1, balance, supply);
    let r2 = Vault::calculate_redeem_amount(amount2, balance, supply);
    assert!(r1 <= r2);
}
