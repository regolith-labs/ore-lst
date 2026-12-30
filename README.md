# ORE LST

ORE liquid staking token (stORE).


## API
- [`Consts`](api/src/consts.rs) – Program constants.
- [`Error`](api/src/error.rs) – Custom program errors.
- [`Instruction`](api/src/instruction.rs) – Declared instructions and arguments.
- [`Sdk`](api/src/sdk.rs) – Instruction builders for clients.

## Instructions

- [`Initialize`](program/src/initialize.rs) - Initializes program variables.
- [`Unwrap`](program/src/unwrap.rs) - Burn stORE and withdraw staked ORE.
- [`Wrap`](program/src/wrap.rs) - Stake ORE and mint new stORE.
- [`Compound`](program/src/compound.rs) - Auto-compound yield.


## State
- [`Vault`](api/src/state/vault.rs) - The program authority for minting stORE.


## Formal Verification

- [`Formal Verification Report`](docs/formal-verification-report.pdf) – Covers the 11 Kani formal verification proofs in `ore-lst-api` and the `steel-fuzz` LiteSVM adversarial and invariant test suite for `ore-lst-program`.
- [`Kani Proofs`](api/KANI.md) – Harnesses, solver domains, and local reproduction commands.

Build the report PDF with `python3 -m weasyprint docs/formal-verification-report.html docs/formal-verification-report.pdf`. Requires `pip install weasyprint==70.0`, the Pango system libraries, and HarfBuzz-Subset >= 4.1.

## Tests

To run the test suite, use the Solana toolchain: 

```
cargo test-sbf
```

For line coverage, use llvm-cov:

```
cargo llvm-cov
```
