# ratsol-cli

The command-line interface of RatSOL, written in Rust.

RatSOL aims to give Solidity smart contracts, including contracts written by AI, a machine-checked proof that they meet their specification. The proofs are built and checked by the Lean core in [`ratsol-lean`](https://github.com/RatSOL-labs/ratsol-lean). This repository is the thin layer around it.

**Website:** [ratsol.dev](https://ratsol.dev) · **Documentation:** [ratsol.dev/docs](https://ratsol.dev/docs)

> **Status:** public beta (0.x). `ratsol verify` proves a contract against its specification for a subset of Solidity, which leaves out, among others, calls to other contracts, loops, arrays and strings in storage, and `block.timestamp`: a contract that uses one of them is reported as `UNSUPPORTED`. [CHANGELOG.md](CHANGELOG.md) lists what is supported, the limits, and what may still change before 1.0. A proof covers what the specification says, and does not replace an audit.

The fifteen examples in [`ratsol-examples`](https://github.com/RatSOL-labs/ratsol-examples) are each `PROVED` from one command, and each of their nineteen mutants is `DISPROVED`, with a counterexample. Six of the specifications have an invariant; for these the proof covers the deployment too.

## Requirements

- macOS (Apple silicon or Intel) or Linux x86-64.
- Rust (stable), to build the command.
- [elan](https://github.com/leanprover/elan), which installs the Lean version the core is pinned to.
- `git` and `curl`.

## Installation

```bash
cargo install --locked --git https://github.com/RatSOL-labs/ratsol-cli --tag v0.2.3 ratsol
ratsol setup
ratsol doctor
```

`--tag` names the release to install. Without it, `cargo` installs the latest state of `main`, which is not a release. [CHANGELOG.md](CHANGELOG.md) says what is in each one.

`ratsol setup` installs the rest into `~/.ratsol`, or `$RATSOL_HOME` if it is set:

| Path | What |
|---|---|
| `lean/<version of ratsol>/` | [`ratsol-lean`](https://github.com/RatSOL-labs/ratsol-lean), at the commit this version of the command is made for, with `ratsol-core` and the `Ratsol` library built. The first build takes a while: it downloads Mathlib's build cache and several gigabytes in all |
| `solc/0.8.39/solc` | The official `solc` 0.8.39 binary, from [binaries.soliditylang.org](https://binaries.soliditylang.org). *Not released yet:* in a project that sets another [supported version](#the-version-of-solc), that one, in a directory of its own |
| `bin/cvc5` | The official `cvc5` binary, from the static release of [cvc5 1.5.0](https://github.com/cvc5/cvc5/releases/tag/cvc5-1.5.0) |

Both binaries are checked by a SHA-256 that is part of the command, before they are run or put in place. Running `ratsol setup` again redoes only what is missing or wrong. To upgrade, run `cargo install` with the tag of the new release, then `ratsol setup` again: `ratsol verify` does not use a core made for another version.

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
| `--spec <file>` | The specification; defaults to `spec/<Contract>.spec` in the project. Only with a source file |
| `--contract <name>` | The contract to verify; defaults to the source file's name without its extension. Only with a source file |
| `--solc <path>` | The `solc` binary; defaults to `$RATSOL_SOLC`, then to the one `ratsol setup` installed, then to solc-select's copy. It must be the official binary of the [version](#the-version-of-solc) that is used |
| `--cvc5 <path>` | The `cvc5` binary, to look for a counterexample; defaults to `$RATSOL_CVC5`, then to the one `ratsol setup` installed, then to `cvc5` on `PATH`. Without one, a contract that is not proved is `UNKNOWN`, never `DISPROVED` |
| `--lean-dir <dir>` | A built checkout of ratsol-lean; defaults to `$RATSOL_LEAN_DIR`, then to the core `ratsol setup` installed |
| `--json` | Print the result, or the results of a project, as JSON instead of a report |
| `--allow-skipped <path>` | *Not released yet.* A file or directory that the verification of a project may skip, from the working directory; give the option once for each. Not with a source file. See [below](#what-was-skipped) |
| `--keep-work-dir` | Keep the working directory (`solc`'s output, the Lean file) and print its path |
| `--max-heartbeats <n>` | The heartbeat limit for the proof; defaults to `verify.max_heartbeats` in `ratsol.toml`, then to 10000000 |

`ratsol verify` exits with 0 if every result is `PROVED` and with 1 otherwise. A usage error exits with 2. On `main`, but not in a release yet, a project also exits with 1 if something was [skipped](#what-was-skipped) without permission.

In a project, the source is named by its path from the project's root and compiled with the project's settings, as described below. Outside one, it is named by its path as given and compiled with the optimizer on and 200 runs, by `solc` 0.8.39 if `--solc` does not give another version. `solc` writes that name into the Yul and the metadata, so the hashes in the report depend on it.

A specification says when each function reverts and what holds after a call that does not. The language is described in [`ratsol-lean`](https://github.com/RatSOL-labs/ratsol-lean#specifications), and [`ratsol-examples`](https://github.com/RatSOL-labs/ratsol-examples/tree/main/spec) has fifteen to start from.

### Foundry projects

```bash
cd my-project
ratsol verify        # every contract that has a specification
```

The project's root is the first directory, from the current one upwards, with a `ratsol.toml` or a `foundry.toml`. `ratsol verify` without a source file verifies every contract `C` that has a specification at `spec/C.spec`, one after another, and ends with a summary:

```text
2 contracts: 1 PROVED, 1 UNSUPPORTED

Not verified, without a specification:
  Free (src/Store.sol)
```

The contracts without a specification do not change the exit code. Foundry's tests and scripts (`.t.sol`, `.s.sol`), abstract contracts, interfaces and libraries are not among them. A specification whose contract no file in `src` declares, or several do, is an `ERROR`. If no contract has a specification, the command exits with 1.

The report also lists what may be missing from it. The lists are on stderr too, for when the report goes to a file, and only there with `--json`. In the releases so far, they do not change the exit code either; on `main`, some do, as [What was skipped](#what-was-skipped) says:

- the specifications that were not verified: every other `.spec` file in the specification directory, in `spec` and in the directories inside them, and those in the rest of the project that start with `spec <Name>`, except in `lib`, `node_modules` and `.git`. Such a contract may be missing from the `[[contract]]` entries of `ratsol.toml`;
- the contracts verified against a specification that is not at the usual place, because their `[[contract]]` entry gives another;
- the directory the contracts are looked for in, if `src` in `ratsol.toml` sets another than Foundry's;
- the contracts of the project that are not verified but have the name of one that is. They may be outside `src`, in a directory that `libs` lists, in a hidden or linked directory, in a test or a script, or in another file than the `source` of a `[[contract]]` entry. Outside `src`, those in `lib`, `node_modules` and `.git` are left out, and so are links out of the project;
- the directories in `src`, or in Foundry's source directory, that were not searched for such contracts, because they are links out of the project or cannot be read.

#### What was skipped

> This section describes `main`. It is not in a release yet.

`ratsol verify` in a project exits with 1, also if every result is `PROVED`, if it skipped one of these: a specification that was not verified, a contract with the name of a verified one, or a directory that was not searched for them. The project's own files decide what is verified, so without this, a project that someone else wrote could hide a contract that breaks its specification. The other two lists, on a specification at another place and on `src`, do not change the exit code. If `src` leads to a copy of a contract, the real one has the same name and is skipped.

To allow what was skipped, name it in the command, with one option for each file or directory:

```bash
ratsol verify --allow-skipped lib --allow-skipped spec/old/Vault.spec
```

- A path is relative to the working directory. The report gives paths from the project's root, so run the command there to copy them.
- A directory allows everything in it, also what is added later, so name the smallest one that does. `lib` does not allow `library`. The whole project, such as `.`, is a usage error.
- `..` is resolved by name, and a link is not followed: a directory does not allow what a link in it leads to elsewhere in the project. The report names such a file by the place where it is, which is the path to allow. What a link leads to outside the project is allowed by the path in the report.
- What is allowed is still listed, and so is a path that allowed nothing. That does not change the exit code.
- Nothing in the project can allow it: there is no such key in `ratsol.toml`.

**In CI**, add the option to the command of the job for what you reviewed. A project with `src = "."` has its libraries in the source directory, and needs `--allow-skipped lib` if one has a contract with the name of a verified one.

The contracts are compiled with the settings of `foundry.toml`, from `[profile.default]` and the profile that `$FOUNDRY_PROFILE` names, so that the Yul that is proved is the Yul `forge build` produces:

| Key | Use |
|---|---|
| `src` | Where the contracts are. Without it, `contracts` if that is there and `src` is not, and `src` otherwise |
| `libs` | Directories `solc` may read imports from. Without it, `lib` and `node_modules`, whichever are there |
| `remappings`, and `remappings.txt` | Passed to `solc`. If `forge` is on `PATH`, `ratsol` asks it (`forge remappings`), which adds the remappings Foundry infers from the libraries |
| `optimizer`, `optimizer_runs` | Passed to `solc`. As in Foundry, the optimizer is off if neither is set |
| `solc_version` or `solc` | Must be `0.8.39`, if set. *Not released yet:* one version from `0.8.20` to `0.8.39`, see [below](#the-version-of-solc) |
| `via_ir` | Must be `true` |
| `evm_version` | Must be `cancun`. *Not released yet:* `shanghai` with `solc` 0.8.20 to 0.8.23 |

Another value of the last three, or no `via_ir` or `evm_version`, makes every result an `ERROR` that names the setting. So does a setting that changes the Yul and that `ratsol` does not follow: `extends`, `optimizer_details`, `revert_strings`, `via_ssa_cfg` or `compilation_restrictions`. Settings that change only the metadata, such as `bytecode_hash`, are not read: with one, the bytecode hashes in the report differ from those of your build. Neither are Foundry's global configuration and its environment variables other than `$FOUNDRY_PROFILE`, except by `forge remappings`.

#### The version of `solc`

> Versions other than 0.8.39 are on `main`. They are not in a release yet.

| `solc_version` | `evm_version` |
|---|---|
| `0.8.24` to `0.8.39` | `cancun` |
| `0.8.20` to `0.8.23` | `shanghai`, since these versions do not know `cancun` |

`ratsol setup` installs the version that the project sets, so run it in the project's directory, and again after you change the version. `ratsol doctor` checks that version there.

If `foundry.toml` sets no version, or there is no project, `ratsol` uses 0.8.39, or the version of the binary that `--solc` or `$RATSOL_SOLC` gives. Without `solc_version`, Foundry chooses a version from the `pragma` of the sources, which can be another one: set it, so that both compile the same code.

On a Mac with Apple silicon, `solc` 0.8.20 to 0.8.23 needs Rosetta, since these versions have binaries for Intel only. An older `solc` has more [known bugs](https://docs.soliditylang.org/en/latest/bugs.html). A result is about the Yul that `solc` writes, so a bug in the step from Yul to bytecode is not found.

Use 0.8.25 or later if you can. With an older version, some contracts that are `PROVED` with a later one are `UNKNOWN`:

- before 0.8.25, one that copies a `string` or `bytes` in memory, such as a function that returns a `string` constant, or `abi.encodePacked` with a `bytes` argument: `solc` writes a loop for the copy, and loops are not supported;
- before 0.8.26, one that calls OpenZeppelin's `Math.mulDiv` or `Math.sqrt`: `solc` writes these functions in a form that the proofs do not cover.

`ratsol.toml` is optional. Its keys, all of them optional but `name`; an unknown key is an error:

```toml
[project]
src = "src"                  # defaults to src in foundry.toml
spec = "spec"                # where the specifications are

[verify]
max_heartbeats = 10000000    # --max-heartbeats wins over it

[[contract]]                 # if there is one, only the listed contracts are verified
name = "Vault"
source = "src/Vault.sol"     # defaults to the file in src that declares the contract
spec = "spec/Vault.spec"     # defaults to <name>.spec where the specifications are
```

With `--json`, the output is one object, in the form of [`schema/project-result.v1.schema.json`](schema/project-result.v1.schema.json): `ok`, which is `true` exactly when the exit code is 0, the number of results with each status, each contract's result as the core wrote it, and the contracts without a specification.

On `main`, but not in a release yet, the form is [`schema/project-result.v2.schema.json`](schema/project-result.v2.schema.json), with `"schemaVersion": 2` and a list `skipped`: the `kind` of each entry, its `path`, the link it was found `through`, if any, whether it is `allowed`, and for a contract its name and the file of the `verified` one. `ok` is `false` if an entry is not allowed. This lists the paths to review:

```bash
ratsol verify --json | jq -r '.skipped[] | select(.allowed | not) | .path'
```

An environment variable that is empty counts as unset.

### Starting a project

> `ratsol init` is on `main`. It is not in a release yet.

```bash
ratsol init                      # the working directory
ratsol init hello --example      # a new directory, with an example in it
```

`ratsol init` sets a directory up as a project, and prints for each file whether it was `created` or `updated`, or `exists` and was left as it is:

```text
updated  foundry.toml    added solc_version = "0.8.39", via_ir = true, evm_version = "cancun", optimizer = true, optimizer_runs = 200
created  ratsol.toml
created  spec/.gitkeep

Contracts in src/ without a specification:
  Counter    ratsol spec new Counter
```

- **`foundry.toml`** is written if there is none, and `src/` with it. Its `src` and `libs` are the directories that Foundry uses without the file; if there is no source directory yet, `src` is the one in `ratsol.toml`. If there is one, only the settings in the output above that are missing from `[profile.default]` are added. `solc` counts as `solc_version`, `evm_version` is the one for the version that is set, and the optimizer is left alone if `optimizer` or `optimizer_runs` is set. Comments and the order stay as they are. With `extends`, nothing is added, since the other file may set it. These settings also change what `forge build` produces: that is the code `ratsol verify` is about.
- **A setting that is there is never changed.** One that `ratsol verify` rejects, such as `via_ir = false`, gives a warning, and the exit code is still 0.
- **`ratsol.toml`** is written with the directories of the contracts and the specifications, if there is none.
- **`spec/`** is created, with a `.gitkeep` so that Git keeps it while it is empty.
- **`--example`** also writes the contract `Owner`, for the version of `solc` that the project sets, and its specification, which `ratsol verify` proves. If `src/Owner.sol` is there with another text, it is left alone and gets no specification. A project in which the example could not be proved is an error: another file declares a contract `Owner`, `spec/Owner.spec` is there with another text but `src/Owner.sol` is not, or `ratsol.toml` lists the contracts to verify without it.

In a directory inside another project, it makes a project of its own and warns about it. It writes only inside the directory, does not run `git init` and installs no libraries.

### Starting a specification

```bash
ratsol spec new Owner        # writes spec/Owner.spec
```

The file is a skeleton: the contract's name and a block for each function a call reaches by selector, inherited functions and public getters included, and for `receive` and `fallback`, each with a `// TODO` in place of its clauses.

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

A parameter whose name a specification cannot use (it has none, or it is a keyword, has a `$` or is a state variable's or an immutable's) is called `arg0`, `arg1`, ... by its position. Several return values get the names they have in Solidity, or `ret0`, `ret1`, ... by position. Return values the specification language cannot describe yet, such as a `string`, are named in a comment.

The contract's source file is the only one in the project's source directory (`src/` outside a project) that declares it; `--source <file>` gives another. The project's settings and `ratsol.toml` apply as they do for `ratsol verify`. It finds `solc` and the Lean core as `ratsol verify` does, without the options: from `$RATSOL_SOLC` and `$RATSOL_LEAN_DIR`, or where `ratsol setup` installed them. It exits with 0 if it wrote the file and with 1 otherwise, and never overwrites a file.

## Results

| Status | Meaning |
|---|---|
| `PROVED` | The Lean kernel accepted the theorem that the contract's Yul meets the specification, with the standard axioms only, and the proof was accepted again without the SMT solver's library, whose native code runs in the process that checks the proof: it has the expected statement and axioms, and `leanchecker` replayed it through the kernel. If the specification has an invariant, the same holds of the theorem that the deployment establishes it |
| `DISPROVED` | The theorem was not proved, and a function has a counterexample: a call that `cvc5` proposed and the Lean core replayed on the semantics and found to break the function's specification. The report shows the call, the ghost variables' values and the storage before it, and any other value a `forall` was tried on, under the function |
| `UNKNOWN` | The theorem was neither proved nor disproved, which says nothing either way. The report lists the goals left open for each function, and its reason says why the SMT solver did not close them. A specification with an invariant is also `UNKNOWN` when every function is proved but not that the deployment establishes the invariant; the report gives that reason. So a constructor that breaks the invariant is `UNKNOWN`, not `DISPROVED`, since no counterexample is looked for there, and so is one with a parameter that is not of a value type, such as a `string` |
| `UNSUPPORTED` | The contract or its Yul is outside the supported subset (the [release notes](CHANGELOG.md#limits) list the limits), reads `msg.data`, has a loop or recursion, or uses what the core does not model: block and transaction data, balances, other accounts' code, calls to other contracts, creating contracts, `selfdestruct`, and `returndatacopy` in inline assembly. A loop or recursion that only the constructor has matters only if the specification has an invariant. So does inline assembly in the constructor that can read bytes sent after the constructor's arguments. `return` and `stop` in that assembly are always refused, since the contract would then have other code than the one proved. The reason names the construct with its file and line, such as `` `block.timestamp` (src/Sale.sol:12) `` |
| `ERROR` | The input cannot be verified as given (a compile error, a specification that does not check, another compiler, …) |

The report lists what the result relies on without proof (the trusted computing base and the assumptions of the model) only for a `PROVED` or a `DISPROVED` result, since nothing else is claimed. The JSON result always has the list. The solver is not on it: a counterexample is replayed before it is reported.

`cvc5` must be the official 1.5.0 binary, checked by its SHA-256 and its `--version`, so that a result can be reproduced. One given with `--cvc5` or `$RATSOL_CVC5`, or installed by `ratsol setup`, that is not is an error; one on `PATH` that is not is left out. When no `cvc5` is used and a function of an `UNKNOWN` result has open goals, `ratsol verify` says why on stderr.

With `--json` and a source file, the output is the Lean core's result, unchanged, in the form of [`schema/verify-result.v1.schema.json`](https://github.com/RatSOL-labs/ratsol-lean/blob/main/schema/verify-result.v1.schema.json) in ratsol-lean. [`schema/README.md`](https://github.com/RatSOL-labs/ratsol-lean/blob/main/schema/README.md) there describes every field. If the CLI gets no result from the core (no `solc`, a `solc` or a `cvc5` that is not the official binary, no usable Lean core, or `ratsol-core` itself failed), it writes an `ERROR` result of its own in the same form. That result has the reason and nothing else: `trusted` is empty, because the list comes from the core.

## How it works

1. Checks that `solc` is the official binary of the version that is used, by its SHA-256 and its `--version`, and that `cvc5`, if there is one, is the official 1.5.0 binary.
2. Compiles the source once with standard JSON: via IR, for the EVM version that goes with the version of `solc`, with the project's optimizer settings and remappings. It asks for the AST, the optimized Yul (`irOptimized`), the storage layout, the selectors, the creation and runtime bytecode, and the metadata. The Yul that is verified and the bytecode whose hashes are reported therefore come from the same run.
3. Runs `lake exe ratsol-core verify` in the ratsol-lean checkout on `solc`'s output and the specification, both unchanged, with `--cvc5` if there is one. If the proof leaves goals open, the core gives each open goal to `cvc5` as an SMT query and replays the call of each model, until the replay confirms one.
4. Prints the core's result.

## What this layer must not do

This layer passes raw inputs to the Lean core and never transforms anything that decides *what is proved*. Parsing Yul, translating specifications, and hashing the specification and Yul all happen in Lean. The one thing it is trusted with is binding the verified Yul to the reported bytecode, which is why both must come from a single `solc` invocation.

## Layout

| Path | Purpose |
|---|---|
| `src/main.rs` | The commands, and `ratsol spec new` |
| `src/verify.rs` | `ratsol verify` |
| `src/project.rs` | A project's root, `ratsol.toml`, and which contracts to verify |
| `src/foundry.rs` | The settings in `foundry.toml`, and the remappings |
| `src/sources.rs` | Finding the contracts the sources declare |
| `src/specs.rs` | Finding the specifications of a project |
| `src/skipped.rs` | What was skipped, and what `--allow-skipped` allows |
| `src/init.rs`, `src/example/` | Setting a directory up for `ratsol init`, and the example it writes, a copy of the one in ratsol-examples |
| `src/files.rs` | Writing files only inside a project, and never over one that is there |
| `src/spec_new.rs` | Writing the skeleton for `ratsol spec new` |
| `src/setup.rs` | `ratsol setup` |
| `src/doctor.rs` | `ratsol doctor` |
| `src/paths.rs` | Where `ratsol setup` installs, and finding programs on `PATH` |
| `src/install.rs` | Downloading a binary and putting it in place |
| `src/lean_core.rs` | The pinned Lean core: fetching it, building it, checking it |
| `solc-versions.json`, `src/releases.rs` | The supported versions of `solc`, each with its EVM version and the SHA-256 of its binaries: a copy of the file in ratsol-lean |
| `src/solc.rs` | `solc`: finding it, downloading it, checking it, compiling with it |
| `src/cvc5.rs` | The pinned `cvc5`: finding it, downloading it, checking it |
| `src/lean.rs` | Running the Lean core from a ratsol-lean checkout |
| `src/result.rs` | The result the core writes (schema version 1), and the results of a project |
| `src/report.rs` | The report for a person |
| `tests/verify.rs` | End-to-end tests of `ratsol verify` on the examples and on `tests/fixtures/` |
| `tests/project.rs` | End-to-end tests of `ratsol verify` on the project in `tests/fixtures/project` |
| `tests/init.rs` | End-to-end tests of `ratsol init` |
| `tests/spec_new.rs` | End-to-end tests of `ratsol spec new` on the examples and on `tests/fixtures/` |

## Testing

```bash
cargo test                  # unit tests
cargo test -- --ignored     # end to end: needs solc 0.8.20, 0.8.24 and 0.8.39 (solc-select install),
                            # a built ratsol-lean, ratsol-examples
                            # and RATSOL_CVC5, the official cvc5 1.5.0 binary
```

The end-to-end tests look for ratsol-lean and ratsol-examples next to this repository, or in `$RATSOL_LEAN_DIR` and `$RATSOL_EXAMPLES_DIR`. They check every JSON result against the schema. The tests of counterexamples use the `cvc5` in `$RATSOL_CVC5`; the others run without `cvc5`, whatever `$RATSOL_CVC5` and `PATH` hold. None of them uses what `ratsol setup` installed.

The installation is tested on clean Linux and macOS runners, by `.github/workflows/installation.yml`: `cargo install`, `ratsol setup`, `ratsol doctor`, `ratsol verify` on the Owner example, which must be `PROVED`, `ratsol spec new`, and `ratsol verify` on the project that `ratsol init --example` writes.

To move to another version of the core, change `COMMIT` in `src/lean_core.rs` to a commit on ratsol-lean's `main`.

## Contributing

Fixes for open issues are welcome, here and in `ratsol-lean`, `ratsol-examples` and `ratsol-web`: see [CONTRIBUTING.md](CONTRIBUTING.md). Report a wrong `PROVED` or a security problem privately, as [SECURITY.md](SECURITY.md) says.

## License

[Apache License 2.0](LICENSE).
