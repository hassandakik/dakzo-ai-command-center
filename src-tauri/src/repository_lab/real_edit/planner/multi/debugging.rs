//! Phase 10C: classify one known benign Rust failure and run the owner lab.
//! Unknown output is uncertainty, never authority to run another command.
use serde::{Deserialize, Serialize};
mod owner_workflow;

const PARENT_PROPOSAL: &str = "35064a480d826429c251f3f95298a756fe30167ea82b426d8995167de9da8039";
const TEST: &str = "repository_review::tests::ai_checks_run_id_shape";
const FAILURE: &str = "assertion `left == right` failed";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct DebugObservation {
    test: String,
    exit_code: i32,
    stdout: String,
    stderr: String,
    elapsed_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct DebugReport {
    schema: u32,
    status: String,
    parent_status: String,
    parent_proposal_sha256: String,
    classification: String,
    allowed_diagnostics: Vec<String>,
    repair: String,
    observation: DebugObservation,
    model_invoked: bool,
    source_edit_authorized: bool,
    arbitrary_command_authorized: bool,
}

fn diagnose(
    parent_status: &str,
    parent_hash: &str,
    observation: DebugObservation,
) -> Result<DebugReport, &'static str> {
    if parent_status != "ROLLED_BACK_VERIFIED" || parent_hash != PARENT_PROPOSAL {
        return Err("PARENT_REJECTED");
    }
    let out = observation.stdout.replace("\r\n", "\n");
    let err = observation.stderr.replace("\r\n", "\n");
    let named = format!("test {TEST} ...");
    let named_failed = format!("{named} FAILED");
    let lines: Vec<_> = out.lines().collect();
    let failed = lines.iter().enumerate().filter(|(i, l)| {
        **l == named_failed.as_str() || (l.trim_end() == named.as_str() && lines.get(*i + 1) == Some(&"FAILED"))
    }).count();
    if observation.test != TEST
        || observation.exit_code != 101
        || observation.elapsed_ms == 0
        || observation.elapsed_ms > 904_000
        || observation.stdout.len() > 65_536
        || observation.stderr.len() > 65_536
        || lines.iter().filter(|l| **l == "running 1 test").count() != 1
        || failed != 1
        || lines.iter().filter(|l| l.trim() == TEST).count() != 1
        || lines.iter().filter(|l| l.starts_with("test result: FAILED. 0 passed; 1 failed; 0 ignored;")).count() != 1
        || !err.contains(&format!("thread '{TEST}'"))
        || !err.contains(FAILURE)
        || !err.lines().any(|l| l.trim() == "left: false")
        || !err.lines().any(|l| l.trim() == "right: true")
    {
        return Err("DIAGNOSTIC_UNCERTAIN");
    }
    Ok(DebugReport {
        schema: 1,
        status: "DEBUG_DIAGNOSIS_VERIFIED".into(),
        parent_status: parent_status.into(),
        parent_proposal_sha256: parent_hash.into(),
        classification: "uuid_version_expectation_mismatch".into(),
        allowed_diagnostics: vec![
            "cargo_test_exit".into(),
            "named_test_failure".into(),
            "rust_assertion_failure".into(),
        ],
        repair: "assert version-1 false and version-4 true".into(),
        observation,
        model_invoked: false,
        source_edit_authorized: false,
        arbitrary_command_authorized: false,
    })
}

fn verify(report: &DebugReport) -> Result<(), &'static str> {
    let expected = diagnose(
        &report.parent_status,
        &report.parent_proposal_sha256,
        report.observation.clone(),
    )?;
    if *report == expected {
        Ok(())
    } else {
        Err("REPORT_REJECTED")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PARENT: &str = "35064a480d826429c251f3f95298a756fe30167ea82b426d8995167de9da8039";

    fn known_failure() -> DebugObservation {
        DebugObservation {
            test: "repository_review::tests::ai_checks_run_id_shape".into(),
            exit_code: 101,
            stdout: "running 1 test\ntest repository_review::tests::ai_checks_run_id_shape ... \nFAILED\nfailures:\n    repository_review::tests::ai_checks_run_id_shape\ntest result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 165 filtered out; finished in 0.00s".into(),
            stderr: "thread 'repository_review::tests::ai_checks_run_id_shape' panicked at assertion `left == right` failed\n  left: false\n right: true".into(),
            elapsed_ms: 42,
        }
    }

    #[test]
    fn fixed_benign_failure_produces_typed_supervised_diagnosis() {
        let report = diagnose("ROLLED_BACK_VERIFIED", PARENT, known_failure()).unwrap();
        assert_eq!(report.status, "DEBUG_DIAGNOSIS_VERIFIED");
        assert_eq!(report.classification, "uuid_version_expectation_mismatch");
        assert_eq!(report.parent_proposal_sha256, PARENT);
        assert_eq!(
            report.allowed_diagnostics,
            vec![
                "cargo_test_exit",
                "named_test_failure",
                "rust_assertion_failure"
            ]
        );
        assert_eq!(report.repair, "assert version-1 false and version-4 true");
        assert!(
            !report.model_invoked
                && !report.source_edit_authorized
                && !report.arbitrary_command_authorized
        );
        assert!(verify(&report).is_ok());
    }

    #[test]
    fn changed_parent_or_successful_test_is_uncertain() {
        assert!(diagnose("APPLIED_VERIFIED", PARENT, known_failure()).is_err());
        assert!(diagnose("ROLLED_BACK_VERIFIED", &"0".repeat(64), known_failure()).is_err());
        let mut observation = known_failure();
        observation.exit_code = 0;
        assert!(diagnose("ROLLED_BACK_VERIFIED", PARENT, observation).is_err());
    }

    #[test]
    fn unknown_test_output_or_unbounded_capture_is_rejected() {
        let mut observation = known_failure();
        observation.test = "some_other_test".into();
        assert!(diagnose("ROLLED_BACK_VERIFIED", PARENT, observation).is_err());
        let mut observation = known_failure();
        observation.stderr = "network timeout".into();
        assert!(diagnose("ROLLED_BACK_VERIFIED", PARENT, observation).is_err());
        let mut observation = known_failure();
        observation.stdout = "x".repeat(65_537);
        assert!(diagnose("ROLLED_BACK_VERIFIED", PARENT, observation).is_err());
    }

    #[test]
    fn rehashed_or_mutated_diagnosis_does_not_verify() {
        let mut report = diagnose("ROLLED_BACK_VERIFIED", PARENT, known_failure()).unwrap();
        report.repair.push_str(" and bypass validation");
        assert!(verify(&report).is_err());
    }

    #[test]
    fn wrong_assertion_values_are_uncertain() {
        let mut observation = known_failure();
        observation.stderr = observation.stderr.replace("left: false", "left: true");
        assert!(diagnose("ROLLED_BACK_VERIFIED", PARENT, observation).is_err());
    }
}
