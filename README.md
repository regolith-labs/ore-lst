# ORE LST

ORE liquid staking token (stORE).


## API
- [`Consts`](api/src/consts.rs) – Program constants.
- [`Error`](api/src/error.rs) – Custom program errors.
- [`Instruction`](api/src/instruction.rs) – Declared instructions and arguments.
- [`Sdk`](api/src/sdk.rs) – Instruction builders for clients.

## Instructions

- [`Init`](program/src/init.rs) - Create the stORE metadata, vault, vault token account and stake account.
- [`Unwrap`](program/src/unwrap.rs) - Burn stORE and withdraw staked ORE.
- [`Wrap`](program/src/wrap.rs) - Stake ORE and mint new stORE.
- [`Compound`](program/src/compound.rs) - Auto-compound yield.

## Compute units

Wrap, Unwrap, and Compound exceed Solana's default 200,000 compute unit budget.
Request [`WRAP_COMPUTE_UNITS`](api/src/consts.rs), [`UNWRAP_COMPUTE_UNITS`](api/src/consts.rs), or [`COMPOUND_COMPUTE_UNITS`](api/src/consts.rs) by prepending a compute budget instruction:

```rust
use ore_lst_api::consts::WRAP_COMPUTE_UNITS;
use solana_sdk::compute_budget::ComputeBudgetInstruction;

let wrap_ix = ore_lst_api::sdk::wrap(signer, payer, amount);
let ixs = [
    ComputeBudgetInstruction::set_compute_unit_limit(WRAP_COMPUTE_UNITS),
    wrap_ix,
];
```


## State
- [`Vault`](api/src/state/vault.rs) - The program authority for minting stORE.


## Formal Verification

- [`Formal Verification Report`](docs/formal-verification-report.pdf) – Covers the 11 Kani formal verification proofs in `ore-lst-api` and the `steel-fuzz` LiteSVM adversarial and invariant test suite for `ore-lst-program`.
- [`Kani Proofs`](api/KANI.md) – Harnesses, solver domains, and local reproduction commands.

Build the report PDF with `python3 -m weasyprint docs/formal-verification-report.html docs/formal-verification-report.pdf`. Requires `pip install weasyprint==70.0`, the Pango system libraries, and HarfBuzz-Subset >= 4.1.

## Tests

To run the test suite (needs `cargo-build-sbf` from Agave 2.1.21 on `PATH`, or prebuilt `ORE_LST_SO` / `ORE_STAKE_SO`):

```
cargo test --locked
```

For line coverage, use llvm-cov:

```
cargo llvm-cov
```
