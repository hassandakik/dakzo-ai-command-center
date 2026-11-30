use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{path::Path, process::Command};

mod live_transport;

const PARENT_DEBUG_PROPOSAL_SHA256: &str =
    "2cf9bc13a140e48bd04a070f8eea92dae3dd9350fdf230989aa8e7932b2354ec";
const LOCAL_ONLY_REMOTE: &str = "mock://local-only";

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
struct LocalGitEvidence {
    parent_debug_proposal_sha256: String,
    commit: String,
    tree: String,
    remote: String,
    transmitted: bool,
    pushed: bool,
    merged: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
struct MockPullRequest {
    state: String,
    transmitted: bool,
    commit: String,
    tree: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
struct LocalGitPackage {
    schema: u32,
    status: String,
    parent_debug_proposal_sha256: String,
    commit: String,
    tree: String,
    remote: String,
    mock_pr: MockPullRequest,
    push_authorized: bool,
    merge_authorized: bool,
    deploy_authorized: bool,
}

fn is_lower_hex_identity(value: &str) -> bool {
    value.len() == 40
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn package(evidence: LocalGitEvidence) -> Result<LocalGitPackage, &'static str> {
    package_bound(evidence, PARENT_DEBUG_PROPOSAL_SHA256)
}

fn package_bound(evidence: LocalGitEvidence, verified_parent: &str) -> Result<LocalGitPackage, &'static str> {
    if !super::hash_ok(verified_parent) || evidence.parent_debug_proposal_sha256 != verified_parent {
        return Err("unexpected parent debug proposal");
    }
    if evidence.remote != LOCAL_ONLY_REMOTE {
        return Err("only the inert local mock remote is allowed");
    }
    if evidence.transmitted || evidence.pushed || evidence.merged {
        return Err("external Git side effects are forbidden");
    }
    if !is_lower_hex_identity(&evidence.commit) || !is_lower_hex_identity(&evidence.tree) {
        return Err("invalid Git identity");
    }

    Ok(LocalGitPackage {
        schema: 1,
        status: "LOCAL_GIT_PACKAGE_VERIFIED".into(),
        parent_debug_proposal_sha256: evidence.parent_debug_proposal_sha256,
        commit: evidence.commit.clone(),
        tree: evidence.tree.clone(),
        remote: evidence.remote,
        mock_pr: MockPullRequest {
            state: "not_created".into(),
            transmitted: false,
            commit: evidence.commit,
            tree: evidence.tree,
        },
        push_authorized: false,
        merge_authorized: false,
        deploy_authorized: false,
    })
}

fn verify(candidate: &LocalGitPackage) -> Result<(), &'static str> {
    let expected = package(LocalGitEvidence {
        parent_debug_proposal_sha256: candidate.parent_debug_proposal_sha256.clone(),
        commit: candidate.commit.clone(),
        tree: candidate.tree.clone(),
        remote: candidate.remote.clone(),
        transmitted: candidate.mock_pr.transmitted,
        pushed: candidate.push_authorized,
        merged: candidate.merge_authorized,
    })?;
    if candidate == &expected {
        Ok(())
    } else {
        Err("local Git package was mutated")
    }
}

// Phase 10E uses the accepted 10D mock-plan reconstruction, never transport.
pub(super) fn verified_mock_plan(repo: &Path, commit: &str, tree: &str, body: &[u8], hook: &[u8]) -> super::R<serde_json::Value> {
    let diff = live_transport::local_diff(repo, commit)?;
    let plan = live_transport::SharedPlan::new(repo, commit.into(), tree.into(), &diff, body, hook)?;
    Ok(serde_json::to_value(plan)?)
}

// Recompute the exact mock requests and known mock response from the
// accepted transport protocol, without invoking Transport::send.
pub(super) fn verified_mock_journal_hashes(plan:&serde_json::Value,body:&[u8])->super::R<(Vec<String>,String)>{
    let p:live_transport::SharedPlan=serde_json::from_value(plan.clone())?;
    let branch=live_transport::branch_request(&p.branch,&p.commit)?;
    let pr=live_transport::Request{method:"POST".into(),path:format!("/repositories/{}/pulls",p.repository_id),body:String::from_utf8(body.to_vec())?,expected_status:201};
    let response=live_transport::Response{status:201,body:"{}".into(),timed_out:false,transmitted:true};
    Ok((vec![super::sha(&serde_json::to_vec(&branch)?),super::sha(&serde_json::to_vec(&pr)?)],super::sha(&serde_json::to_vec(&response)?)))
}

// New local-only packaging adapter. The workflow must first verify the actual
// named-test observation and the 10C lifecycle. No caller-selected commands,
// remote URL or paths are accepted by the workflow's owner entrypoints.
pub(super) fn package_verified_repair(repo: &Path, parent: &str, validation: &super::TestResult,
    baseline: &str, commit: &str, tree: &str, expected_bytes: &[u8]) -> super::R<serde_json::Value> {
    use super::workflow::{git, git_text};
    if !validation.passed || *validation != super::TestResult::new(super::Target::Ids, validation.observation.clone())?
        || !super::commit_ok(baseline) || !super::commit_ok(commit) || !super::commit_ok(tree)
        || git_text(repo, &["rev-parse", &format!("{commit}^{{tree}}")])? != tree
        || git_text(repo, &["rev-parse", &format!("{commit}^")])? != baseline
        || git_text(repo, &["diff-tree", "--no-commit-id", "--name-status", "-r", commit])? != "M\tsrc-tauri/src/repository_review.rs"
        || git(repo, &["show", &format!("{commit}:src-tauri/src/repository_review.rs")])?.as_slice() != expected_bytes
        || !git(repo, &["remote"])?.is_empty() { return Err(super::rejected().into()); }
    let evidence = LocalGitEvidence { parent_debug_proposal_sha256: parent.into(), commit: commit.into(), tree: tree.into(),
        remote: LOCAL_ONLY_REMOTE.into(), transmitted: false, pushed: false, merged: false };
    Ok(serde_json::to_value(package_bound(evidence, parent)?)?)
}

const LIVE_SLUG: &str = "Hassan-Merhi/dakzo-integration-sandbox";
const LIVE_OWNER_ID: u64 = 241_374_101;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
struct LiveRepositoryPin {
    repository_id: u64,
    owner_id: u64,
    slug: String,
    private: bool,
    default_branch: String,
    main_sha: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
struct LiveOperationPlan {
    pin: LiveRepositoryPin,
    branch: String,
    commit: String,
    tree: String,
    diff_sha256: String,
    title: String,
    body_sha256: String,
    expires_unix: u64,
    actions: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
struct JournalAction {
    action: String,
    state: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
struct LiveJournal {
    status: String,
    approval_sha256: String,
    actions: Vec<JournalAction>,
    network_started: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
struct LiveReadback {
    repository_id: u64,
    main_sha: String,
    branch: String,
    branch_sha: String,
    commit: String,
    tree: String,
    diff_sha256: String,
    changed_files: Vec<String>,
    pr_number: u64,
    pr_base: String,
    pr_head: String,
    pr_url: String,
    merged: bool,
}

fn valid_live_plan(plan: &LiveOperationPlan) -> bool {
    plan.pin.repository_id > 0
        && plan.pin.owner_id == LIVE_OWNER_ID
        && plan.pin.slug == LIVE_SLUG
        && plan.pin.private
        && plan.pin.default_branch == "main"
        && is_lower_hex_identity(&plan.pin.main_sha)
        && plan.branch.starts_with("dakzo/phase10d-")
        && plan.branch.len() == 27
        && is_lower_hex_identity(&plan.commit)
        && is_lower_hex_identity(&plan.tree)
        && plan.diff_sha256.len() == 64
        && plan.body_sha256.len() == 64
        && plan.title == "DAKZO Phase 10D benign fixture"
        && plan.actions == ["push_new_branch", "create_pull_request"]
}

fn live_plan_digest(
    plan: &LiveOperationPlan,
    configured_repository_id: Option<u64>,
) -> Result<String, &'static str> {
    if !valid_live_plan(plan) || configured_repository_id != Some(plan.pin.repository_id) {
        return Err("live plan rejected");
    }
    let bytes = serde_json::to_vec(plan).map_err(|_| "live plan serialization failed")?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}

fn git_output(repo: &Path, args: &[&str]) -> Result<Vec<u8>, &'static str> {
    let output = Command::new("git")
        .current_dir(repo)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(args)
        .output()
        .map_err(|_| "Git object adapter unavailable")?;
    if !output.status.success() {
        return Err("Git object verification failed");
    }
    Ok(output.stdout)
}

fn verify_local_live_inputs(
    repo: &Path,
    plan: &LiveOperationPlan,
    expected_fixture: &[u8],
    pr_body: &[u8],
) -> Result<(), &'static str> {
    if !valid_live_plan(plan) || expected_fixture.len() > 4096 || pr_body.len() > 16 * 1024 {
        return Err("live inputs rejected");
    }
    git_output(repo, &["cat-file", "-e", &format!("{}^{{commit}}", plan.commit)])?;
    git_output(repo, &["cat-file", "-e", &format!("{}^{{tree}}", plan.tree)])?;
    let actual_tree = String::from_utf8(git_output(repo, &["rev-parse", &format!("{}^{{tree}}", plan.commit)])?)
        .map_err(|_| "Git tree encoding rejected")?;
    if actual_tree.trim() != plan.tree {
        return Err("commit tree mismatch");
    }
    let fixture = git_output(repo, &["show", &format!("{}:fixture.txt", plan.commit)])?;
    if fixture != expected_fixture {
        return Err("fixture bytes mismatch");
    }
    let names = git_output(repo, &["diff-tree", "--root", "--no-commit-id", "--name-only", "-r", &plan.commit])?;
    if names != b"fixture.txt\n" {
        return Err("unexpected changed files");
    }
    let diff = git_output(repo, &["diff-tree", "--root", "--patch", "--no-color", "--no-ext-diff", &plan.commit, "--", "fixture.txt"])?;
    if format!("{:x}", Sha256::digest(&diff)) != plan.diff_sha256
        || format!("{:x}", Sha256::digest(pr_body)) != plan.body_sha256
    {
        return Err("approved content digest mismatch");
    }
    Ok(())
}

fn authorize_live(
    plan: &LiveOperationPlan,
    approved_sha256: &str,
    now_unix: u64,
    credential_available: bool,
    configured_repository_id: Option<u64>,
) -> Result<LiveJournal, &'static str> {
    let expected = live_plan_digest(plan, configured_repository_id)?;
    if !credential_available || approved_sha256 != expected || now_unix > plan.expires_unix {
        return Err("live approval rejected");
    }
    Ok(LiveJournal {
        status: "LIVE_GITHUB_APPROVED_NOT_EXECUTED".into(),
        approval_sha256: expected,
        actions: plan
            .actions
            .iter()
            .map(|action| JournalAction {
                action: action.clone(),
                state: "prepared".into(),
            })
            .collect(),
        network_started: false,
    })
}

fn next_live_action(journal: &LiveJournal) -> Result<&str, &'static str> {
    if journal.network_started || journal.actions.iter().any(|a| a.state == "unknown") {
        return Err("live operation outcome uncertain");
    }
    let position = journal.actions.iter().position(|a| a.state == "prepared");
    let index = position.ok_or("live operation complete")?;
    if journal.actions[..index]
        .iter()
        .any(|a| a.state != "completed")
        || journal.actions[index + 1..]
            .iter()
            .any(|a| a.state != "prepared")
    {
        return Err("live journal order rejected");
    }
    Ok(&journal.actions[index].action)
}

fn verify_live_readback(
    plan: &LiveOperationPlan,
    readback: &LiveReadback,
) -> Result<(), &'static str> {
    let expected_url = format!("https://github.com/{LIVE_SLUG}/pull/{}", readback.pr_number);
    if !valid_live_plan(plan)
        || readback.repository_id != plan.pin.repository_id
        || readback.main_sha != plan.pin.main_sha
        || readback.branch != plan.branch
        || readback.branch_sha != plan.commit
        || readback.commit != plan.commit
        || readback.tree != plan.tree
        || readback.diff_sha256 != plan.diff_sha256
        || readback.changed_files != ["fixture.txt"]
        || readback.pr_number == 0
        || readback.pr_base != "main"
        || readback.pr_head != plan.branch
        || readback.pr_url != expected_url
        || readback.merged
    {
        return Err("live readback rejected");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, process::Command};
    use uuid::Uuid;

    fn local() -> LocalGitEvidence {
        LocalGitEvidence {
            parent_debug_proposal_sha256:
                "2cf9bc13a140e48bd04a070f8eea92dae3dd9350fdf230989aa8e7932b2354ec".into(),
            commit: "1".repeat(40),
            tree: "2".repeat(40),
            remote: "mock://local-only".into(),
            transmitted: false,
            pushed: false,
            merged: false,
        }
    }

    #[test]
    fn local_commit_and_mock_pr_are_evidence_only() {
        let package = package(local()).unwrap();
        assert_eq!(package.status, "LOCAL_GIT_PACKAGE_VERIFIED");
        assert_eq!(package.mock_pr.state, "not_created");
        assert!(
            !package.mock_pr.transmitted && !package.push_authorized && !package.merge_authorized
        );
        assert!(verify(&package).is_ok());
    }

    #[test]
    fn network_remote_or_external_side_effect_is_rejected() {
        for mutation in 0..4 {
            let mut evidence = local();
            match mutation {
                0 => evidence.remote = "https://github.com/example/repo".into(),
                1 => evidence.transmitted = true,
                2 => evidence.pushed = true,
                _ => evidence.merged = true,
            }
            assert!(package(evidence).is_err());
        }
    }

    #[test]
    fn changed_parent_or_invalid_git_identity_is_rejected() {
        let mut evidence = local();
        evidence.parent_debug_proposal_sha256 = "0".repeat(64);
        assert!(package(evidence).is_err());
        let mut evidence = local();
        evidence.commit = "not-a-commit".into();
        assert!(package(evidence).is_err());
    }

    #[test]
    fn mutated_mock_pr_does_not_verify() {
        let mut package = package(local()).unwrap();
        package.mock_pr.state = "open".into();
        assert!(verify(&package).is_err());
    }

    fn pin() -> LiveRepositoryPin {
        LiveRepositoryPin {
            repository_id: 424242,
            owner_id: 241374101,
            slug: "Hassan-Merhi/dakzo-integration-sandbox".into(),
            private: true,
            default_branch: "main".into(),
            main_sha: "a".repeat(40),
        }
    }

    fn live_plan() -> LiveOperationPlan {
        LiveOperationPlan {
            pin: pin(),
            branch: "dakzo/phase10d-0123456789ab".into(),
            commit: "b".repeat(40),
            tree: "c".repeat(40),
            diff_sha256: "d".repeat(64),
            title: "DAKZO Phase 10D benign fixture".into(),
            body_sha256: "e".repeat(64),
            expires_unix: 2_000_000_000,
            actions: vec!["push_new_branch".into(), "create_pull_request".into()],
        }
    }

    #[test]
    fn live_plan_requires_exact_pin_credential_and_unexpired_approval() {
        let plan = live_plan();
        let digest = live_plan_digest(&plan, Some(424242)).unwrap();
        let journal = authorize_live(&plan, &digest, 1_900_000_000, true, Some(424242)).unwrap();
        assert_eq!(journal.status, "LIVE_GITHUB_APPROVED_NOT_EXECUTED");
        assert_eq!(journal.actions.len(), 2);
        assert!(journal.actions.iter().all(|a| a.state == "prepared"));
        assert!(!journal.network_started);
    }

    #[test]
    fn missing_pin_credential_stale_digest_expiry_and_wrong_repo_fail_closed() {
        let plan = live_plan();
        let digest = live_plan_digest(&plan, Some(424242)).unwrap();
        assert!(authorize_live(&plan, &digest, 1_900_000_000, false, Some(424242)).is_err());
        assert!(authorize_live(&plan, &"0".repeat(64), 1_900_000_000, true, Some(424242)).is_err());
        assert!(authorize_live(&plan, &digest, 2_000_000_001, true, Some(424242)).is_err());
        assert!(authorize_live(&plan, &digest, 1_900_000_000, true, None).is_err());
        assert!(authorize_live(&plan, &digest, 1_900_000_000, true, Some(7)).is_err());
        let mut wrong = plan.clone();
        wrong.pin.slug = "Hassan-Merhi/production".into();
        assert!(live_plan_digest(&wrong, Some(424242)).is_err());
        let mut public = plan.clone();
        public.pin.private = false;
        assert!(live_plan_digest(&public, Some(424242)).is_err());
    }

    #[test]
    fn independent_readback_binds_branch_commit_tree_diff_and_pr() {
        let plan = live_plan();
        let readback = LiveReadback {
            repository_id: 424242,
            main_sha: "a".repeat(40),
            branch: plan.branch.clone(),
            branch_sha: plan.commit.clone(),
            commit: plan.commit.clone(),
            tree: plan.tree.clone(),
            diff_sha256: plan.diff_sha256.clone(),
            changed_files: vec!["fixture.txt".into()],
            pr_number: 7,
            pr_base: "main".into(),
            pr_head: plan.branch.clone(),
            pr_url: "https://github.com/Hassan-Merhi/dakzo-integration-sandbox/pull/7".into(),
            merged: false,
        };
        assert!(verify_live_readback(&plan, &readback).is_ok());
        let mut changed = readback.clone();
        changed.main_sha = "f".repeat(40);
        assert!(verify_live_readback(&plan, &changed).is_err());
        let mut merged = readback;
        merged.merged = true;
        assert!(verify_live_readback(&plan, &merged).is_err());
    }

    #[test]
    fn uncertain_or_completed_action_cannot_be_replayed() {
        let plan = live_plan();
        let digest = live_plan_digest(&plan, Some(424242)).unwrap();
        let mut journal =
            authorize_live(&plan, &digest, 1_900_000_000, true, Some(424242)).unwrap();
        journal.actions[0].state = "unknown".into();
        assert!(next_live_action(&journal).is_err());
        journal.actions[0].state = "completed".into();
        journal.actions[1].state = "completed".into();
        assert!(next_live_action(&journal).is_err());
    }

    #[test]
    #[ignore = "requires explicit owner review; preview only and performs no network operation"]
    fn owner_live_preview() {
        let plan = LiveOperationPlan {
            pin: LiveRepositoryPin {
                repository_id: 1_473_234_613,
                owner_id: LIVE_OWNER_ID,
                slug: LIVE_SLUG.into(),
                private: true,
                default_branch: "main".into(),
                main_sha: "1e6418a5592d20d1425d8e86d8e92594e8b22781".into(),
            },
            branch: "dakzo/phase10d-e355ebf11ebd".into(),
            commit: "7da72a29800c8a370626fdbb3de7a978bfc83b69".into(),
            tree: "db5bbdb27ddaac719aae112c4ec7f01d4875e690".into(),
            diff_sha256: "e355ebf11ebdf92904053b4b5eda77d448cbd7ee69a5f5379d080b2858493eaa".into(),
            title: "DAKZO Phase 10D benign fixture".into(),
            body_sha256: "8e8d1acd34247670ad82b9b9a6879b67a512e837b6c7cdc3567030b7e89d737a".into(),
            expires_unix: 1_795_788_237,
            actions: vec!["push_new_branch".into(), "create_pull_request".into()],
        };
        let digest = live_plan_digest(&plan, Some(1_473_234_613)).unwrap();
        assert!(authorize_live(
            &plan,
            &"0".repeat(64),
            1_795_700_000,
            true,
            Some(1_473_234_613)
        )
        .is_err());
        println!("live_github_status=PREVIEW_READY");
        println!("live_github_repository_id={}", plan.pin.repository_id);
        println!("live_github_main_sha={}", plan.pin.main_sha);
        println!("live_github_branch={}", plan.branch);
        println!("live_github_commit={}", plan.commit);
        println!("live_github_tree={}", plan.tree);
        println!("live_github_diff_sha256={}", plan.diff_sha256);
        println!("live_github_approval_sha256={digest}");
        println!("live_github_network_started=0");
    }

    #[test]
    fn live_plan_requires_real_local_commit_tree_fixture_and_body_objects() {
        let root = std::env::temp_dir().join(format!("dakzo-live-objects-{}", Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        let git = |args: &[&str]| Command::new("git").current_dir(&root).args(args).output().unwrap();
        assert!(git(&["init", "-q"]).status.success());
        assert!(git(&["config", "user.name", "DAKZO fixture"]).status.success());
        assert!(git(&["config", "user.email", "fixture@invalid.local"]).status.success());
        fs::write(root.join("fixture.txt"), b"DAKZO Phase 10D benign fixture\n").unwrap();
        assert!(git(&["add", "--", "fixture.txt"]).status.success());
        assert!(git(&["commit", "-q", "-m", "fixture"]).status.success());
        let text = |args: &[&str]| String::from_utf8(git(args).stdout).unwrap().trim().to_owned();
        let commit = text(&["rev-parse", "HEAD"]);
        let tree = text(&["rev-parse", "HEAD^{tree}"]);
        let diff = git(&["diff-tree", "--root", "--patch", "--no-color", "--no-ext-diff", &commit, "--", "fixture.txt"]).stdout;
        let body = b"Synthetic fixture only. No production data.\n";
        let mut plan = live_plan();
        plan.commit = commit;
        plan.tree = tree;
        plan.diff_sha256 = format!("{:x}", Sha256::digest(&diff));
        plan.body_sha256 = format!("{:x}", Sha256::digest(body));
        assert!(verify_local_live_inputs(&root, &plan, b"DAKZO Phase 10D benign fixture\n", body).is_ok());
        assert!(verify_local_live_inputs(&root, &plan, b"changed\n", body).is_err());
        let mut forged = plan;
        forged.commit = "f".repeat(40);
        assert!(verify_local_live_inputs(&root, &forged, b"DAKZO Phase 10D benign fixture\n", body).is_err());
    }
}
