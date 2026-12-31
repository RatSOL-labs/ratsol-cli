# Contributing to RatSOL

Thank you for helping. Contributions to RatSOL fix problems: you pick an open issue and send a pull request that resolves it. New features are planned and written by the maintainer.

This guide covers this repository and three others. Each of those adds how to build and test it: [`ratsol-lean`](https://github.com/RatSOL-labs/ratsol-lean/blob/main/CONTRIBUTING.md), [`ratsol-examples`](https://github.com/RatSOL-labs/ratsol-examples/blob/main/CONTRIBUTING.md) and [`ratsol-web`](https://github.com/RatSOL-labs/ratsol-web/blob/main/CONTRIBUTING.md). The maintainer makes the changes to [`EVMYulLean`](https://github.com/RatSOL-labs/EVMYulLean), RatSOL's fork of the EVM semantics: open an issue if you find a problem in it.

## Reporting a problem

All issues are [in this repository](https://github.com/RatSOL-labs/ratsol-cli/issues/new/choose), whichever part of RatSOL they are about. Search the open ones first.

**Do not open an issue for a wrong `PROVED` or a security problem.** Report it privately, as [SECURITY.md](SECURITY.md) says.

Requests for features and for more of Solidity are welcome as issues. They are answered, noted for planning, and closed, so an open issue is always one that you can work on. So are reports of something that is already planned.

## Taking an issue

1. Pick any open issue that nobody has taken.
2. Say in a comment that you are working on it. You need no permission or assignment.
3. If you have no pull request after 14 days, give a sign that you are still on it. Without one, someone else may take the issue.

If the right fix is not clear, describe your plan in the issue before you write much code.

## What a pull request needs

- **An issue.** Write `Fixes #12`, or `Fixes RatSOL-labs/ratsol-cli#12` in another repository.
- **A test** that fails without the fix and passes with it. The website has no tests: describe what you checked instead.
- **One fix.** Leave out refactoring, reformatting and anything else the issue does not need.
- **No new feature.** Propose it in an issue instead.
- **English**, in the code, the commit messages and the description.

Corrections of spelling, broken links and wrong statements in the documentation need no issue and no test.

A pull request that does not meet these points may be closed without a review. You are welcome to open it again when it does.

### Fixes that can change a result

Some fixes can change whether a contract is `PROVED` or `DISPROVED`. Most are in `ratsol-lean`; in this repository, they are those in how `ratsol` picks and compiles a contract. A mistake there can make RatSOL claim something false, so these pull requests also need:

- the smallest contract and specification that show the problem, with the result before and after;
- a contract that breaks its specification in the same area, and is still not `PROVED`;
- a list of the variants you tried in order to break your own fix, and what each one gave.

If a case cannot be proved soundly, `UNSUPPORTED` with a clear reason is a good fix. The maintainer runs the full test before such a change is merged, which takes hours.

If you find that a contract can be `PROVED` although it breaks its specification, stop and [report it privately](SECURITY.md), also when you find it while working on an issue.

### Using AI

You may use AI tools. You answer for the result: understand every line, run the tests yourself, and say in the pull request which tool you used and for what. Pull requests that were clearly not checked by a person are closed.

## Review

The maintainer reviews and merges every pull request. There is no promised time, and changes to `ratsol-lean` take longer. CI on a first contribution starts after the maintainer approves it.

Pull requests go to `main`. A merged fix reaches users with the next release, and the [release notes](CHANGELOG.md) name you, unless you ask them not to.

## Building and testing this repository

You need stable Rust. These run without Lean, `solc` or `cvc5`, and must pass:

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

The end-to-end tests need more, and take most of an hour. [Testing](README.md#testing) says what. Run the ones your change touches, for example:

```bash
cargo test --test project -- --ignored
```

If you could not run them, say so in the pull request. Add a line to the "Unreleased" section at the top of [CHANGELOG.md](CHANGELOG.md), above the latest release, if users will notice the change; create the section if it is not there.

`ratsol` passes its inputs to the Lean core unchanged. [What this layer must not do](README.md#what-this-layer-must-not-do) explains the limit, and a fix must keep to it.

## License

RatSOL is under the [Apache License 2.0](LICENSE). By sending a contribution you agree that it is under the same license, as its section 5 says. There is no other agreement to sign. Contributions are not paid.
