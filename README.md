# ratsol-cli

The command-line interface of Ratsol, written in Rust.

Ratsol aims to give Solidity smart contracts, including contracts written by AI, a machine-checked proof that they meet their specification. The proofs are built and checked by the Lean core in [`ratsol-lean`](https://github.com/RatSOL-labs/ratsol-lean); this repository is the thin layer around it.

> **Status:** early design. Nothing here is functional yet.

## Responsibilities

- The `ratsol verify` command.
- Invoking a pinned `solc` once (via-IR, standard JSON) to obtain the Yul IR, AST, storage layout, function selectors, and bytecode together.
- Invoking the Lean core and SMT solvers.
- Human-readable reports and JSON output for AI agents.
- Foundry integration (planned for a later phase).

## What this layer must not do

This layer passes raw inputs to the Lean core and never transforms anything that decides *what is proved*. Parsing Yul, translating specifications, and hashing the specification and Yul all happen in Lean. The one thing it is trusted with is binding the verified Yul to the reported bytecode, which is why both must come from a single `solc` invocation.

The data contract with the Lean core is defined in [`ratsol-lean/schema`](https://github.com/RatSOL-labs/ratsol-lean).

## Layout

| Path | Purpose |
|---|---|
| `src/` | CLI source |
| `tests/` | Integration tests |
