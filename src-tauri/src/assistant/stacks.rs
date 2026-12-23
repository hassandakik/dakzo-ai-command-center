//! What a project is built with, and the usual commands for it. Each
//! technology is one adapter: files that give it away and commands to use.
use super::{files, store::{self, R}};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Stack {
    pub name: String,
    /// File names or `*.ending`; one of them in a folder is enough.
    pub files: Vec<String>,
    #[serde(default)] pub build: String,
    #[serde(default)] pub test: String,
    #[serde(default)] pub run: String,
    /// For frameworks: one of these packages must be named in the file.
    #[serde(default)] pub packages: Vec<String>,
    /// Patterns of test files.
    #[serde(default)] pub tests: Vec<String>,
}
#[derive(Serialize, Clone, PartialEq, Debug)]
pub(super) struct Found { pub name: String, pub folder: String, pub file: String, pub build: String, pub test: String, pub run: String }

const BUILT_IN: &[(&str, &str, &str, &str, &str, &str)] = &[
    ("Node.js", "package.json", "npm run build", "npm test", "npm start", "**/*.test.* **/*.spec.* **/__tests__/**"),
    ("Rust", "Cargo.toml", "cargo build", "cargo test", "cargo run", "**/tests/*.rs"),
    ("Python", "pyproject.toml requirements.txt setup.py Pipfile", "python -m build", "python -m pytest", "python -m app", "**/test_*.py **/*_test.py"),
    ("Go", "go.mod", "go build ./...", "go test ./...", "go run .", "**/*_test.go"),
    ("Java (Maven)", "pom.xml", "mvn package", "mvn test", "", "**/src/test/**"),
    ("Java or Kotlin (Gradle)", "build.gradle build.gradle.kts", "gradle build", "gradle test", "gradle run", "**/src/test/**"),
    (".NET", "*.csproj *.fsproj *.sln", "dotnet build", "dotnet test", "dotnet run", "**/*Tests.cs **/*Tests/**"),
    ("PHP", "composer.json", "composer install", "composer test", "php -S localhost:8000", "**/*Test.php"),
    ("Ruby", "Gemfile", "bundle install", "bundle exec rake test", "", "**/*_test.rb **/*_spec.rb"),
    ("Flutter or Dart", "pubspec.yaml", "flutter build", "flutter test", "flutter run", "**/*_test.dart"),
    ("Swift", "Package.swift", "swift build", "swift test", "swift run", "**/Tests/**"),
    ("Elixir", "mix.exs", "mix compile", "mix test", "mix run", "**/*_test.exs"),
    ("C or C++ (CMake)", "CMakeLists.txt", "cmake --build build", "ctest --test-dir build", "", "**/*_test.cpp **/test_*.cpp"),
    ("Docker", "Dockerfile compose.yaml docker-compose.yml", "docker build .", "", "docker compose up", ""),
];
pub(super) fn built_in() -> Vec<Stack> {
    let words = |t: &str| t.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
    BUILT_IN.iter().map(|(name, files, build, test, run, tests)| Stack { name: (*name).into(), files: words(files), build: (*build).into(), test: (*test).into(), run: (*run).into(), packages: vec![], tests: words(tests) })
        .chain(FRAMEWORKS.iter().map(|(name, files, packages, build, test, run)| Stack { name: (*name).into(), files: words(files), build: (*build).into(), test: (*test).into(), run: (*run).into(), packages: words(packages), tests: vec![] })).collect()
}
/// More exact than the language they are written in.
const FRAMEWORKS: &[(&str, &str, &str, &str, &str, &str)] = &[
    ("Next.js", "package.json", "next", "npx next build", "", "npx next start"),
    ("Angular", "angular.json", "", "npx ng build", "npx ng test", "npx ng serve"),
    ("Django", "manage.py", "", "", "python manage.py test", "python manage.py runserver"),
    ("Spring Boot", "pom.xml", "spring-boot", "", "", "mvn spring-boot:run"),
    ("Laravel", "artisan", "", "", "php artisan test", "php artisan serve"),
];
const KEY: &str = "adapters";
/// Adapters the owner wrote. They come first and replace one of the same name.
pub(super) fn own(db: &rusqlite::Connection) -> R<Vec<Stack>> { store::setting(db, KEY).map_or(Ok(Vec::new()), |t| serde_json::from_str(&t).map_err(|_| "ASSISTANT_STORE_DAMAGED")) }
pub(super) fn all(db: &rusqlite::Connection) -> R<Vec<Stack>> {
    let mut all = own(db)?;
    for s in built_in() { if !all.iter().any(|a| a.name.eq_ignore_ascii_case(&s.name)) { all.push(s) } }
    Ok(all)
}
pub(super) fn save(db: &rusqlite::Connection, adapters: Vec<Stack>) -> R<()> {
    let line = |t: &str, max: usize| t.len() <= max && !t.chars().any(char::is_control);
    let bad = |s: &Stack| s.name.trim().is_empty() || !line(&s.name, 60) || s.files.is_empty() || [&s.files, &s.packages, &s.tests].iter().any(|l| l.len() > 20 || l.iter().any(|f| f.trim().is_empty() || !line(f, 120)))
        || s.files.iter().any(|f| f.contains(['/', '\\']) || f == "*" || f[1..].contains('*')) || [&s.build, &s.test, &s.run].iter().any(|c| !line(c, 300)) || [&s.build, &s.test, &s.run].iter().any(|c| super::redact::redact(c) != **c);
    if adapters.len() > 40 || adapters.iter().any(bad) || adapters.iter().enumerate().any(|(n, a)| adapters[..n].iter().any(|b| a.name.eq_ignore_ascii_case(&b.name))) { return Err("ADAPTER_REJECTED") }
    store::exec(db, "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", &[&KEY, &json!(adapters).to_string()]).map(|_| ())
}
fn names(pattern: &str, name: &str) -> bool { match pattern.strip_prefix('*') { Some(end) => name.len() > end.len() && name.ends_with(end), None => name == pattern } }

/// Every technology with the folder it lives in. Earlier adapters win a tie.
pub(super) fn detect(root: &Path, adapters: &[Stack], stop: &dyn Fn() -> bool) -> R<Vec<Found>> {
    let mut out: Vec<Found> = Vec::new();
    files::walk(root, stop, &mut |path, full, _| {
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        for s in adapters.iter().filter(|s| s.files.iter().any(|f| names(f, name))) {
            if out.iter().any(|f| f.name == s.name && f.folder == folder) { continue }
            if !s.packages.is_empty() && !std::fs::read_to_string(full).is_ok_and(|t| s.packages.iter().any(|p| t.contains(&format!("\"{p}\"")) || t.contains(&format!("<artifactId>{p}")) || t.lines().any(|l| l.trim_start().split(['=', '<', '>', '~', ' ', '[']).next() == Some(p.as_str())))) { continue }
            let mut found = Found { name: s.name.clone(), folder: folder.into(), file: path.into(), build: s.build.clone(), test: s.test.clone(), run: s.run.clone() };
            // Only the scripts that exist are commands here.
            if name == "package.json" && s.name == "Node.js" {
                let scripts = std::fs::read(full).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()).map(|v| v["scripts"].clone()).unwrap_or_default();
                if scripts["build"].is_null() { found.build.clear() }
                if scripts["test"].as_str().is_none_or(|t| t.contains("no test specified")) { found.test.clear() }
                if scripts["start"].is_null() { found.run = if scripts["dev"].is_null() { String::new() } else { "npm run dev".into() } }
            }
            out.push(found);
        }
        out.len() < 60
    })?;
    // A framework is more exact than its language: it takes its place and
    // borrows the commands it does not know itself.
    let exact: Vec<Found> = out.iter().filter(|f| adapters.iter().any(|s| s.name == f.name && !s.packages.is_empty())).cloned().collect();
    for e in exact {
        let Some(n) = out.iter().position(|f| f.file == e.file && f.name != e.name && adapters.iter().any(|s| s.name == f.name && s.packages.is_empty())) else { continue };
        let base = out.remove(n);
        if let Some(f) = out.iter_mut().find(|f| **f == e) { for (mine, its) in [(&mut f.build, base.build), (&mut f.test, base.test), (&mut f.run, base.run)] { if mine.is_empty() { *mine = its } } }
    }
    out.sort_by(|a, b| (a.folder.matches('/').count(), &a.folder, &a.name).cmp(&(b.folder.matches('/').count(), &b.folder, &b.name)));
    Ok(out)
}
pub(super) fn is_test(adapters: &[Stack], path: &str) -> bool { adapters.iter().any(|s| s.tests.iter().any(|t| super::standards::matches(t, path))) }

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    use serde_json::Value;
    #[test]
    fn several_technologies_are_told_apart_and_own_adapters_are_used() {
        let b = Bench::new();
        let root = b.dir.join("project");
        let write = |p: &str, t: &str| { std::fs::create_dir_all(root.join(p).parent().unwrap()).unwrap(); std::fs::write(root.join(p), t).unwrap() };
        let ask = |v: Value| b.call(json!({"op":"work","request":v}));
        write("web/package.json", r#"{"dependencies":{"next":"15"},"scripts":{"test":"vitest"}}"#);
        write("tool/Cargo.toml", "[package]"); write("shop/manage.py", ""); write("java/pom.xml", "<artifactId>spring-boot-starter</artifactId>"); write("plain/package.json", r#"{"scripts":{"nextstep":"x"}}"#);
        write("odd/build.zig", ""); write("odd/a_check.zig", "");
        let seen = || ask(json!({"do":"make_profile","project_id":b.project})).unwrap()["stacks"].as_array().unwrap().iter().map(|s| format!("{} {}|{}|{}", s["folder"].as_str().unwrap(), s["name"].as_str().unwrap(), s["build"].as_str().unwrap(), s["test"].as_str().unwrap())).collect::<Vec<_>>();
        assert_eq!(seen(), ["java Spring Boot|mvn package|mvn test", "plain Node.js||", "shop Django||python manage.py test", "tool Rust|cargo build|cargo test", "web Next.js|npx next build|npm test"]);
        let zig = json!({"name":"Zig","files":["build.zig"],"build":"zig build","test":"zig build test","run":"","packages":[],"tests":["**/*_check.zig"]});
        let mut rust = zig.clone();
        for (k, v) in [("name", json!("rust")), ("files", json!(["Cargo.toml"])), ("test", json!("cargo nextest run")), ("tests", json!([]))] { rust[k] = v }
        ask(json!({"do":"save_adapters","adapters":[zig, rust]})).unwrap();
        let now = seen();
        assert!(now.contains(&"odd Zig|zig build|zig build test".into()) && now.contains(&"tool rust|zig build|cargo nextest run".into()) && !now.iter().any(|s| s.starts_with("tool Rust")), "{now:?}");
        assert!(is_test(&all(&b.a.inner.db().unwrap()).unwrap(), "odd/a_check.zig"));
        for bad in [json!({"name":"","files":["x"]}), json!({"name":"X","files":[]}), json!({"name":"X","files":["*"]}), json!({"name":"X","files":["a/b"]}), json!({"name":"X","files":["x"],"build":"a\nb"})] { assert_eq!(ask(json!({"do":"save_adapters","adapters":[bad]})), Err("ADAPTER_REJECTED")) }
        assert_eq!(ask(json!({"do":"adapters"})).unwrap()["own"].as_array().unwrap().len(), 2, "a refused list changes nothing");
    }
}
