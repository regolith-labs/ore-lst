# ore-lst (on-chain program)

Read before changing anything here. The launcher follows the ORE engineering playbook; this file is the repo-local copy of the rules that matter here.

## What this repo is, and is not
Liquid staking token: wrap staked ORE into stORE, unwrap to withdraw, compound yield into the vault. Instructions: Init, Compound, Unwrap, Wrap.
- `api/` is the published SDK crate `ore-lst-api` (0.3.3), `program/` is the SBF program, `cli/` is the client. Program ID `storeD7bEkywTTMrje19WRoyrkEhbhrvyjVnLxWih6a`.
- Depends on `steel` 4.0.9, `ore-mint-api` 0.1.3, `ore-stake-api` 0.3.0. Depended on by `ore-api` (HTTP), `x100-app` (pinned 0.3.2, plus deprecated 0.2.5).
- It is NOT the HTTP API, the UI, or the framework (`steel`).

## Neighbors: what to change where
| Need | Repo |
|---|---|
| Shared macros, parsers, CPI helpers | `steel` |
| Mining rounds, deploy, claim | `ore` |
| How it appears in the app or API | `x100-app`, `ore-api` |
| Sibling programs (staking, stORE, mint, liquidity) | `ore-stake`, `ore-mint`, `ore-liq` |

## Local build and test
- rustc 1.88.0. `cargo build --locked` builds the workspace on the host.
- `localnet.sh` here is the copied ore script, not an lst script.
- `cargo test --locked` runs the unit tests in `api/` and the LiteSVM suites in `program/tests/`. The suites need `cargo-build-sbf` (Agave 2.1.21) and network access to fetch ore-stake, or prebuilt `ORE_LST_SO` / `ORE_STAKE_SO`. Say what you actually ran.

## Risk tier
**High.** On-chain program: funds, rewards or minting. Changes only for a real issue, and any change to instructions, account layouts, constants or math goes to the maintainer as a spec before code. The maintainer upgrades the program; you never do. Holds custody of staked ORE and mints stORE.
Reviewer runs the full panel (`/deslop`, `/thermo-nuclear-code-quality-review`, `/no-comments`, `/blast-radius`, `/interrogate`). Keep the code readable: the maintainer reads it.
- A new `ore-lst-api` version is published by the maintainer only. Every consumer listed above pins to it afterwards.

## Process for every change
1. Confirm this is the right repo (rule below). Read this file, then the task brief.
2. State the intent and the smallest change that meets it. Prefer deleting to adding. No guard for a state you have not shown is reachable.
3. Interfaces shared with another repo: spec them first (`/architect`). A program change is an interface change for every consumer: the spec goes to the maintainer first.
4. Implement, reusing existing helpers. Run the local commands above and report exactly what you ran.
5. Self-pass on your diff with `/deslop` and `/no-comments`, then open the PR ready for review using `.github/pull_request_template.md`. Title: `type(scope): subject`.
6. Report the PR to whoever launched you, then apply the independent reviewer's findings. Two rounds maximum. PRs opened by the maintainer's coding agents go through an agent review loop run by the launching bot; PRs from human engineers are not part of it.
7. Never merge, deploy, upgrade a program or publish a crate. The maintainer does that.
8. If the change needs a new crate version published, stop and tell the launcher which crate and version. The maintainer publishes, then you update the pin.

## Wrong-repo rule
If the task needs a change that belongs in another repo (see the neighbors above), stop. Change nothing, and report to the launcher: the repo you think is right and why. Do not "just fix it here".

## Report back
When you open the PR, tell the launcher: PR link, tier, two-sentence summary, net lines changed, the commands you ran and their result, and anything unproven. After review, add the verdict and round count. Keep it short: link first, evidence second, no pasted code.
