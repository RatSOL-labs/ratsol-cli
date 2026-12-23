//! The report for a person: the result of a verification, in plain text.

use std::fmt::Write;

use crate::result::{FunctionStatus, Status, VerifyResult};

/// What was verified against what, for the report's first line.
pub struct Subject<'a> {
    pub contract: &'a str,
    pub source: &'a str,
    pub spec: &'a str,
}

/// Indents every line of `text` by `n` spaces.
fn indent(text: &str, n: usize) -> String {
    let pad = " ".repeat(n);
    text.lines()
        .map(|l| format!("{pad}{l}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The report on `r`.
pub fn render(subject: &Subject, r: &VerifyResult) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{} ({}) against {}: {}",
        subject.contract,
        subject.source,
        subject.spec,
        r.status.name()
    );
    if let Some(reason) = &r.reason {
        let _ = writeln!(out, "\n{}", reason.trim_end());
    }

    if !r.functions.is_empty() {
        let _ = writeln!(out, "\nFunctions");
        for f in &r.functions {
            let status = match f.status {
                FunctionStatus::Proved => "proved",
                FunctionStatus::Open => "open",
                FunctionStatus::NotTried => "not tried",
            };
            let _ = writeln!(out, "  {status:<9} {}", f.signature);
            for half in &f.open {
                let n = half.goals.len();
                let goals = if n == 1 {
                    "1 goal".to_string()
                } else {
                    format!("{n} goals")
                };
                let _ = writeln!(out, "            {}; {goals} left open:", half.requirement);
                for goal in &half.goals {
                    let _ = writeln!(out, "{}\n", indent(goal, 14));
                }
            }
            if let Some(error) = &f.error {
                let _ = writeln!(out, "            the proof stopped with an error:");
                let _ = writeln!(out, "{}", indent(error, 14));
            }
        }
    }

    if r.theorem.is_some() || r.compiler.is_some() {
        out.push('\n');
    }
    if let Some(t) = &r.theorem {
        let _ = writeln!(out, "Theorem   {}: {}", t.name, t.statement);
        let axioms = if t.axioms.is_empty() {
            "none".to_string()
        } else {
            t.axioms.join(", ")
        };
        let _ = writeln!(out, "Axioms    {axioms}");
    }
    if let Some(c) = &r.compiler {
        let ir = if c.via_ir {
            "via IR"
        } else {
            "legacy pipeline"
        };
        let optimizer = if c.optimizer.enabled {
            format!("optimizer on ({} runs)", c.optimizer.runs)
        } else {
            "optimizer off".to_string()
        };
        let _ = writeln!(
            out,
            "Compiler  solc {}, {ir}, {optimizer}, EVM version {}",
            c.version, c.evm_version
        );
    }

    let h = &r.hashes;
    let hashes = [
        (
            "specification",
            "sha256",
            h.specification.as_ref().map(|x| &x.sha256),
        ),
        (
            "Yul (irOptimized)",
            "sha256",
            h.yul.as_ref().map(|x| &x.sha256),
        ),
        (
            "creation bytecode",
            "keccak256",
            h.creation_bytecode.as_ref().map(|x| &x.keccak256),
        ),
        (
            "runtime bytecode",
            "keccak256",
            h.runtime_bytecode.as_ref().map(|x| &x.keccak256),
        ),
    ];
    if hashes.iter().any(|(_, _, v)| v.is_some()) {
        let _ = writeln!(out, "\nHashes");
        for (what, alg, value) in hashes {
            if let Some(value) = value {
                let _ = writeln!(out, "  {what:<18} {alg:<9} {value}");
            }
        }
    }

    // what the result relies on matters only for a proof; the JSON keeps the list for every status
    if r.status == Status::Proved && !r.trusted.is_empty() {
        let _ = writeln!(out, "\nThis result relies on, without proof:");
        for t in &r.trusted {
            let _ = writeln!(out, "  - {t}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> VerifyResult {
        let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        VerifyResult::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    const OWNER: Subject = Subject {
        contract: "Owner",
        source: "src/Owner.sol",
        spec: "spec/Owner.spec",
    };

    #[test]
    fn reports_a_proof() {
        let text = render(&OWNER, &fixture("owner-proved.json"));
        assert!(text.starts_with("Owner (src/Owner.sol) against spec/Owner.spec: PROVED\n\n"));
        assert!(text.contains("  proved    setOwner(address)\n  proved    owner()\n"));
        assert!(text.contains("Axioms    propext, Classical.choice, Quot.sound\n"));
        assert!(text.contains(
            "Compiler  solc 0.8.39+commit.ce47f2c8, via IR, optimizer on (200 runs), EVM version cancun\n"
        ));
        assert!(text.contains(
            "  runtime bytecode   keccak256 d8044d60cd2f04ca28d89a996cb4cc8ccef920ec1129516a3e595c3f07c299c1\n"
        ));
        assert!(text.contains("This result relies on, without proof:\n  - The specification"));
    }

    #[test]
    fn reports_the_open_goals() {
        let text = render(&OWNER, &fixture("owner-buggy-unknown.json"));
        assert!(text.contains(": UNKNOWN\n\n1 of 2 functions not proved: setOwner(address)\n"));
        assert!(text.contains(
            "  open      setOwner(address)\n            when reverts_if holds, the call must revert; \
             1 goal left open:\n              σ : EvmYul.Storage\n"
        ));
        assert!(text.contains("              ⊢ False\n"));
        assert!(text.contains("  proved    owner()\n"));
        assert!(text.contains("sorryAx"));
        assert!(!text.contains("relies on"), "{text}");
    }

    #[test]
    fn separates_the_compiler_from_the_reason() {
        let text = render(&OWNER, &fixture("owner-buggy-error.json"));
        assert!(
            text.contains("'OwnerBuggy'\n\nCompiler  solc 0.8.39"),
            "{text}"
        );
        // the core's ERROR has the trusted list, which the report leaves out
        assert!(text.contains(": ERROR\n"));
        assert!(!text.contains("relies on"), "{text}");
    }

    #[test]
    fn reports_an_error_without_empty_sections() {
        let text = render(&OWNER, &VerifyResult::error("no solc found"));
        assert_eq!(
            text,
            "Owner (src/Owner.sol) against spec/Owner.spec: ERROR\n\nno solc found\n"
        );
    }
}
