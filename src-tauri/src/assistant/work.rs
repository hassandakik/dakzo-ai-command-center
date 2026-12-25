//! Everything a project keeps besides its files: one document per topic in
//! `project_data` and saved things with a state in `records`. One request type
//! and one tool entry lead to the modules behind them.
use super::{engine::{Project, Run}, scaffold, standards, suites, store::{self, R}, Assistant};
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Request {
    Standards { project_id: String },
    SaveStandards { project_id: String, rules: Vec<standards::Rule> },
    SuggestStandards { project_id: String },
    Earlier,
    LeaveOut { id: String },
    SandboxState { project_id: String },
    SandboxRun { project_id: String, folder: String, name: String, test: bool },
    SandboxStop {},
    Processes {},
    JoinTwins { project_id: String, path: String, name: String, report: String },
    Voice {},
    Understand { text: String },
    Listen { language: String },
    Dictate { language: String },
    StopListening {},
    Accounts { project_id: String },
    AllowRepository { project_id: String, remote: String, user: Option<String>, allow: bool },
    AddRemote { project_id: String, name: String, url: String },
    CheckRepository { project_id: String, remote: String },
    SaveAuthor { project_id: String, name: String, email: String },
    Builds {},
    StartBuild { idea: String, table: String, attachment: Option<String> },
    AnswerBuild { id: String, answers: Vec<String> },
    RetryBuild { id: String },
    PlanBuild { id: String, design: Value, kind: String, into: String },
    MakeBuild { id: String, approved: String },
    WalkBuild { id: String, step: usize, note: String },
    ForgetBuild { id: String },
    Improvements { project_id: String },
    SaveImprovement { project_id: String, name: String, text: String, points: Vec<String> },
    DraftImprovements { project_id: String },
    StartImprovement { id: String, report: String },
    DropImprovement { id: String },
    UndoImprovement { id: String },
    Roles {},
    Policy {},
    SavePolicy { version: i64, policy: Value, why: String, agreed: Vec<String> },
    Scope { conversation_id: String },
    SaveScope { conversation_id: String, goal: String, paths: Vec<String>, why: String, shared: bool },
    Similar { project_id: Option<String>, text: String },
    Urgent,
    RepairFirst { project_id: String, key: String, text: String },
    PassUrgent { project_id: String, key: String, on: bool },
    Better { id: String },
    DraftBetter { id: String },
    DecideBetter { id: String, sha256: String, accept: bool },
    ModelOffers,
    LookUpModel { name: String },
    DownloadModel { name: String, digest: String },
    StopDownload,
    EarlierModel { name: String },
    Cloud { project_id: String },
    CloudPreview { project_id: String, question: String, files: Vec<String> },
    CloudPrivate { project_id: String, paths: Vec<String> },
    CloudWords { project_id: String, out: Vec<String>, keep: Vec<String> },
    CloudLook { project_id: String, question: String, files: Vec<String> },
    CloudQueue { project_id: String, question: String, files: Vec<String>, digest: String, #[serde(default)] to: Vec<String> },
    Github {},
    GithubConnect { key: String },
    GithubDisconnect {},
    CreatePull { project_id: String },
    CloudConnect { service: String, key: String },
    CloudDisconnect { service: String },
    CloudModel { service: String, model: String },
    CloudLimit { dollars: i64 },
    CloudSimulate { provider: String, state: String },
    CloudCancel { id: String },
    CloudForget { id: String },
    CloudHere { id: String },
    Programs,
    AddProgram { path: String },
    RemoveProgram { id: String },
    Sites,
    AddSite { name: String },
    RemoveSite { id: String },
    OpenSite { id: String },
    ForgetSites,
    Calendar { from_ms: i64, to_ms: i64 },
    SaveEvent { id: Option<String>, event: super::calendar::Event },
    SaveEventFrom { id: String, at_ms: i64, event: Option<super::calendar::Event> },
    SaveEventDate { id: String, at_ms: i64, event: Option<super::calendar::Event>, leave_out: bool },
    DeleteEvent { id: String },
    ImportEvents { events: Vec<super::calendar::Event> },
    AllEvents,
    SaveCalendarFile { text: String },
    Permissions,
    SetPermission { key: String, project_id: Option<String>, on: bool },
    Councils,
    AskCouncil { question: String, models: Vec<String> },
    StopCouncil { id: String },
    BestAnswer { id: String, model: String },
    ForgetCouncil { id: String },
    Pull { project_id: String, base: Option<String>, report: Option<String> },
    ApprovePull { project_id: String, base: String, report: String, seal: String, title: String, text: String, anyway: bool },
    OpenPull { project_id: String },
    Findings { project_id: String },
    SaveFinding { project_id: String, name: String, severity: String, detail: String, steps: String, requirements: Vec<String>, key: Option<String> },
    AddEvidence { id: String, text: String, path: String },
    Dispute { id: String, reason: String },
    AnswerDispute { id: String, stands: bool, answer: String },
    RepairFinding { id: String, report: String },
    FindingTests { id: String },
    RepairedWithoutTest { id: String, reason: String },
    RecheckFinding { id: String },
    PointsFirst { project_id: String },
    SavePointsFirst { project_id: String, on: bool },
    Features { project_id: String },
    StartFeature { project_id: String, name: String, text: String, points: Vec<String>, report: String },
    DraftPlan { id: String },
    ApprovePlan { id: String, text: String },
    TestsFailedFirst { id: String },
    CloseFeature { id: String },
    Structure { project_id: String },
    SaveStructure { project_id: String, limits: super::structure::Limits },
    DraftTest { project_id: String, path: String, name: String, #[serde(default)] other: Option<(String, String)> },
    Coverage { project_id: String },
    DraftSuite { project_id: String, url: String, goal: String },
    SwitchOff { id: String },
    ProveTest { id: String, report: String },
    Refactor { project_id: String, path: String, name: String, report: String },
    SaveCriteria { conversation_id: String, criteria: Vec<super::criteria::Criterion> },
    ConfirmCriterion { conversation_id: String, id: String, note: String },
    Triggers {},
    PreviewTrigger { rule: super::triggers::Rule },
    SaveTrigger { id: Option<String>, name: String, prompt: String, mode: String, project_id: Option<String>, rule: super::triggers::Rule, catch_up: bool, enabled: bool },
    StartTrigger { id: String },
    DeleteTrigger { id: String },
    RouteQuality {},
    Benchmarks {},
    Benchmark { models: Vec<String> },
    StopBenchmark {},
    ChooseModel { role: String, model: Option<String> },
    Monitor {},
    SaveMonitor { on: bool },
    LookAround {},
    Milestones {},
    SaveMilestones { config: super::milestones::Config },
    ReportMilestone { goal_id: String },
    TaskReport { id: String, online: bool },
    TaskTests { id: String, path: String },
    SaveReport { id: String, name: String, text: String },
    Mending { project_id: String },
    SaveMending { project_id: String, on: bool },
    Mend { project_id: String },
    SettleReview { id: String, test: String, report: String, answer: String },
    Settlement { id: String },
    AddPackage { project_id: String, name: String, version: String, dev: bool, #[serde(default)] place: String },
    Software { project_id: String },
    RequestSoftware { project_id: String, name: String, why: String },
    DecideSoftware { id: String, state: String },
    Standing { project_id: Option<String> },
    GrantStanding { project_id: String, what: String, paths: Vec<String>, branch: String, most_lines: i64, uses: i64, days: i64 },
    RevokeStanding { id: String },
    Incidents {},
    ReleaseIncident { id: String },
    Audit { kind: String },
    Classes { project_id: String },
    SaveClasses { project_id: String, classes: super::classify::Classes },
    Adapters {},
    SaveAdapters { adapters: Vec<super::stacks::Stack> },
    Docs { project_id: String },
    WriteDocs { project_id: String, version: String },
    WriteDecision { project_id: String, title: String, context: String, decision: String, consequences: String },
    PlanApp { kind: String, name: String, into: String, requirements: Vec<String>, #[serde(default)] extras: scaffold::Extras },
    CreateApp { kind: String, name: String, into: String, requirements: Vec<String>, #[serde(default)] extras: scaffold::Extras, approved: String },
    Workspaces { project_id: String },
    NewWorkspace { project_id: String, task: String },
    AutoWorkspaces { project_id: String, on: bool },
    CloseWorkspace { id: String },
    Ci { project_id: String },
    WatchCi { project_id: String, on: bool },
    RunCi { project_id: String },
    FixCi { project_id: String, number: i64 },
    RerunCi { project_id: String, id: String, branch: String },
    Cleanup { project_id: String, report: String },
    RemoveUnused { project_id: String, report: String, chosen: Vec<String> },
    Merge { project_id: String },
    StartMerge { project_id: String, branch: String },
    SolveMerge { project_id: String },
    AbandonMerge { project_id: String },
    FinishMerge { project_id: String, seal: String, accept_doubts: bool, report: String },
    Updates { project_id: String },
    LookForUpdates { project_id: String },
    PrepareUpdate { project_id: String, name: String, to: String, #[serde(default)] place: String },
    Proposals { project_id: String },
    DecideProposal { id: String, approve: bool, without_review: Option<bool> },
    ReviewProposal { id: String },
    UndoProposal { id: String },
    CheckProposal { id: String, report: String },
    Suites { project_id: String },
    SaveSuite { project_id: String, id: Option<String>, suite: suites::Suite },
    RunSuite { project_id: String, id: String },
    DeleteSuite { project_id: String, id: String },
    Clone { from: String, into: String, #[serde(default)] user: Option<String> },
    Profile { project_id: String },
    MakeProfile { project_id: String },
    JudgeRule { project_id: String, id: String, real: Option<bool> },
}

/// The document of one topic, or null.
pub(super) fn data(db: &Connection, project: &str, kind: &str) -> R<Value> {
    let Some(row) = store::rows(db, "SELECT data FROM project_data WHERE project_id=?1 AND kind=?2", &[&project, &kind])?.pop() else { return Ok(Value::Null) };
    // Something unreadable must not look like "nothing decided".
    row["data"].as_str().and_then(|t| serde_json::from_str(t).ok()).ok_or("ASSISTANT_STORE_DAMAGED")
}
pub(super) fn put(db: &Connection, project: &str, kind: &str, data: &Value) -> R<()> {
    store::row(db, "SELECT id FROM projects WHERE id=?1", &[&project])?;
    store::exec(db, "INSERT INTO project_data VALUES(?1,?2,?3,?4) ON CONFLICT(project_id,kind) DO UPDATE SET data=?3,updated_ms=?4", &[&project, &kind, &data.to_string(), &store::now_ms()]).map(|_| ())
}

/// Turns a stored JSON column into the value it holds.
pub(super) fn unpack(row: &mut Value, key: &str) { let v = row[key].as_str().and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default(); row[key] = v }

impl super::Inner {
    /// Saves a file of a project that belongs to no chat; returns its id.
    pub(super) fn keep(&self, project: &str, name: &str, bytes: &[u8]) -> R<String> {
        let name = super::file_name(name)?;
        if bytes.len() > super::MAX_ATTACHMENT { return Err("FILE_TOO_LARGE") }
        let (id, dir) = (store::id(), self.dir.join("artifacts"));
        std::fs::create_dir_all(&dir).and_then(|_| super::vault::write(&dir.join(&id), bytes)).map_err(|_| "ARTIFACT_WRITE_FAILED")?;
        let db = self.db()?;
        store::exec(&db, "INSERT INTO artifacts(id,project_id,name,version,mime,size,sha256,created_ms) VALUES(?1,?2,?3,(SELECT COALESCE(MAX(version),0)+1 FROM artifacts WHERE project_id=?2 AND conversation_id IS NULL AND name=?3),?4,?5,?6,?7)",
            &[&id, &project, &name, &super::mime(&name), &(bytes.len() as i64), &super::files::sha(bytes), &store::now_ms()])?;
        Ok(id)
    }
}
impl Assistant {
    /// Regular work of these modules, once a minute.
    pub(super) fn work_tick(&self) { let _ = self.inner.db().and_then(|db| super::criteria::tidy(&db)); let _ = self.follow_ci(); let _ = self.watch_audit(); let _ = self.watch_urgent(); let _ = self.inner.db().and_then(|db| super::scope::tidy(&db)); let _ = self.watch_milestones(); let _ = self.cloud_tick(super::store::now_ms()); let _ = self.watch_around(super::store::now_ms()); }
    pub(super) fn work(&self, request: Request) -> R<Value> {
        use Request as Q;
        match request {
            Q::Standards { project_id } => self.standards(&project_id),
            Q::SaveStandards { project_id, rules } => self.save_standards(&project_id, rules),
            Q::Clone { from, into, user } => self.clone_project(&from, &into, user.as_deref()),
            Q::Profile { project_id } => self.project_profile(&project_id),
            Q::MakeProfile { project_id } => self.make_profile(&project_id),
            Q::JudgeRule { project_id, id, real } => self.judge_rule(&project_id, &id, real),
            Q::Suites { project_id } => self.suites(&project_id),
            Q::SaveSuite { project_id, id, suite } => self.save_suite(&project_id, id, suite),
            Q::RunSuite { project_id, id } => self.run_suite(&project_id, &id),
            Q::DeleteSuite { project_id, id } => self.delete_suite(&project_id, &id),
            Q::Proposals { project_id } => self.proposals(&project_id),
            Q::DecideProposal { id, approve, without_review } => self.decide_proposal(&id, approve, without_review == Some(true)),
            Q::ReviewProposal { id } => self.review_proposal(&id),
            Q::UndoProposal { id } => self.undo_proposal(&id),
            Q::CheckProposal { id, report } => self.check_proposal(&id, &report),
            Q::Updates { project_id } => self.updates(&project_id),
            Q::LookForUpdates { project_id } => self.look_for_updates(&project_id, &super::web::service),
            Q::PrepareUpdate { project_id, name, to, place } => if place.is_empty() { self.prepare_update(&project_id, &name, &to, &super::web::service) } else { self.prepare_other(&project_id, &place, &name, &to, &super::web::service) },
            Q::Merge { project_id } => self.merge_state(&project_id),
            Q::StartMerge { project_id, branch } => self.start_merge(&project_id, &branch),
            Q::SolveMerge { project_id } => self.solve_merge(&project_id),
            Q::AbandonMerge { project_id } => self.abandon_merge(&project_id),
            Q::FinishMerge { project_id, seal, accept_doubts, report } => self.finish_merge(&project_id, &seal, accept_doubts, &report),
            Q::Cleanup { project_id, report } => self.cleanup(&project_id, &report),
            Q::RemoveUnused { project_id, report, chosen } => self.remove_unused(&project_id, &report, &chosen),
            Q::Ci { project_id } => self.ci(&project_id),
            Q::WatchCi { project_id, on } => self.watch_ci(&project_id, on),
            Q::RunCi { project_id } => self.run_ci(&project_id),
            Q::FixCi { project_id, number } => self.fix_ci(&project_id, number),
            Q::RerunCi { project_id, id, branch } => self.rerun_ci(&project_id, &id, &branch),
            Q::Workspaces { project_id } => self.workspaces(&project_id),
            Q::NewWorkspace { project_id, task } => self.new_workspace(&project_id, &task),
            Q::AutoWorkspaces { project_id, on } => self.auto_workspaces(&project_id, on),
            Q::CloseWorkspace { id } => self.close_workspace(&id),
            Q::PlanApp { kind, name, into, requirements, extras } => self.plan_app(&kind, &name, &into, &requirements, &extras),
            Q::CreateApp { kind, name, into, requirements, extras, approved } => self.create_app(&kind, &name, &into, &requirements, &extras, &approved),
            Q::Docs { project_id } => self.docs(&project_id),
            Q::WriteDocs { project_id, version } => self.write_docs(&project_id, &version),
            Q::WriteDecision { project_id, title, context, decision, consequences } => self.write_decision(&project_id, &title, &context, &decision, &consequences),
            Q::Adapters {} => Ok(json!({"own":super::stacks::own(&*self.inner.db()?)?,"built_in":super::stacks::built_in()})),
            Q::SaveAdapters { adapters } => super::stacks::save(&*self.inner.db()?, adapters).map(|()| Value::Null),
            Q::Classes { project_id } => self.classes(&project_id),
            Q::SaveClasses { project_id, classes } => self.save_classes(&project_id, classes),
            Q::Incidents {} => self.incidents(),
            Q::ReleaseIncident { id } => self.release_incident(&id),
            Q::Audit { kind } => self.audit(&kind),
            Q::Standing { project_id } => self.standing(project_id.as_deref()),
            Q::GrantStanding { project_id, what, paths, branch, most_lines, uses, days } => self.grant_standing(&project_id, &what, &paths, &branch, most_lines, uses, days),
            Q::RevokeStanding { id } => self.revoke_standing(&id),
            Q::AddPackage { project_id, name, version, dev, place } => if place.is_empty() { self.add_package(&project_id, None, &name, &version, dev, &super::web::service) } else { self.add_other(&project_id, None, &place, &name, &version, dev, &super::web::service) },
            Q::Software { project_id } => self.software(&project_id),
            Q::RequestSoftware { project_id, name, why } => self.request_software(&project_id, None, &name, &why),
            Q::DecideSoftware { id, state } => self.decide_software(&id, &state),
            Q::SettleReview { id, test, report, answer } => self.settle_review(&id, &test, &report, &answer),
            Q::Settlement { id } => self.settlement(&id),
            Q::Mending { project_id } => self.mending(&project_id),
            Q::SaveMending { project_id, on } => self.save_mending(&project_id, on),
            Q::Mend { project_id } => self.mend(&project_id, &super::web::service),
            Q::TaskReport { id, online } => { let signed = |url: &str, body: Option<&Value>| self.signed(url, body, &super::web::service); self.task_report(&id, if online { Some(&signed) } else { None }) }
            Q::TaskTests { id, path } => self.task_tests(&id, &path),
            Q::SaveReport { id, name, text } => self.save_report(&id, &name, &text),
            Q::Milestones {} => self.milestones(),
            Q::SaveMilestones { config } => self.save_milestones(config),
            Q::ReportMilestone { goal_id } => self.report_milestone(&goal_id),
            Q::Monitor {} => self.monitor(),
            Q::SaveMonitor { on } => self.save_monitor(on),
            Q::LookAround {} => { self.look_around()?; self.monitor() }
            Q::Benchmarks {} => self.benchmarks(),
            Q::Benchmark { models } => self.benchmark(models),
            Q::StopBenchmark {} => self.stop_benchmark(),
            Q::ChooseModel { role, model } => self.choose_model(&role, model.as_deref()),
            Q::RouteQuality {} => self.route_quality(),
            Q::Triggers {} => self.triggers(),
            Q::PreviewTrigger { rule } => self.preview_trigger(&rule),
            Q::SaveTrigger { id, name, prompt, mode, project_id, rule, catch_up, enabled } => self.save_trigger(id, &name, &prompt, &mode, project_id.as_deref(), &rule, catch_up, enabled),
            Q::StartTrigger { id } => self.start_trigger(&id),
            Q::DeleteTrigger { id } => self.delete_trigger(&id),
            Q::SaveCriteria { conversation_id, criteria } => self.save_criteria(&conversation_id, criteria),
            Q::ConfirmCriterion { conversation_id, id, note } => self.confirm_criterion(&conversation_id, &id, &note),
            Q::Structure { project_id } => self.structure(&project_id),
            Q::SaveStructure { project_id, limits } => self.save_structure(&project_id, limits),
            Q::DraftTest { project_id, path, name, other } => self.draft_test(&project_id, &path, &name, other),
            Q::Coverage { project_id } => self.coverage(&project_id),
            Q::DraftSuite { project_id, url, goal } => self.draft_suite(&project_id, &url, &goal),
            Q::SwitchOff { id } => self.switch_off(&id),
            Q::ProveTest { id, report } => self.prove_test(&id, &report),
            Q::Refactor { project_id, path, name, report } => self.refactor(&project_id, &path, &name, &report),
            Q::Features { project_id } => self.features(&project_id),
            Q::StartFeature { project_id, name, text, points, report } => self.start_feature(&project_id, &name, &text, &points, &report),
            Q::DraftPlan { id } => self.draft_plan(&id),
            Q::ApprovePlan { id, text } => self.approve_plan(&id, &text),
            Q::TestsFailedFirst { id } => self.tests_failed_first(&id),
            Q::CloseFeature { id } => self.close_feature(&id),
            Q::PointsFirst { project_id } => self.points_first(&project_id),
            Q::SavePointsFirst { project_id, on } => self.save_points_first(&project_id, on),
            Q::Findings { project_id } => self.findings(&project_id),
            Q::SaveFinding { project_id, name, severity, detail, steps, requirements, key } => self.save_finding(&project_id, &name, &severity, &detail, &steps, &requirements, key.as_deref()),
            Q::AddEvidence { id, text, path } => self.add_evidence(&id, &text, &path),
            Q::Dispute { id, reason } => self.dispute(&id, &reason),
            Q::AnswerDispute { id, stands, answer } => self.answer_dispute(&id, stands, &answer),
            Q::RepairFinding { id, report } => self.repair_finding(&id, &report),
            Q::FindingTests { id } => self.finding_tests(&id),
            Q::RepairedWithoutTest { id, reason } => self.repaired_without_test(&id, &reason),
            Q::RecheckFinding { id } => self.recheck_finding(&id),
            Q::Pull { project_id, base, report } => self.pull(&project_id, base.as_deref(), report.as_deref()),
            Q::ApprovePull { project_id, base, report, seal, title, text, anyway } => self.approve_pull(&project_id, &base, &report, &seal, &title, &text, anyway),
            Q::OpenPull { project_id } => self.open_pull(&project_id),
            Q::Councils => self.councils(),
            Q::AskCouncil { question, models } => self.ask_council(&question, &models),
            Q::StopCouncil { id } => self.stop_council(&id),
            Q::BestAnswer { id, model } => self.best_answer(&id, &model),
            Q::ForgetCouncil { id } => self.forget_council(&id),
            Q::Permissions => self.permissions(),
            Q::SetPermission { key, project_id, on } => self.set_permission(&key, project_id.as_deref(), on),
            Q::Calendar { from_ms, to_ms } => self.calendar(from_ms, to_ms),
            Q::SaveEventFrom { id, at_ms, event } => self.save_event_from(&id, at_ms, event),
            Q::SaveEventDate { id, at_ms, event, leave_out } => self.save_event_date(&id, at_ms, event, leave_out),
            Q::SaveEvent { id, event } => self.save_event(id.as_deref(), event),
            Q::DeleteEvent { id } => self.delete_event(&id),
            Q::ImportEvents { events } => self.import_events(events),
            Q::AllEvents => self.all_events(),
            Q::SaveCalendarFile { text } => self.save_calendar_file(&text),
            Q::Programs => self.programs(),
            Q::AddProgram { path } => self.add_program(&path),
            Q::RemoveProgram { id } => self.remove_program(&id),
            Q::Sites => self.sites(),
            Q::AddSite { name } => self.add_site(&name),
            Q::RemoveSite { id } => self.remove_site(&id),
            Q::OpenSite { id } => self.open_site(&id),
            Q::ForgetSites => self.forget_sites(),
            Q::Cloud { project_id } => self.cloud(&project_id),
            Q::CloudPreview { project_id, question, files } => self.cloud_preview(&project_id, &question, &files),
            Q::CloudPrivate { project_id, paths } => self.cloud_private(&project_id, &paths),
            Q::CloudWords { project_id, out, keep } => self.cloud_words(&project_id, &out, &keep),
            Q::CloudLook { project_id, question, files } => self.cloud_look(&project_id, &question, &files),
            Q::CloudQueue { project_id, question, files, digest, to } => self.cloud_queue(&project_id, &question, &files, &digest, &to),
            Q::Github {} => self.github_state(),
            Q::GithubConnect { key } => self.github_connect(&key),
            Q::GithubDisconnect {} => self.github_disconnect(),
            Q::CreatePull { project_id } => self.create_pull(&project_id),
            Q::CloudConnect { service, key } => self.online_connect(&service, &key),
            Q::CloudDisconnect { service } => self.online_disconnect(&service),
            Q::CloudModel { service, model } => self.online_model(&service, &model),
            Q::CloudLimit { dollars } => self.online_limit(dollars),
            Q::CloudSimulate { provider, state } => self.cloud_simulate(&provider, &state),
            Q::CloudCancel { id } => self.cloud_cancel(&id),
            Q::CloudForget { id } => self.cloud_forget(&id),
            Q::CloudHere { id } => self.cloud_here(&id),
            Q::ModelOffers => self.offers(),
            Q::LookUpModel { name } => self.look_up_model(&name),
            Q::DownloadModel { name, digest } => self.download_model(&name, &digest),
            Q::StopDownload => self.stop_download(),
            Q::EarlierModel { name } => self.earlier_model(&name),
            Q::Better { id } => self.better(&id),
            Q::DraftBetter { id } => self.draft_better(&id),
            Q::DecideBetter { id, sha256, accept } => self.decide_better(&id, &sha256, accept),
            Q::Urgent => self.urgent(),
            Q::RepairFirst { project_id, key, text } => self.repair_first(&project_id, &key, &text),
            Q::PassUrgent { project_id, key, on } => self.pass_urgent(&project_id, &key, on),
            Q::Similar { project_id, text } => self.similar(project_id.as_deref().filter(|p| !p.is_empty()), &text),
            Q::Scope { conversation_id } => self.scope(&conversation_id),
            Q::SaveScope { conversation_id, goal, paths, why, shared } => self.save_scope(&conversation_id, &goal, &paths, &why, shared),
            Q::Policy {} => self.policy(),
            Q::SavePolicy { version, policy, why, agreed } => self.save_policy(version, policy, &why, &agreed),
            Q::Roles {} => Ok(self.roles()),
            Q::Improvements { project_id } => self.improvements(&project_id),
            Q::SaveImprovement { project_id, name, text, points } => self.save_improvement(&project_id, &name, &text, &points),
            Q::DraftImprovements { project_id } => self.draft_improvements(&project_id),
            Q::StartImprovement { id, report } => self.start_improvement(&id, &report),
            Q::DropImprovement { id } => self.drop_improvement(&id),
            Q::UndoImprovement { id } => self.undo_improvement(&id),
            Q::Builds {} => self.builds(),
            Q::StartBuild { idea, table, attachment } => self.start_build(&idea, &table, attachment.as_deref()),
            Q::AnswerBuild { id, answers } => self.answer_build(&id, &answers),
            Q::RetryBuild { id } => self.retry_build(&id),
            Q::PlanBuild { id, design, kind, into } => self.plan_build(&id, &design, &kind, &into),
            Q::MakeBuild { id, approved } => self.make_build(&id, &approved),
            Q::WalkBuild { id, step, note } => self.walk_build(&id, step, &note),
            Q::ForgetBuild { id } => self.forget_build(&id),
            Q::Accounts { project_id } => self.accounts(&project_id),
            Q::AllowRepository { project_id, remote, user, allow } => self.allow_repository(&project_id, &remote, user.as_deref(), allow),
            Q::AddRemote { project_id, name, url } => self.add_remote(&project_id, &name, &url),
            Q::CheckRepository { project_id, remote } => self.check_repository(&project_id, &remote),
            Q::SaveAuthor { project_id, name, email } => self.save_author(&project_id, &name, &email),
            Q::Voice {} => self.voice(),
            Q::Understand { text } => self.understand(&text),
            Q::Listen { language } => self.listen(&language, false),
            Q::Dictate { language } => self.listen(&language, true),
            Q::StopListening {} => self.stop_listening(),
            Q::JoinTwins { project_id, path, name, report } => self.join_twins(&project_id, &path, &name, &report),
            Q::Processes {} => Ok(self.processes()),
            Q::SandboxState { project_id } => self.sandbox_state(&project_id),
            Q::SandboxRun { project_id, folder, name, test } => self.sandbox_run(&project_id, &folder, &name, test),
            Q::SandboxStop {} => self.sandbox_stop(),
            Q::Earlier => self.earlier(),
            Q::LeaveOut { id } => self.leave_out(&id),
            Q::SuggestStandards { project_id } => standards::suggest(&self.project_root(&project_id)?),
        }
    }
}

/// Tools of these modules for a chat task.
pub(super) fn tools(mode: &str, _project: &Project) -> Vec<Value> {
    let tool = |name: &str, description: &str, properties: Value, required: &[&str]| json!({"type":"function","function":{"name":name,"description":description,"parameters":{"type":"object","properties":properties,"required":required}}});
    let mut all = vec![];
    if mode != "ask" { all.push(tool("check_standards", "Check the project against the owner's coding standards and architecture rules.", json!({}), &[])) }
    if mode == "execute" { all.push(tool("run_browser_tests", "Run a browser test suite the owner saved for this project. Give its name; without one the names are listed. Needs the owner's approval.", json!({"name":{"type":"string"}}), &[])) }
    all.push(tool("read_checks", "Read the newest result and log of the project's practice checks (simulated CI), with the diagnosis.", json!({}), &[]));
    if mode == "execute" {
        all.push(tool("add_package", "Prepare adding one public npm, Rust or Python package. It is verified first and then waits for the owner, unless the owner named it in advance.", json!({"name":{"type":"string"},"version":{"type":"string","description":"range, empty for the newest"},"system":{"type":"string","enum":["npm","cargo","pip"]},"dev":{"type":"boolean"}}), &["name"]));
        all.push(tool("request_software", "Tell the owner that software is missing on this computer. DAKZO never installs it.", json!({"name":{"type":"string"},"why":{"type":"string"}}), &["name", "why"]));
    }
    all
}
impl Run {
    pub(super) fn work_tool(&mut self, name: &str, args: &Value, p: &Project, _model: &str) -> Result<String, String> {
        match name {
            "check_standards" => {
                let a = self.begin("review", "DAKZO", "Checking the coding standards", "")?;
                let rules = standards::of(&*self.inner.db()?, &p.id)?;
                self.close(a, standards::check(&p.root, &rules, &|| self.stopped().is_some()).map(|(found, cut)| if rules.is_empty() { "The owner has set no standards.".into() } else if found.is_empty() { "All standards are met.".into() } else { format!("{} violation(s){}:\n{}", found.len(), if cut { ", list cut" } else { "" }, standards::listed(&found)) }))
            }
            "run_browser_tests" => {
                let wanted = args["name"].as_str().unwrap_or("").trim().to_owned();
                let Ok((id, suite)) = suites::find(&self.inner, &p.id, &wanted) else {
                    let names = store::rows(&*self.inner.db()?, "SELECT name FROM records WHERE project_id=?1 AND kind='suite'", &[&p.id])?;
                    return Ok(if names.is_empty() { "The owner has saved no browser tests for this project.".into() } else { format!("Saved suites: {}", names.iter().filter_map(|n| n["name"].as_str()).collect::<Vec<_>>().join(", ")) });
                };
                self.approval("browser", "Run saved browser tests", "Runs these steps on an app on this computer, which may change that app's own data. The browser has an empty profile and cannot reach other sites.", json!({"files":suites::plan(&suite)}))?;
                self.guard()?;
                let a = self.begin("browser", "Browser", "Running saved browser tests", &wanted)?;
                self.close(a, suites::run(&self.inner, &p.id, &id, &suite, &|| self.stopped().is_some()).map(|r| {
                    let cases = r["cases"].as_array().map(Vec::as_slice).unwrap_or_default();
                    let first = if !cases.is_empty() && cases.iter().all(|c| c["passed"] == true) { super::proof::PASSED } else { super::proof::FAILED };
                    std::iter::once(format!("{first}\n")).chain(cases.iter().map(|c| format!("{} {}\n{}\n", if c["passed"] == true { "PASSED" } else { "FAILED" }, c["name"].as_str().unwrap_or(""), super::files::clip(c["text"].as_str().unwrap_or(""), 2500)))).collect()
                }))
            }
            "read_checks" => { let a = self.begin("review", "DAKZO", "Reading the check results", "")?; self.close(a, super::ci::told(&self.inner, &p.id)) }
            "add_package" => {
                let (name, version) = (args["name"].as_str().unwrap_or(""), args["version"].as_str().unwrap_or(""));
                let me = Assistant { inner: self.inner.clone() };
                let place = me.package_kind(&p.id, args["system"].as_str().unwrap_or(""));
                let a = self.begin("review", place.split(':').next().filter(|s| !s.is_empty()).unwrap_or("npm"), &format!("Verifying the package {}", super::files::clip(name, 100)), "")?;
                self.close(a, (if place.is_empty() { me.add_package(&p.id, Some(&self.conversation), name, version, args["dev"] == true, &super::web::service) } else { me.add_other(&p.id, Some(&self.conversation), &place, name, version, args["dev"] == true, &super::web::service) }).map(|r| if r["applied"] == true { "Verified and added to the project's package files under the owner's standing permission.".to_owned() } else { "Verified and prepared. It waits for the owner's approval under Project tools; nothing was changed yet.".to_owned() }))
            }
            "request_software" => {
                let a = self.begin("review", "DAKZO", "Asking for software on this computer", args["name"].as_str().unwrap_or(""))?;
                let me = Assistant { inner: self.inner.clone() };
                self.close(a, me.request_software(&p.id, Some(&self.conversation), args["name"].as_str().unwrap_or(""), args["why"].as_str().unwrap_or("")).map(|_| "Noted for the owner. Nothing was installed. Continue without it or stop.".to_owned()))
            }
            _ => Err("Unknown tool.".into()),
        }
    }
}
