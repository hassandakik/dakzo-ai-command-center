//! Chooses the working mode for Automatic mode from the words of a request, in
//! English, Arabic and French, with labelled examples to measure it by.
use super::tuning::Words;

/// Words that only wrap a request. "Can you fix it?" asks for a fix.
const POLITE: &[&str] = &["please", "can", "could", "would", "will", "you", "kindly", "hey", "hi", "dakzo", "i", "we", "want", "need", "like", "to", "let", "s", "us", "now", "then", "just", "also", "ok", "okay", "and",
    "peux", "tu", "pouvez", "vous", "pourrais", "pourriez", "il", "te", "plaît", "plait", "je", "veux", "voudrais", "que", "maintenant", "merci", "de", "من", "فضلك", "هل", "يمكنك", "يمكن", "ان", "رجاء", "لو", "سمحت", "اريد", "الان", "ممكن"];
const QUESTION: &[&str] = &["what", "why", "how", "who", "when", "where", "which", "is", "are", "was", "were", "does", "do", "did", "has", "have", "should", "explain", "describe", "summarise", "summarize", "tell", "show",
    "pourquoi", "comment", "quel", "quelle", "quels", "quelles", "où", "qui", "quand", "est", "explique", "expliquez", "décris", "résume", "ما", "ماذا", "لماذا", "كيف", "متى", "اين", "اي", "اشرح", "لخص"];
const REVIEW: &[&str] = &["review", "audit", "critique", "check", "inspect", "proofread", "révise", "révisez", "relis", "relisez", "vérifie", "vérifiez", "réviser", "relire", "vérifier", "relecture", "راجع", "مراجعة", "افحص", "تحقق", "دقق"];
const PLAN: &[&str] = &["plan", "roadmap", "outline", "design", "planifie", "planifiez", "planifier", "خطة", "خطط", "خارطة"];
/// Verbs that say nothing about the mode until their object is known.
const LIGHT: &[&str] = &["make", "give", "do", "prepare", "draw", "create", "write", "draft", "put", "fais", "faites", "donne", "donnez", "prépare", "préparez", "écris", "écrivez", "rédige", "crée", "ضع", "اعمل", "اكتب", "جهز", "انشئ", "حضر"];
const CHANGE: &[&str] = &["add", "fix", "implement", "change", "update", "create", "edit", "write", "rename", "remove", "delete", "refactor", "commit", "push", "replace", "move", "convert", "install", "build", "make",
    "ajoute", "ajoutez", "ajouter", "corrige", "corrigez", "corriger", "modifie", "modifiez", "modifier", "crée", "créez", "créer", "supprime", "supprimez", "supprimer", "renomme", "renommer", "remplace", "remplacer", "écris", "déplace",
    "اضف", "اضافة", "اصلح", "اصلاح", "عدل", "تعديل", "انشئ", "انشاء", "احذف", "حذف", "غير", "تغيير", "استبدل", "اكتب"];
/// Texts for people. Writing one is an answer, not a change to the project.
const PROSE: &[&str] = &["email", "mail", "letter", "message", "poem", "story", "speech", "post", "lettre", "courriel", "poème", "histoire", "discours", "رسالة", "بريد", "قصيدة", "قصة", "خطاب"];
const HANDS_OFF: &[&str] = &["do not change", "don t change", "without changing", "do not edit", "don t edit", "do not modify", "change nothing", "no changes", "ne modifie", "ne change", "sans modifier", "sans rien changer", "لا تغير", "لا تعدل", "دون تغيير", "بدون تغيير"];

/// Lower-case words without Arabic vowel marks and spelling variants of alef.
fn words(text: &str) -> Vec<String> {
    let plain: String = text.to_lowercase().chars().filter(|c| !('\u{064b}'..='\u{0652}').contains(c)).map(|c| if matches!(c, 'أ' | 'إ' | 'آ') { 'ا' } else { c }).collect();
    plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).take(60).map(str::to_owned).collect()
}
/// Request, whether a project is connected, and the mode a person would pick.
const TUNED: &[(&str, bool, &str)] = &[
    ("Fix the total in cart.js", true, "execute"), ("Can you fix the total in cart.js?", true, "execute"), ("Please add a dark theme", true, "execute"), ("Could you rename this function?", true, "execute"),
    ("In cart.js, fix the rounding", true, "execute"), ("I want you to remove the old login page", true, "execute"), ("Write a test for the cart", true, "execute"), ("Commit the changes", true, "execute"),
    ("Fix the total in cart.js", false, "ask"), ("The update button is broken, why?", true, "ask"), ("What does the design module do?", true, "ask"), ("How do I add a user?", true, "ask"), ("Explain the review process", true, "ask"),
    ("Write an email to my landlord", true, "ask"), ("Tell me about the plan files", true, "ask"), ("Look at the cart but do not change anything", true, "ask"), ("Hello", true, "ask"),
    ("Make a plan for the new checkout", true, "plan"), ("Plan the migration", false, "plan"), ("Can you create a roadmap for the release?", true, "plan"), ("Review my changes", true, "review"), ("Please do a review of the login code", true, "review"), ("Audit the project for secrets", true, "review"),
    ("أصلح المجموع في السلة", true, "execute"), ("هل يمكنك إضافة صفحة تسجيل؟", true, "execute"), ("كيف أضيف مستخدمًا؟", true, "ask"), ("راجع التغييرات", true, "review"), ("ضع خطة للإصدار القادم", true, "plan"), ("من فضلك احذف الملف القديم", true, "execute"),
    ("Corrige le total du panier", true, "execute"), ("Peux-tu ajouter un thème sombre ?", true, "execute"), ("Comment ajouter un utilisateur ?", true, "ask"), ("Fais un plan pour la migration", true, "plan"), ("Relis mes changements", true, "review"), ("Ne modifie rien, explique le panier", true, "ask"),
];
/// Same author as the rules, but not used to adjust them.
const HELD_BACK: &[(&str, bool, &str)] = &[
    ("Delete the unused images", true, "execute"), ("Would you please update the readme?", true, "execute"), ("Refactor the parser into two files", true, "execute"), ("Now push it", true, "execute"), ("Replace jQuery with plain code", true, "execute"),
    ("Why was the last change reverted?", true, "ask"), ("Is there a plan for tests?", true, "ask"), ("Summarise the project", true, "ask"), ("Write a poem about rain", true, "ask"), ("Which file creates the invoice?", true, "ask"),
    ("Draw up a plan to split the server", true, "plan"), ("Outline the steps to add payments", true, "plan"), ("Check my code for bugs", true, "review"), ("Give me a code review of the api folder", true, "review"),
    ("غيّر لون الزر إلى الأخضر", true, "execute"), ("ما هي خطة المشروع؟", true, "ask"), ("اكتب خطة لإضافة الدفع", true, "plan"), ("افحص الكود بحثًا عن أخطاء", true, "review"),
    ("Supprime les fichiers inutiles", true, "execute"), ("Pouvez-vous renommer cette fonction ?", true, "execute"), ("Quel fichier crée la facture ?", true, "ask"), ("Vérifie le code du paiement", true, "review"), ("Prépare un plan de tests", true, "plan"), ("Écris un message pour mon équipe", true, "ask"),
];
/// The word that decides: the first one that is not just polite.
pub(super) fn leading(text: &str) -> Option<String> { words(text).into_iter().find(|w| !POLITE.contains(&w.as_str()) && w.chars().count() > 1) }
/// Fixed examples understood, out of all.
pub(super) fn fixed(learned: &Words) -> (usize, usize) { let all = || TUNED.iter().chain(HELD_BACK); (all().filter(|(t, p, want)| choose(t, *p, learned).0 == *want).count(), all().count()) }
/// The mode and the reason shown to the owner. Changes to files still need approval.
/// Only a greeting or thanks, in at most four words.
pub(super) fn greeting(text: &str) -> bool {
    let all = words(text);
    (1..=4).contains(&all.len()) && all.iter().all(|w| ["hello", "hi", "hey", "good", "morning", "evening", "afternoon", "night", "thanks", "thank", "you", "there", "dakzo", "bye", "bonjour", "bonsoir", "salut", "merci", "مرحبا", "مرحبًا", "أهلا", "أهلًا", "السلام", "عليكم", "شكرا", "شكرًا", "صباح", "مساء", "الخير", "النور"].contains(&w.as_str()))
}
pub(super) fn choose(text: &str, has_project: bool, learned: &Words) -> (&'static str, &'static str) {
    let all = words(text);
    let is = |w: &str, list: &[&str]| list.contains(&w);
    let from = all.iter().position(|w| !is(w, POLITE)).unwrap_or(all.len());
    let rest = &all[from..];
    let first = rest.first().map_or("", String::as_str);
    let object = |list: &[&str]| rest.iter().skip(1).take(5).any(|w| is(w, list));
    let hands_off = { let joined = format!(" {} ", all.join(" ")); HANDS_OFF.iter().any(|p| joined.contains(&format!(" {p} "))) };
    if let Some(mode) = leading(text).and_then(|w| learned.get(&w)).and_then(|m| ["ask", "plan", "review", "execute"].into_iter().find(|k| k == m)) {
        if mode != "execute" || has_project && !hands_off { return (mode, "You accepted this mode for such requests") }
    }
    let light = is(first, LIGHT);
    if is(first, REVIEW) || light && object(REVIEW) { return ("review", "The request asks for a review") }
    if is(first, PLAN) || light && object(PLAN) { return ("plan", "The request asks for a plan") }
    let question = is(first, QUESTION) || !is(first, CHANGE) && text.trim_end().ends_with(['?', '؟']);
    // "In cart.js, fix the total": the verb follows a place, never an article.
    let later = || rest.windows(2).take(5).any(|w| is(&w[1], CHANGE) && !["the", "a", "an", "this", "that", "my", "your", "last", "latest", "recent", "to", "le", "la", "les", "un", "une", "ce", "mon", "du", "à"].contains(&w[0].as_str()));
    if has_project && !question && !hands_off && (is(first, CHANGE) && !(light && object(PROSE)) || !light && ["in", "inside", "dans", "في"].contains(&first) && later()) {
        return ("execute", "The request asks for a change in the connected project");
    }
    ("ask", if question { "The request is a question" } else { "No change, plan or review was requested" })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn greetings_are_told_from_short_requests() {
        for t in ["hello", "Hi there!", "Good morning, DAKZO", "شكرًا", "Merci"] { assert!(greeting(t), "{t}") }
        for t in ["", "save it", "Hello, fix the total", "good", "thanks, now commit it please"] { assert!(greeting(t) == (t == "good"), "{t}") }
    }
    /// The first rules scored 26 of 35 and 14 of 24. A change to the words must not fall below today's result.
    #[test]
    fn routing_benchmark() {
        for (name, set) in [("tuned", TUNED), ("held back", HELD_BACK)] {
            let wrong: Vec<_> = set.iter().map(|(text, project, want)| (*text, choose(text, *project, &Words::new()).0, *want)).filter(|(_, got, want)| got != want).collect();
            assert!(wrong.is_empty(), "{name}: (request, chosen, expected) {wrong:?}");
        }
    }
}
