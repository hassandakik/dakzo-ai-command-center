//! What a task takes for granted. When a request leaves something open, the
//! model names it with its options and its choice. DAKZO itself decides from
//! the words whether a wrong choice would matter: then the owner is asked,
//! otherwise the choice is written down, shown with the answer, and the work
//! goes on.
use super::{engine::Run, files, redact::redact, store};
use serde_json::{json, Value};

const MOST: usize = 6;
/// Beginnings of words, in the three languages, that make a choice weigh more.
const WEIGHTY: &[(&str, &[&str])] = &[
    ("lasting", &["delet", "remov", "drop", "overwrit", "eras", "migrat", "irrevers", "permanent", "reset", "supprim", "efface", "écras", "migr", "définitif", "حذف", "احذف", "مسح", "ترحيل", "نهائي"]),
    ("money", &["price", "pricing", "money", "tax", "vat", "pay", "invoice", "discount", "refund", "cost", "currency", "fee", "salar", "prix", "taxe", "tva", "paie", "paye", "factur", "remise", "rembours", "coût", "devise", "سعر", "أسعار", "ضريبة", "دفع", "فاتورة", "خصم", "تكلفة", "عملة"]),
    ("people", &["customer data", "personal", "privacy", "private", "patient", "health", "email address", "personnel", "privé", "données client", "santé", "شخصي", "خصوصية", "بيانات العملاء", "صحي"]),
    ("access", &["permission", "password", "login", "admin", "role", "security", "secret", "token", "encrypt", "mot de passe", "connexion", "rôle", "sécurité", "chiffr", "صلاحي", "كلمة المرور", "دخول", "مدير", "أمان", "تشفير"]),
    ("outside", &["publish", "deploy", "production", "send", "live site", "release", "public", "publi", "déploi", "envoy", "نشر", "إرسال", "إنتاج", "إطلاق"]),
    ("law", &["legal", "licence", "license", "contract", "gdpr", "consent", "légal", "juridique", "contrat", "rgpd", "consentement", "قانون", "ترخيص", "عقد", "موافقة"]),
];
/// Why this choice needs the owner, or nothing.
fn weight(text: &str) -> Option<&'static str> {
    let low = format!(" {} ", text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
    // Arabic writes "the", "and" and "for" together with the word.
    WEIGHTY.iter().find(|(_, all)| all.iter().any(|w| if w.is_ascii() || !w.starts_with(|c| ('\u{600}'..='\u{6ff}').contains(&c)) { low.contains(&format!(" {w}")) } else { low.contains(w) })).map(|x| x.0)
}
struct Open { open: String, options: Vec<String>, choice: String, matters: bool }
fn read(args: &Value) -> Option<Open> {
    let clean = |v: &Value, n: usize| v.as_str().map(|t| files::clip(redact(t.trim()).as_str(), n).replace(['\n', '\r'], " ")).filter(|t| !t.is_empty());
    let mut options: Vec<String> = args["options"].as_array()?.iter().filter_map(|o| clean(o, 200)).collect();
    options.dedup();
    let choice = clean(&args["choice"], 200)?;
    // Small models sometimes give the number of the option.
    let choice = choice.parse::<usize>().ok().and_then(|n| options.get(n.checked_sub(1)?).cloned()).unwrap_or(choice);
    if !options.iter().any(|o| o.eq_ignore_ascii_case(&choice)) { options.push(choice.clone()) }
    if !(2..=5).contains(&options.len()) { return None }
    Some(Open { open: clean(&args["open"], 400)?, options, choice, matters: args["matters"] == true || args["matters"] == "true" })
}
pub(super) fn tool() -> Value {
    json!({"type":"function","function":{"name":"decide_open_point","description":"When the request leaves a choice open: name it, the options and your pick. DAKZO asks the owner only if it matters.","parameters":{"type":"object","properties":{
        "open":{"type":"string","description":"What is unclear"},"options":{"type":"array","items":{"type":"string"}},"choice":{"type":"string","description":"The safest option"},"matters":{"type":"boolean","description":"Is a wrong pick costly?"}},"required":["open","options","choice"]}}})
}
impl Run {
    pub(super) fn open_point(&mut self, args: &Value) -> Result<String, String> {
        let p = read(args).ok_or("Give what is open, two to five options and your choice.")?;
        let before = store::rows(&*self.inner.db()?, "SELECT title,detail FROM activities WHERE run_id=?1 AND kind='assumption'", &[&self.id])?;
        // Settled once is settled; asking again would only cost the owner's time.
        if let Some(b) = before.iter().find(|b| b["detail"].as_str().and_then(|d| d.split_once('\n')).is_some_and(|(open, _)| open.eq_ignore_ascii_case(&p.open))) { return Ok(format!("Already settled: {}", b["detail"].as_str().and_then(|d| d.split_once('\n')).map_or("", |x| x.1))) }
        if before.len() >= MOST { return Err("Enough open points for one task. Do what is clear and list the rest in your answer.".into()) }
        let why = weight(&format!("{} {}", p.open, p.options.join(" "))).or(p.matters.then_some("said"));
        let Some(why) = why else {
            let a = self.begin("assumption", "DAKZO", "Assumed", &format!("{}\n{}", p.open, p.choice))?;
            self.end(a, Ok(&p.options.join("\n")))?;
            return Ok(format!("Written down for the owner. Go on with: {}", p.choice));
        };
        let asked = self.approval("question", "Decide an open point", "The answer changes the result, so DAKZO does not guess.", json!({"question":p.open,"options":p.options,"choice":p.choice,"why":why}));
        let note = store::rows(&*self.inner.db()?, "SELECT note FROM approvals WHERE run_id=?1 AND kind='question' ORDER BY rowid DESC LIMIT 1", &[&self.id])?.pop().and_then(|r| r["note"].as_str().map(|n| n.trim().to_owned())).unwrap_or_default();
        if asked.is_err() {
            self.guard()?;
            let a = self.begin("assumption", "You", "Left open by you", &format!("{}\n{}", p.open, note))?;
            self.end(a, Ok(""))?;
            return Err(format!("The owner left this open. Do not decide it yourself: leave that part undone and say so. {note}"));
        }
        let answer = if note.is_empty() { p.choice } else { note };
        let a = self.begin("assumption", "You", "Decided by you", &format!("{}\n{answer}", p.open))?;
        self.end(a, Ok(&p.options.join("\n")))?;
        Ok(format!("The owner decided: {answer}"))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn harmless_choices_are_told_from_those_with_consequences() {
        for harmless in ["Name of the new file: list.js or items.js", "Tabs or spaces", "Quelle couleur pour le titre", "أي لون للعنوان", "Sort by name or by date"] { assert_eq!(weight(harmless), None, "{harmless}") }
        for (text, why) in [("Delete old orders or keep them", "lasting"), ("Is the price with or without tax", "money"), ("Who may see personal notes", "people"), ("Should every admin be able to log in", "access"), ("Deploy today", "outside"), ("Quel contrat s'applique", "law"), ("Supprimer les anciens fichiers", "lasting"), ("هل نحذف الطلبات القديمة", "lasting"), ("السعر مع الضريبة", "money")] { assert_eq!(weight(text), Some(why), "{text}") }
    }
    #[test]
    fn a_number_or_a_new_choice_is_understood_and_one_option_is_no_choice() {
        let p = read(&json!({"open":"Where?","options":["left","right"],"choice":"2"})).unwrap();
        assert_eq!((p.choice.as_str(), p.options.len(), p.matters), ("right", 2, false));
        assert_eq!(read(&json!({"open":"Where?","options":["left"],"choice":"middle"})).unwrap().options, ["left", "middle"]);
        assert!(read(&json!({"open":"Where?","options":["left"],"choice":"left"})).is_none() && read(&json!({"open":"","options":["a","b"],"choice":"a"})).is_none());
    }
}
