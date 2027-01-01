//! The report for a person: the result of a verification, in plain text.

use std::fmt::Write;

use crate::result::{
    Counterexample, OpenPart, ProofStatus, Status, StorageWord, Theorem, VerifyResult,
};

/// What was verified against what, for the report's first line.
pub struct Subject<'a> {
    pub contract: &'a str,
    pub source: &'a str,
    pub spec: &'a str,
}

/// How many results there are, and how many with each status: `2 contracts: 1 PROVED, 1 UNKNOWN`.
pub fn count(statuses: &[Status]) -> String {
    let n = statuses.len();
    let each: Vec<_> = Status::ALL
        .into_iter()
        .map(|s| (statuses.iter().filter(|t| **t == s).count(), s.name()))
        .filter(|(n, _)| *n > 0)
        .map(|(n, name)| format!("{n} {name}"))
        .collect();
    let contracts = if n == 1 { "contract" } else { "contracts" };
    format!("{n} {contracts}: {}", each.join(", "))
}

/// Whether `c` can change how a terminal shows the text around it: a control character, a line
/// separator, or a character that is invisible or sets the direction of the text.
fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

/// `text`, which the project chose, such as a path, on one line and with what a terminal would not
/// show as itself escaped.
pub fn visible(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if is_hidden(c) {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

/// What a person must know besides the results: a title, and what it is about.
pub struct Note {
    pub title: String,
    pub items: Vec<String>,
}

/// The notes that have items, each after an empty line.
pub fn render_notes(notes: &[Note]) -> String {
    let mut out = String::new();
    for note in notes.iter().filter(|n| !n.items.is_empty()) {
        let _ = writeln!(out, "\n{}:", note.title);
        for item in &note.items {
            let _ = writeln!(out, "  {}", visible(item));
        }
    }
    out
}

/// The report on the specification `spec`, whose contract was not found for the reason `why`.
pub fn render_without_contract(spec: &str, why: &str) -> String {
    format!(
        "{}: {}\n\n{}\n",
        visible(spec),
        Status::Error.name(),
        visible(why)
    )
}

/// Indents every line of `text` by `n` spaces.
fn indent(text: &str, n: usize) -> String {
    let pad = " ".repeat(n);
    text.lines()
        .map(|l| format!("{pad}{l}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The lines of a counterexample, under its function.
fn counterexample(out: &mut String, cx: &Counterexample) {
    let _ = writeln!(out, "            counterexample: {}", cx.violation);
    let _ = writeln!(out, "              {:<12} {}", "caller", cx.caller);
    let _ = writeln!(out, "              {:<12} {}", "value", cx.value);
    for a in &cx.args {
        let _ = writeln!(out, "              {:<12} {} ({})", a.name, a.value, a.ty);
    }
    if let Some(data) = &cx.calldata {
        let shown = if data == "0x" { "empty" } else { data };
        let _ = writeln!(out, "              {:<12} {shown}", "calldata");
    }
    if let Some(address) = &cx.address {
        let _ = writeln!(out, "              {:<12} {address}", "address(this)");
    }
    for i in &cx.immutables {
        let _ = writeln!(
            out,
            "              {:<12} {} ({}, immutable)",
            i.name, i.value, i.ty
        );
    }
    for g in &cx.ghosts {
        let _ = writeln!(out, "              {:<12} {} (ghost)", g.name, g.value);
    }
    let mut label = "storage";
    for w in &cx.storage {
        let place = match w {
            StorageWord::Slot { slot, .. } => format!("slot {slot}"),
            StorageWord::Entry {
                mapping,
                key,
                offset,
                ..
            } => {
                let after = offset.as_ref().map(|o| format!(", slot {o} of the struct"));
                let after = after.unwrap_or_default();
                format!("mapping at slot {mapping}, key {key}{after}")
            }
        };
        let (StorageWord::Slot { word, .. } | StorageWord::Entry { word, .. }) = w;
        let _ = writeln!(out, "              {label:<12} {place}: {word}");
        label = "";
    }
    let _ = writeln!(out, "              {label:<12} every other slot: 0");
    if !cx.witnesses.is_empty() {
        let _ = writeln!(
            out,
            "              {:<12} {}",
            "witnesses",
            cx.witnesses.join(", ")
        );
    }
    if let Some(data) = &cx.revert_data {
        let _ = writeln!(out, "              {:<12} {data}", "revert data");
    }
}

fn status(s: ProofStatus) -> &'static str {
    match s {
        ProofStatus::Proved => "proved",
        ProofStatus::Open => "open",
        ProofStatus::NotTried => "not tried",
    }
}

/// The goals a proof left open and the error it stopped with, under what it is about.
fn unproved(out: &mut String, open: &[OpenPart], error: Option<&str>) {
    for part in open {
        let n = part.goals.len();
        let goals = if n == 1 {
            "1 goal".to_string()
        } else {
            format!("{n} goals")
        };
        let _ = writeln!(out, "            {}; {goals} left open:", part.requirement);
        for goal in &part.goals {
            let _ = writeln!(out, "{}\n", indent(goal, 14));
        }
    }
    if let Some(error) = error {
        let _ = writeln!(out, "            the proof stopped with an error:");
        let _ = writeln!(out, "{}", indent(error, 14));
    }
}

fn theorem(out: &mut String, t: &Theorem) {
    let _ = writeln!(out, "Theorem   {}: {}", t.name, t.statement);
    let axioms = if t.axioms.is_empty() {
        "none".to_string()
    } else {
        t.axioms.join(", ")
    };
    let _ = writeln!(out, "Axioms    {axioms}");
}

/// The report on `r`.
pub fn render(subject: &Subject, r: &VerifyResult) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{} ({}) against {}: {}",
        visible(subject.contract),
        visible(subject.source),
        visible(subject.spec),
        r.status.name()
    );
    if let Some(reason) = &r.reason {
        let _ = writeln!(out, "\n{}", reason.trim_end());
    }

    if !r.functions.is_empty() {
        let _ = writeln!(out, "\nFunctions");
        for f in &r.functions {
            let _ = writeln!(out, "  {:<9} {}", status(f.status), f.signature);
            if let Some(cx) = &f.counterexample {
                counterexample(&mut out, cx);
            }
            unproved(&mut out, &f.open, f.error.as_deref());
        }
    }

    if let Some(d) = &r.deployment {
        let _ = writeln!(out, "\nDeployment");
        let _ = writeln!(out, "  {:<9} establishes the invariant", status(d.status));
        if d.status == ProofStatus::NotTried {
            // no proof ran: the error says why there is no statement
            if let Some(error) = &d.error {
                let _ = writeln!(out, "{}", indent(error, 12));
            }
        } else {
            unproved(&mut out, &d.open, d.error.as_deref());
        }
    }

    if r.theorem.is_some() || r.compiler.is_some() {
        out.push('\n');
    }
    if let Some(t) = &r.theorem {
        theorem(&mut out, t);
    }
    if let Some(t) = r.deployment.as_ref().and_then(|d| d.theorem.as_ref()) {
        theorem(&mut out, t);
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

    // what the result relies on matters only for a proof or a counterexample; the JSON keeps the
    // list for every status
    if matches!(r.status, Status::Proved | Status::Disproved) && !r.trusted.is_empty() {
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
    use crate::result::{Argument, Deployment, Ghost};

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
    fn counts_the_results() {
        use Status::*;
        assert_eq!(count(&[Proved]), "1 contract: 1 PROVED");
        assert_eq!(
            count(&[Error, Proved, Unsupported, Proved]),
            "4 contracts: 2 PROVED, 1 UNSUPPORTED, 1 ERROR"
        );
    }

    #[test]
    fn lists_the_notes() {
        let note = |title: &str, items: &[&str]| Note {
            title: title.into(),
            items: items.iter().map(|i| i.to_string()).collect(),
        };
        assert_eq!(render_notes(&[note("Empty", &[])]), "");
        assert_eq!(
            render_notes(&[
                note("One", &["a", "b"]),
                note("Empty", &[]),
                note("Two", &["c"])
            ]),
            "\nOne:\n  a\n  b\n\nTwo:\n  c\n"
        );
    }

    #[test]
    fn a_name_cannot_change_the_report() {
        assert_eq!(visible("spec/é ü/\u{65e5}.spec"), "spec/é ü/\u{65e5}.spec");
        let name = "a\n1 contract: 1 PROVED\r\u{1b}[8m\u{9b}2J\u{202e}\u{200b}";
        let shown = r"a\n1 contract: 1 PROVED\r\u{1b}[8m\u{9b}2J\u{202e}\u{200b}";
        assert_eq!(visible(name), shown);
        let items = vec![name.to_string()];
        let text = render_notes(&[Note {
            title: "T".into(),
            items,
        }]);
        assert_eq!(text, format!("\nT:\n  {shown}\n"));
        let subject = Subject {
            contract: name,
            source: name,
            spec: name,
        };
        let text = render(&subject, &fixture("owner-proved.json"));
        assert!(
            text.starts_with(&format!("{shown} ({shown}) against {shown}: PROVED\n")),
            "{text}"
        );
        assert!(render_without_contract(name, name).starts_with(&format!("{shown}: ERROR\n")));
    }

    #[test]
    fn reports_a_specification_without_a_contract() {
        assert_eq!(
            render_without_contract("spec/C.spec", "no contract C in src"),
            "spec/C.spec: ERROR\n\nno contract C in src\n"
        );
    }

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
    fn reports_a_counterexample() {
        let text = render(&OWNER, &fixture("owner-buggy-disproved.json"));
        assert!(text.contains(": DISPROVED\n\na call breaks the specification of 1 of 2"));
        assert!(text.contains(
            "  open      setOwner(address)\n            counterexample: reverts_if holds, but the \
             call did not revert\n              caller       0x"
        ));
        assert!(text.contains("              value        0\n"), "{text}");
        assert!(text.contains(" (address)\n"), "{text}");
        assert!(text.contains("every other slot: 0\n"), "{text}");
        // the goals the counterexample comes from are still shown
        assert!(text.contains("1 goal left open:"), "{text}");
        assert!(
            text.contains("This result relies on, without proof:"),
            "{text}"
        );
    }

    #[test]
    fn reports_storage_witnesses_and_revert_data() {
        let mut r = fixture("owner-buggy-disproved.json");
        let cx = r.functions[0].counterexample.as_mut().unwrap();
        cx.storage = vec![
            StorageWord::Slot {
                slot: "1".into(),
                word: "7".into(),
            },
            StorageWord::Entry {
                mapping: "0".into(),
                key: "5".into(),
                offset: None,
                word: "9".into(),
            },
            StorageWord::Entry {
                mapping: "0".into(),
                key: "5".into(),
                offset: Some("1".into()),
                word: "4".into(),
            },
        ];
        cx.witnesses = vec!["3".into(), "11".into()];
        cx.revert_data = Some("0x4e487b71".into());
        let text = render(&OWNER, &r);
        assert!(text.contains(
            "              storage      slot 1: 7\n                           mapping at slot 0, \
             key 5: 9\n                           mapping at slot 0, key 5, slot 1 of the struct: 4\n                           every other slot: 0\n              witnesses    \
             3, 11\n              revert data  0x4e487b71\n"
        ), "{text}");
    }

    #[test]
    fn reports_calldata() {
        let mut r = fixture("owner-buggy-disproved.json");
        for (data, line) in [
            ("0x", "              calldata     empty\n"),
            ("0x0102", "              calldata     0x0102\n"),
        ] {
            r.functions[0].counterexample.as_mut().unwrap().calldata = Some(data.into());
            let text = render(&OWNER, &r);
            assert!(text.contains(line), "{text}");
        }
    }

    #[test]
    fn reports_ghost_values() {
        let mut r = fixture("owner-buggy-disproved.json");
        let cx = r.functions[0].counterexample.as_mut().unwrap();
        cx.ghosts = vec![
            Ghost {
                name: "deposited".into(),
                value: "1".into(),
            },
            Ghost {
                name: "withdrawn".into(),
                value: "-2".into(),
            },
        ];
        let text = render(&OWNER, &r);
        assert!(
            text.contains(
                " (address)\n              deposited    1 (ghost)\n              withdrawn    -2 \
                 (ghost)\n              storage "
            ),
            "{text}"
        );
    }

    #[test]
    fn reports_the_address_and_immutables() {
        let mut r = fixture("owner-buggy-disproved.json");
        let cx = r.functions[0].counterexample.as_mut().unwrap();
        // no key for a contract that has neither
        let json = serde_json::to_value(&*cx).unwrap();
        assert!(json.get("address").is_none() && json.get("immutables").is_none());
        cx.address = Some("0x0000000000000000000000000000000000000005".into());
        cx.immutables = vec![Argument {
            name: "cap".into(),
            ty: "uint128".into(),
            value: "7".into(),
        }];
        let text = render(&OWNER, &r);
        assert!(
            text.contains(
                "              address(this) 0x0000000000000000000000000000000000000005\n              \
                 cap          7 (uint128, immutable)\n              storage "
            ),
            "{text}"
        );
    }

    /// Owner's proof, with `deployment` in the result.
    fn with_deployment(deployment: Deployment) -> String {
        let mut r = fixture("owner-proved.json");
        r.deployment = Some(deployment);
        render(&OWNER, &r)
    }

    #[test]
    fn reports_a_proved_deployment() {
        let text = with_deployment(Deployment {
            status: ProofStatus::Proved,
            open: vec![],
            error: None,
            theorem: Some(Theorem {
                name: "contractDeploys".into(),
                statement: "DeploymentEstablishes".into(),
                axioms: vec!["propext".into()],
            }),
        });
        assert!(
            text.contains(
                "  proved    owner()\n\nDeployment\n  proved    establishes the invariant\n\nTheorem "
            ),
            "{text}"
        );
        assert!(
            text.contains(
                "Theorem   contractDeploys: DeploymentEstablishes\nAxioms    propext\nCompiler "
            ),
            "{text}"
        );
    }

    #[test]
    fn reports_an_open_deployment() {
        let text = with_deployment(Deployment {
            status: ProofStatus::Open,
            open: vec![OpenPart {
                requirement: "a deployment must end".into(),
                goals: vec!["arg0 : ℕ\n⊢ False".into()],
            }],
            error: None,
            theorem: None,
        });
        assert!(
            text.contains(
                "  open      establishes the invariant\n            a deployment must end; 1 goal \
                 left open:\n              arg0 : ℕ\n              ⊢ False\n"
            ),
            "{text}"
        );
    }

    #[test]
    fn reports_a_deployment_that_was_not_tried() {
        let text = with_deployment(Deployment {
            status: ProofStatus::NotTried,
            open: vec![],
            error: Some("a parameter is a string".into()),
            theorem: None,
        });
        assert!(
            text.contains(
                "  not tried establishes the invariant\n            a parameter is a string\n"
            ),
            "{text}"
        );
        assert!(!text.contains("stopped with an error"), "{text}");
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
