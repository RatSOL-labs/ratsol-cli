# Security

## What to report privately

- **A wrong `PROVED`**: RatSOL proves a contract that breaks its specification. People may rely on that result, so it is treated as a security problem.
- **Harm to the person who runs `ratsol`**, for example a project that makes it write or run something it should not.
- **The installation**, for example a download that is not checked.
- **The website** [ratsol.dev](https://ratsol.dev).

Report any of these [with this form](https://github.com/RatSOL-labs/ratsol-cli/security/advisories/new). It covers every repository of RatSOL. Only you and the maintainer can read it. Please do not open an issue or a pull request about it, and do not share the details until a fix is released.

A wrong `DISPROVED`, an `UNKNOWN`, an `ERROR` or an `UNSUPPORTED` you did not expect is not a security problem: [open an issue](https://github.com/RatSOL-labs/ratsol-cli/issues/new/choose).

A bug in a contract that you verified is not a problem of RatSOL, unless RatSOL proved that the contract does not have it.

## What to include

- What `ratsol --version` prints, and your system.
- For a wrong `PROVED`: the contract, the specification, the whole report, and a call that breaks the specification. The smaller the contract, the sooner the cause is found.
- For anything else: the steps to see the problem, and what someone could do with it.

## What happens then

The maintainer checks the report, writes the fix and releases it. You may be invited to work on it in private. There is no promised time, but these reports come before all other work. The release notes name you, unless you ask them not to. There is no reward in money or tokens.

## Supported versions

Only the [latest release](https://github.com/RatSOL-labs/ratsol-cli/releases/latest) gets fixes.
