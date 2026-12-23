//! Finds top-level names that are written exactly once in a whole project.
//! Any second mention counts as use, also in a string, a comment, HTML or a
//! configuration file, so names reached dynamically are left alone. It would
//! rather miss dead code than call living code dead.
use std::{collections::HashMap, hash::{Hash, Hasher}};

/// Names that frameworks and tools call by convention.
const CALLED: &[&str] = &["main", "init", "setup", "teardown", "handler", "handle", "default", "loader", "action", "middleware", "config", "metadata", "viewport", "revalidate", "dynamic", "runtime", "preferredRegion", "maxDuration", "fetchCache", "generateMetadata", "generateStaticParams", "getServerSideProps", "getStaticProps", "getStaticPaths", "register", "activate", "deactivate", "load", "actions", "prerender", "ssr", "csr", "GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS", "upgrade", "downgrade", "revision", "down_revision", "application", "app"];

struct Definition { name: String, path: String, line: usize, shared: bool }
#[derive(Default)]
pub(super) struct Names { seen: HashMap<u64, u8>, defined: Vec<Definition> }

fn word(c: char) -> bool { c.is_alphanumeric() || c == '_' || c == '$' }
fn key(name: &str) -> u64 { let mut h = std::collections::hash_map::DefaultHasher::new(); name.hash(&mut h); h.finish() }
pub(super) fn tested(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    p.split('/').any(|d| matches!(d, "test" | "tests" | "__tests__" | "spec" | "e2e" | "stories" | "fixtures" | "examples")) || [".test.", ".spec.", ".stories.", ".config.", ".d.ts", "_test.", "conftest"].iter().any(|m| p.contains(m)) || p.rsplit('/').next().is_some_and(|n| n.starts_with("test_"))
}
/// The name an unindented line defines, and whether other projects may use it.
pub(super) fn definition<'a>(line: &'a str, ext: &str) -> Option<(&'a str, bool)> {
    let (mut rest, mut shared) = (line, false);
    let (skip, starts): (&[&str], &[&str]) = match ext {
        "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" => (&["export ", "async ", "declare ", "abstract "], &["function* ", "function ", "class ", "const ", "let ", "var ", "type ", "interface ", "enum "]),
        "py" => (&["async "], &["def ", "class "]),
        "rs" => (&["pub(crate) ", "pub(super) ", "pub ", "async ", "unsafe "], &["const fn ", "fn ", "struct ", "enum ", "trait ", "type ", "const ", "static "]),
        "go" => (&[], &["func ", "type "]),
        _ => return None,
    };
    while let Some(p) = skip.iter().find(|p| rest.starts_with(**p)) { shared |= matches!(*p, "export " | "pub "); rest = &rest[p.len()..] }
    let rest = starts.iter().find_map(|p| rest.strip_prefix(*p))?;
    let name = &rest[..rest.find(|c| !word(c)).unwrap_or(rest.len())];
    if ext == "go" { shared = name.starts_with(char::is_uppercase) }
    let after = rest[name.len()..].trim_start();
    // `type` and similar can also be ordinary words at the start of a line.
    let plausible = after.starts_with(['(', '<', '=', ':', '{', ';', '[', ',']) || ["extends ", "implements ", "struct", "interface", "where "].iter().any(|w| after.starts_with(w)) || ext == "go";
    (plausible && name.chars().count() > 2 && !name.starts_with('_') && !name.starts_with(|c: char| c.is_ascii_digit())).then_some((name, shared))
}
impl Names {
    pub(super) fn read(&mut self, path: &str, ext: &str, text: &str) {
        for w in text.split(|c| !word(c)).filter(|w| w.len() > 2) { let n = self.seen.entry(key(w)).or_insert(0); *n = n.saturating_add(1) }
        if tested(path) { return }
        let mut before = "";
        for (n, line) in text.lines().enumerate() {
            // A decorator or attribute usually hands the item to something else.
            let marked = before.starts_with('@') || before.starts_with("#[") || before.starts_with(')');
            if let (Some((name, shared)), false) = (definition(line, ext), marked) {
                if !CALLED.contains(&name) && !name.starts_with("Test") && !name.starts_with("Benchmark") && !name.starts_with("Example") { self.defined.push(Definition { name: name.into(), path: path.into(), line: n + 1, shared }) }
            }
            if !line.trim().is_empty() { before = line }
        }
    }
    /// Path, line, name and whether the name is exported.
    pub(super) fn unused(self) -> Vec<(String, usize, String, bool)> {
        let Self { seen, defined } = self;
        defined.into_iter().filter(|d| seen.get(&key(&d.name)) == Some(&1)).map(|d| (d.path, d.line, d.name, d.shared)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_names_without_any_other_mention_are_reported() {
        let mut n = Names::default();
        n.read("src/a.ts", "ts", "export function forgotten() {}\nfunction used() {}\nused();\nexport const onSave = () => 1;\nexport default function Page() {}\nexport async function GET() {}\nconst {picked} = x;\ntype text\n  function nested() {}\n");
        n.read("src/b.ts", "ts", "const handlers = lookup['on' + event]; // onSave\nhandlers();\n");
        n.read("web/index.html", "html", "<button onclick=\"clicked()\">");
        n.read("src/c.js", "js", "function clicked() {}\n");
        n.read("app/m.py", "py", "@route('/')\ndef index_page():\n    pass\n\ndef left_over():\n    pass\n");
        n.read("src/l.rs", "rs", "#[no_mangle]\npub fn outside() {}\npub(crate) const fn lonely() {}\n");
        n.read("m.go", "go", "func helper() {}\nfunc (s *T) Method() {}\nfunc main() {}\n");
        n.read("tests/t.py", "py", "def test_case():\n    pass\n");
        let found: Vec<_> = n.unused().into_iter().map(|(p, l, n, s)| format!("{p}:{l} {n} {s}")).collect();
        assert_eq!(found, ["src/a.ts:1 forgotten true", "app/m.py:5 left_over false", "src/l.rs:3 lonely false", "m.go:1 helper false"]);
    }
}
