use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub(crate) const MAX_BATCH_FILES: usize = 5;
pub(crate) const DEFAULT_PROJECT_BUDGET_SECONDS: u64 = 60 * 60;
pub(crate) const MAX_PROJECT_BUDGET_SECONDS: u64 = 60 * 60;
const MIN_PROJECT_BUDGET_SECONDS: u64 = 60;
const SCHEMA: u32 = 3;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(crate) enum BudgetPhase {
    Planning,
    Implementation,
    Verification,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct BudgetSnapshot {
    pub authorized_ms: u64,
    pub elapsed_ms: u64,
    pub remaining_ms: u64,
    pub planning_used_ms: u64,
    pub planning_remaining_ms: u64,
    pub implementation_used_ms: u64,
    pub implementation_remaining_ms: u64,
    pub verification_used_ms: u64,
    pub verification_remaining_ms: u64,
    pub estimated_remaining_ms: u64,
}

#[derive(Debug, Clone)]
pub(crate) struct ExecutionBudget {
    authorized_ms: u64,
    phase_limits_ms: [u64; 3],
    phase_used_ms: [u64; 3],
    task_count: usize,
    completed_tasks: usize,
    observed_request_ms: u64,
    observed_tokens_per_second: f64,
}

impl ExecutionBudget {
    pub(crate) fn new(seconds: u64) -> Result<Self, &'static str> {
        if !(MIN_PROJECT_BUDGET_SECONDS..=MAX_PROJECT_BUDGET_SECONDS).contains(&seconds) {
            return Err("PROJECT_BUDGET_REJECTED");
        }
        let authorized_ms = seconds.saturating_mul(1_000);
        let planning = (authorized_ms / 4).min(15 * 60 * 1_000);
        let verification = (authorized_ms / 5).min(10 * 60 * 1_000);
        let implementation = authorized_ms
            .saturating_sub(planning)
            .saturating_sub(verification);
        Ok(Self {
            authorized_ms,
            phase_limits_ms: [planning, implementation, verification],
            phase_used_ms: [0; 3],
            task_count: 0,
            completed_tasks: 0,
            observed_request_ms: 0,
            observed_tokens_per_second: 0.0,
        })
    }
    fn index(phase: BudgetPhase) -> usize {
        match phase {
            BudgetPhase::Planning => 0,
            BudgetPhase::Implementation => 1,
            BudgetPhase::Verification => 2,
        }
    }
    fn exhausted_code(phase: BudgetPhase) -> &'static str {
        match phase {
            BudgetPhase::Planning => "PLANNING_BUDGET_EXHAUSTED",
            BudgetPhase::Implementation => "IMPLEMENTATION_BUDGET_EXHAUSTED",
            BudgetPhase::Verification => "VERIFICATION_BUDGET_EXHAUSTED",
        }
    }
    pub(crate) fn configure_tasks(&mut self, task_count: usize, completed_tasks: usize) {
        self.task_count = task_count;
        self.completed_tasks = completed_tasks.min(task_count);
    }
    pub(crate) fn observe_inference(
        &mut self,
        _phase: BudgetPhase,
        duration_ms: u64,
        _tokens: u64,
        tokens_per_second: f64,
    ) {
        if duration_ms > 0 {
            self.observed_request_ms = if self.observed_request_ms == 0 {
                duration_ms
            } else {
                self.observed_request_ms.saturating_add(duration_ms) / 2
            };
        }
        if tokens_per_second.is_finite() && tokens_per_second > 0.0 {
            self.observed_tokens_per_second = tokens_per_second;
        }
    }
    pub(crate) fn charge(
        &mut self,
        phase: BudgetPhase,
        duration: std::time::Duration,
    ) -> Result<(), &'static str> {
        let index = Self::index(phase);
        let millis = duration.as_millis().min(u64::MAX as u128) as u64;
        if millis > self.phase_limits_ms[index].saturating_sub(self.phase_used_ms[index])
            || millis
                > self
                    .authorized_ms
                    .saturating_sub(self.phase_used_ms.iter().sum())
        {
            return Err(Self::exhausted_code(phase));
        }
        self.phase_used_ms[index] = self.phase_used_ms[index].saturating_add(millis);
        Ok(())
    }
    pub(crate) fn request_allowance(
        &self,
        phase: BudgetPhase,
        requested: std::time::Duration,
    ) -> Result<std::time::Duration, &'static str> {
        let index = Self::index(phase);
        let phase_remaining = self.phase_limits_ms[index].saturating_sub(self.phase_used_ms[index]);
        let overall_remaining = self
            .authorized_ms
            .saturating_sub(self.phase_used_ms.iter().sum());
        let available = phase_remaining.min(overall_remaining);
        if available == 0 {
            return Err(Self::exhausted_code(phase));
        }
        Ok(requested.min(std::time::Duration::from_millis(available)))
    }
    pub(crate) fn renew(&self) -> Result<Self, &'static str> {
        Self::new(self.authorized_ms / 1_000)
    }
    pub(crate) fn snapshot(&self) -> BudgetSnapshot {
        let elapsed = self.phase_used_ms.iter().sum::<u64>();
        let remaining = self.authorized_ms.saturating_sub(elapsed);
        let tasks = self.task_count.saturating_sub(self.completed_tasks) as u64;
        let inferred = if self.observed_tokens_per_second > 0.0 {
            (1_024.0 / self.observed_tokens_per_second * 1_000.0).ceil() as u64
        } else if self.observed_request_ms > 0 {
            self.observed_request_ms
        } else {
            120_000
        };
        let estimate = tasks
            .saturating_mul(inferred.saturating_add(90_000))
            .saturating_add(if tasks > 0 { 120_000 } else { 0 })
            .min(remaining);
        BudgetSnapshot {
            authorized_ms: self.authorized_ms,
            elapsed_ms: elapsed,
            remaining_ms: remaining,
            planning_used_ms: self.phase_used_ms[0],
            planning_remaining_ms: self.phase_limits_ms[0].saturating_sub(self.phase_used_ms[0]),
            implementation_used_ms: self.phase_used_ms[1],
            implementation_remaining_ms: self.phase_limits_ms[1]
                .saturating_sub(self.phase_used_ms[1]),
            verification_used_ms: self.phase_used_ms[2],
            verification_remaining_ms: self.phase_limits_ms[2]
                .saturating_sub(self.phase_used_ms[2]),
            estimated_remaining_ms: estimate,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(crate) enum ProjectStatus {
    Queued,
    Planning,
    Ready,
    Implementing,
    Testing,
    Reviewing,
    Repairing,
    Blocked,
    Completed,
    Failed,
    Cancelled,
    Interrupted,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(crate) enum TaskStatus {
    Queued,
    Planning,
    Ready,
    Implementing,
    Testing,
    Checkpointed,
    Reviewing,
    Repairing,
    Blocked,
    Completed,
    Failed,
    Cancelled,
    Interrupted,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) enum AiRole {
    Architect,
    Developer,
    Tester,
    Reviewer,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct InferenceRecord {
    pub role: AiRole,
    pub model: String,
    pub duration_ms: u64,
    pub tokens: u64,
    pub tokens_per_second: f64,
    pub outcome: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct FailureRecord {
    pub attempt: u16,
    pub code: String,
    pub evidence: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct ReviewRecord {
    pub summary: String,
    pub approved: bool,
    pub defects: Vec<String>,
    pub candidate_checkpoint: String,
    pub test_evidence: String,
    pub context_complete: bool,
    pub resolution: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct DurableTask {
    pub id: String,
    pub title: String,
    pub target: String,
    pub dependencies: Vec<String>,
    #[serde(default)]
    pub references: Vec<String>,
    pub priority: u16,
    pub status: TaskStatus,
    pub attempts: u16,
    pub max_attempts: u16,
    pub batch: Option<u16>,
    pub checkpoint: Option<String>,
    pub evidence: Option<String>,
    pub outcome: Option<String>,
    pub failures: Vec<FailureRecord>,
}

impl DurableTask {
    pub(crate) fn queued<'a>(
        id: &str,
        title: &str,
        target: &str,
        dependencies: impl IntoIterator<Item = &'a str>,
        priority: u16,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            target: target.into(),
            dependencies: dependencies.into_iter().map(str::to_owned).collect(),
            references: Vec::new(),
            priority,
            status: TaskStatus::Queued,
            attempts: 0,
            max_attempts: 2,
            batch: None,
            checkpoint: None,
            evidence: None,
            outcome: None,
            failures: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct DurableProject {
    pub schema: u32,
    pub id: String,
    pub objective: String,
    #[serde(default)]
    pub source_path: String,
    pub source_manifest: String,
    pub test_manifest: String,
    pub primary_model: String,
    pub fallback_models: Vec<String>,
    pub escalation_authorized: bool,
    pub status: ProjectStatus,
    pub current_role: Option<AiRole>,
    pub active_task: Option<String>,
    pub sequence: u64,
    pub completed_batches: u16,
    pub tasks: Vec<DurableTask>,
    pub inference: Vec<InferenceRecord>,
    pub blockers: Vec<String>,
    #[serde(default)]
    pub reviews: Vec<ReviewRecord>,
    #[serde(default)]
    pub checkpoint_baseline: Option<String>,
    pub final_evidence_valid: bool,
    #[serde(default)]
    pub final_evidence_digest: Option<String>,
}

impl DurableProject {
    pub(crate) fn new(
        id: &str,
        objective: &str,
        source_manifest: &str,
        test_manifest: &str,
        primary_model: &str,
        tasks: Vec<DurableTask>,
    ) -> Self {
        Self {
            schema: SCHEMA,
            id: id.into(),
            objective: objective.into(),
            source_path: String::new(),
            source_manifest: source_manifest.into(),
            test_manifest: test_manifest.into(),
            primary_model: primary_model.into(),
            fallback_models: Vec::new(),
            escalation_authorized: false,
            status: ProjectStatus::Queued,
            current_role: None,
            active_task: None,
            sequence: 0,
            completed_batches: 0,
            tasks,
            inference: Vec::new(),
            blockers: Vec::new(),
            reviews: Vec::new(),
            checkpoint_baseline: None,
            final_evidence_valid: false,
            final_evidence_digest: None,
        }
    }

    pub(crate) fn bind_checkpoint_identity(
        &mut self,
        baseline: String,
    ) -> Result<(), &'static str> {
        if baseline.len() != 40 || !baseline.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err("CHECKPOINT_IDENTITY_INVALID");
        }
        match self.checkpoint_baseline.as_deref() {
            None => {
                self.checkpoint_baseline = Some(baseline);
                Ok(())
            }
            Some(current) if current == baseline => Ok(()),
            Some(_) => Err("CHECKPOINT_IDENTITY_MISMATCH"),
        }
    }
    pub(crate) fn verify_checkpoint_identity(&self, baseline: &str) -> Result<(), &'static str> {
        match self.checkpoint_baseline.as_deref() {
            None => Err("CHECKPOINT_IDENTITY_MISSING"),
            Some(current) if current == baseline => Ok(()),
            Some(_) => Err("CHECKPOINT_IDENTITY_MISMATCH"),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Scheduler {
    tasks: Vec<DurableTask>,
}

impl Scheduler {
    pub(crate) fn new(tasks: &[DurableTask]) -> Result<Self, &'static str> {
        if tasks.is_empty() {
            return Err("TASK_QUEUE_EMPTY");
        }
        let ids = tasks
            .iter()
            .map(|task| task.id.as_str())
            .collect::<HashSet<_>>();
        if ids.len() != tasks.len() || tasks.iter().any(|task| task.id.is_empty()) {
            return Err("TASK_ID_INVALID");
        }
        if tasks
            .iter()
            .flat_map(|task| &task.dependencies)
            .any(|dependency| !ids.contains(dependency.as_str()))
        {
            return Err("TASK_DEPENDENCY_INVALID");
        }
        let scheduler = Self {
            tasks: tasks.to_vec(),
        };
        scheduler.batches()?;
        Ok(scheduler)
    }

    pub(crate) fn batches(&self) -> Result<Vec<Vec<String>>, &'static str> {
        let mut completed = BTreeSet::new();
        let mut remaining = self.tasks.iter().collect::<Vec<_>>();
        let mut batches = Vec::new();
        while !remaining.is_empty() {
            let mut ready = remaining
                .iter()
                .copied()
                .filter(|task| {
                    task.dependencies
                        .iter()
                        .all(|dependency| completed.contains(dependency))
                })
                .collect::<Vec<_>>();
            ready.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| a.id.cmp(&b.id)));
            if ready.is_empty() {
                return Err("TASK_DEPENDENCY_CYCLE");
            }
            let batch = ready
                .into_iter()
                .take(MAX_BATCH_FILES)
                .map(|task| task.id.clone())
                .collect::<Vec<_>>();
            for id in &batch {
                completed.insert(id.clone());
            }
            remaining.retain(|task| !completed.contains(&task.id));
            batches.push(batch);
        }
        Ok(batches)
    }

    pub(crate) fn next_batch(&self, current: &[DurableTask]) -> Result<Vec<String>, &'static str> {
        if current.len() != self.tasks.len() {
            return Err("TASK_QUEUE_CHANGED");
        }
        let expected = self
            .tasks
            .iter()
            .map(|task| task.id.as_str())
            .collect::<BTreeSet<_>>();
        let actual = current
            .iter()
            .map(|task| task.id.as_str())
            .collect::<BTreeSet<_>>();
        if expected != actual {
            return Err("TASK_QUEUE_CHANGED");
        }
        let completed = current
            .iter()
            .filter(|task| {
                matches!(
                    task.status,
                    TaskStatus::Completed | TaskStatus::Checkpointed
                )
            })
            .map(|task| task.id.as_str())
            .collect::<BTreeSet<_>>();
        let mut ready = current
            .iter()
            .filter(|task| {
                matches!(
                    task.status,
                    TaskStatus::Queued | TaskStatus::Ready | TaskStatus::Interrupted
                ) && task.attempts < task.max_attempts
                    && task
                        .dependencies
                        .iter()
                        .all(|dependency| completed.contains(dependency.as_str()))
            })
            .collect::<Vec<_>>();
        ready.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| a.id.cmp(&b.id)));
        Ok(ready
            .into_iter()
            .take(MAX_BATCH_FILES)
            .map(|task| task.id.clone())
            .collect())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct ModelPolicy {
    pub primary: String,
    pub fallbacks: Vec<String>,
    pub escalation_authorized: bool,
    pub failure_threshold: u16,
    pub max_attempts_per_model: u16,
}

impl ModelPolicy {
    pub(crate) fn new(
        primary: &str,
        fallbacks: Vec<String>,
        escalation_authorized: bool,
        failure_threshold: u16,
        max_attempts_per_model: u16,
    ) -> Result<Self, &'static str> {
        let valid = |value: &str| {
            !value.is_empty()
                && value.len() <= 64
                && value.bytes().all(|byte| {
                    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b':' | b'-')
                })
        };
        if !valid(primary)
            || fallbacks.iter().any(|model| !valid(model))
            || failure_threshold == 0
            || max_attempts_per_model == 0
            || failure_threshold > max_attempts_per_model
        {
            return Err("MODEL_POLICY_REJECTED");
        }
        let mut seen = BTreeSet::from([primary.to_owned()]);
        if fallbacks.iter().any(|model| !seen.insert(model.clone())) {
            return Err("MODEL_POLICY_REJECTED");
        }
        Ok(Self {
            primary: primary.into(),
            fallbacks,
            escalation_authorized,
            failure_threshold,
            max_attempts_per_model,
        })
    }

    fn models(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.primary.as_str()).chain(self.fallbacks.iter().map(String::as_str))
    }

    pub(crate) fn restored_model<'a>(
        &'a self,
        history: &[InferenceRecord],
    ) -> Result<&'a str, &'static str> {
        let models = self.models().collect::<Vec<_>>();
        let mut selected = 0usize;
        for record in history {
            let Some(position) = models.iter().position(|model| *model == record.model) else {
                #[cfg(test)]
                if record.model == "synthetic" {
                    continue;
                }
                return Err("MODEL_HISTORY_REJECTED");
            };
            if position > 0 && !self.escalation_authorized {
                return Err("MODEL_HISTORY_REJECTED");
            }
            selected = selected.max(position);
        }
        Ok(models[selected])
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub(crate) struct ModelPerformance {
    pub attempts: u16,
    pub invalid: u16,
    pub ineffective: u16,
    pub timeouts: u16,
    pub total_duration_ms: u64,
    pub last_tokens_per_second: f64,
    #[serde(default)]
    pub last_duration_ms: u64,
    #[serde(default)]
    pub last_tokens: u64,
}

#[derive(Debug, Clone)]
pub(crate) struct ModelRouter {
    policy: ModelPolicy,
    installed: BTreeSet<String>,
    current: usize,
    performance: BTreeMap<String, ModelPerformance>,
    scoped_attempts: BTreeMap<(String, String), u16>,
}

impl ModelRouter {
    pub(crate) fn new(
        policy: ModelPolicy,
        installed: &BTreeSet<String>,
    ) -> Result<Self, &'static str> {
        if std::iter::once(&policy.primary)
            .chain(policy.fallbacks.iter())
            .any(|model| is_cloud_model(model))
        {
            return Err("CLOUD_MODEL_REJECTED");
        }
        if !installed.contains(&policy.primary) {
            return Err("MODEL_UNAVAILABLE");
        }
        if policy
            .fallbacks
            .iter()
            .any(|model| !installed.contains(model))
        {
            return Err("FALLBACK_MODEL_UNAVAILABLE");
        }
        Ok(Self {
            policy,
            installed: installed.clone(),
            current: 0,
            performance: BTreeMap::new(),
            scoped_attempts: BTreeMap::new(),
        })
    }
    fn models(&self) -> Vec<&str> {
        std::iter::once(self.policy.primary.as_str())
            .chain(self.policy.fallbacks.iter().map(String::as_str))
            .collect()
    }
    pub(crate) fn current(&self) -> &str {
        self.models()[self.current]
    }
    pub(crate) fn restore_from_history(
        &mut self,
        history: &[InferenceRecord],
    ) -> Result<(), &'static str> {
        let restored = self.policy.restored_model(history)?.to_owned();
        for record in history {
            if record.duration_ms == 0 {
                continue;
            }
            let entry = self.performance.entry(record.model.clone()).or_default();
            entry.total_duration_ms = entry.total_duration_ms.saturating_add(record.duration_ms);
            entry.last_duration_ms = record.duration_ms;
            entry.last_tokens = record.tokens;
            if record.tokens_per_second.is_finite() && record.tokens_per_second > 0.0 {
                entry.last_tokens_per_second = record.tokens_per_second;
            }
        }
        self.current = self
            .models()
            .iter()
            .position(|model| *model == restored)
            .ok_or("MODEL_HISTORY_REJECTED")?;
        Ok(())
    }
    fn record(
        &mut self,
        model: &str,
        duration_ms: u64,
        speed: f64,
        kind: &str,
    ) -> Result<(), &'static str> {
        if !self.installed.contains(model) || model != self.current() {
            return Err("MODEL_ROUTER_STATE_REJECTED");
        }
        let entry = self.performance.entry(model.into()).or_default();
        if entry.attempts >= self.policy.max_attempts_per_model {
            return Err("MODEL_RETRY_BUDGET_EXHAUSTED");
        }
        entry.attempts += 1;
        entry.total_duration_ms = entry.total_duration_ms.saturating_add(duration_ms);
        entry.last_tokens_per_second = speed;
        match kind {
            "invalid" => entry.invalid += 1,
            "ineffective" => entry.ineffective += 1,
            "timeout" => entry.timeouts += 1,
            _ => {}
        }
        let failures = entry.invalid + entry.ineffective + entry.timeouts;
        if self.policy.escalation_authorized
            && failures >= self.policy.failure_threshold
            && self.current + 1 < self.models().len()
        {
            self.current += 1;
        }
        Ok(())
    }
    pub(crate) fn record_invalid(
        &mut self,
        model: &str,
        duration_ms: u64,
        speed: f64,
    ) -> Result<(), &'static str> {
        self.record(model, duration_ms, speed, "invalid")
    }
    pub(crate) fn record_ineffective(
        &mut self,
        model: &str,
        duration_ms: u64,
        speed: f64,
    ) -> Result<(), &'static str> {
        self.record(model, duration_ms, speed, "ineffective")
    }
    pub(crate) fn record_timeout(
        &mut self,
        model: &str,
        duration_ms: u64,
    ) -> Result<(), &'static str> {
        self.record(model, duration_ms, 0.0, "timeout")
    }

    pub(crate) fn record_scoped_failure(
        &mut self,
        scope: &str,
        model: &str,
        duration_ms: u64,
        speed: f64,
        kind: &str,
    ) -> Result<(), &'static str> {
        if !self.installed.contains(model) || model != self.current() || scope.is_empty() {
            return Err("MODEL_ROUTER_STATE_REJECTED");
        }
        let key = (model.to_owned(), scope.to_owned());
        let attempts = self.scoped_attempts.entry(key).or_default();
        if *attempts >= self.policy.max_attempts_per_model {
            return Err("MODEL_RETRY_BUDGET_EXHAUSTED");
        }
        *attempts += 1;
        let entry = self.performance.entry(model.into()).or_default();
        entry.attempts = entry.attempts.saturating_add(1);
        entry.total_duration_ms = entry.total_duration_ms.saturating_add(duration_ms);
        entry.last_tokens_per_second = speed;
        match kind {
            "invalid" => entry.invalid = entry.invalid.saturating_add(1),
            "ineffective" => entry.ineffective = entry.ineffective.saturating_add(1),
            "timeout" => entry.timeouts = entry.timeouts.saturating_add(1),
            _ => return Err("MODEL_ROUTER_STATE_REJECTED"),
        }
        let scope_failures = *attempts;
        if self.policy.escalation_authorized
            && scope_failures >= self.policy.failure_threshold
            && self.current + 1 < self.models().len()
        {
            self.current += 1
        }
        Ok(())
    }

    pub(crate) fn can_retry_scope(&self, scope: &str) -> bool {
        self.scoped_attempts
            .get(&(self.current().to_owned(), scope.to_owned()))
            .copied()
            .unwrap_or(0)
            < self.policy.max_attempts_per_model
    }

    pub(crate) fn observe_success(
        &mut self,
        model: &str,
        duration_ms: u64,
        tokens: u64,
        speed: f64,
    ) -> Result<(), &'static str> {
        if !self.installed.contains(model) || model != self.current() {
            return Err("MODEL_ROUTER_STATE_REJECTED");
        }
        let entry = self.performance.entry(model.into()).or_default();
        entry.last_duration_ms = duration_ms;
        entry.last_tokens = tokens;
        if speed.is_finite() && speed > 0.0 {
            entry.last_tokens_per_second = speed
        }
        Ok(())
    }

    pub(crate) fn can_retry(&self) -> bool {
        self.performance
            .get(self.current())
            .map_or(true, |performance| {
                performance.attempts < self.policy.max_attempts_per_model
            })
    }

    pub(crate) fn deadline(&self, kind: &str) -> std::time::Duration {
        let bounded_recovery = matches!(kind, "repair" | "diagnose");
        let expected_tokens = if matches!(kind, "plan" | "review") {
            512.0
        } else if kind == "diagnose" {
            256.0
        } else if kind == "repair" {
            512.0
        } else {
            1_024.0
        };
        let performance = self.performance.get(self.current());
        let measured = performance
            .map(|value| value.last_tokens_per_second)
            .unwrap_or(0.0);
        let seconds = if measured.is_finite() && measured > 0.0 {
            let observed_overhead = performance
                .map(|value| {
                    value
                        .last_duration_ms
                        .saturating_sub((value.last_tokens as f64 / measured * 1_000.0) as u64)
                        as f64
                        / 1_000.0
                })
                .unwrap_or(0.0);
            ((observed_overhead + expected_tokens / measured)
                * if bounded_recovery { 2.0 } else { 3.0 }
                + 20.0)
                .ceil() as u64
        } else if kind == "repair" && self.current().contains("7b") {
            270
        } else if kind == "diagnose" && self.current().contains("7b") {
            180
        } else if self.current().contains("7b") {
            300
        } else if self.current().contains("3b") {
            180
        } else {
            120
        };
        std::time::Duration::from_secs(seconds.clamp(
            if bounded_recovery { 90 } else { 45 },
            if kind == "repair" {
                270
            } else if kind == "diagnose" {
                240
            } else {
                300
            },
        ))
    }
}

fn is_cloud_model(model: &str) -> bool {
    let lower = model.to_ascii_lowercase();
    lower.ends_with("-cloud") || lower.contains(":cloud") || lower.starts_with("http")
}

#[derive(Debug, Clone)]
pub(crate) struct DurableStore {
    root: PathBuf,
}

impl DurableStore {
    pub(crate) fn create(root: &Path, project: DurableProject) -> Result<Self, &'static str> {
        super::path_security::reject_redirects(&root.join("transitions"))
            .map_err(|_| "PROJECT_STORE_UNAVAILABLE")?;
        if root.join("transitions").exists() {
            return Err("PROJECT_STORE_EXISTS");
        }
        fs::create_dir_all(root.join("transitions")).map_err(|_| "PROJECT_STORE_WRITE_FAILED")?;
        let store = Self {
            root: root.to_path_buf(),
        };
        store.write(&project)?;
        Ok(store)
    }
    pub(crate) fn open(root: &Path) -> Result<Self, &'static str> {
        super::path_security::reject_redirects(root).map_err(|_| "PROJECT_STORE_UNAVAILABLE")?;
        let meta = fs::symlink_metadata(root).map_err(|_| "PROJECT_STORE_UNAVAILABLE")?;
        if !meta.is_dir() || super::path_security::is_redirect(&meta) {
            return Err("PROJECT_STORE_UNAVAILABLE");
        }
        Ok(Self {
            root: root.to_path_buf(),
        })
    }
    fn transition_path(&self, sequence: u64) -> PathBuf {
        self.root
            .join("transitions")
            .join(format!("{sequence:020}.json"))
    }
    fn write(&self, project: &DurableProject) -> Result<(), &'static str> {
        super::path_security::reject_redirects(&self.root.join("transitions"))
            .map_err(|_| "PROJECT_STORE_UNAVAILABLE")?;
        let bytes = serde_json::to_vec_pretty(project).map_err(|_| "PROJECT_STATE_INVALID")?;
        if bytes.len() > 2 * 1024 * 1024 {
            return Err("PROJECT_STATE_LIMIT");
        }
        let path = self.transition_path(project.sequence);
        if path.exists() {
            return Err("PROJECT_TRANSITION_CONFLICT");
        }
        let temporary = self.root.join("transitions").join(format!(
            ".{:020}.tmp-{}",
            project.sequence,
            uuid::Uuid::new_v4()
        ));
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temporary)
            .map_err(|_| "PROJECT_TRANSITION_CONFLICT")?;
        if file
            .write_all(&bytes)
            .and_then(|_| file.sync_all())
            .is_err()
        {
            let _ = fs::remove_file(&temporary);
            return Err("PROJECT_STORE_WRITE_FAILED");
        }
        drop(file);
        fs::rename(&temporary, &path).map_err(|_| {
            let _ = fs::remove_file(&temporary);
            "PROJECT_STORE_WRITE_FAILED"
        })?;
        #[cfg(not(windows))]
        fs::File::open(self.root.join("transitions"))
            .and_then(|directory| directory.sync_all())
            .map_err(|_| "PROJECT_STORE_WRITE_FAILED")?;
        Ok(())
    }
    pub(crate) fn load(&self) -> Result<DurableProject, &'static str> {
        super::path_security::reject_redirects(&self.root.join("transitions"))
            .map_err(|_| "PROJECT_STORE_UNAVAILABLE")?;
        let entries = fs::read_dir(self.root.join("transitions"))
            .map_err(|_| "PROJECT_STORE_UNAVAILABLE")?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| "PROJECT_STORE_UNAVAILABLE")?;
        let mut published = Vec::new();
        for entry in entries {
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                return Err("PROJECT_JOURNAL_INVALID");
            };
            if entry.path().extension().and_then(|value| value.to_str()) == Some("json") {
                published.push(entry)
            } else if !(name.starts_with('.') && name.contains(".tmp-")) {
                return Err("PROJECT_JOURNAL_INVALID");
            }
        }
        let mut entries = published;
        entries.sort_by_key(|entry| entry.file_name());
        let mut latest: Option<DurableProject> = None;
        for (expected, entry) in entries.into_iter().enumerate() {
            if entry.file_name().to_str() != Some(format!("{expected:020}.json").as_str()) {
                return Err("PROJECT_JOURNAL_INVALID");
            }
            let meta = fs::symlink_metadata(entry.path()).map_err(|_| "PROJECT_STATE_INVALID")?;
            if !meta.is_file() || super::path_security::is_redirect(&meta) || meta.len() > 2 * 1024 * 1024 {
                return Err("PROJECT_STATE_INVALID");
            }
            let project: DurableProject = serde_json::from_slice(
                &fs::read(entry.path()).map_err(|_| "PROJECT_STATE_INVALID")?,
            )
            .map_err(|_| "PROJECT_STATE_INVALID")?;
            if project.schema != SCHEMA || project.sequence != expected as u64 {
                return Err("PROJECT_JOURNAL_INVALID");
            }
            if let Some(previous) = &latest {
                if project.id != previous.id
                    || project.objective != previous.objective
                    || project.source_path != previous.source_path
                    || project.source_manifest != previous.source_manifest
                    || project.test_manifest != previous.test_manifest
                {
                    return Err("PROJECT_IDENTITY_CHANGED");
                }
            }
            latest = Some(project);
        }
        latest.ok_or("PROJECT_STATE_MISSING")
    }
    pub(crate) fn transition(
        &self,
        expected_sequence: u64,
        change: impl FnOnce(&mut DurableProject),
    ) -> Result<DurableProject, &'static str> {
        let mut project = self.load()?;
        if project.sequence != expected_sequence {
            return Err("STALE_PROJECT_TRANSITION");
        }
        change(&mut project);
        project.sequence = project
            .sequence
            .checked_add(1)
            .ok_or("PROJECT_SEQUENCE_EXHAUSTED")?;
        self.write(&project)?;
        Ok(project)
    }
}

pub(crate) fn validate_final_evidence(
    project: &DurableProject,
    source_manifest: &str,
    test_manifest: &str,
    independent_tests_green: bool,
) -> Result<(), &'static str> {
    if project.source_manifest != source_manifest {
        return Err("STALE_SOURCE_EVIDENCE");
    }
    if project.test_manifest != test_manifest {
        return Err("STALE_TEST_EVIDENCE");
    }
    if !independent_tests_green {
        return Err("FINAL_TEST_EVIDENCE_REJECTED");
    }
    if project
        .tasks
        .iter()
        .any(|task| task.status != TaskStatus::Completed)
    {
        return Err("TASKS_INCOMPLETE");
    }
    if project.tasks.iter().any(|task| {
        task.checkpoint.as_deref().is_none_or(|value| {
            value.len() != 40 || !value.bytes().all(|byte| byte.is_ascii_hexdigit())
        }) || task.evidence.as_deref().is_none_or(str::is_empty)
    }) {
        return Err("TASK_CHECKPOINT_EVIDENCE_REJECTED");
    }
    Ok(())
}

pub(crate) fn test_manifest_id(files: &[super::workspace::TestFile]) -> String {
    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new();
    for file in files {
        digest.update(file.path.as_bytes());
        digest.update([0]);
        digest.update(file.sha256.as_bytes());
        digest.update([0]);
    }
    format!("{:x}", digest.finalize())
}

pub(crate) fn task_map(tasks: &[DurableTask]) -> HashMap<String, usize> {
    tasks
        .iter()
        .enumerate()
        .map(|(index, task)| (task.id.clone(), index))
        .collect()
}
