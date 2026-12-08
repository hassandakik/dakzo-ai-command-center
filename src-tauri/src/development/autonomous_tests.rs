use super::autonomous::{
    validate_final_evidence, AiRole, BudgetPhase, DurableProject, DurableStore, DurableTask,
    ExecutionBudget, InferenceRecord, ModelPolicy, ModelRouter, ProjectStatus, Scheduler,
    TaskStatus, DEFAULT_PROJECT_BUDGET_SECONDS, MAX_BATCH_FILES, MAX_PROJECT_BUDGET_SECONDS,
};
use std::{collections::BTreeSet, fs, path::PathBuf, time::Duration};
use uuid::Uuid;

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("dakzo-phase3-{}", Uuid::new_v4()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn task(id: &str, dependencies: &[&str], priority: u16) -> DurableTask {
    DurableTask::queued(
        id,
        id,
        &format!("src/{id}.js"),
        dependencies.iter().copied(),
        priority,
    )
}

#[test]
fn schedules_more_than_five_files_in_dependency_ready_bounded_batches() {
    let tasks = vec![
        task("a", &[], 10),
        task("b", &[], 20),
        task("c", &["a"], 30),
        task("d", &["a"], 40),
        task("e", &["b"], 50),
        task("f", &["c", "d"], 60),
        task("g", &["e"], 70),
    ];
    let batches = Scheduler::new(&tasks).unwrap().batches().unwrap();
    assert!(batches.len() >= 2);
    assert!(batches.iter().all(|batch| batch.len() <= MAX_BATCH_FILES));
    let flattened = batches.concat();
    assert_eq!(flattened.len(), 7);
    assert!(flattened.iter().position(|id| id == "a") < flattened.iter().position(|id| id == "c"));
    assert!(flattened.iter().position(|id| id == "c") < flattened.iter().position(|id| id == "f"));
}

#[test]
fn runtime_scheduler_skips_blocked_dependents_and_keeps_independent_work_eligible() {
    let mut tasks = vec![
        task("blocked-root", &[], 30),
        task("blocked-child", &["blocked-root"], 20),
        task("independent", &[], 10),
    ];
    tasks[0].status = TaskStatus::Blocked;
    tasks[1].status = TaskStatus::Queued;
    tasks[2].status = TaskStatus::Queued;
    let scheduler = Scheduler::new(&tasks).unwrap();
    assert_eq!(scheduler.next_batch(&tasks).unwrap(), vec!["independent"]);
}

#[test]
fn rejects_missing_dependencies_and_cycles_before_execution() {
    assert_eq!(
        Scheduler::new(&[task("a", &["missing"], 1)]).unwrap_err(),
        "TASK_DEPENDENCY_INVALID"
    );
    assert_eq!(
        Scheduler::new(&[task("a", &["b"], 1), task("b", &["a"], 2)]).unwrap_err(),
        "TASK_DEPENDENCY_CYCLE"
    );
}

#[test]
fn model_fallback_is_installed_authorized_and_bounded() {
    let installed = BTreeSet::from(["small:3b".to_string(), "strong:7b".to_string()]);
    let policy = ModelPolicy::new("small:3b", vec!["strong:7b".into()], true, 2, 4).unwrap();
    let mut router = ModelRouter::new(policy, &installed).unwrap();
    assert_eq!(router.current(), "small:3b");
    router.record_ineffective("small:3b", 100, 4.0).unwrap();
    assert_eq!(router.current(), "small:3b");
    router.record_invalid("small:3b", 200, 3.0).unwrap();
    assert_eq!(router.current(), "strong:7b");
    for _ in 0..4 {
        router.record_invalid("strong:7b", 100, 2.0).unwrap();
    }
    assert_eq!(
        router.record_invalid("strong:7b", 100, 2.0).unwrap_err(),
        "MODEL_RETRY_BUDGET_EXHAUSTED"
    );

    let denied = ModelPolicy::new("small:3b", vec!["strong:7b".into()], false, 1, 2).unwrap();
    let mut denied_router = ModelRouter::new(denied, &installed).unwrap();
    denied_router.record_invalid("small:3b", 1, 1.0).unwrap();
    assert_eq!(denied_router.current(), "small:3b");
}

#[test]
fn repair_deadline_is_finite_and_shorter_than_the_old_unmeasured_cap() {
    let installed = BTreeSet::from(["strong:7b".to_string()]);
    let policy = ModelPolicy::new("strong:7b", vec![], false, 1, 4).unwrap();
    let router = ModelRouter::new(policy, &installed).unwrap();
    assert!(router.deadline("repair") < Duration::from_secs(300));
    assert!(router.deadline("repair") >= Duration::from_secs(120));
}

#[test]
fn repair_deadline_uses_observed_slow_model_performance_without_returning_to_300_seconds() {
    let installed = BTreeSet::from(["strong:7b".to_string()]);
    let policy = ModelPolicy::new("strong:7b", vec![], false, 1, 4).unwrap();
    let mut router = ModelRouter::new(policy, &installed).unwrap();
    router
        .observe_success("strong:7b", 146_819, 138, 2.748)
        .unwrap();
    let deadline = router.deadline("repair");
    assert!(deadline >= Duration::from_secs(240));
    assert_eq!(deadline, Duration::from_secs(270));
}

#[test]
fn targeted_diagnosis_has_a_separate_finite_deadline() {
    let installed = BTreeSet::from(["strong:7b".to_string()]);
    let policy = ModelPolicy::new("strong:7b", vec![], false, 1, 2).unwrap();
    let router = ModelRouter::new(policy, &installed).unwrap();
    assert_eq!(router.deadline("diagnose"), Duration::from_secs(180));
}

#[test]
fn recovery_restores_the_strongest_authorized_model_and_its_measured_deadline() {
    let installed = BTreeSet::from(["small:3b".to_string(), "strong:7b".to_string()]);
    let policy = ModelPolicy::new("small:3b", vec!["strong:7b".into()], true, 1, 2).unwrap();
    let history = vec![
        InferenceRecord {
            role: AiRole::Developer,
            model: "small:3b".into(),
            duration_ms: 56_147,
            tokens: 129,
            tokens_per_second: 6.25,
            outcome: "stop".into(),
        },
        InferenceRecord {
            role: AiRole::Developer,
            model: "strong:7b".into(),
            duration_ms: 191_270,
            tokens: 162,
            tokens_per_second: 2.956,
            outcome: "stop".into(),
        },
        InferenceRecord {
            role: AiRole::Tester,
            model: "strong:7b".into(),
            duration_ms: 0,
            tokens: 0,
            tokens_per_second: 0.0,
            outcome: "ineffective-test-result".into(),
        },
    ];
    let mut router = ModelRouter::new(policy, &installed).unwrap();
    router.restore_from_history(&history).unwrap();
    assert_eq!(router.current(), "strong:7b");
    assert_eq!(router.deadline("repair"), Duration::from_secs(270));
    router
        .record_scoped_failure("repair:src/total.js", "strong:7b", 0, 0.0, "ineffective")
        .unwrap();
    assert!(router.can_retry_scope("repair:src/total.js"));
    router
        .record_scoped_failure("repair:src/total.js", "strong:7b", 0, 0.0, "ineffective")
        .unwrap();
    assert!(!router.can_retry_scope("repair:src/total.js"));
}

#[test]
fn recovery_rejects_history_that_was_not_authorized_by_the_project_policy() {
    let installed = BTreeSet::from(["small:3b".to_string(), "strong:7b".to_string()]);
    let policy = ModelPolicy::new("small:3b", vec!["strong:7b".into()], false, 1, 2).unwrap();
    let history = vec![InferenceRecord {
        role: AiRole::Developer,
        model: "strong:7b".into(),
        duration_ms: 1,
        tokens: 1,
        tokens_per_second: 1.0,
        outcome: "stop".into(),
    }];
    let mut router = ModelRouter::new(policy, &installed).unwrap();
    assert_eq!(
        router.restore_from_history(&history).unwrap_err(),
        "MODEL_HISTORY_REJECTED"
    );
}

#[test]
fn phase_budgets_keep_slow_escalated_planning_from_spending_implementation_allowance() {
    let mut budget = ExecutionBudget::new(DEFAULT_PROJECT_BUDGET_SECONDS).unwrap();
    budget.configure_tasks(7, 0);
    budget
        .charge(BudgetPhase::Planning, Duration::from_millis(119_464))
        .unwrap();
    budget
        .charge(BudgetPhase::Planning, Duration::from_millis(69_242))
        .unwrap();
    budget
        .charge(BudgetPhase::Planning, Duration::from_millis(257_363))
        .unwrap();
    budget.observe_inference(BudgetPhase::Planning, 257_363, 726, 2.82);
    let snapshot = budget.snapshot();
    assert_eq!(snapshot.planning_used_ms, 446_069);
    assert_eq!(snapshot.implementation_used_ms, 0);
    assert!(snapshot.implementation_remaining_ms >= 2_000_000);
    assert!(snapshot.estimated_remaining_ms > 7 * 84_061);
}

#[test]
fn project_budget_and_each_phase_request_are_finite_and_capped() {
    assert!(ExecutionBudget::new(MAX_PROJECT_BUDGET_SECONDS + 1).is_err());
    let budget = ExecutionBudget::new(MAX_PROJECT_BUDGET_SECONDS).unwrap();
    assert_eq!(
        budget
            .request_allowance(BudgetPhase::Planning, Duration::from_secs(10_000))
            .unwrap(),
        Duration::from_secs(900)
    );
    assert_eq!(
        budget
            .request_allowance(BudgetPhase::Implementation, Duration::from_secs(10_000))
            .unwrap(),
        Duration::from_secs(2_100)
    );
    assert_eq!(
        budget
            .request_allowance(BudgetPhase::Verification, Duration::from_secs(10_000))
            .unwrap(),
        Duration::from_secs(600)
    );
}

#[test]
fn exhaustion_preserves_other_phase_allowances_and_renewal_starts_a_fresh_bounded_window() {
    let mut budget = ExecutionBudget::new(600).unwrap();
    budget
        .charge(BudgetPhase::Planning, Duration::from_secs(150))
        .unwrap();
    assert_eq!(
        budget
            .charge(BudgetPhase::Planning, Duration::from_millis(1))
            .unwrap_err(),
        "PLANNING_BUDGET_EXHAUSTED"
    );
    assert_eq!(budget.snapshot().implementation_used_ms, 0);
    assert!(budget
        .request_allowance(BudgetPhase::Implementation, Duration::from_secs(30))
        .is_ok());
    let renewed = budget.renew().unwrap();
    assert_eq!(renewed.snapshot().elapsed_ms, 0);
    assert_eq!(renewed.snapshot().authorized_ms, 600_000);
}

#[test]
fn cloud_and_unapproved_model_identities_are_rejected_even_when_reported_installed() {
    let installed = BTreeSet::from([
        "qwen2.5-coder:3b".to_string(),
        "qwen3-coder:480b-cloud".to_string(),
    ]);
    let cloud = ModelPolicy::new("qwen3-coder:480b-cloud", vec![], false, 1, 2).unwrap();
    assert_eq!(
        ModelRouter::new(cloud, &installed).unwrap_err(),
        "CLOUD_MODEL_REJECTED"
    );
    let missing = ModelPolicy::new("unapproved:7b", vec![], false, 1, 2).unwrap();
    assert_eq!(
        ModelRouter::new(missing, &installed).unwrap_err(),
        "MODEL_UNAVAILABLE"
    );
}

#[test]
fn durable_transitions_are_append_only_and_recover_latest_complete_record() {
    let temp = Temp::new();
    let store = DurableStore::create(
        &temp.0,
        DurableProject::new(
            "project-1",
            "Implement objective",
            "manifest",
            "tests",
            "small:3b",
            vec![task("a", &[], 1)],
        ),
    )
    .unwrap();
    store
        .transition(0, |project| {
            project.status = ProjectStatus::Planning;
            project.tasks[0].status = TaskStatus::Planning;
        })
        .unwrap();
    store
        .transition(1, |project| {
            project.status = ProjectStatus::Implementing;
            project.tasks[0].status = TaskStatus::Implementing;
            project.tasks[0].attempts = 1;
        })
        .unwrap();
    let recovered = DurableStore::open(&temp.0).unwrap().load().unwrap();
    assert_eq!(recovered.sequence, 2);
    assert_eq!(recovered.status, ProjectStatus::Implementing);
    assert_eq!(recovered.tasks[0].attempts, 1);
    assert_eq!(
        store.transition(0, |_| {}).unwrap_err(),
        "STALE_PROJECT_TRANSITION"
    );
    assert_eq!(fs::read_dir(temp.0.join("transitions")).unwrap().count(), 3);
}

#[test]
fn unpublished_atomic_journal_temp_is_never_loaded_as_a_transition() {
    let temp = Temp::new();
    let store = DurableStore::create(
        &temp.0,
        DurableProject::new(
            "project-1",
            "Implement objective",
            "manifest",
            "tests",
            "small:3b",
            vec![task("a", &[], 1)],
        ),
    )
    .unwrap();
    fs::write(
        temp.0
            .join("transitions")
            .join(".00000000000000000001.tmp-dead"),
        b"{",
    )
    .unwrap();
    let recovered = DurableStore::open(&temp.0).unwrap().load().unwrap();
    assert_eq!(recovered.sequence, 0);
    store
        .transition(0, |project| project.status = ProjectStatus::Planning)
        .unwrap();
    assert_eq!(store.load().unwrap().sequence, 1);
}

#[cfg(windows)]
#[test]
fn recovery_rejects_a_junction_in_the_transition_directory() {
    use std::os::windows::process::CommandExt;
    let temp = Temp::new();
    let store = DurableStore::create(&temp.0, DurableProject::new(
        "project-1", "objective", "source", "tests", "small:3b", vec![task("a", &[], 1)])).unwrap();
    let transitions = temp.0.join("transitions");
    let redirected = temp.0.join("redirected");
    fs::rename(&transitions, &redirected).unwrap();
    let result = std::process::Command::new("C:\\Windows\\System32\\cmd.exe")
        .args(["/d", "/c", "mklink", "/J"]).arg(&transitions).arg(&redirected)
        .creation_flags(0x08000000).output().unwrap();
    assert!(result.status.success());
    let loaded = store.load();
    fs::remove_dir(&transitions).unwrap();
    fs::rename(&redirected, &transitions).unwrap();
    assert!(loaded.is_err(), "recovery followed a redirected journal");
    assert_eq!(store.load().unwrap().sequence, 0);
}

#[test]
fn final_evidence_requires_current_manifests_all_tasks_and_verified_checkpoint() {
    let mut project = DurableProject::new(
        "p",
        "objective",
        "source-a",
        "tests-a",
        "m",
        vec![task("a", &[], 1)],
    );
    project.tasks[0].status = TaskStatus::Completed;
    project.tasks[0].checkpoint = Some("0123456789012345678901234567890123456789".into());
    project.tasks[0].evidence = Some("evidence-a".into());
    assert!(validate_final_evidence(&project, "source-a", "tests-a", true).is_ok());
    assert_eq!(
        validate_final_evidence(&project, "source-b", "tests-a", true).unwrap_err(),
        "STALE_SOURCE_EVIDENCE"
    );
    assert_eq!(
        validate_final_evidence(&project, "source-a", "tests-b", true).unwrap_err(),
        "STALE_TEST_EVIDENCE"
    );
    assert_eq!(
        validate_final_evidence(&project, "source-a", "tests-a", false).unwrap_err(),
        "FINAL_TEST_EVIDENCE_REJECTED"
    );
    project.tasks[0].status = TaskStatus::Testing;
    assert_eq!(
        validate_final_evidence(&project, "source-a", "tests-a", true).unwrap_err(),
        "TASKS_INCOMPLETE"
    );
}

#[test]
fn recovery_checkpoint_identity_is_bound_to_the_original_baseline() {
    let mut project = DurableProject::new(
        "run",
        "objective",
        "source-manifest",
        "test-manifest",
        "local",
        vec![task("one", &[], 1)],
    );
    assert_eq!(
        project.verify_checkpoint_identity("a".repeat(40).as_str()),
        Err("CHECKPOINT_IDENTITY_MISSING")
    );
    project.bind_checkpoint_identity("a".repeat(40)).unwrap();
    assert_eq!(
        project.verify_checkpoint_identity("a".repeat(40).as_str()),
        Ok(())
    );
    assert_eq!(
        project.verify_checkpoint_identity("b".repeat(40).as_str()),
        Err("CHECKPOINT_IDENTITY_MISMATCH")
    );
    assert_eq!(
        project.bind_checkpoint_identity("b".repeat(40)),
        Err("CHECKPOINT_IDENTITY_MISMATCH")
    );
}
