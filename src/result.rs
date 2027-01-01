//! The result of a verification, as the Lean core writes it.
//!
//! These types follow version 1 of the schema in ratsol-lean
//! (`schema/verify-result.v1.schema.json`). The CLI reads the core's result into them to print a
//! report; with `--json` it prints the core's bytes unchanged instead. It writes a result itself
//! only when it gets none from the core (`VerifyResult::error`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use crate::skipped::Skipped;

/// The schema version these types follow.
pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifyResult {
    pub schema_version: u32,
    pub status: Status,
    /// Why the status is not PROVED; `None` exactly when it is.
    pub reason: Option<String>,
    pub contract: Option<Contract>,
    pub compiler: Option<Compiler>,
    pub hashes: Hashes,
    pub theorem: Option<Theorem>,
    pub functions: Vec<Function>,
    /// For a specification with an invariant, whether the deployment is proved to establish it.
    /// `None` without an invariant, if the core did not get to the proof, or in a result from
    /// before the core reported it.
    #[serde(default)]
    pub deployment: Option<Deployment>,
    /// What a PROVED result, or a DISPROVED one, relies on without proof.
    pub trusted: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Status {
    Proved,
    Disproved,
    Unknown,
    Unsupported,
    Error,
}

impl Status {
    pub const ALL: [Status; 5] = [
        Status::Proved,
        Status::Disproved,
        Status::Unknown,
        Status::Unsupported,
        Status::Error,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Status::Proved => "PROVED",
            Status::Disproved => "DISPROVED",
            Status::Unknown => "UNKNOWN",
            Status::Unsupported => "UNSUPPORTED",
            Status::Error => "ERROR",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Contract {
    /// The source unit, as named in solc's input.
    pub source: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Compiler {
    pub version: String,
    #[serde(rename = "viaIR")]
    pub via_ir: bool,
    pub evm_version: String,
    pub optimizer: Optimizer,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Optimizer {
    pub enabled: bool,
    pub runs: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hashes {
    pub specification: Option<Sha256Hash>,
    pub yul: Option<Sha256Hash>,
    pub creation_bytecode: Option<Keccak256Hash>,
    pub runtime_bytecode: Option<Keccak256Hash>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sha256Hash {
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Keccak256Hash {
    pub keccak256: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Theorem {
    pub name: String,
    pub statement: String,
    pub axioms: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Function {
    pub signature: String,
    pub status: ProofStatus,
    /// For an open function, each half of its statement that is not proved.
    pub open: Vec<OpenPart>,
    pub error: Option<String>,
    /// For an open function, a call that breaks its statement, if one was found.
    pub counterexample: Option<Counterexample>,
}

/// The proof that the deployment establishes the specification's invariant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Deployment {
    pub status: ProofStatus,
    /// Each part of the statement that is not proved.
    pub open: Vec<OpenPart>,
    /// The error the proof stopped with, or why it was not tried.
    pub error: Option<String>,
    pub theorem: Option<Theorem>,
}

/// How far the proof about a function, or about the deployment, got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProofStatus {
    Proved,
    Open,
    NotTried,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpenPart {
    /// What this part of the statement asks of the call, or of the deployment.
    pub requirement: String,
    /// The goals left open, one per path through the code.
    pub goals: Vec<String>,
}

/// A call that breaks a function's statement: found by cvc5, confirmed by the core's replay.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Counterexample {
    /// The half of the statement the call breaks.
    pub requirement: String,
    /// How the call breaks it.
    pub violation: String,
    /// msg.sender, in hexadecimal.
    pub caller: String,
    /// msg.value, in decimal.
    pub value: String,
    pub args: Vec<Argument>,
    /// The calldata of a call that runs `receive` or `fallback`, in hexadecimal.
    #[serde(default)]
    pub calldata: Option<String>,
    /// The words of the storage before the call; every other slot holds 0.
    pub storage: Vec<StorageWord>,
    /// The other values a `forall` over a large type was tried on, in decimal.
    pub witnesses: Vec<String>,
    /// The revert data, if the call reverted.
    pub revert_data: Option<String>,
    /// The ghost variables' values before the call, in the order they are declared.
    #[serde(default)]
    pub ghosts: Vec<Ghost>,
    /// The contract's address, in hexadecimal, if its code or the specification reads it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// The values of the contract's immutables, in the order they are declared.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub immutables: Vec<Argument>,
}

/// The value of a ghost variable before the call, in decimal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ghost {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Argument {
    pub name: String,
    #[serde(rename = "type")]
    pub ty: String,
    /// An address in hexadecimal, a bool as true or false, an integer in decimal.
    pub value: String,
}

/// A word of the storage, in a slot or in a mapping's entry; numbers in decimal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum StorageWord {
    Slot {
        slot: String,
        word: String,
    },
    Entry {
        mapping: String,
        key: String,
        /// For an entry that is a struct of several slots, how many slots after its first one the
        /// word is, if it is not in the first.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        offset: Option<String>,
        word: String,
    },
}

impl VerifyResult {
    /// An ERROR result for a failure to get a result from the Lean core, such as a missing solc.
    /// It has the reason only: `trusted` is empty, because the list comes from the core.
    pub fn error(reason: impl Into<String>) -> Self {
        VerifyResult {
            schema_version: SCHEMA_VERSION,
            status: Status::Error,
            reason: Some(reason.into()),
            contract: None,
            compiler: None,
            hashes: Hashes::default(),
            theorem: None,
            functions: Vec::new(),
            deployment: None,
            trusted: Vec::new(),
        }
    }

    /// Whether a function has a goal left open, which the core can look for a counterexample to.
    /// It looks for none to the deployment's.
    pub fn has_open_goals(&self) -> bool {
        self.functions.iter().any(|f| !f.open.is_empty())
    }

    /// Whether solc did not find a file that the contract imports.
    pub fn has_missing_import(&self) -> bool {
        self.status == Status::Error
            && (self.reason.as_deref()).is_some_and(|r| r.contains("not found: File not found"))
    }

    /// Reads the core's result.
    pub fn parse(text: &str) -> Result<Self, String> {
        let result: VerifyResult = serde_json::from_str(text)
            .map_err(|e| format!("the Lean core's result is not in the expected form: {e}"))?;
        if result.schema_version != SCHEMA_VERSION {
            return Err(format!(
                "the Lean core's result follows schema version {}, this CLI reads version \
                 {SCHEMA_VERSION}",
                result.schema_version
            ));
        }
        Ok(result)
    }
}

/// The results of a project's contracts (`schema/project-result.v2.schema.json`).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectResult {
    pub schema_version: u32,
    pub ratsol: Versions,
    /// Whether there is a result, every one is PROVED and everything in `skipped` is allowed: exactly
    /// then the exit code is 0.
    pub ok: bool,
    /// The number of results with each status.
    pub summary: BTreeMap<Status, usize>,
    /// Each contract's result, as the core wrote it.
    pub results: Vec<Box<RawValue>>,
    /// The contracts that were not verified because they have no specification.
    pub unspecified: Vec<Contract>,
    /// What was passed over, whether or not it is allowed.
    pub skipped: Vec<Skipped>,
}

/// What wrote the results.
#[derive(Debug, Serialize)]
pub struct Versions {
    /// The version of this command.
    pub version: &'static str,
    /// The commit of the Lean core, if it is known.
    pub core: Option<String>,
}

impl ProjectResult {
    /// `results` holds each result's status and its JSON.
    pub fn new(
        core: Option<String>,
        results: Vec<(Status, String)>,
        unspecified: Vec<Contract>,
        skipped: Vec<Skipped>,
    ) -> Result<Self, String> {
        let mut summary = BTreeMap::from(Status::ALL.map(|s| (s, 0)));
        for (status, _) in &results {
            *summary.entry(*status).or_default() += 1;
        }
        Ok(ProjectResult {
            schema_version: 2,
            ratsol: Versions {
                version: env!("CARGO_PKG_VERSION"),
                core,
            },
            ok: !results.is_empty()
                && summary[&Status::Proved] == results.len()
                && skipped.iter().all(|s| s.allowed),
            summary,
            results: results
                .into_iter()
                .map(|(_, json)| RawValue::from_string(json.trim_end().to_string()))
                .collect::<Result<_, _>>()
                .map_err(|e| format!("a result is not JSON: {e}"))?,
            unspecified,
            skipped,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::skipped::Kind;

    fn fixture(name: &str) -> VerifyResult {
        let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        VerifyResult::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn reads_a_proved_result() {
        let r = fixture("owner-proved.json");
        assert_eq!(r.status, Status::Proved);
        assert_eq!(r.reason, None);
        let contract = r.contract.unwrap();
        assert_eq!(
            (contract.source.as_str(), contract.name.as_str()),
            ("src/Owner.sol", "Owner")
        );
        let compiler = r.compiler.unwrap();
        assert_eq!(compiler.version, "0.8.39+commit.ce47f2c8");
        assert!(compiler.via_ir);
        assert_eq!(
            compiler.optimizer,
            Optimizer {
                enabled: true,
                runs: 200
            }
        );
        assert_eq!(
            r.theorem.unwrap().axioms,
            ["propext", "Classical.choice", "Quot.sound"]
        );
        assert_eq!(
            r.hashes.runtime_bytecode.unwrap().keccak256,
            "d8044d60cd2f04ca28d89a996cb4cc8ccef920ec1129516a3e595c3f07c299c1"
        );
        assert_eq!(r.functions.len(), 2);
        assert!(r.functions.iter().all(|f| f.status == ProofStatus::Proved));
        assert!(!r.trusted.is_empty());
    }

    #[test]
    fn reads_an_unknown_result() {
        let r = fixture("owner-buggy-unknown.json");
        assert_eq!(r.status, Status::Unknown);
        assert_eq!(
            r.reason.as_deref(),
            Some("1 of 2 functions not proved: setOwner(address)")
        );
        let f = &r.functions[0];
        assert_eq!(f.signature, "setOwner(address)");
        assert_eq!(f.status, ProofStatus::Open);
        assert_eq!(f.open.len(), 1);
        assert!(f.open[0].goals[0].ends_with("⊢ False"));
        assert!(r.theorem.unwrap().axioms.contains(&"sorryAx".to_string()));
    }

    #[test]
    fn reads_a_disproved_result() {
        let r = fixture("owner-buggy-disproved.json");
        assert_eq!(r.status, Status::Disproved);
        assert!(
            r.reason
                .as_deref()
                .unwrap()
                .starts_with("a call breaks the specification of 1 of 2 functions")
        );
        let cx = r.functions[0].counterexample.as_ref().unwrap();
        assert_eq!(
            cx.requirement,
            "when reverts_if holds, the call must revert"
        );
        assert_eq!(
            cx.violation,
            "reverts_if holds, but the call did not revert"
        );
        assert_eq!(cx.caller.len(), 42);
        assert_eq!(cx.args.len(), 1);
        assert_eq!(
            (cx.args[0].name.as_str(), cx.args[0].ty.as_str()),
            ("newOwner", "address")
        );
        assert!(
            cx.storage
                .iter()
                .all(|w| matches!(w, StorageWord::Slot { slot, .. } if slot == "0"))
        );
        assert_eq!(cx.revert_data, None);
        // a result from before ghost variables were reported reads as having none
        assert!(cx.ghosts.is_empty());
        assert_eq!(cx.calldata, None);
        assert_eq!(r.functions[1].counterexample, None);
        assert!(!r.trusted.is_empty());
    }

    #[test]
    fn reads_a_mapping_entry() {
        let w: StorageWord =
            serde_json::from_str(r#"{"mapping": "0", "key": "5", "word": "1"}"#).unwrap();
        assert_eq!(
            w,
            StorageWord::Entry {
                mapping: "0".into(),
                key: "5".into(),
                offset: None,
                word: "1".into()
            }
        );
    }

    #[test]
    fn keeps_the_offset_in_a_struct() {
        let json = r#"{"mapping":"0","key":"5","offset":"1","word":"7"}"#;
        let w: StorageWord = serde_json::from_str(json).unwrap();
        assert!(matches!(&w, StorageWord::Entry { offset: Some(o), .. } if o == "1"));
        assert_eq!(serde_json::to_string(&w).unwrap(), json);
    }

    #[test]
    fn reads_ghost_values() {
        let g: Vec<Ghost> =
            serde_json::from_str(r#"[{"name": "withdrawn", "value": "-1"}]"#).unwrap();
        assert_eq!(
            g,
            vec![Ghost {
                name: "withdrawn".into(),
                value: "-1".into()
            }]
        );
    }

    #[test]
    fn reads_the_deployment() {
        let d: Deployment = serde_json::from_str(
            r#"{"status": "notTried", "open": [], "error": "a string", "theorem": null}"#,
        )
        .unwrap();
        assert_eq!(d.status, ProofStatus::NotTried);
        assert_eq!(d.error.as_deref(), Some("a string"));
        // a result from before the deployment was reported reads as having none
        assert_eq!(fixture("owner-proved.json").deployment, None);
    }

    #[test]
    fn only_functions_have_goals_to_search() {
        assert!(fixture("owner-buggy-unknown.json").has_open_goals());
        let mut r = fixture("owner-proved.json");
        r.deployment = Some(Deployment {
            status: ProofStatus::Open,
            open: vec![OpenPart {
                requirement: "a deployment must end".into(),
                goals: vec!["⊢ False".into()],
            }],
            error: None,
            theorem: None,
        });
        assert!(!r.has_open_goals());
    }

    #[test]
    fn reads_an_error_result() {
        let r = fixture("owner-buggy-error.json");
        assert_eq!(r.status, Status::Error);
        assert!(
            r.reason
                .unwrap()
                .starts_with("the specification does not check")
        );
        assert!(r.theorem.is_none() && r.functions.is_empty());
        assert!(r.hashes.specification.is_some() && r.hashes.yul.is_some());
    }

    #[test]
    fn writes_every_field_of_an_error() {
        let json = serde_json::to_value(VerifyResult::error("no solc")).unwrap();
        let mut keys: Vec<_> = json.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(
            keys,
            [
                "compiler",
                "contract",
                "deployment",
                "functions",
                "hashes",
                "reason",
                "schemaVersion",
                "status",
                "theorem",
                "trusted"
            ]
        );
        assert_eq!(json["status"], "ERROR");
        assert_eq!(json["reason"], "no solc");
        assert_eq!(json["hashes"]["yul"], serde_json::Value::Null);
    }

    #[test]
    fn rejects_another_schema_version() {
        let mut json = serde_json::to_value(VerifyResult::error("x")).unwrap();
        json["schemaVersion"] = 0.into();
        let err = VerifyResult::parse(&json.to_string()).unwrap_err();
        assert!(err.contains("schema version 0"), "{err}");
    }

    /// A project's result as JSON, checked against its schema.
    fn project_json(results: Vec<(Status, String)>, unspecified: Vec<Contract>) -> Value {
        let result = ProjectResult::new(None, results, unspecified, vec![]).unwrap();
        let json = serde_json::to_value(&result).unwrap();
        let path = "/schema/project-result.v2.schema.json";
        let schema = std::fs::read_to_string([env!("CARGO_MANIFEST_DIR"), path].concat()).unwrap();
        let schema: Value = serde_json::from_str(&schema).unwrap();
        jsonschema::validate(&schema, &json).unwrap();
        json
    }

    #[test]
    fn gathers_the_results_of_a_project() {
        let proved = (Status::Proved, "{\"b\": 1, \"a\": 2}\n".to_string());
        let json = project_json(vec![proved.clone()], vec![]);
        assert_eq!(json["ok"], true);

        let error = (Status::Error, "{}".to_string());
        let free = Contract {
            source: "src/Free.sol".into(),
            name: "Free".into(),
        };
        let json = project_json(vec![proved.clone(), error], vec![free]);
        assert_eq!(json["ok"], false);
        assert_eq!(json["summary"]["PROVED"], 1);
        assert_eq!(json["summary"]["ERROR"], 1);
        assert_eq!(json["summary"]["UNKNOWN"], 0);
        assert_eq!(json["unspecified"][0]["name"], "Free");

        // nothing was proved
        assert_eq!(project_json(vec![], vec![])["ok"], false);

        // a result is as the core wrote it
        let result = ProjectResult::new(None, vec![proved], vec![], vec![]).unwrap();
        let text = serde_json::to_string(&result).unwrap();
        assert!(text.contains("{\"b\": 1, \"a\": 2}"), "{text}");
    }

    #[test]
    fn what_was_skipped_fails_unless_it_is_allowed() {
        let skipped = |allowed| Skipped {
            kind: Kind::Specification,
            path: "spec/Vault.spec".into(),
            through: None,
            contract: None,
            verified: None,
            allowed,
            at: "/p/spec/Vault.spec".into(),
        };
        for (all, ok) in [
            (vec![], true),
            (vec![skipped(true)], true),
            (vec![skipped(true), skipped(false)], false),
        ] {
            let proved = (Status::Proved, "{}".to_string());
            let result = ProjectResult::new(None, vec![proved], vec![], all).unwrap();
            assert_eq!(result.ok, ok);
        }
    }
}
