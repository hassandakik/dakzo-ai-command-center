//! Types of fields as the code states them: written-out values, descriptions
//! made with zod, Joi or yup, interfaces of TypeScript, classes of Python and
//! what the code does with a value. A type nothing states is left out.
use super::migrations::inside;

fn word(c: char) -> bool { c.is_alphanumeric() || c == '_' || c == '$' }
fn plain(t: &str) -> bool { !t.is_empty() && t.chars().all(word) && !t.starts_with(|c: char| c.is_ascii_digit()) }
/// `name`, `name: type`, or `name?: type` when it may be missing.
pub(super) fn field(name: &str, kind: Option<&str>, free: bool) -> String {
    let kind = kind.map(|k| k.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|k| !k.is_empty() && k.chars().count() <= 60 && !k.contains('`'));
    format!("{name}{}{}", if free { "?" } else { "" }, kind.map_or(String::new(), |k| format!(": {k}")))
}
fn name(f: &str) -> &str { f.split(['?', ':']).next().unwrap_or(f) }
/// Adds a field once. What says more about it replaces what said less.
pub(super) fn put(all: &mut Vec<String>, f: String) {
    match all.iter_mut().find(|x| name(x) == name(&f)) {
        Some(old) => if !old.contains(": ") && f.contains(": ") { *old = f } else if !old.contains(['?', ':']) && f.contains('?') { *old = f },
        None => if all.len() < 30 { all.push(f) },
    }
}
/// The type of a value that is written out.
pub(super) fn literal(py: bool, v: &str) -> Option<&'static str> {
    let v = v.trim();
    let c = v.chars().next()?;
    if "'\"`".contains(c) && v.len() > 1 && v.ends_with(c) && !v[1..v.len() - 1].contains(c) || py && (v.starts_with("f'") || v.starts_with("f\"")) { return Some(if py { "str" } else { "string" }) }
    if v.trim_start_matches('-').parse::<f64>().is_ok() && v.trim_start_matches('-').starts_with(|c: char| c.is_ascii_digit()) { return Some(if !py { "number" } else if v.contains('.') { "float" } else { "int" }) }
    match v { "true" | "false" if !py => Some("boolean"), "True" | "False" if py => Some("bool"), _ if v.starts_with('[') && v.ends_with(']') => Some(if py { "list" } else { "array" }), _ if v.starts_with('{') && v.ends_with('}') => Some(if py { "dict" } else { "object" }), _ => None }
}
/// A description such as `z.string().optional()`: its type, and whether the
/// field may be missing.
pub(super) fn described(e: &str) -> (Option<String>, bool) {
    let e = e.trim();
    let calls: Vec<(String, Vec<&str>)> = {
        let (mut out, mut at) = (Vec::new(), 0);
        while let Some(i) = e[at..].find('(').map(|i| i + at) {
            let from = e[..i].rfind(|c| !word(c)).map_or(0, |x| x + 1);
            let Some((all, len)) = inside(&e[i..]) else { break };
            out.push((e[from..i].to_owned(), all));
            at = i + len;
        }
        out
    };
    let has = |n: &str| calls.iter().any(|c| c.0 == n);
    let mut kind = None;
    for (n, args) in &calls {
        let of = |a: Option<&&str>| a.and_then(|a| described(a).0).unwrap_or_else(|| "unknown".into());
        let k: Option<String> = match n.as_str() {
            "string" | "email" | "uuid" | "url" | "cuid" | "nanoid" | "ulid" | "datetime" => Some("string".into()),
            "number" | "int" | "float" | "integer" => Some("number".into()),
            "boolean" | "bool" => Some("boolean".into()), "date" | "isoDate" => Some("date".into()), "bigint" => Some("bigint".into()),
            "array" => Some(if args.is_empty() { "array".into() } else { format!("{}[]", of(args.first())) }), "items" if kind.as_deref() == Some("array") => { kind = Some(format!("{}[]", of(args.first()))); None }
            "object" | "strictObject" | "record" | "map" => Some("object".into()),
            "enum" | "valid" | "oneOf" | "literal" => { let all: Vec<&str> = if args.len() == 1 && args[0].starts_with('[') { inside(args[0]).map(|x| x.0).unwrap_or_default() } else { args.clone() }; let all: Vec<String> = all.into_iter().filter(|a| literal(false, a).is_some()).map(|a| a.replace('\'', "\"")).collect(); if all.is_empty() { None } else { kind = None; Some(all.join(" | ")) } }
            _ => None,
        };
        if kind.is_none() { kind = k }
    }
    let needs = e.starts_with("Joi") || e.starts_with("joi") || e.starts_with("yup");
    (kind, has("optional") || has("nullish") || has("default") || needs && !has("required"))
}
/// The type the code expects by what it does with a value.
pub(super) fn used(py: bool, text: &str, value: &str) -> Option<String> {
    let called = |f: &str| text.match_indices(&format!("{f}({value}")).any(|(i, m)| !text[..i].ends_with(|c: char| word(c)) && text[i + m.len()..].starts_with([')', ',']));
    if py {
        for (f, k) in [("int", "int"), ("float", "float"), ("Decimal", "decimal"), ("len", "")] { if called(f) && !k.is_empty() { return Some(k.into()) } }
        return text.split_once(&format!("isinstance({value},")).map(|x| x.1.trim().chars().take_while(|c| word(*c)).collect::<String>()).filter(|k| !k.is_empty());
    }
    if ["Number", "parseInt", "parseFloat", "Number.parseInt", "Number.isInteger", "Number.isFinite"].iter().any(|f| called(f)) { return Some("number".into()) }
    if called("Array.isArray") { return Some("array".into()) }
    for op in ["===", "!==", "==", "!="] { if let Some(k) = text.split_once(&format!("typeof {value} {op} ")).and_then(|x| x.1.strip_prefix(['\'', '"'])).map(|r| r.chars().take_while(|c| c.is_ascii_alphabetic()).collect::<String>()).filter(|k| ["string", "number", "boolean", "object"].contains(&k.as_str())) { return Some(k) } }
    [".trim(", ".toLowerCase(", ".toUpperCase(", ".startsWith(", "?.trim("].iter().any(|m| text.match_indices(&format!("{value}{m}")).any(|(i, _)| !text[..i].ends_with(|c: char| word(c) || c == '.'))).then(|| "string".into())
}
/// Fields of `{ name: string; age?: number }`, one of them on each line or
/// between `;` and `,`. Functions are left out.
pub(super) fn members(t: &str) -> Option<Vec<String>> {
    let t = t.trim_start();
    if !t.starts_with('{') { return None }
    let (mut deep, mut quote, mut one, mut all) = (0i32, None::<char>, String::new(), Vec::new());
    for c in t.chars() {
        if let Some(q) = quote { if c == q { quote = None } one.push(c); continue }
        match c {
            '\'' | '"' => { quote = Some(c); one.push(c) }
            '{' | '(' | '[' | '<' => { deep += 1; if deep > 1 { one.push(c) } }
            '}' | ')' | ']' | '>' if !(c == '>' && one.ends_with('=')) => { deep -= 1; if deep == 0 { all.push(std::mem::take(&mut one)); break } one.push(c) }
            ';' | ',' | '\n' if deep == 1 => all.push(std::mem::take(&mut one)),
            _ => one.push(c),
        }
    }
    if deep != 0 { return None }
    Some(all.iter().filter_map(|f| {
        let (n, kind) = f.trim().trim_start_matches("readonly ").split_once(':')?;
        let free = n.trim().ends_with('?');
        let n = n.trim().trim_end_matches('?').trim_matches(['\'', '"']);
        (!n.is_empty() && n.chars().all(|c| word(c) || c == '-') && !kind.contains("=>")).then(|| field(n, Some(kind.trim()), free))
    }).take(30).collect())
}
/// One line of a Python class or one value of a function: `price: float = 0`.
pub(super) fn annotated(l: &str) -> Option<String> {
    let (n, rest) = l.split_once(':')?;
    let n = n.trim();
    if !plain(n) { return None }
    let cut = { let (mut deep, mut at) = (0, rest.len()); for (i, c) in rest.char_indices() { match c { '[' | '(' => deep += 1, ']' | ')' => deep -= 1, '=' if deep == 0 => { at = i; break } _ => {} } } at };
    let (kind, given) = (rest[..cut].trim(), rest[cut..].trim_start_matches('=').trim());
    let free = match given.strip_prefix("Field(").or_else(|| given.strip_prefix("Query(")).or_else(|| given.strip_prefix("Body(")) { Some(a) => !a.starts_with("...") && (a.contains("default") || !a.starts_with(')') && !a.split([',', ')']).next().unwrap_or("").contains('=')), None => !given.is_empty() };
    Some(field(n, Some(kind), free))
}
/// Entries of `Request<Params, Answer, Body, Query>`.
pub(super) fn generic<'a>(text: &'a str, of: &str) -> Vec<&'a str> {
    let Some(r) = text.split_once(&format!("{of}<")).map(|x| x.1) else { return vec![] };
    let (mut deep, mut from, mut out) = (0, 0, Vec::new());
    for (i, c) in r.char_indices().take(600) { match c { '<' | '{' | '[' | '(' => deep += 1, '>' if deep == 0 => { out.push(r[from..i].trim()); return out } '>' | '}' | ']' | ')' => deep -= 1, ',' if deep == 0 => { out.push(r[from..i].trim()); from = i + 1 } _ => {} } }
    vec![]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn types_are_named_only_when_something_states_them() {
        let d = |e: &str| { let (k, free) = described(e); field("x", k.as_deref(), free) };
        assert_eq!([d("z.string().min(1)"), d("z.coerce.number().int().optional()"), d("z.array(z.string()).default([])"), d("z.enum(['a', 'b'])"), d("Joi.string().required()"), d("Joi.number()"), d("yup.date().required()"), d("Joi.array().items(Joi.number()).required()"), d("Other"), d("z.object({ a: z.number() })")],
            ["x: string", "x?: number", "x?: string[]", "x: \"a\" | \"b\"", "x: string", "x?: number", "x: date", "x: number[]", "x", "x: object"]);
        assert_eq!([literal(false, "'a'"), literal(false, "-1.5"), literal(true, "2"), literal(true, "True"), literal(false, "'a' + b + 'c'"), literal(false, "rows")], [Some("string"), Some("number"), Some("int"), Some("bool"), None, None]);
        let u = |t: &str, v: &str| used(false, t, v).unwrap_or_default();
        assert_eq!([u("a(Number(b.x))", "b.x"), u("if (typeof x !== 'string') y", "x"), u("x.trim()", "x"), u("box.trim()", "x"), u("Array.isArray(x)", "x"), u("print(x)", "x")], ["number", "string", "string", "", "array", ""]);
        assert_eq!((used(true, "print(x)\nint(x)", "x").as_deref(), used(true, "print(x)", "x")), (Some("int"), None));
        assert_eq!(members("{\n  id: string;\n  readonly tags?: Array<string, x>,\n  save(a: string): void\n  go: () => void;\n  in: { a: number; b: string }\n}\nrest").unwrap(), ["id: string", "tags?: Array<string, x>", "in: { a: number; b: string }"]);
        assert_eq!([annotated("price: float = 0"), annotated("m: dict[str, int]"), annotated("n: str = Field(..., max_length=3)"), annotated("n: str = Field(max_length=3)"), annotated("n: int = Field(3)")].map(Option::unwrap), ["price?: float", "m: dict[str, int]", "n: str", "n: str", "n?: int"]);
        assert_eq!(generic("(req: Request<{}, any, New>, res)", "Request"), ["{}", "any", "New"]);
        let mut all = vec!["a".to_owned(), "b: string".into()];
        for f in ["a: number", "b", "b?: number", "c?"] { put(&mut all, f.into()) }
        assert_eq!(all, ["a: number", "b: string", "c?"]);
    }
}
