//! Small programming tasks of the comparison of models that are really run:
//! the model writes one function, and fixed tests judge it in the protected
//! area. A known right answer goes first. Only if that passes there is a place
//! to measure in; otherwise these tasks are left out and nothing is claimed.
use super::{store::{self, R}, tried::{self, Copy}, tryout, Coder, Inner};
use serde_json::{json, Value};

struct Doing { name: &'static str, ask: &'static str, test: &'static str, known: &'static str }
const ALL: &[Doing] = &[
    Doing { name: "slug", ask: "Write the JavaScript function slug(text). It returns the text in small letters. Every run of characters that are not letters a-z or digits becomes one hyphen, and there is no hyphen at the start or the end. slug('Hello, World!') is 'hello-world'.",
        test: "assert.equal(slug('Hello, World!'), 'hello-world');\n  assert.equal(slug('  A  b--C 3 '), 'a-b-c-3');\n  assert.equal(slug('!?'), '');", known: "export function slug(text) { return text.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, ''); }" },
    Doing { name: "average", ask: "This JavaScript function has mistakes. Correct it so that it returns the average of the numbers, and 0 for an empty list. Do not change the list.\nfunction average(list) {\n  let sum = 0;\n  for (let i = 1; i <= list.length; i++) sum += list[i];\n  return sum / list.length;\n}",
        test: "const list = Object.freeze([2, 4, 9]);\n  assert.equal(average(list), 5);\n  assert.equal(average([7]), 7);\n  assert.equal(average([]), 0);", known: "export function average(list) { return list.length ? list.reduce((a, b) => a + b, 0) / list.length : 0; }" },
    Doing { name: "group", ask: "Write the JavaScript function group(orders). Each order looks like {customer:'ann', amount:5}. It returns a list of {customer, total} with one entry for each customer, the largest total first; customers with the same total are in the order of the alphabet.",
        test: "assert.deepEqual(group([{customer:'ben',amount:5},{customer:'ann',amount:2},{customer:'ben',amount:1},{customer:'cleo',amount:9}]), [{customer:'cleo',total:9},{customer:'ben',total:6},{customer:'ann',total:2}]);\n  assert.deepEqual(group([{customer:'zoe',amount:1},{customer:'ann',amount:1}]).map(x => x.customer), ['ann', 'zoe']);\n  assert.deepEqual(group([]), []);", known: "export function group(orders) { const all = new Map(); for (const o of orders) all.set(o.customer, (all.get(o.customer) ?? 0) + o.amount); return [...all].map(([customer, total]) => ({customer, total})).sort((a, b) => b.total - a.total || (a.customer < b.customer ? -1 : 1)); }" },
];
pub(super) const COUNT: usize = ALL.len();
/// The function so that the test can take it, however the model handed it over.
fn handed(name: &str, code: &str) -> String {
    let code = code.trim();
    let inside = code.find("```").and_then(|a| { let r = &code[a + 3..]; let r = &r[r.find('\n')? + 1..]; Some(r[..r.find("```").unwrap_or(r.len())].trim()) }).unwrap_or(code);
    let plain: Vec<String> = inside.lines().filter(|l| !l.trim_start().starts_with("module.exports") && !l.trim_start().starts_with("export {")).map(|l| l.strip_prefix("export default ").or(l.strip_prefix("export ")).unwrap_or(l).to_owned()).collect();
    format!("{}\nexport {{{name}}};\n", plain.join("\n"))
}
impl Inner {
    fn judged(&self, coder: &dyn Coder, d: &Doing, code: &str, stop: &dyn Fn() -> Option<&'static str>) -> R<Result<bool, String>> {
        let copy = Copy::new(&self.dir)?;
        for (f, t) in [("package.json", "{\"name\":\"measured\",\"version\":\"1.0.0\",\"type\":\"module\"}\n".to_owned()), ("work.js", handed(d.name, code)),
            ("work.test.js", format!("import {{test}} from 'node:test';\nimport assert from 'node:assert/strict';\nimport {{{0}}} from './work.js';\ntest('{0}', () => {{\n  {1}\n}});\n", d.name, d.test))] { std::fs::write(copy.0.join(f), t).map_err(|_| "ASSISTANT_STORAGE_UNAVAILABLE")? }
        Ok(tried::run(coder, &copy.0, &tryout::plain("node --test --test-reporter=tap work.test.js")?, stop)?.map(|v| v["exit_code"] == 0 && tryout::named(v["output"].as_str().unwrap_or(""), true).iter().any(|c| c.name == d.name && c.outcome == "passed")))
    }
    /// `None`: there is no protected area here.
    pub(super) fn does(&self, model: &str, max: usize, step: &dyn Fn(), stop: &dyn Fn() -> Option<&'static str>) -> R<Option<Vec<Value>>> {
        let Some(coder) = self.coder.clone() else { return Ok(None) };
        for d in ALL { if self.judged(&*coder, d, d.known, stop)? != Ok(true) { return Ok(None) } }
        let mut out = vec![];
        for d in ALL {
            let begun = std::time::Instant::now();
            let late = || stop().or((begun.elapsed().as_secs() > 240).then_some("BENCH_TOO_SLOW"));
            let said = self.ask_model(model, max.min(8192), "You write one JavaScript function. Give only the complete function.", d.ask, &json!({"code":{"type":"string"}}), &late);
            if let Some(code) = stop() { return Err(code) }
            let (right, answer, error) = match said {
                Ok(v) => { let code = v["code"].as_str().unwrap_or("").to_owned(); match self.judged(&*coder, d, &code, stop)? { Ok(ok) => (ok, code, None), Err(_) => return Ok(None) } }
                Err(code) => (false, String::new(), Some(code)),
            };
            out.push(json!({"skill":"doing","right":right,"answer":super::files::clip(&answer, 600),"error":error}));
            step();
        }
        Ok(Some(out))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_function_is_taken_however_it_was_handed_over() {
        for t in ["function slug(t) { return t; }", "export function slug(t) { return t; }", "```js\nexport default function slug(t) { return t; }\n```", "Here:\n```javascript\nfunction slug(t) { return t; }\nmodule.exports = slug;\n```"] { assert_eq!(handed("slug", t), "function slug(t) { return t; }\nexport {slug};\n", "{t}") }
    }
}
