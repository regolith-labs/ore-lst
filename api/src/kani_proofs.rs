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

/// Exact integer product fits in `u64` — precondition for the non-fallback
/// path (tight for integer ratios; `to_u64` panics above this).
fn exact_fits_u64(amount: u64, numerator: u64, denominator: u64) -> bool {
    (amount as u128) * (numerator as u128) / (denominator as u128) <= u64::MAX as u128
}

fn assume_in_domain(amount: u64, balance: u64, supply: u64, max: u64) {
    kani::assume(amount <= max);
    kani::assume(balance <= max);
    kani::assume(supply <= max);
}

/// At extreme mint ratio `supply/balance = u64::MAX`, `amount == 1` is the
/// largest value whose exact product still fits in `u64` — returns `u64::MAX`.
#[kani::proof]
fn proof_mint_ok_at_u64_product_boundary() {
    assert!(Vault::calculate_mint_amount(1, 1, u64::MAX) == u64::MAX);
}

/// One past that boundary panics in `Numeric::to_u64` (`fixed` overflow).
#[kani::proof]
#[kani::should_panic]
fn proof_mint_panics_above_u64_product_boundary() {
    let _ = Vault::calculate_mint_amount(2, 1, u64::MAX);
}

/// Symmetric redeem boundary: `balance/supply = u64::MAX`, `amount == 1`.
#[kani::proof]
fn proof_redeem_ok_at_u64_product_boundary() {
    assert!(Vault::calculate_redeem_amount(1, u64::MAX, 1) == u64::MAX);
}

/// One past the redeem boundary panics.
#[kani::proof]
#[kani::should_panic]
fn proof_redeem_panics_above_u64_product_boundary() {
    let _ = Vault::calculate_redeem_amount(2, u64::MAX, 1);
}

/// No panic on mint when the exact product fits in `u64` (or on the 1:1
/// fallback).
///
/// Assumes: `amount, balance, supply <= NUMERIC_AMOUNT_MAX`; on the
/// non-fallback path, `exact_fits_u64(amount, supply, balance)` (same cut as
/// the concrete boundary harnesses, restricted here for solver time).
#[kani::proof]
fn proof_mint_no_panic_when_exact_fits_u64() {
    let amount: u64 = kani::any();
    let balance: u64 = kani::any();
    let supply: u64 = kani::any();
    assume_in_domain(amount, balance, supply, NUMERIC_AMOUNT_MAX);

    if balance == 0 || supply == 0 {
        let _ = Vault::calculate_mint_amount(amount, balance, supply);
        return;
    }
    kani::assume(exact_fits_u64(amount, supply, balance));
    let _ = Vault::calculate_mint_amount(amount, balance, supply);
}

/// No panic on redeem under the same exact-fits cut.
///
/// Assumes: `amount, balance, supply <= NUMERIC_AMOUNT_MAX`; on the
/// non-fallback path, `exact_fits_u64(amount, balance, supply)`.
#[kani::proof]
fn proof_redeem_no_panic_when_exact_fits_u64() {
    let amount: u64 = kani::any();
    let balance: u64 = kani::any();
    let supply: u64 = kani::any();
    assume_in_domain(amount, balance, supply, NUMERIC_AMOUNT_MAX);

    if balance == 0 || supply == 0 {
        let _ = Vault::calculate_redeem_amount(amount, balance, supply);
        return;
    }
    kani::assume(exact_fits_u64(amount, balance, supply));
    let _ = Vault::calculate_redeem_amount(amount, balance, supply);
}

/// `stake_balance == 0 || store_supply == 0` ⇒ mint is 1:1 (`== amount`).
///
/// Assumes: unrestricted `u64` inputs — fallback skips `from_fraction`.
#[kani::proof]
fn proof_mint_fallback_one_to_one() {
    let amount: u64 = kani::any();
    let balance: u64 = kani::any();
    let supply: u64 = kani::any();
    kani::assume(balance == 0 || supply == 0);
    assert!(Vault::calculate_mint_amount(amount, balance, supply) == amount);
}

/// `stake_balance == 0 || store_supply == 0` ⇒ redeem is 1:1 (`== amount`).
///
/// Assumes: unrestricted `u64` inputs — fallback skips `from_fraction`.
#[kani::proof]
fn proof_redeem_fallback_one_to_one() {
    let amount: u64 = kani::any();
    let balance: u64 = kani::any();
    let supply: u64 = kani::any();
    kani::assume(balance == 0 || supply == 0);
    assert!(Vault::calculate_redeem_amount(amount, balance, supply) == amount);
}

/// `amount == 0` ⇒ mint returns `0` (non-fallback path).
///
/// Assumes: `balance, supply > 0` and `<= NUMERIC_AMOUNT_MAX`.
#[kani::proof]
fn proof_mint_zero_amount() {
    let balance: u64 = kani::any();
    let supply: u64 = kani::any();
    kani::assume(balance > 0);
    kani::assume(supply > 0);
    kani::assume(balance <= NUMERIC_AMOUNT_MAX);
    kani::assume(supply <= NUMERIC_AMOUNT_MAX);
    assert!(Vault::calculate_mint_amount(0, balance, supply) == 0);
}

/// `amount == 0` ⇒ redeem returns `0` (non-fallback path).
///
/// Assumes: `balance, supply > 0` and `<= NUMERIC_AMOUNT_MAX`.
#[kani::proof]
fn proof_redeem_zero_amount() {
    let balance: u64 = kani::any();
    let supply: u64 = kani::any();
    kani::assume(balance > 0);
    kani::assume(supply > 0);
    kani::assume(balance <= NUMERIC_AMOUNT_MAX);
    kani::assume(supply <= NUMERIC_AMOUNT_MAX);
    assert!(Vault::calculate_redeem_amount(0, balance, supply) == 0);
}

/// Mint never exceeds the exact floor oracle (pool-favoring); shortfall
/// from ratio truncation is at most `amount`.
///
/// Assumes: `<= NUMERIC_AMOUNT_MAX`; `balance, supply > 0`.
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
    assert!(exact - got <= amount);
}

/// Redeem never exceeds the exact floor oracle (pool-favoring); shortfall
/// from ratio truncation is at most `amount`.
///
/// Assumes: `<= NUMERIC_AMOUNT_MAX`; `balance, supply > 0`.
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
    assert!(exact - got <= amount);
}

/// With `0 < supply <= balance`, mint ratio ≤ 1 ⇒ `mint <= amount`.
///
/// Assumes: `<= NUMERIC_AMOUNT_MAX`; `supply > 0`; `supply <= balance`.
#[kani::proof]
fn proof_mint_leq_amount_when_supply_leq_balance() {
    let amount: u64 = kani::any();
    let balance: u64 = kani::any();
    let supply: u64 = kani::any();
    assume_in_domain(amount, balance, supply, NUMERIC_AMOUNT_MAX);
    kani::assume(supply > 0);
    kani::assume(supply <= balance);

    let got = Vault::calculate_mint_amount(amount, balance, supply);
    assert!(got <= amount);
}

/// With `0 < supply <= balance` and `amount <= supply`, redeem ≤ `balance`.
///
/// Assumes: `<= NUMERIC_AMOUNT_MAX`; `supply > 0`; `supply <= balance`;
/// `amount <= supply`.
#[kani::proof]
fn proof_redeem_leq_balance_when_supply_leq_balance() {
    let amount: u64 = kani::any();
    let balance: u64 = kani::any();
    let supply: u64 = kani::any();
    assume_in_domain(amount, balance, supply, NUMERIC_AMOUNT_MAX);
    kani::assume(supply > 0);
    kani::assume(supply <= balance);
    kani::assume(amount <= supply);

    let got = Vault::calculate_redeem_amount(amount, balance, supply);
    assert!(got <= balance);
}

/// Redeeming what a deposit minted never extracts more ORE than deposited.
///
/// Assumes a well-formed vault: empty (`balance == supply == 0`) or both
/// sides positive. Excludes `balance > 0 && supply == 0`, where the 1:1
/// mint fallback would credit stake that already holds ORE and round-trip
/// can return more than deposited (concrete CE: amount=1, balance=1,
/// supply=0 → redeemed=2). That state is not reachable through normal
/// wrap/unwrap (first deposit starts at 0/0; later both stay positive).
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
///
/// Assumes: `amount2, balance, supply <= MULTI_CALL_AMOUNT_MAX`;
/// `amount1 <= amount2`; `balance, supply > 0`.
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
///
/// Assumes: `amount2, balance, supply <= MULTI_CALL_AMOUNT_MAX`;
/// `amount1 <= amount2`; `balance, supply > 0`.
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

/// Redeeming the full supply never exceeds the stake balance.
///
/// Assumes: `balance, supply <= NUMERIC_AMOUNT_MAX`; `balance > 0` and
/// `supply > 0` so the path is not the 1:1 fallback (`balance == 0` would
/// return `supply`, which can exceed an empty stake).
#[kani::proof]
fn proof_full_supply_redeem_leq_balance() {
    let balance: u64 = kani::any();
    let supply: u64 = kani::any();
    kani::assume(balance <= NUMERIC_AMOUNT_MAX);
    kani::assume(supply <= NUMERIC_AMOUNT_MAX);
    kani::assume(balance > 0);
    kani::assume(supply > 0);

    let got = Vault::calculate_redeem_amount(supply, balance, supply);
    assert!(got <= balance);
}
