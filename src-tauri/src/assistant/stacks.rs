//! What a project is built with, and the usual commands for it. Each
//! technology is one adapter: files that give it away and commands to use.
use super::{files, store::R};
use serde::{Deserialize, Serialize};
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
    BUILT_IN.iter().map(|(name, files, build, test, run, tests)| Stack { name: (*name).into(), files: words(files), build: (*build).into(), test: (*test).into(), run: (*run).into(), tests: words(tests) }).collect()
}
fn names(pattern: &str, name: &str) -> bool { match pattern.strip_prefix('*') { Some(end) => name.len() > end.len() && name.ends_with(end), None => name == pattern } }

/// Every technology with the folder it lives in. Earlier adapters win a tie.
pub(super) fn detect(root: &Path, adapters: &[Stack], stop: &dyn Fn() -> bool) -> R<Vec<Found>> {
    let mut out: Vec<Found> = Vec::new();
    files::walk(root, stop, &mut |path, full, _| {
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        for s in adapters.iter().filter(|s| s.files.iter().any(|f| names(f, name))) {
            if out.iter().any(|f| f.name == s.name && f.folder == folder) { continue }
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
    out.sort_by(|a, b| (a.folder.matches('/').count(), &a.folder, &a.name).cmp(&(b.folder.matches('/').count(), &b.folder, &b.name)));
    Ok(out)
}
pub(super) fn is_test(adapters: &[Stack], path: &str) -> bool { adapters.iter().any(|s| s.tests.iter().any(|t| super::standards::matches(t, path))) }
