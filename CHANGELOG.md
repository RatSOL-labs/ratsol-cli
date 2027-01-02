# Changelog

What each release of `ratsol` has. A release includes one exact commit of the Lean core, [`ratsol-lean`](https://github.com/RatSOL-labs/ratsol-lean), which `ratsol setup` installs, so these notes cover both.

Versions are `MAJOR.MINOR.PATCH`. While the major version is 0, `ratsol` is a beta:

- a patch release, such as 0.1.1, only fixes: what worked before works the same way;
- a minor release, such as 0.2.0, adds features, and may need changes to specifications, commands or programs that read the JSON output. Its notes say which.

## Unreleased

**`ratsol verify` in a project can now fail where it passed.** It exits with 1, also if every result is `PROVED`, if it skipped one of these without your permission:

- a specification that no contract was verified against;
- a contract that has the name of a verified one;
- a directory that it did not search for them, because it is outside the project or cannot be read.

Since 0.2.2 these were only listed after the results, so a CI job passed although the project's own `ratsol.toml` or `foundry.toml` had left a contract out.

To adapt a CI job, run `ratsol verify` once and read the lists after the results. For each entry, either have it verified, such as with a `[[contract]]` entry, or allow it in the command, with one option for each file or directory:

```bash
ratsol verify --allow-skipped lib --allow-skipped spec/old/Vault.spec
```

A project with `src = "."` and libraries inside it needs `--allow-skipped lib` if a library has a contract with the name of a verified one. `ratsol verify` with a source file does not change.

### Fixed

- A project whose contracts are in `contracts/`, without a `src/` and without `src` in `foundry.toml`, is read as Foundry reads it. `ratsol` looked in `src/` and found no contract. Without `libs`, the libraries are in `node_modules/` too if that is there, as for Foundry.
- **A misleading `PROVED` for memory that no gas pays for.** On chain, memory costs more the further out it is, so a call that uses an address such as `shl(200, 1)` always runs out of gas, whatever its gas limit. The core does not model gas and went on: a function with `log0(shl(200, 1), 1)` in inline assembly was `PROVED` to revert only if it is sent ether, and `DISPROVED` for a specification that says it always reverts. A contract is now `UNSUPPORTED` if its code or its constructor is known to use memory after the first 2^30 bytes (1 GiB), with a builtin in inline assembly or with an allocation such as `new bytes(2 ** 40)`. The address may come from a constant, arithmetic, a function or one of two branches. The reason names the place. An access of 0 bytes costs nothing and is not refused. An address or a length that depends on a parameter, storage or memory is not recognized, so `PROVED` still says nothing about running out of gas there. If you have a result for a contract with inline assembly that computes memory addresses, verify it again.

### Added

- **`solc` 0.8.20 to 0.8.39.** A project can set any of these versions in `foundry.toml`, where only 0.8.39 was accepted. Set `evm_version` to `cancun`, or to `shanghai` for 0.8.20 to 0.8.23, which do not know `cancun`. Another version of either is an `ERROR` that names the setting. `ratsol setup` installs the version of the project it runs in, and `ratsol doctor` checks it, so run `ratsol setup` in the project before the first `ratsol verify`. A binary given with `--solc` or `$RATSOL_SOLC` must be the official one of the project's version, or of any supported version if the project sets none. Use 0.8.25 or later if you can: before it, a contract that copies a `string` or `bytes` in memory, such as one that returns a `string` constant, is `UNKNOWN`, and before 0.8.26 so is one that calls OpenZeppelin's `Math.mulDiv` or `Math.sqrt`.
- **`ratsol init [<dir>] [--example]`** sets a directory up as a project. It writes `foundry.toml`, or adds the compiler settings that `ratsol verify` needs and that are missing from it, writes `ratsol.toml` and `spec/`, and lists the contracts without a specification with the command that starts one. It never overwrites a file or changes a setting that is there: one that `ratsol verify` rejects gives a warning. With `--example`, it also writes a contract and its specification, ready for `ratsol verify`.
- **The zero address in specifications.** `address(0)` can be compared with another address, as in `reverts_if to == address(0);`, be an argument of `emits`, as in `emits Transfer(address(0), to, amount);`, and be a key of a mapping, as in `balanceOf[address(0)]` and `allowance[address(0)][spender]`. Until now, no specification could describe a function that checks for the zero address. Other addresses still have no literal, and `to == 0` is still an error.
- `ratsol verify --allow-skipped <path>`, for a file or a directory, from the working directory. Allowed entries stay in the report and the JSON. Only the command line can allow them: `ratsol.toml` has no such setting, since whoever wrote the project decides what it says. A symbolic link in an allowed directory does not allow what it leads to elsewhere in the project, and the whole project cannot be allowed at once.

### Changed

- The JSON output for a project has `"schemaVersion": 2`, in the form of `schema/project-result.v2.schema.json`. It has a new list, `skipped`, with what was skipped and whether it is allowed, and `ok` is `false` if one of the entries is not. Programs that check for version 1 must accept 2. The results inside it, and the output for one source file, are still version 1.
- A specification or a contract that is found through a linked directory of the project is listed at the place where it is, with the link after it.

## 0.2.3

Fixes from the security review of 0.2.0: `ratsol` relies less on the library of the SMT solver cvc5, which Lean loads to find proofs, and a wrong result for contracts with inline assembly is fixed. No feature is added.

**Verify again what you verified with an earlier version** if the contract has inline assembly. This matters most if someone you do not trust wrote the contract: the earlier versions, 0.2.2 included, could report `PROVED` for a contract that breaks its specification.

To upgrade, run `cargo install` with the tag of this release, then `ratsol setup`. Specifications, commands, `ratsol.toml` files, exit codes and the form of the JSON output are the same. Some contracts with inline assembly can now be `UNSUPPORTED`.

### Fixed

- `ratsol setup` stops if the cvc5 library that the core loads is not the expected one. The build downloads it from GitHub, where the owner of a release can replace its files, and it was not checked. The SHA-256 of each archive is now part of the build. The earlier versions do not check it, also when they are installed anew. There is no sign that an archive was changed.
- A result is `PROVED` only if the finished proof passes a second check without that library, whose native code runs inside the process that checks the proof. The proof must be of the expected statements and depend only on the three standard axioms. Until now, the second check only replayed the proof through the kernel, and took the statement and the axioms from the first process. It takes a few seconds more for each proved contract.
- A contract with inline assembly could be `PROVED` although its code read calldata outside a function's arguments, or an argument as another type: the check for this followed the arguments of a call in the opposite order to the EVM. Such a contract is now `UNSUPPORTED`. Contracts without inline assembly are not affected.

## 0.2.2

Fixes that make `ratsol` safer to run on a project that someone else wrote, and that make every installation of one version the same. No feature is added.

**Upgrade before you run `ratsol spec new` in a project you do not trust.** Until 0.2.1, the project's `ratsol.toml` could make it create a file outside the project. If you verified such a project, run `ratsol verify` again and read the lists after the results: they name what the project's settings left out.

To upgrade, run `cargo install` with the tag of this release, then `ratsol setup`. Commands, `ratsol.toml` files, exit codes and the form of the JSON output are the same, except that `ratsol spec new` refuses a path outside the project or without `.spec`, and that a contract name that `ratsol` did not see twice before can now be an `ERROR`.

### Fixed

- `ratsol spec new` writes only inside the project, and only a file that ends in `.spec`. The `spec` paths of `ratsol.toml` could make it create a file with another name or in another directory, also through a symbolic link. It now stops with an error before it creates anything. `ratsol verify` still reads a specification outside the project; to start one there, write the file yourself.
- `ratsol verify` in a project names every specification that it did not verify. With a `[[contract]]` entry in `ratsol.toml`, only the listed contracts are verified, and one that was left out appeared nowhere, although it had a specification. Specifications in a directory inside `spec`, and those elsewhere in the project when `ratsol.toml` names another directory, are listed too. So is each contract whose entry gives a specification at another place than the usual one. The lists are in the report and on stderr; with `--json`, only on stderr. The exit code and the JSON do not change.
- `ratsol verify` in a project finds a contract that follows a `//` comment ended by a carriage return, where `solc` ends the comment too. Such a contract was not seen, so another one with its name was verified in its place. Now that is the error for a name that several files declare.
- `ratsol verify` in a project names every other contract of the project that has the name of a verified one, except those of dependencies in `lib` and `node_modules`. A contract was passed over without a word outside `src`, in a directory that `libs` lists, in a hidden or linked directory, and in a `.t.sol` or `.s.sol` file, and so was one that is not the `source` of its `[[contract]]` entry. Linked directories outside the project are not searched, but those in `src` are named. The lists are in the report and on stderr; with `--json`, only on stderr. The exit code and the JSON do not change.
- `ratsol verify` in a project says so when `src` in `ratsol.toml` is another directory than the one Foundry takes the contracts from, and names both. The contracts that people deploy could be outside the directory that was looked in. This changes neither the exit code nor the JSON.
- The report escapes control and invisible characters in the names of contracts and in the paths of sources and specifications, which could hide or imitate parts of it on a terminal.
- `ratsol setup` always builds the core with the same C code for keccak256 and SHA-256. The code is now part of the fork of EVMYulLean that the core uses, at `ratsol-v0.8`, and was read before it was added. The build of 0.1.0, 0.2.0 and 0.2.1 downloads it from two other repositories at their latest commit, so two installations of the same version can have different code, and a new installation of these versions still does this. Nothing harmful was found in either repository, and results do not change: the code added is the latest of both as of 2026-12-31.

## 0.2.1

Fixes for wrong results that a security review of 0.2.0 found. No feature is added.

**Verify again what you verified with 0.1.0 or 0.2.0** if the contract has inline assembly, or if its specification reads a `private` variable of a base contract. This matters most if someone you do not trust wrote the contract: 0.2.0 could report `PROVED` for a contract that breaks its specification.

To upgrade, run `cargo install` with the tag of this release, then `ratsol setup`. Commands, `ratsol.toml` files and the form of the JSON output are the same. Some contracts that were `PROVED` are now `UNSUPPORTED`, since the proof did not cover all that they can do. A specification that names a parameter or a constant in one of the ways below is now an `ERROR`.

### Fixed

- **A wrong `PROVED`.** Inline assembly could make a contract read calldata after a function's arguments, or an argument that is not a value of its type. The proof did not cover such calls, so a function that was proved to always revert could succeed for a caller who sent more bytes. These contracts are now `UNSUPPORTED`:
  - inline assembly sets a calldata variable, such as `a.offset := 4`, `a.length := 1` or `s := 4`;
  - the contract has inline assembly, and uses a function with a calldata parameter or return value as a function pointer;
  - the contract has inline assembly, and the compiled code of a function reads calldata after its arguments, or at a position that `ratsol` cannot tell.

  The reason names the variable or the function, with its file and line. As for `msg.data`, code in a base contract, a library or a free function counts, even if the contract does not call it. If you have a result for a contract with inline assembly, verify it again.
- **A wrong `PROVED` for an invariant.** Whoever deploys a contract can send more bytes after the constructor's arguments. The deployed code is the same, but inline assembly in the constructor could read these bytes and break the invariant, and the proof did not cover such a deployment. If the specification has an invariant, these contracts are now `UNSUPPORTED`:
  - the constructor can run inline assembly with `codesize` or `codecopy`;
  - the constructor has parameters, and can run any inline assembly: the compiled code copies the added bytes to memory.

  This includes assembly in modifiers, base contracts, initial values, libraries and functions that the constructor uses. Assembly that only other functions run is not affected. The reason names the assembly, with its file and line. If you have a result for a contract with an invariant and inline assembly in its constructor, verify it again.
- **A wrong `PROVED` for a contract that deploys other code.** `return` in inline assembly in a constructor deploys the bytes it returns, in place of the code that was proved, and `stop` deploys no code. This gave a wrong result with or without an invariant. A contract is now `UNSUPPORTED` if its constructor can run one of them, also in a modifier, a base contract, an initial value, a library or a function that the constructor uses, even if calls use that function too. The same holds if the contract has inline assembly and its compiled constructor does not end by returning the contract's code. `return` and `stop` in functions that the constructor does not use are not affected. For this fix and the one above, a function counts as used if the constructor uses a function of the contract with the same name, such as an overload. If you have a result for a contract with inline assembly in its constructor, verify it again.
- **A misleading `PROVED` for a constant's name.** A specification can read a `private` variable of a base contract. If the contract had a constant with the same name, such as `cap`, then `reverts_if n > cap` was about the variable, without a warning. This is now an `ERROR` that names both declarations. It covers constants of the contract, of its base contracts and of their files, also if imported under another name. For a member `x.y` of a struct, it also covers a library, contract, enum, imported file or other variable `x`. Rename one of the two or, if you mean the constant, write its value. A variable of the contract itself is not affected. If you have a result for a contract with such a name, verify it again.
- **Swapped parameter names.** For `move(address from, address to)`, a specification could write `function move(address to, address from)`, and its clauses were about the wrong parameters. The same went for `function deposit(uint256 shares)`, for a contract with `deposit(uint256 assets) returns (uint256 shares)`. A parameter or return value with the name that another one of the function has in the contract is now an `ERROR`. Names that the contract does not use there are allowed, as before.
- **A wrong `DISPROVED` for `returndatacopy`.** On chain, `returndatacopy` in inline assembly reverts if it reads past the end of the return data. Calls to other contracts are not supported, so there is no return data, and `returndatacopy(0, 0, 1)` always reverts. The core copied zeros and went on, so a contract that always reverts was `DISPROVED` for a specification that says so. A contract that uses `returndatacopy` is now `UNSUPPORTED`, also if only its constructor does, or a modifier, base contract, library or free function that it runs. This includes `returndatacopy(0, 0, returndatasize())`, which copies nothing and does not revert. The reason names the place.

### Changed

- The list of what a result relies on without proof says for every contract that the constructor returns the code that was proved. Before, only a specification with an invariant had this line. The form of the JSON output is the same.

## 0.2.0

A larger part of Solidity: inheritance, structs, `immutable` variables, `receive` and `fallback`, several return values and `address(this)`. A specification can now also say which events a call emits.

To upgrade, run `cargo install` with the tag of this release, then `ratsol setup`, which installs the core of this version next to the old one. Specifications, commands and `ratsol.toml` files written for 0.1.0 work without changes. The JSON output has new fields, listed below: a program that checks it against its own copy of the schema needs the new one, since the schema allows no unknown field.

### Added

- **Inheritance.** A contract may inherit from others and implement interfaces, with `virtual`, `override` and `super`. Its specification names the inherited state variables and specifies the inherited public functions as if they were the contract's own. If two state variables have the same name, a specification cannot use it.
- **Several return values.** `returns (uint256 amountOut, bool capped)` names them, and `ensures` reads them by these names. A single return value is `result`, as before.
- **`receive` and `fallback`.** A specification has a block for each, `receive() { ... }` and `fallback() { ... }`, and a contract that has one of them needs its block. A `fallback` that takes the calldata as a parameter is still `UNSUPPORTED`.
- `ratsol spec new` writes all of these into the skeleton.
- **`immutable` variables**, of any supported type. A specification names one like a state variable. A function's proof holds for all their values, so say what the constructor sets in an `invariant`, such as `price != 0`; the proof of the deployment checks it.
- **`address(this)`**, in contracts and in specifications. With `invariant __self == address(this)`, a check such as `require(address(this) == __self)` can be proved not to stop a direct call.
- **Events in specifications.** `emits Transfer(msg.sender, to, value);` lists an event of a call that does not revert, and `emits FeePaid(msg.sender, fee) if fee != 0;` one that is emitted only under a condition. The list is exact: a missing event, a wrong argument, another order or one event too many is `DISPROVED`, with a counterexample. A function without an `emits` clause says nothing about its events, so specifications written for 0.1.0 mean the same.
- **Structs**, in state variables, in mappings from `address`, and as parameters and return values. A specification reads them by their members: `limits.maxDebt`, `positions[msg.sender].debt`, `result.debt`. An array or a `string` inside a struct is still `UNSUPPORTED`, and a specification cannot read a struct in a nested mapping, or a mapping inside a struct that is itself in a mapping.
- In the JSON output, a storage word in a struct of several slots has the new field `offset` if it is not in the struct's first slot. `offset` is how many slots after the first one it is. The report for a person says it too.
- In the JSON output, a counterexample has `calldata`: the calldata of a call that runs `receive` or `fallback`, and `null` for a function. The report for a person shows it too.
- A counterexample shows the values of the immutables, and the contract's address if it matters. In the JSON output these are the new fields `immutables` and `address`, present only for such contracts.

### Fixed

- A function that reverts with a custom error that has one argument, such as `revert NotOwner(msg.sender)`, can now be `PROVED`. Its proof stopped with an error before, and the result was `UNKNOWN`.
- A contract that chooses between two values by a `bool` it stores, such as `if (flag) tag = x; else tag = y;`, can now be `PROVED`. It could be `UNKNOWN` although it met its specification.
- The proof of an invariant such as `b == a * 2`, over two variables packed in one slot, now finishes. It ran without end before.

### Limits

These are still `UNSUPPORTED`. The reason names the construct, with its file and line.

- Calls to other contracts, sending ether, `delegatecall`, creating contracts and `selfdestruct`. State variables and parameters of a contract type too.
- Loops and recursion.
- State variables and parameters that are arrays, `string`, `bytes`, enums or user-defined types, and structs with an array or a `string` inside.
- `transient` variables.
- `block`, `tx`, `gasleft()`, balances, the code of other accounts and `msg.data`, and a `fallback` that takes the calldata as a parameter.
- `sha256` and `ecrecover`.

A specification still cannot say:

- what data a revert has, or which events the constructor emits;
- what a function returns if it returns a `string` or an array;
- what a mapping holds, unless it goes from `address` to `uint256` or to a struct, or from `address` to a mapping from `address` to `uint256`;
- a constant's name: write its value.

The other limits of 0.1.0 still hold, except the one on two variables packed in one slot, which is fixed: `solc` 0.8.39 via IR for `cancun`, correct contracts that can be `UNKNOWN`, and no counterexample for a constructor.

Proofs of larger contracts need more memory than those of 0.1.0's examples. On a laptop, ERC20 took about 7 minutes and 4.8 GB, and Sale, with four immutables and three invariants, about 3.5 minutes and 8.4 GB. A machine with 8 GB of memory is not enough for a contract like Sale.

## 0.1.0

The first public beta. `ratsol verify` takes a Solidity contract and a specification of what each of its functions must do, and either proves in Lean that the contract meets it, for every caller, argument, value and storage, or looks for a call that breaks it.

### What it does

- **`ratsol verify`** verifies one contract, or every contract of a Foundry project that has a specification, with the project's compiler settings. The result is `PROVED`, `DISPROVED` with a counterexample, `UNKNOWN`, `UNSUPPORTED` or `ERROR`; the [README](README.md#results) says what each one means. `--json` prints it for other programs.
- **`ratsol spec new`** writes the skeleton of a specification for a contract.
- **`ratsol setup`** and **`ratsol doctor`** install and check the Lean core, `solc` and `cvc5`.

It runs on macOS (Apple silicon and Intel) and Linux x86-64.

### Supported Solidity

- State variables of type `uintN`, `intN`, `bytesN`, `address` and `bool`, packed ones too, mappings, nested ones too, and `constant`.
- Functions with parameters of these value types, public getters, overloading, modifiers, internal functions, free functions, and libraries with `internal` functions.
- `if`/`else`, `c ? a : b`, early `return`, `require`, `assert`, `revert` and custom errors.
- Checked and `unchecked` arithmetic, bit operations, and conversions between the types.
- Events.
- Structs and arrays in memory, `abi.encode`, `abi.decode` and `keccak256`.
- Inline assembly, as long as it uses nothing from the list of what is not supported.
- Constructors. They are verified only if the specification has an invariant.

### Specifications

For each function, when a call reverts (`reverts_if`) and what holds after one that does not (`ensures`), with integer arithmetic that does not wrap, `old`, `result` and `forall`. For the contract, invariants that the deployment establishes and every call keeps, sums over a mapping, and ghost variables. The language is described in the [README of ratsol-lean](https://github.com/RatSOL-labs/ratsol-lean#specifications).

### Limits

These are `UNSUPPORTED`. The reason names the construct, with its file and line.

- Inheritance, interfaces that a contract implements, and state variables or parameters of a contract type. So contracts built on OpenZeppelin's base contracts are not supported yet.
- Calls to other contracts, sending ether, `delegatecall`, creating contracts and `selfdestruct`.
- Loops and recursion.
- State variables and parameters that are structs, arrays, `string`, `bytes`, enums or user-defined types.
- `immutable` and `transient` variables.
- `block`, `tx`, `gasleft()`, balances, `address(this)`, the code of other accounts and `msg.data`.
- `receive` and `fallback`.
- `sha256` and `ecrecover`.

A specification cannot say:

- which events a call emits, or what data a revert has;
- what a function returns if it returns several values, a `string` or an array;
- what a mapping holds, unless it goes from `address` to `uint256`, or from `address` to such a mapping;
- a constant's name: write its value.

Other limits:

- The compiler must be `solc` 0.8.39, via IR, for the EVM version `cancun`.
- A correct contract can be `UNKNOWN`, for example one that returns an array, or one that raises a large number to a power.
- No counterexample is looked for in a constructor, so one that breaks the invariant is `UNKNOWN`, not `DISPROVED`.
- Some proofs do not finish, such as those for an invariant `b == a * 2` over two variables packed in one slot. Interrupt the command if this happens.
- Proofs take time and memory. The Owner example takes less than a minute; ERC20 took about 6 minutes and 4.6 GB on a laptop.

### What a proof relies on

A `PROVED` is a theorem about the Yul code that `solc` produces. That `solc` turns this Yul into the right bytecode is trusted, not proved, and gas is not modelled. Every report lists what its result relies on, and [`TRUSTED-BASE.md`](https://github.com/RatSOL-labs/ratsol-lean/blob/main/docs/TRUSTED-BASE.md) explains it.

A proof is only as good as its specification: it says nothing about what the specification leaves out. `ratsol` does not replace an audit.

### What may change before 1.0

- **The specification language:** clauses will be added, and the meaning of existing ones may be corrected.
- **The commands**, their options, and the keys of `ratsol.toml`.
- **The JSON output.** It has a schema with a version number.
- **Verdicts.** A contract that is `UNSUPPORTED` or `UNKNOWN` today may be proved by a later release.

### Reporting a problem

Open an [issue](https://github.com/RatSOL-labs/ratsol-cli/issues/new/choose). A wrong result comes before everything else. Report a `PROVED` for a contract that breaks its specification, or a security problem, [privately](SECURITY.md) instead.
