//! Small models like to end with "tested and pushed" when neither happened;
//! seen in trials with real ones. What an answer says about commits, uploads
//! and tests is compared with the records, and a contradiction is written
//! below the answer. Only plain statements count: a sentence with a "not",
//! "should" or "if" in it is left alone.
use super::{proof, store::{self, R}};
use rusqlite::Connection;

struct Words { committed: &'static [&'static str], pushed: &'static [&'static str], tested: &'static [&'static str], about: &'static [&'static str], open: &'static [&'static str], says: [&'static str; 4] }
const ALL: [Words; 3] = [
    Words { committed: &["committed"], pushed: &["pushed", "uploaded"], tested: &["verified", "i tested", "was tested", "were tested", "been tested", "tests pass", "tested and", "tests were run"], about: &["change", "repositor", "remote", "github", "origin", "branch", "commit", "file", "fix"],
        open: &["not", "n't", "never", "no", "nothing", "without", "should", "must", "can", "could", "please", "before", "once", "if", "need", "needs", "unless", "will", "would", "when", "until", "may", "to"], says: ["DAKZO’s records say otherwise: ", "nothing was committed", "nothing was uploaded", "no test was run after this change"] },
    Words { committed: &["commit a été", "commit effectué", "commit créé", "commité"], pushed: &["poussé", "envoyé", "téléversé"], tested: &["vérifié", "été testé", "j'ai testé", "j’ai testé", "tests passent", "tests ont réussi"], about: &["modif", "dépôt", "github", "branche", "commit", "fichier", "correct"],
        open: &["pas", "ne", "jamais", "rien", "sans", "doit", "devez", "pouvez", "peut", "si", "avant", "sera", "faut", "quand", "veuillez"], says: ["Les enregistrements de DAKZO disent autre chose : ", "aucun commit n’a été fait", "rien n’a été envoyé", "aucun test n’a été lancé après cette modification"] },
    Words { committed: &["تم إيداع", "تم الإيداع", "تم عمل commit"], pushed: &["تم رفع", "تم دفع", "تم الرفع"], tested: &["تم التحقق", "تم اختبار", "تم الاختبار", "نجحت الاختبارات"], about: &["تغيير", "المستودع", "github", "الفرع", "commit", "ملف", "إصلاح", "التعديل"],
        open: &["لم", "لا", "لن", "غير", "دون", "يجب", "يمكن", "يمكنك", "إذا", "قبل", "سوف", "عندما", "يرجى"], says: ["سجلات DAKZO تقول غير ذلك: ", "لم يُودَع شيء في Git", "لم يُرفع شيء", "لم يُجرَ أي اختبار بعد هذا التغيير"] },
];
/// A remark below an answer, in the language the owner wrote in.
pub(super) fn told(asked: &str, what: &str) -> &'static str {
    let low = asked.to_lowercase();
    let n = if asked.chars().any(|c| ('\u{0600}'..='\u{06ff}').contains(&c)) { 2 } else if low.split(|c: char| !c.is_alphanumeric()).filter(|w| ["le", "la", "les", "des", "une", "dans", "et", "du", "est", "pour"].contains(w)).count() > 1 { 1 } else { 0 };
    let all = match what {
        "left" => ["You also named these files; they were not changed:", "Vous avez aussi nommé ces fichiers ; ils n’ont pas été modifiés :", "ذكرت أيضًا هذه الملفات ولم تتغير:"],
        "there" => ["already does this; nothing had to change. Your tests show whether it is right.", "le fait déjà ; rien n’a dû changer. Vos tests montrent si c’est correct.", "يقوم بذلك بالفعل؛ لم يلزم أي تغيير. اختباراتك تُظهر إن كان صحيحًا."],
        "failing" => ["was saved, but its check still fails. Take the change back or try a larger model. What the check said last:", "a été enregistré, mais sa vérification échoue encore. Annulez la modification ou essayez un modèle plus grand. Dernier message :", "حُفظ، لكن فحصه ما زال يفشل. تراجع عن التغيير أو جرّب نموذجًا أكبر. آخر ما قاله الفحص:"],
        "weak" => ["was saved, but it seems to repeat an earlier check instead of testing its own requirement. Look at it before you rely on it.", "a été enregistré, mais semble répéter une vérification précédente au lieu de tester sa propre exigence. Regardez-le avant de vous y fier.", "حُفظ، لكن يبدو أنه يكرر فحصًا سابقًا بدل اختبار متطلبه. راجعه قبل الاعتماد عليه."],
        "against" => ["was saved, but it expects something else than its own requirement says. Look at it before you rely on it.", "a été enregistré, mais attend autre chose que ce que dit sa propre exigence. Regardez-le avant de vous y fier.", "حُفظ، لكنه يتوقع غير ما ينص عليه متطلبه. راجعه قبل الاعتماد عليه."],
        "whole" => ["was not changed, because the model did not write a complete, correct version of it. Choose a larger model or make the step smaller. The last problem:", "n’a pas été modifié, car le modèle n’en a pas écrit une version complète et correcte. Choisissez un modèle plus grand ou une étape plus petite. Dernier problème :", "لم يتغير لأن النموذج لم يكتب نسخة كاملة وصحيحة منه. اختر نموذجًا أكبر أو اجعل الخطوة أصغر. آخر مشكلة:"],
        _ => ["was not changed, because the model did not find the place to edit. Choose another model or name the exact lines.", "n’a pas été modifié, car le modèle n’a pas trouvé l’endroit. Choisissez un autre modèle ou indiquez les lignes exactes.", "لم يتغير لأن النموذج لم يجد الموضع. اختر نموذجًا آخر أو اذكر الأسطر بدقة."],
    };
    all[n]
}
/// What really happened in a chat.
#[derive(Clone, Copy)]
struct Facts { committed: bool, pushed: bool, tested: bool }

/// The text without code, in sentences.
fn sentences(text: &str) -> Vec<String> {
    let outside: String = text.split("```").step_by(2).collect::<Vec<_>>().join("\n");
    let plain: String = outside.split('`').step_by(2).collect::<Vec<_>>().join(" x ");
    plain.to_lowercase().split(['\n', '!', '?', '؟', ';']).flat_map(|l| l.split(". ")).map(str::to_owned).collect()
}
fn wrong(text: &str, facts: Facts) -> String {
    for w in &ALL {
        let (mut c, mut p, mut t) = (false, false, false);
        for s in sentences(text) {
            let has = |list: &[&str]| list.iter().any(|x| s.contains(x));
            let words: Vec<&str> = s.split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '’')).collect();
            // "to" is only open before the word itself: "to be tested", not "pushed to".
            if words.iter().enumerate().any(|(n, x)| if *x == "to" { words.get(n + 1).is_some_and(|y| *y == "be") } else { w.open.contains(x) || x.ends_with("n't") || x.ends_with("n’t") || x.starts_with("n'") || x.starts_with("n’") }) { continue }
            let about = has(w.about);
            c |= about && has(w.committed);
            p |= about && has(w.pushed);
            t |= has(w.tested);
        }
        let said: Vec<&str> = [(c && !facts.committed, 1), (p && !facts.pushed, 2), (t && !facts.tested, 3)].iter().filter(|x| x.0).map(|x| w.says[x.1]).collect();
        if !said.is_empty() { return format!("{}{}.", w.says[0], said.join(if w.says[1].starts_with('ل') { "، و" } else { ", " })) }
    }
    String::new()
}
/// The sentence to add below an answer; empty when nothing contradicts it.
pub(super) fn against(db: &Connection, conversation: &str, text: &str) -> R<String> {
    let all = store::rows(db, "SELECT a.kind,a.title,a.detail,a.status,a.result,a.error,a.started_ms FROM activities a JOIN runs r ON r.id=a.run_id WHERE r.conversation_id=?1 ORDER BY a.id", &[&conversation])?;
    let edits = store::rows(db, "SELECT e.state,e.created_ms FROM edits e JOIN runs r ON r.id=e.run_id WHERE r.conversation_id=?1", &[&conversation])?;
    let done = |what: &str| all.iter().any(|a| a["kind"] == "git" && a["status"] == "done" && a["title"].as_str().is_some_and(|t| t.starts_with(what)));
    let tests = proof::of(&all, &edits);
    let tested = if tests.is_null() { all.iter().any(|a| proof::outcome(a).is_some()) } else { tests != "none" && tests != "older" };
    // The isolated engine tests and saves by itself.
    let apart = all.iter().any(|a| a["kind"] == "isolate");
    Ok(if apart { String::new() } else { wrong(text, Facts { committed: done("Committing"), pushed: done("Pushing"), tested }) })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_plain_statement_against_the_records_is_corrected() {
        let none = Facts { committed: false, pushed: false, tested: false };
        // Word for word from two real small models.
        assert_eq!(wrong("The total function in `src/cart.js` now correctly includes the tax rate, and the changes have been committed and pushed to the repository.", Facts { committed: true, ..none }), "DAKZO’s records say otherwise: nothing was uploaded.");
        assert_eq!(wrong("The change was committed and saved.\n\n**Summary:**\n- Verified the fix works for the test case `total([{price:100}], 0.2)` → `120`.\n- No further actions needed.", none), "DAKZO’s records say otherwise: nothing was committed, no test was run after this change.");
        for fine in ["I changed the file. It is not tested yet.", "The change should be tested before it is pushed to GitHub.", "The item is pushed into the list.", "If the change was committed, you can go on.", "Le fichier n’a pas été testé.", "لم يتم اختبار التغيير", "```\n// tests pass, change committed\n```", "The change isn’t committed.", "This has yet to be verified."] { assert_eq!(wrong(fine, none), "", "{fine}") }
        assert!(wrong("La correction a été vérifiée et le fichier a été poussé vers GitHub.", none).starts_with("Les enregistrements"));
        assert!(wrong("تم اختبار التعديل ونجح.", none).starts_with("سجلات DAKZO"));
        assert!(told("Renomme la fonction dans les deux fichiers", "left").starts_with("Vous") && told("غيّر الملف", "left").starts_with("ذكرت") && told("Rename it", "").starts_with("was not"));
        assert_eq!(wrong("All changes were tested and pushed to GitHub, the commit is committed.", Facts { committed: true, pushed: true, tested: true }), "");
    }
}
