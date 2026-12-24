# ratsol-cli

The command-line interface of Ratsol, written in Rust.

Ratsol aims to give Solidity smart contracts, including contracts written by AI, a machine-checked proof that they meet their specification. The proofs are built and checked by the Lean core in [`ratsol-lean`](https://github.com/RatSOL-labs/ratsol-lean). This repository is the thin layer around it.

> **Status:** early. `ratsol verify` proves a contract against its specification for the subset of Solidity and the specification language that ratsol-lean supports today. The Owner example in [`ratsol-examples`](https://github.com/RatSOL-labs/ratsol-examples) is `PROVED` from one command, and each of the six mutants there that has a specification is `DISPROVED`, with a counterexample. Vault, Tally, Token and Range are `UNKNOWN`: every function is proved, but their specifications have an invariant, and that the deployment establishes it is not proved automatically yet (ratsol-lean proves it for these four by hand).

## Requirements

- Rust (stable).
- `solc` 0.8.39, the official binary: `solc-select install 0.8.39`, or any copy whose SHA-256 is the one [binaries.soliditylang.org](https://binaries.soliditylang.org) lists (macOS universal binary, or Linux x86-64).
- Optionally, `cvc5` 1.5.0, the official binary: `bin/cvc5` from the static release for the platform ([cvc5 1.5.0](https://github.com/cvc5/cvc5/releases/tag/cvc5-1.5.0): `cvc5-macOS-arm64-static.zip`, `cvc5-macOS-x86_64-static.zip` or `cvc5-Linux-x86_64-static.zip`). Without it, a contract that is not proved is `UNKNOWN`, never `DISPROVED`.
- A checkout of [`ratsol-lean`](https://github.com/RatSOL-labs/ratsol-lean) built with `lake build ratsol-core` (see its README; this needs [elan](https://github.com/leanprover/elan)).

## Usage

```bash
cargo build --release
export RATSOL_LEAN_DIR=/path/to/ratsol-lean
cd /path/to/ratsol-examples
/path/to/ratsol-cli/target/release/ratsol verify src/Owner.sol --spec spec/Owner.spec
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

| Option | Meaning |
|---|---|
| `--spec <file>` | The specification (required) |
| `--contract <name>` | The contract to verify; defaults to the source file's name without its extension |
| `--solc <path>` | The `solc` binary; defaults to `$RATSOL_SOLC`, then to solc-select's copy of 0.8.39 |
| `--cvc5 <path>` | The `cvc5` binary, to look for a counterexample; defaults to `$RATSOL_CVC5`, then to `cvc5` on `PATH` |
| `--lean-dir <dir>` | The ratsol-lean checkout; defaults to `$RATSOL_LEAN_DIR` |
| `--json` | Print the result as JSON instead of a report |
| `--keep-work-dir` | Keep the working directory (`solc`'s output, the Lean file) and print its path |
| `--max-heartbeats <n>` | The heartbeat limit for the proof (default 4000000) |

`ratsol verify` exits with 0 if the result is `PROVED` and with 1 otherwise. A usage error exits with 2.

The source unit is named by its path as given on the command line. `solc` writes that name into the Yul and the metadata, so the hashes in the report depend on it. Run the command from the project's root, so that the names match the ones your build uses.

## Results

| Status | Meaning |
|---|---|
| `PROVED` | The Lean kernel accepted the theorem that the contract's Yul meets the specification, with the standard axioms only, and accepted it again when `leanchecker` replayed the proof without the SMT solver's library, whose proofs the core rebuilds in Lean |
| `DISPROVED` | The theorem was not proved, and a function has a counterexample: a call that `cvc5` proposed and the Lean core replayed on the semantics and found to break the function's specification. The report shows the call, the ghost variables' values and the storage before it, and any other value a `forall` was tried on, under the function |
| `UNKNOWN` | The theorem was neither proved nor disproved, which says nothing either way. The report lists the goals left open for each function, and its reason says why the SMT solver did not close them. A specification with an invariant is also `UNKNOWN` when every function is proved, since that the deployment establishes the invariant is not proved automatically yet; the report gives that reason |
| `UNSUPPORTED` | The contract or its Yul is outside the supported subset |
| `ERROR` | The input cannot be verified as given (a compile error, a specification that does not check, another compiler, …) |

The report lists what the result relies on without proof (the trusted computing base and the assumptions of the model) only for a `PROVED` or a `DISPROVED` result, since nothing else is claimed. The JSON result always has the list. The solver is not on it: a counterexample is replayed before it is reported.

`cvc5` must be the official 1.5.0 binary, checked by its SHA-256 and its `--version`, so that a result can be reproduced. One given with `--cvc5` or `$RATSOL_CVC5` that is not is an error; one on `PATH` that is not is left out. When no `cvc5` is used and the result is `UNKNOWN`, `ratsol verify` says why on stderr.

With `--json`, the output is the Lean core's result, unchanged, in the form of [`schema/verify-result.v1.schema.json`](https://github.com/RatSOL-labs/ratsol-lean/blob/main/schema/verify-result.v1.schema.json) in ratsol-lean. Its README describes every field. If the CLI gets no result from the core (no `solc`, a `solc` or a `cvc5` that is not the pinned binary, no ratsol-lean checkout, or `ratsol-core` itself failed), it writes an `ERROR` result of its own in the same form. That result has the reason and nothing else: `trusted` is empty, because the list comes from the core.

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
| `src/main.rs` | The `ratsol verify` command |
| `src/solc.rs` | The pinned `solc`: finding it, checking it, compiling with it |
| `src/cvc5.rs` | The pinned `cvc5`: finding it, checking it |
| `src/lean.rs` | Running the Lean core from a ratsol-lean checkout |
| `src/result.rs` | The result the core writes (schema version 1) |
| `src/report.rs` | The report for a person |
| `tests/verify.rs` | End-to-end tests on the examples and on `tests/fixtures/` |

## Testing

```bash
cargo test                  # unit tests
cargo test -- --ignored     # end to end: needs solc 0.8.39, a built ratsol-lean, ratsol-examples
                            # and RATSOL_CVC5, the official cvc5 1.5.0 binary
```

The end-to-end tests look for ratsol-lean and ratsol-examples next to this repository, or in `$RATSOL_LEAN_DIR` and `$RATSOL_EXAMPLES_DIR`. They check every JSON result against the schema. The tests of counterexamples use the `cvc5` in `$RATSOL_CVC5`; the others run without `cvc5`, whatever `$RATSOL_CVC5` and `PATH` hold.

Foundry integration is planned for a later phase.
