# Kani proofs for `ore-lst-api`

Formal verification harnesses for pure vault pricing math in
`Vault::calculate_mint_amount` and `Vault::calculate_redeem_amount`.
They compile only under `cfg(kani)` and do not affect normal, SBF, or
`cargo test` builds.

## Install

```bash
cargo install --locked kani-verifier
cargo kani setup
```

Requires network access the first time (`cargo kani setup` downloads the Kani bundle).

Verified with **Kani 0.68.0** (rustc nightly from `cargo kani setup`).

## Run

From the workspace root:

```bash
cargo kani -p ore-lst-api
```

Harnesses live in `api/src/kani_proofs.rs`.

## Reference oracle

Exact rational floor (widening to `u128` before divide):

- mint: `floor(amount * store_supply / stake_balance)`
- redeem: `floor(amount * stake_balance / store_supply)`

Production uses `Numeric` (`I80F48`): `from_fraction` then multiply by
`from_u64(amount)`, then `to_u64()` (floor). Intermediate ratio truncation
and fixed-point mul make the result ≤ the oracle (pool-favoring).

## Domain constants

| Symbol | Value | Meaning |
|---|---|---|
| `NUMERIC_AMOUNT_MAX` | `64` | Solver-friendly bound for single-call `Numeric` / I80F48 harnesses |
| `MULTI_CALL_AMOUNT_MAX` | `32` | Tighter bound when a harness calls vault math more than once |
| `u64` product boundary | `amount * numerator / denominator ≤ u64::MAX` | Safety cut for `to_u64` / I80F48; beyond this, debug builds and Kani panic |

### Overflow boundary

Under debug assertions (unit tests and Kani), `Numeric::to_u64` panics when
the fixed-point value exceeds `u64::MAX`. Concrete extreme-ratio witnesses:

| Call | Result |
|---|---|
| `calculate_mint_amount(1, 1, u64::MAX)` | `u64::MAX` (ok) |
| `calculate_mint_amount(2, 1, u64::MAX)` | panic (`#[kani::should_panic]`) |
| `calculate_redeem_amount(1, u64::MAX, 1)` | `u64::MAX` (ok) |
| `calculate_redeem_amount(2, u64::MAX, 1)` | panic (`#[kani::should_panic]`) |

For ratio `u64::MAX / 1`, `amount == 1` is the exact maximum that still fits.
More generally, the non-fallback path is panic-free when
`(amount as u128) * (numerator as u128) / (denominator as u128) ≤ u64::MAX`
(mint numerator = supply, redeem numerator = balance). The 1:1 fallback
(`balance == 0 || supply == 0`) never takes `from_fraction` and is panic-free
over the full `u64` domain.

Release/`fixed` builds without `debug_assertions` may wrap instead of panic on
the same overflow; the on-chain program does not change in this PR. Production
wrap/unwrap also reject `amount > 0 && output == 0`.

## Harnesses

| Harness | Property | `kani::assume` domain |
|---|---|---|
| `proof_mint_ok_at_u64_product_boundary` | Extreme mint ratio returns `u64::MAX` | concrete `(1, 1, u64::MAX)` |
| `proof_mint_panics_above_u64_product_boundary` | One past boundary panics | concrete `(2, 1, u64::MAX)`; `should_panic` |
| `proof_redeem_ok_at_u64_product_boundary` | Extreme redeem ratio returns `u64::MAX` | concrete `(1, u64::MAX, 1)` |
| `proof_redeem_panics_above_u64_product_boundary` | One past boundary panics | concrete `(2, u64::MAX, 1)`; `should_panic` |
| `proof_mint_no_panic_when_exact_fits_u64` | No panic when exact product fits (or fallback) | `≤ NUMERIC_AMOUNT_MAX`; exact-fits assume on non-fallback |
| `proof_redeem_no_panic_when_exact_fits_u64` | Same for redeem | same |
| `proof_mint_fallback_one_to_one` | `balance == 0 \|\| supply == 0` ⇒ mint `== amount` | full `u64` |
| `proof_redeem_fallback_one_to_one` | Same for redeem | full `u64` |
| `proof_mint_zero_amount` | `amount == 0` ⇒ `0` | `balance, supply > 0`, `≤ NUMERIC_AMOUNT_MAX` |
| `proof_redeem_zero_amount` | Same for redeem | same |
| `proof_mint_leq_exact_floor` | `mint ≤ exact` and `exact - mint ≤ amount` | `≤ NUMERIC_AMOUNT_MAX`; `balance, supply > 0` |
| `proof_redeem_leq_exact_floor` | `redeem ≤ exact` and `exact - redeem ≤ amount` | same |
| `proof_mint_leq_amount_when_supply_leq_balance` | `0 < supply ≤ balance` ⇒ `mint ≤ amount` | `≤ NUMERIC_AMOUNT_MAX` |
| `proof_redeem_leq_balance_when_supply_leq_balance` | same pool + `amount ≤ supply` ⇒ `redeem ≤ balance` | same |
| `proof_roundtrip_never_profits` | `redeem(mint, balance+amount, supply+mint) ≤ amount` | `≤ MULTI_CALL_AMOUNT_MAX`; no add overflow; well-formed vault (`0/0` or both `> 0`) |
| `proof_mint_mono_in_amount` | `amount1 ≤ amount2` ⇒ mint non-decreasing | `≤ MULTI_CALL_AMOUNT_MAX`; `balance, supply > 0` |
| `proof_redeem_mono_in_amount` | Same for redeem | same |
| `proof_full_supply_redeem_leq_balance` | `redeem(supply, balance, supply) ≤ balance` | `≤ NUMERIC_AMOUNT_MAX`; `balance > 0`, `supply > 0` |

## Edge cases (documented, not weakened away)

- **`balance > 0 && supply == 0` round-trip:** the 1:1 mint fallback ignores
  existing stake, so `redeem(mint, balance+amount, supply+mint)` can exceed
  `amount` (Kani CE: `amount=1, balance=1, supply=0` → redeemed `2`).
  `proof_roundtrip_never_profits` assumes a well-formed vault (`0/0` or both
  positive). Unreachable via normal wrap/unwrap construction.
- **Full-supply redeem with `balance == 0`:** fallback returns `supply`, which
  exceeds an empty stake. `proof_full_supply_redeem_leq_balance` assumes
  `balance > 0`.
- **Fixed-point shortfall:** production computes `amount * (numerator / denominator)`
  in `I80F48`, not `(amount * numerator) / denominator` in integers. Truncating
  the ratio first can make the result strictly smaller than the `u128` oracle.
  Under `NUMERIC_AMOUNT_MAX`, harnesses prove the shortfall is at most `amount`.
  Pool-favoring (`≤` oracle) is the solvency-relevant direction.

## Notes

- Production math, layouts, and `0.3.3` signatures are unchanged. Only `api/`
  gains `#[cfg(kani)]` harnesses, `check-cfg` for `kani` in `api/Cargo.toml`,
  and this doc.
- `NUMERIC_AMOUNT_MAX` / `MULTI_CALL_AMOUNT_MAX` are SAT/CBMC solver limits for
  I80F48 paths; fallback identity and the concrete overflow witnesses are not
  limited to those bounds.
- If a harness fails, treat it as a real counterexample candidate: do not weaken
  assumes to hide it — document the failing inputs in the PR.
