//! Who asks, and what they may do. DAKZO has one user, the owner, and the
//! window always speaks for that user. The other roles are prepared only:
//! nothing can create such a person, but every request already passes through
//! this one check, which knows people, roles and projects. A request that is
//! not named here belongs to the owner alone.
use super::{ledger, services, store::{self, R}, work, Assistant, Request};
use rusqlite::Connection;
use serde_json::{json, Value};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) enum Role { Owner, Maintainer, Member, Viewer }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Right { See, Work, Decide, Manage }
const ROLES: &[Role] = &[Role::Owner, Role::Maintainer, Role::Member, Role::Viewer];
const RIGHTS: &[(Right, &str)] = &[(Right::See, "see"), (Right::Work, "work"), (Right::Decide, "decide"), (Right::Manage, "manage")];
impl Role {
    fn may(self, right: Right) -> bool {
        match self { Self::Owner => true, Self::Maintainer => right != Right::Manage, Self::Member => matches!(right, Right::See | Right::Work), Self::Viewer => right == Right::See }
    }
    fn name(self) -> &'static str { match self { Self::Owner => "owner", Self::Maintainer => "maintainer", Self::Member => "member", Self::Viewer => "viewer" } }
}
/// One person. `projects` says where a role counts; the owner's counts everywhere.
pub(crate) struct Actor { id: String, role: Role, projects: Vec<String> }
impl Actor { pub(crate) fn owner() -> Self { Self { id: "owner".into(), role: Role::Owner, projects: vec![] } } }

/// What a request belongs to, so that its project can be looked up.
enum Of<'a> { Project(&'a str), Chat(&'a str), Run(&'a str), Approval(&'a str), Action(&'a str) }
fn needs(request: &Request) -> (Right, Option<Of<'_>>) {
    use Request as Q;
    match request {
        Q::Conversation { id } | Q::ExportConversation { id } => (Right::See, Some(Of::Chat(id))),
        Q::ProjectInfo { id } | Q::ProjectFiles { id, .. } | Q::ProjectFile { id, .. } => (Right::See, Some(Of::Project(id))),
        // A chat named beside a project decides; both must not disagree.
        Q::Send { conversation_id: Some(c), project_id: None, .. } => (Right::Work, Some(Of::Chat(c))),
        Q::Send { conversation_id: None, project_id: Some(p), .. } => (Right::Work, Some(Of::Project(p))),
        Q::Control { run_id, .. } | Q::Instruct { run_id, .. } => (Right::Work, Some(Of::Run(run_id))),
        Q::Decide { approval_id, .. } => (Right::Decide, Some(Of::Approval(approval_id))),
        Q::Work { request: work::Request::Findings { project_id } | work::Request::Features { project_id } } => (Right::See, Some(Of::Project(project_id))),
        Q::Services { request: services::Request::Actions { project_id } } => (Right::See, Some(Of::Project(project_id))),
        Q::Services { request: services::Request::Decide { id, .. } } => (Right::Decide, Some(Of::Action(id))),
        _ => (Right::Manage, None),
    }
}
fn project(db: &Connection, of: &Of<'_>) -> R<Option<String>> {
    let (sql, id) = match of {
        Of::Project(p) => return Ok(Some((*p).to_owned())),
        Of::Chat(id) => ("SELECT project_id FROM conversations WHERE id=?1", id),
        Of::Run(id) => ("SELECT c.project_id FROM runs r JOIN conversations c ON c.id=r.conversation_id WHERE r.id=?1", id),
        Of::Approval(id) => ("SELECT c.project_id FROM approvals a JOIN runs r ON r.id=a.run_id JOIN conversations c ON c.id=r.conversation_id WHERE a.id=?1", id),
        Of::Action(id) => ("SELECT project_id FROM service_actions WHERE id=?1", id),
    };
    Ok(store::rows(db, sql, &[id])?.pop().and_then(|r| r["project_id"].as_str().map(str::to_owned)))
}

impl Assistant {
    /// The only way in for the window.
    pub(crate) fn request_as(&self, who: &Actor, request: Request) -> R<Value> {
        if who.role != Role::Owner {
            let (right, of) = needs(&request);
            let db = self.inner.db()?;
            // Something that does not exist is refused like something hidden.
            let mine = match &of { Some(of) => project(&db, of)?.is_some_and(|p| who.projects.contains(&p)), None => false };
            if !mine || !who.role.may(right) {
                ledger::add(&self.inner, &db, "violation", "Refused a request of another person", &format!("{} as {}", who.id, who.role.name()))?;
                return Err("ROLE_NOT_ALLOWED");
            }
        }
        self.request(request)
    }
    pub(super) fn roles(&self) -> Value {
        let me = Actor::owner();
        json!({"me":me.role.name(),"people":1,"roles":ROLES.iter().map(|r| json!({"name":r.name(),"rights":RIGHTS.iter().filter(|x| r.may(x.0)).map(|x| x.1).collect::<Vec<_>>()})).collect::<Vec<_>>()})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    fn actor(role: Role, projects: &[&str]) -> Actor { Actor { id: "anna".into(), role, projects: projects.iter().map(|p| (*p).to_owned()).collect() } }
    #[test]
    fn the_owner_may_everything_and_prepared_roles_only_their_own_projects() {
        let b = Bench::new();
        let ask = |who: &Actor, v: Value| b.a.request_as(who, serde_json::from_value(v).unwrap());
        let (p, other) = (b.project.clone(), store::id());
        {
            let db = b.a.inner.db().unwrap();
            super::super::services::propose(&db, Some(&p), "sync", &p, "Update issues", &json!({"changes":[]})).unwrap();
        }
        let action = ask(&Actor::owner(), json!({"op":"services","request":{"do":"actions","project_id":p}})).unwrap()[0]["id"].clone();
        let see = json!({"op":"work","request":{"do":"findings","project_id":p}});
        let decide = json!({"op":"services","request":{"do":"decide","id":action,"approve":false}});
        let manage = json!({"op":"save_setting","key":"theme","value":"dark"});
        for (role, here) in [(Role::Viewer, 1), (Role::Member, 1), (Role::Maintainer, 2)] {
            let who = actor(role, &[&p]);
            assert!(ask(&who, see.clone()).is_ok(), "{role:?} reads");
            assert_eq!(ask(&who, manage.clone()), Err("ROLE_NOT_ALLOWED"), "{role:?} manages nothing");
            assert_eq!(ask(&who, decide.clone()).is_ok(), here == 2, "{role:?} decides");
            // The same person elsewhere, and things that do not exist, look alike.
            assert_eq!((ask(&actor(role, &[&other]), see.clone()), ask(&actor(role, &[]), see.clone())), (Err("ROLE_NOT_ALLOWED"), Err("ROLE_NOT_ALLOWED")));
            assert_eq!(ask(&who, json!({"op":"conversation","id":"nothing"})), Err("ROLE_NOT_ALLOWED"));
            // Lists over all projects, the policy, backups and the lock stay with the owner.
            for v in [json!({"op":"bootstrap"}), json!({"op":"conversations","query":""}), json!({"op":"backups"}), json!({"op":"work","request":{"do":"policy"}}), json!({"op":"set_lock","current":"","passcode":null}), json!({"op":"work","request":{"do":"set_permission","key":"web","project_id":null,"on":true}})] { assert_eq!(ask(&who, v), Err("ROLE_NOT_ALLOWED")) }
        }
        assert!(ask(&Actor::owner(), manage).is_ok() && ask(&Actor::owner(), json!({"op":"bootstrap"})).is_ok());
        let record = ask(&Actor::owner(), json!({"op":"work","request":{"do":"audit","kind":"violation"}})).unwrap().to_string();
        assert!(record.contains("anna as viewer"));
        assert_eq!(b.a.roles()["people"], 1);
    }
    #[test]
    fn a_wider_role_never_loses_a_right_of_a_smaller_one() {
        for w in ROLES.windows(2) { for (r, _) in RIGHTS { assert!(w[0].may(*r) || !w[1].may(*r)) } }
        assert_eq!(ROLES.iter().filter(|r| r.may(Right::Manage)).count(), 1);
    }
}
