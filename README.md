# ratsol-cli

The command-line interface of Ratsol, written in Rust.

Ratsol aims to give Solidity smart contracts, including contracts written by AI, a machine-checked proof that they meet their specification. The proofs are built and checked by the Lean core in [`ratsol-lean`](https://github.com/RatSOL-labs/ratsol-lean). This repository is the thin layer around it.

> **Status:** early. `ratsol verify` proves a contract against its specification for the subset of Solidity and the specification language that ratsol-lean supports today. The seven examples in [`ratsol-examples`](https://github.com/RatSOL-labs/ratsol-examples) that have a specification, Owner, Vault, Tally, Token, Range, Listing and Position, are each `PROVED` from one command, and each of their nine mutants is `DISPROVED`, with a counterexample. The specifications of Vault, Tally, Token and Range have an invariant; for these the proof covers the deployment too.

## Requirements

- macOS (Apple silicon or Intel) or Linux x86-64.
- Rust (stable), to build the command.
- [elan](https://github.com/leanprover/elan), which installs the Lean version the core is pinned to.
- `git` and `curl`.

## Installation

```bash
cargo install --locked --git https://github.com/RatSOL-labs/ratsol-cli ratsol
ratsol setup
ratsol doctor
```

`ratsol setup` installs the rest into `~/.ratsol`, or `$RATSOL_HOME` if it is set:

| Path | What |
|---|---|
| `lean/<version of ratsol>/` | [`ratsol-lean`](https://github.com/RatSOL-labs/ratsol-lean), at the commit this version of the command is made for, with `ratsol-core` and the `Ratsol` library built. The first build takes a while: it downloads Mathlib's build cache and several gigabytes in all |
| `solc/0.8.39/solc` | The official `solc` 0.8.39 binary, from [binaries.soliditylang.org](https://binaries.soliditylang.org) |
| `bin/cvc5` | The official `cvc5` binary, from the static release of [cvc5 1.5.0](https://github.com/cvc5/cvc5/releases/tag/cvc5-1.5.0) |

Both binaries are checked by a SHA-256 that is part of the command, before they are run or put in place. Running `ratsol setup` again redoes only what is missing or wrong. After an upgrade of the command, run it again: `ratsol verify` does not use a core made for another version.

`ratsol doctor` prints each dependency with its path, its version and whether it is right, and exits with 1 if one is missing or wrong. Foundry's `forge` is listed too, but is optional. It looks where `ratsol verify` looks, so it also checks the copies that `$RATSOL_LEAN_DIR`, `$RATSOL_SOLC` and `$RATSOL_CVC5` name.

To work on the core, use a checkout of your own instead of the installed one:

```bash
ratsol setup --lean-dir /path/to/ratsol-lean       # builds the core in it
export RATSOL_LEAN_DIR=/path/to/ratsol-lean        # selects it; setup does not remember it
```

## Usage

```bash
cd /path/to/ratsol-examples
ratsol verify src/Owner.sol --spec spec/Owner.spec
```

```text
Owner (src/Owner.sol) against spec/Owner.spec: PROVED

Functions
  proved    setOwner(address)
  proved    owner()

Theorem   RatsolVerify.contractVerified: Ratsol.Spec.Verified contractInterface contractYul contractSpec
Axioms    propext, Classical.choice, Quot.sound
Compiler  solc 0.8.39+commit.ce47f2c8, via IR, optimizer on (200 runs), EVM version cancun

Hashes
  specification      sha256    …
  Yul (irOptimized)  sha256    …
  creation bytecode  keccak256 …
  runtime bytecode   keccak256 …

This result relies on, without proof:
  - …
```

If the specification has an invariant, the report also has a section on the deployment, which must establish it:

```text
Deployment
  proved    establishes the invariant
```

The theorem about the deployment is listed after the one about the functions.

| Option | Meaning |
|---|---|
| `--spec <file>` | The specification (required) |
| `--contract <name>` | The contract to verify; defaults to the source file's name without its extension |
| `--solc <path>` | The `solc` binary; defaults to `$RATSOL_SOLC`, then to the one `ratsol setup` installed, then to solc-select's copy of 0.8.39 |
| `--cvc5 <path>` | The `cvc5` binary, to look for a counterexample; defaults to `$RATSOL_CVC5`, then to the one `ratsol setup` installed, then to `cvc5` on `PATH`. Without one, a contract that is not proved is `UNKNOWN`, never `DISPROVED` |
| `--lean-dir <dir>` | A built checkout of ratsol-lean; defaults to `$RATSOL_LEAN_DIR`, then to the core `ratsol setup` installed |
| `--json` | Print the result as JSON instead of a report |
| `--keep-work-dir` | Keep the working directory (`solc`'s output, the Lean file) and print its path |
| `--max-heartbeats <n>` | The heartbeat limit for the proof (default 4000000) |

`ratsol verify` exits with 0 if the result is `PROVED` and with 1 otherwise. A usage error exits with 2.

The source unit is named by its path as given on the command line. `solc` writes that name into the Yul and the metadata, so the hashes in the report depend on it. Run the command from the project's root, so that the names match the ones your build uses.

An environment variable that is empty counts as unset.

### Starting a specification

```bash
ratsol spec new Owner        # writes spec/Owner.spec
```

The file is a skeleton: the contract's name and a block for each function a call reaches by selector, public getters included, each with a `// TODO` in place of its clauses.

```text
// Generated by `ratsol spec new Owner` from src/Owner.sol.
// Replace each TODO with the clauses the function must meet.
spec Owner {
  function setOwner(address newOwner) {
    // TODO: reverts_if ...;
    // TODO: ensures ...;
  }

  function owner() returns (address) {
    // TODO: reverts_if ...;
    // TODO: ensures ...;
  }
}
```

No clause is inferred from the code: what a function must do is for a person to say. The skeleton is a valid specification, but it claims that no function ever reverts, so a function that is not payable is not proved against it.

A parameter whose name a specification cannot use (it has none, or it is a keyword, has a `$` or is a state variable's) is called `arg0`, `arg1`, ... by its position. Return values the specification language cannot describe yet, such as several values, are named in a comment. `receive` and `fallback` are not listed, since the language does not cover them yet.

The contract's source file is the only `<Contract>.sol` in `src/` and its subdirectories; `--source <file>` gives another. Run the command from the project's root. It finds `solc` and the Lean core as `ratsol verify` does, without the options: from `$RATSOL_SOLC` and `$RATSOL_LEAN_DIR`, or where `ratsol setup` installed them. It exits with 0 if it wrote the file and with 1 otherwise, and never overwrites a file.

## Results

| Status | Meaning |
|---|---|
| `PROVED` | The Lean kernel accepted the theorem that the contract's Yul meets the specification, with the standard axioms only, and accepted it again when `leanchecker` replayed the proof without the SMT solver's library, whose proofs the core rebuilds in Lean. If the specification has an invariant, the same holds of the theorem that the deployment establishes it |
| `DISPROVED` | The theorem was not proved, and a function has a counterexample: a call that `cvc5` proposed and the Lean core replayed on the semantics and found to break the function's specification. The report shows the call, the ghost variables' values and the storage before it, and any other value a `forall` was tried on, under the function |
| `UNKNOWN` | The theorem was neither proved nor disproved, which says nothing either way. The report lists the goals left open for each function, and its reason says why the SMT solver did not close them. A specification with an invariant is also `UNKNOWN` when every function is proved but not that the deployment establishes the invariant; the report gives that reason. So a constructor that breaks the invariant is `UNKNOWN`, not `DISPROVED`, since no counterexample is looked for there, and so is one with a parameter that is not of a value type, such as a `string` |
| `UNSUPPORTED` | The contract or its Yul is outside the supported subset, or uses what the core does not model: block and transaction data, balances, other accounts' code, the contract's own address, calls to other contracts, creating contracts, `selfdestruct`, loops and recursion. A loop or recursion that only the constructor has matters only if the specification has an invariant. The reason names the construct with its file and line, such as `` `block.timestamp` (src/Sale.sol:12) ``; Yul that `solc` writes on its own, such as a loop that copies an array, has no line |
| `ERROR` | The input cannot be verified as given (a compile error, a specification that does not check, another compiler, …) |

The report lists what the result relies on without proof (the trusted computing base and the assumptions of the model) only for a `PROVED` or a `DISPROVED` result, since nothing else is claimed. The JSON result always has the list. The solver is not on it: a counterexample is replayed before it is reported.

`cvc5` must be the official 1.5.0 binary, checked by its SHA-256 and its `--version`, so that a result can be reproduced. One given with `--cvc5` or `$RATSOL_CVC5`, or installed by `ratsol setup`, that is not is an error; one on `PATH` that is not is left out. When no `cvc5` is used and a function of an `UNKNOWN` result has open goals, `ratsol verify` says why on stderr.

With `--json`, the output is the Lean core's result, unchanged, in the form of [`schema/verify-result.v1.schema.json`](https://github.com/RatSOL-labs/ratsol-lean/blob/main/schema/verify-result.v1.schema.json) in ratsol-lean. Its README describes every field. If the CLI gets no result from the core (no `solc`, a `solc` or a `cvc5` that is not the pinned binary, no usable Lean core, or `ratsol-core` itself failed), it writes an `ERROR` result of its own in the same form. That result has the reason and nothing else: `trusted` is empty, because the list comes from the core.

## How it works

1. Checks that `solc` is the official 0.8.39 binary, by its SHA-256 and its `--version`, and that `cvc5`, if there is one, is the official 1.5.0 binary.
2. Compiles the source once with standard JSON: via IR, optimizer on with 200 runs, EVM version `cancun`. It asks for the AST, the optimized Yul (`irOptimized`), the storage layout, the selectors, the creation and runtime bytecode, and the metadata. The Yul that is verified and the bytecode whose hashes are reported therefore come from the same run.
3. Runs `lake exe ratsol-core verify` in the ratsol-lean checkout on `solc`'s output and the specification, both unchanged, with `--cvc5` if there is one. If the proof leaves goals open, the core gives each open goal to `cvc5` as an SMT query and replays the call of each model, until the replay confirms one.
4. Prints the core's result.

## What this layer must not do

This layer passes raw inputs to the Lean core and never transforms anything that decides *what is proved*. Parsing Yul, translating specifications, and hashing the specification and Yul all happen in Lean. The one thing it is trusted with is binding the verified Yul to the reported bytecode, which is why both must come from a single `solc` invocation.

## Layout

| Path | Purpose |
|---|---|
| `src/main.rs` | The commands, `ratsol verify` and `ratsol spec new` |
| `src/spec_new.rs` | Finding the source file and writing the skeleton for `ratsol spec new` |
| `src/setup.rs` | `ratsol setup` |
| `src/doctor.rs` | `ratsol doctor` |
| `src/paths.rs` | Where `ratsol setup` installs, and finding programs on `PATH` |
| `src/install.rs` | Downloading a binary and putting it in place |
| `src/lean_core.rs` | The pinned Lean core: fetching it, building it, checking it |
| `src/solc.rs` | The pinned `solc`: finding it, downloading it, checking it, compiling with it |
| `src/cvc5.rs` | The pinned `cvc5`: finding it, downloading it, checking it |
| `src/lean.rs` | Running the Lean core from a ratsol-lean checkout |
| `src/result.rs` | The result the core writes (schema version 1) |
| `src/report.rs` | The report for a person |
| `tests/verify.rs` | End-to-end tests of `ratsol verify` on the examples and on `tests/fixtures/` |
| `tests/spec_new.rs` | End-to-end tests of `ratsol spec new` on the examples and on `tests/fixtures/` |

## Testing

```bash
cargo test                  # unit tests
cargo test -- --ignored     # end to end: needs solc 0.8.39, a built ratsol-lean, ratsol-examples
                            # and RATSOL_CVC5, the official cvc5 1.5.0 binary
```

The end-to-end tests look for ratsol-lean and ratsol-examples next to this repository, or in `$RATSOL_LEAN_DIR` and `$RATSOL_EXAMPLES_DIR`. They check every JSON result against the schema. The tests of counterexamples use the `cvc5` in `$RATSOL_CVC5`; the others run without `cvc5`, whatever `$RATSOL_CVC5` and `PATH` hold. None of them uses what `ratsol setup` installed.

The installation is tested on clean Linux and macOS runners, by `.github/workflows/installation.yml`: `cargo install`, `ratsol setup`, `ratsol doctor`, `ratsol verify` on the Owner example, which must be `PROVED`, and `ratsol spec new`.

To move to another version of the core, change `COMMIT` in `src/lean_core.rs` to a commit on ratsol-lean's `main`.

Foundry integration is planned for a later phase.
