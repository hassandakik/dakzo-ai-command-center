//! What a web address takes and gives back, read from the code: the fields of
//! the body and the query, also where another function or file checks them,
//! and the forms and codes of its answers. What is built while the program
//! runs stays unnamed.
use super::{flow::Flow, links::{self, Links, Place}, migrations::inside, shapes::{self, put}};
use std::{cell::RefCell, collections::{BTreeMap, BTreeSet}};

pub(super) fn reads(path: &str) -> bool { ["js", "jsx", "ts", "tsx", "mjs", "cjs", "py"].contains(&links::ext(path)) }
fn word(c: char) -> bool { c.is_alphanumeric() || c == '_' || c == '$' }
fn plain(t: &str) -> bool { !t.is_empty() && t.chars().all(word) && !t.starts_with(|c: char| c.is_ascii_digit()) }
/// Fields of an object at the start of the text, with what `about` says of
/// each value; `…` stands for the ones another object brings.
fn fields(t: &str, about: &dyn Fn(&str) -> (Option<String>, bool)) -> Option<Vec<String>> {
    let t = t.trim_start();
    if !t.starts_with('{') { return None }
    let mut out = Vec::new();
    for p in inside(t)?.0 {
        let p = p.trim();
        if p.starts_with("...") || p.starts_with("**") { if out.last().is_none_or(|l| l != "…") { out.push("…".into()) } continue }
        let name = p.split([':', '(', '=']).next().unwrap_or("").trim().trim_start_matches("async ").trim_matches(['\'', '"', '`', ' ']);
        if !name.is_empty() && name.len() < 60 && name.chars().all(|c| word(c) || c == '-' || c == '.') { let (kind, free) = p.split_once(':').map_or((None, false), |x| about(x.1)); out.push(shapes::field(name, kind.as_deref(), free)) }
    }
    Some(out)
}
/// Names only, as in `({ name, age = 1 })`.
fn keys(t: &str) -> Option<Vec<String>> { fields(t, &|_| (None, false)) }
/// An answer: types of the values written out in it.
fn sent(py: bool, t: &str) -> Option<Vec<String>> { fields(t, &|v| (shapes::literal(py, v).map(str::to_owned), false)) }

/// Names the code takes out of `what` (such as `req.body`) in these lines:
/// `req.body.name`, `req.body["name"]`, `.get("name")` and `{ name, age = 1 } = req.body`.
fn taken(py: bool, body: &str, what: &str, out: &mut Vec<String>) {
    let word = |s: &str| s.chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$').collect::<String>();
    let mut add = |n: String, value: &str, given: Option<&str>, said: Option<&str>| if !n.is_empty() {
        let kind = said.map(str::to_owned).or_else(|| shapes::used(py, body, value)).or_else(|| shapes::literal(py, given?).map(str::to_owned));
        put(out, shapes::field(&n, kind.as_deref(), given.is_some()));
    };
    for (at, _) in body.match_indices(what) {
        if body[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '$' || c == '.') { continue }
        let rest = body[at + what.len()..].trim_start_matches('?');
        if rest.starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '$') { continue }
        let quoted = |s: &str| s.trim_start().strip_prefix(['"', '\'']).map(&word).unwrap_or_default();
        let begin = body.len() - rest.len();
        if rest.starts_with(".get(") || rest.starts_with('[') || rest.starts_with(".[") {
            let open = rest.find(['(', '[']).unwrap_or(0);
            let Some((all, len)) = inside(&rest[open..]) else { add(quoted(&rest[open + 1..]), "\0", None, None); continue };
            let value = &body[at..begin + open + len];
            // `request.args.get('page', 1, type=int)` says it itself.
            add(quoted(all.first().copied().unwrap_or("")), value, all.iter().skip(1).find(|a| !a.contains("type=")).copied(), all.iter().find_map(|a| a.strip_prefix("type=")));
        }
        else if let Some(r) = rest.strip_prefix('.') { let n = word(r); if !r[n.len()..].starts_with('(') { let value = &body[at..begin + 1 + n.len()]; add(n, value, None, None) } }
        else if let Some(names) = body[..at].trim_end().strip_suffix("await").unwrap_or(&body[..at]).trim_end().strip_suffix('=').map(|b| { let b = b.trim_end(); b.rsplit_once(':').filter(|(a, k)| a.trim_end().ends_with('}') && plain(k.trim())).map_or(b, |x| x.0.trim_end()) }).and_then(|b| b.strip_suffix('}')).and_then(|b| b.rsplit_once('{')) {
            for n in names.1.split(',') { let n = n.trim(); if !n.starts_with("...") { let (left, given) = n.split_once('=').map_or((n, None), |(a, b)| (a, Some(b))); let own = left.split_once(':').map_or(left, |x| x.1).trim(); add(word(n), own, given, None) } }
        }
    }
}

pub(super) struct Around { flows: BTreeMap<String, Flow>, links: Links, far: RefCell<BTreeMap<String, BTreeMap<String, Place>>> }
/// One function an address reaches: its file, its text and its values.
struct Part { path: String, text: String, params: Vec<String> }
impl Around {
    pub(super) fn read(files: &BTreeMap<String, String>) -> Self {
        let flows: BTreeMap<String, Flow> = files.iter().filter(|(p, _)| reads(p)).map(|(p, t)| (p.clone(), Flow::read(links::ext(p), t))).collect();
        Self { links: Links::read(&flows), flows, far: RefCell::default() }
    }
    fn part(&self, path: &str, name: &str) -> Option<Part> {
        let of = |path: &str, name: &str| { let f = self.flows.get(path)?; Some(Part { path: path.into(), text: f.body(name)?, params: f.about(name)?.0 }) };
        if let Some(p) = of(path, name) { return Some(p) }
        let mut far = self.far.borrow_mut();
        let known = far.entry(path.to_owned()).or_insert_with(|| self.links.functions(path, &self.flows));
        let to = known.get(name)?;
        of(&to.0, &to.1)
    }
    /// The text a constant or class starts with, here or where it comes from.
    fn thing(&self, path: &str, name: &str) -> Option<(String, usize)> {
        let at = |path: &str, name: &str| self.flows.get(path)?.lines.iter().position(|l| { let l = l.trim_start_matches("export ").trim_start_matches("default "); [format!("const {name}"), format!("let {name}"), format!("var {name}"), format!("class {name}"), format!("{name} =")].iter().any(|k| l.strip_prefix(k.as_str()).is_some_and(|r| !r.starts_with(word))) }).map(|n| (path.to_owned(), n));
        at(path, name).or_else(|| self.links.origins(path).into_iter().find(|o| o.0 == name).and_then(|o| at(&o.2.0, &o.2.1)))
    }
    /// Fields of a form made with zod, Joi, yup or superstruct.
    fn form(&self, path: &str, name: &str) -> Option<Vec<String>> {
        let (file, n) = self.thing(path, name)?;
        let whole = self.flows[&file].lines[n..].iter().take(200).cloned().collect::<Vec<_>>().join("\n");
        let head = whole.split_once('=')?.1.trim_start();
        let made = ["z.object(", "z.strictObject(", "Joi.object(", "joi.object(", "yup.object(", "v.object(", "object("].iter().find_map(|k| head.strip_prefix(k)).or_else(|| ["Joi.object().keys(", "yup.object().shape("].iter().find_map(|k| head.strip_prefix(k)))?;
        fields(made, &shapes::described)
    }
    /// Fields of a Python class that describes a body.
    fn class(&self, path: &str, name: &str) -> Option<Vec<String>> {
        let (file, n) = self.thing(path, name)?;
        let lines = &self.flows[&file].lines;
        let deep = |l: &str| l.len() - l.trim_start().len();
        if !lines[n].contains("class ") { return None }
        let inside: Vec<&String> = lines[n + 1..].iter().filter(|l| !l.trim().is_empty()).take_while(|l| deep(l) > deep(&lines[n])).collect();
        let first = deep(inside.first()?);
        Some(inside.iter().filter(|l| deep(l) == first).filter_map(|l| shapes::annotated(l.trim())).filter(|a| !a.starts_with("model_config")).collect())
    }
    /// Fields of an interface or type of TypeScript, or of a form it is made from.
    fn shape(&self, path: &str, name: &str, deep: usize) -> Option<Vec<String>> {
        if name.trim_start().starts_with('{') { return shapes::members(name) }
        let begins = |path: &str, name: &str| self.flows.get(path)?.lines.iter().position(|l| { let l = l.trim_start_matches("export ").trim_start_matches("declare "); ["interface ", "type "].iter().any(|k| l.strip_prefix(k).and_then(|r| r.strip_prefix(name)).is_some_and(|r| !r.starts_with(word))) }).map(|n| (path.to_owned(), n));
        let (file, n) = begins(path, name).or_else(|| { let end = self.links.typed(path, name)?; begins(&end.0, &end.1) })?;
        let whole = self.flows[&file].lines[n..].iter().take(200).cloned().collect::<Vec<_>>().join("\n");
        if let Some(form) = whole.lines().next().and_then(|l| l.split_once("infer<typeof ")).map(|x| x.1.chars().take_while(|c| word(*c)).collect::<String>()) { return self.form(&file, &form) }
        let head = &whole[..whole.find('{')?];
        let mut out = shapes::members(&whole[head.len()..])?;
        // What it is built upon stands in front of the brackets.
        let from = head.split_once("extends ").map(|x| x.1).or_else(|| head.split_once('=').map(|x| x.1)).unwrap_or("");
        for up in from.split([',', '&']).map(str::trim).filter(|u| plain(u)) { match self.shape(&file, up, deep + 1).filter(|_| deep < 4) { Some(f) => for f in f { put(&mut out, f) }, None => put(&mut out, "…".into()) } }
        Some(out)
    }
    /// Fields the code gives a type of its own: `const input: Order = req.body`,
    /// `req.body as Order`, `Request<P, A, Order, Query>`.
    fn stated(&self, path: &str, text: &str, body: &mut Vec<String>, query: &mut Vec<String>) {
        for l in text.lines() {
            for (what, into) in [("body", &mut *body), ("query", &mut *query)] {
                let Some((left, right)) = ["req.", "request."].iter().find_map(|r| l.split_once(&format!("{r}{what}"))) else { continue };
                let kind = right.trim_start().strip_prefix("as ").map(|r| r.split([';', ')', ',']).next().unwrap_or("").trim())
                    .or_else(|| left.trim_end().strip_suffix('=').and_then(|b| b.rsplit_once(':')).map(|x| x.1.trim()).filter(|k| k.starts_with(|c: char| c.is_uppercase())));
                for f in kind.and_then(|k| self.shape(path, k, 0)).unwrap_or_default() { put(into, f) }
            }
        }
        let all = shapes::generic(text, "Request");
        for (i, into) in [(2, &mut *body), (3, &mut *query)] { if let Some(k) = all.get(i) { for f in self.shape(path, k, 0).unwrap_or_default() { put(into, f) } } }
    }

    /// ` body: name, price; query: page -> 200 {id}; 404 {error}`
    pub(super) fn of(&self, path: &str, line: usize, own: (usize, String)) -> String {
        let ext = links::ext(path);
        let py = ext == "py";
        let lines = &self.flows[path].lines;
        let own_text = own.1.clone();
        let mut todo = vec![(Part { path: path.into(), text: own.1, params: vec![] }, 0)];
        // `app.post('/x', check, orders.create)`: every named function counts.
        if !py {
            let call = self.flows[path].statement(line, &lines[line]);
            if let Some((all, _)) = call.find('(').and_then(|i| inside(&call[i..])) {
                for a in all.iter().skip(1) { let a = a.trim(); let name = a.split('(').next().unwrap_or(""); if name.split('.').all(plain) { if let Some(p) = self.part(path, name).filter(|p| p.text != todo[0].0.text) { todo.push((p, 0)) } } }
            }
        }
        let (mut body, mut query) = (Vec::new(), Vec::new());
        let mut gives: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut seen = BTreeSet::new();
        let mut n = 0;
        while n < todo.len() && n < 12 {
            let (Part { path, text, params }, deep) = (Part { path: todo[n].0.path.clone(), text: todo[n].0.text.clone(), params: todo[n].0.params.clone() }, todo[n].1);
            n += 1;
            if !seen.insert((path.clone(), text.clone())) { continue }
            let (all, more) = self.words(&text, &params, py);
            for (w, b) in all.iter().chain(&more) { taken(py, &text, w, if *b { &mut body } else { &mut query }) }
            if !py { self.stated(&path, &text, &mut body, &mut query) }
            let bodies: Vec<&String> = all.iter().filter(|w| w.1).map(|w| &w.0).collect();
            for (name, args) in calls(&text) {
                // `Order.parse(req.body)` and `validate(Order)`.
                let whole = args.iter().any(|a| bodies.iter().any(|b| a.trim_start_matches("await ").trim() == **b));
                if let Some((form, how)) = name.rsplit_once('.') { if whole && ["parse", "safeParse", "parseAsync", "safeParseAsync", "validate", "validateAsync", "validateSync", "assert"].contains(&how) { for f in self.form(&path, form).unwrap_or_default() { put(&mut body, f) } } }
                if n == 1 && !py { for a in &args { if plain(a) { for f in self.form(&path, a).unwrap_or_default() { put(&mut body, f) } } } }
                if deep >= 3 { continue }
                let handed: Vec<(usize, &str)> = args.iter().enumerate().filter(|(_, a)| ["req", "request", "ctx", "res", "reply", "response"].contains(&a.trim())).map(|(i, a)| (i, a.trim())).collect();
                if !whole && handed.is_empty() { continue }
                let Some(far) = self.part(&path, &name) else { continue };
                for (i, a) in args.iter().enumerate() { if bodies.iter().any(|b| a.trim_start_matches("await ").trim() == **b) { if let Some(p) = far.params.get(i) { taken(py, &far.text, p, &mut body); if p.starts_with('{') { for k in keys(p).unwrap_or_default() { put(&mut body, k) } } for (name, args) in calls(&far.text) { if let Some((form, _)) = name.rsplit_once('.') { if args.iter().any(|a| a.trim() == p) { for f in self.form(&far.path, form).unwrap_or_default() { put(&mut body, f) } } } } } } }
                if !handed.is_empty() { todo.push((far, deep + 1)) }
            }
            if py { self.python(&path, &text, &mut body, &mut gives) } else { self.script(&path, &text, &mut gives) }
        }
        // The decorator can name the form and the usual code.
        if py {
            let call = self.flows[path].statement(line, &lines[line]);
            let get = |k: &str| call.split_once(&format!("{k}=")).map(|x| x.1.chars().take_while(|c| word(*c) || *c == '.').collect::<String>());
            let code = get("status_code").filter(|c| c.chars().all(|c| c.is_ascii_digit()) && !c.is_empty());
            if let Some(c) = &code { if let Some(v) = gives.remove("200") { gives.insert(c.clone(), v); } }
            // FastAPI: a plain value that is not in the address comes from the query.
            if !call.contains(".route(") { if let Some(head) = own_text.split_once("def ").and_then(|x| x.1.find('(').and_then(|i| inside(&x.1[i..]))) { for a in head.0 {
                let kind = a.split_once(':').map_or("", |x| x.1.split('=').next().unwrap_or("")).trim();
                let name = a.split(':').next().unwrap_or("").trim();
                if !["int", "str", "float", "bool", "Optional[", "list[", "List["].iter().any(|k| kind.starts_with(k)) || call.contains(&format!("{{{name}}}")) || call.contains(&format!("{{{name}:")) || a.contains("Depends(") || a.contains("Header(") || a.contains("Cookie(") || a.contains("Form(") || a.contains("Body(") { continue }
                if let Some(f) = shapes::annotated(a) { put(&mut query, f) }
            } } }
            if let Some(m) = get("response_model") { gives.insert(code.unwrap_or_else(|| "200".into()), self.class(path, &m).unwrap_or_else(|| vec![m])); }
        }
        let part = |name: &str, list: &[String]| if list.is_empty() { None } else { Some(format!("{name}: {}", list.join(", "))) };
        let all: Vec<String> = [part("body", &body), part("query", &query)].into_iter().flatten().collect();
        let end: Vec<String> = gives.iter().take(8).map(|(c, k)| if k.is_empty() { c.clone() } else { format!("{c} {{{}}}", k.join(", ")) }).collect();
        format!("{}{}", if all.is_empty() { String::new() } else { format!(" {}", all.join("; ")) }, if end.is_empty() { String::new() } else { format!(" -> {}", end.join("; ")) })
    }
    /// Names under which body (true) and query (false) are known in a text:
    /// the ones that hold the whole, and the ways to reach a single field.
    #[allow(clippy::type_complexity)]
    fn words(&self, text: &str, params: &[String], py: bool) -> (Vec<(String, bool)>, Vec<(String, bool)>) {
        let mut all: Vec<(String, bool)> = Vec::new();
        let mut who = vec!["req".to_owned(), "request".into(), "ctx.request".into()];
        // The first value of a handler may have a name of its own.
        if let Some(p) = params.first().filter(|p| plain(p) && ["r", "rq", "_req", "event", "c"].contains(&p.as_str())) { who.push(p.clone()) }
        for w in who { all.push((format!("{w}.body"), true)); all.push((format!("{w}.query"), false)) }
        if py { for (w, b) in [("request.json", true), ("request.form", true), ("request.args", false), ("request.query_params", false)] { all.push((w.into(), b)) } }
        // `data = request.get_json()` or `const input = req.body`: then its own name counts.
        let mut more = Vec::new();
        for l in text.lines() {
            let Some((name, value)) = l.split_once(" = ") else { continue };
            let name = name.trim().trim_start_matches("const ").trim_start_matches("let ").trim_start_matches("var ").trim();
            let value = value.trim().trim_start_matches("await ").trim_end_matches(';').trim_end_matches(" || {}");
            if !plain(name) { continue }
            if ["request.get_json()", "request.get_json(force=True)", "request.json", "request.json()", "request.form", "req.body", "request.body", "ctx.request.body", "req.json()"].contains(&value) { all.push((name.into(), true)) }
            // The checked copy of a body has its fields too.
            else if [".parse(req.body)", ".parse(request.body)", ".parse(await req.json())"].iter().any(|e| value.ends_with(e)) { more.push((name.into(), true)) }
        }
        for w in ["request.get_json()", "await req.json()", "req.json()"] { if text.contains(w) { more.push((w.into(), true)) } }
        (all, more)
    }
    fn script(&self, path: &str, text: &str, gives: &mut BTreeMap<String, Vec<String>>) {
        let held = |v: &str| { let v = v.trim(); sent(false, v).or_else(|| if plain(v) { ["const", "let", "var"].iter().find_map(|k| text.split_once(&format!("{k} {v} = "))).and_then(|x| sent(false, x.1)).or_else(|| { let kind = ["const", "let"].iter().find_map(|k| text.split_once(&format!("{k} {v}: ")))?.1.split('=').next()?.trim(); self.shape(path, kind, 0) }) } else { None }) };
        let mut add = |code: String, k: Option<Vec<String>>| { let all = gives.entry(code).or_default(); for k in k.unwrap_or_default() { put(all, k) } };
        for who in ["res", "reply", "response", "ctx", "c", "Response", "NextResponse"] {
            for (i, _) in text.match_indices(who) {
                if text[..i].ends_with(|c: char| word(c) || c == '.') { continue }
                let mut rest = text[i + who.len()..].trim_start();
                if let Some(r) = rest.strip_prefix(".body").and_then(|r| r.trim_start().strip_prefix('=')).filter(|_| who == "ctx") { add("200".into(), held(r)); continue }
                let mut code: Option<String> = None;
                let mut out = None;
                while let Some(r) = rest.strip_prefix('.') {
                    let name: String = r.chars().take_while(|c| word(*c)).collect();
                    let r = r[name.len()..].trim_start();
                    let Some((args, len)) = r.starts_with('(').then(|| inside(r)).flatten() else { break };
                    let number = |a: Option<&&str>| a.map(|a| a.trim()).filter(|a| a.len() == 3 && a.chars().all(|c| c.is_ascii_digit())).map(str::to_owned);
                    match name.as_str() {
                        "status" | "code" => code = Some(number(args.first()).unwrap_or_else(|| "?".into())),
                        "sendStatus" => { code = number(args.first()); out = Some(None) }
                        "json" | "send" => {
                            if who.ends_with("Response") { code = args.get(1).and_then(|a| a.split_once("status:")).map(|x| x.1.trim().chars().take_while(|c| c.is_ascii_digit()).collect()) } else if who == "c" { code = number(args.get(1)).or(code) }
                            out = Some(args.first().and_then(|a| held(a)));
                        }
                        "end" => out = Some(None),
                        "type" | "set" | "header" | "cookie" => {}
                        _ => break,
                    }
                    rest = r[len..].trim_start();
                }
                if let Some(k) = out { add(code.unwrap_or_else(|| "200".into()), k) }
            }
        }
    }
    fn python(&self, path: &str, text: &str, body: &mut Vec<String>, gives: &mut BTreeMap<String, Vec<String>>) {
        // A typed value names the form of the whole body.
        if let Some(head) = text.split_once("def ").and_then(|x| x.1.find('(').and_then(|i| inside(&x.1[i..]))) {
            for a in head.0 { if let Some((_, kind)) = a.split_once(':') { let k = kind.split('=').next().unwrap_or("").trim(); if k.starts_with(|c: char| c.is_uppercase()) && plain(k) && !["Request", "Response", "Session", "BackgroundTasks", "Optional", "AsyncSession", "HttpRequest", "Depends"].contains(&k) { match self.class(path, k).filter(|c| !c.is_empty()) { Some(f) => for f in f { put(body, f) }, None => put(body, k.into()) } } } }
        }
        let held = |v: &str| { let v = v.trim(); sent(true, v).or_else(|| if plain(v) { text.split_once(&format!("{v} = ")).and_then(|x| sent(true, x.1)) } else { None }) };
        let number = |t: &str| Some(t.trim().chars().take_while(|c| c.is_ascii_digit()).collect::<String>()).filter(|c| c.len() == 3);
        let mut add = |code: String, k: Option<Vec<String>>| { let all = gives.entry(code).or_default(); for k in k.unwrap_or_default() { put(all, k) } };
        for (i, _) in text.match_indices("return ") {
            if text[..i].ends_with(word) { continue }
            let r = text[i + 7..].trim_start();
            if let Some(form) = r.strip_prefix("jsonify").or_else(|| r.strip_prefix("JSONResponse")).or_else(|| r.strip_prefix("JsonResponse")) {
                let Some((args, len)) = inside(form) else { continue };
                let code = args.iter().find_map(|a| a.split_once("status_code=").or_else(|| a.split_once("status="))).and_then(|x| number(x.1)).or_else(|| form[len..].trim_start().strip_prefix(',').and_then(number)).unwrap_or_else(|| "200".into());
                let named: Vec<String> = args.iter().filter_map(|a| a.split_once('=')).map(|(k, v)| (k.trim(), v)).filter(|(k, _)| plain(k) && !["status_code", "status", "content", "safe", "headers"].contains(k)).map(|(k, v)| shapes::field(k, shapes::literal(true, v), false)).collect();
                let first = args.first().map(|a| a.trim_start_matches("content=")).and_then(held);
                add(code, first.or(Some(named)));
            } else if r.starts_with('{') {
                let len = inside(r).map_or(0, |x| x.1);
                add(r[len..].trim_start().strip_prefix(',').and_then(number).unwrap_or_else(|| "200".into()), sent(true, r));
            } else { let v = r.lines().next().unwrap_or(""); let (v, code) = v.split_once(',').map_or((v, None), |(a, b)| (a, number(b))); if let Some(k) = held(v) { add(code.unwrap_or_else(|| "200".into()), Some(k)) } }
        }
        for who in ["HTTPException(", "abort("] { for (i, _) in text.match_indices(who) { if text[..i].ends_with(word) { continue } let r = text[i + who.len()..].trim_start().trim_start_matches("status_code="); if let Some(c) = number(r) { add(c, if who.starts_with('H') { Some(vec!["detail".into()]) } else { None }) } } }
    }
}
/// Every call in a text: `a.b(x, y)` → name and values.
fn calls(text: &str) -> Vec<(String, Vec<String>)> {
    text.match_indices('(').filter_map(|(i, _)| {
        let from = text[..i].rfind(|c| !word(c) && c != '.').map_or(0, |x| x + text[x..].chars().next().map_or(1, char::len_utf8));
        let name = &text[from..i];
        if name.is_empty() || name.starts_with(['.', '0', '1', '2']) || ["if", "for", "while", "switch", "function", "return", "catch"].contains(&name) || text[..from].trim_end().ends_with("function") || text[..from].trim_end().ends_with("def") { return None }
        Some((name.to_owned(), inside(&text[i..])?.0.into_iter().map(str::to_owned).collect()))
    }).take(400).collect()
}
