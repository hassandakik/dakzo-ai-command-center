//! Recognises names, addresses, telephone numbers, birth dates and identity
//! numbers in a text, in English, French, German and Arabic. It knows forms
//! and common first names, not people: some will be missed, and now and then
//! a harmless word is taken. The owner corrects both with two lists, and
//! reads every text before it goes.
use regex::Regex;
use std::{collections::BTreeSet, ops::Range, sync::OnceLock};

/// Words the owner always wants out, and words that may stay.
#[derive(Default)]
pub(super) struct Words { pub out: Vec<String>, pub keep: Vec<String> }
impl Words {
    pub(super) fn of(db: &rusqlite::Connection, project: &str) -> super::store::R<Words> {
        let v = super::work::data(db, project, "sharing")?;
        let list = |k: &str| v[k].as_array().into_iter().flatten().filter_map(|w| w.as_str().map(str::to_owned)).collect();
        Ok(Words { out: list("out"), keep: list("keep") })
    }
}

/// First names that are hardly ever ordinary words, so "Will", "Mark",
/// "Max", "Rose" and "May" are missing, and names of well-known programs.
const FIRST: &str = "Aaron Abdul Abdullah Adam Adele Adrian Adrien Agnes Ahmad Ahmed Aicha Aisha Alain Albert Alejandro Alexander Alexandra Alexandre Alexis Alfred Ali Alice Alicia Amanda Amelia Amina Amir Amy Ana Anas Andrea Andreas Andrew Angela Anita Anja Anna Anne Annie Anthony Antoine Antonio Arnaud Arthur Audrey Ayman Aymen Aziz Barbara Beatrice Benjamin Bernard Bernd Bernhard Betty Bilal Birgit Boris Brahim Brandon Brenda Brian Brigitte Bruno Camille Carlos Carol Caroline Catherine Cecile Céline Charles Charlotte Chloe Chloé Christian Christina Christine Christophe Christopher Claire Clara Claudia Clément Cynthia Damien Daniel Daniela Danielle David Deborah Denis Dennis Diana Didier Dieter Dominique Donald Dorothy Driss Edward Elena Elias Elisabeth Elizabeth Emily Emma Emmanuel Eric Erik Esther Ethan Eugene Eva Evelyn Fabien Fatiha Fatima Felix Fernando Florence Florian François Françoise Francisco Frank Franz Frédéric Friedrich Gabriel Gary Geoffrey George Georges Gérard Gerald Gerhard Gilles Giovanni Giulia Greg Gregory Guillaume Günter Hamid Hamza Hanna Hannah Hans Harold Hassan Hassane Heather Heinz Helen Helene Hélène Helga Helmut Henri Henry Hicham Houda Hugo Hussein Ibrahim Idriss Imane Ingrid Isabel Isabella Isabelle Ismail Jacob Jacqueline Jacques James Jamal Jamila Jan Janet Jason Javier Jean Jeffrey Jennifer Jeremy Jérôme Jessica Joan Joana Johannes John Jonas Jonathan Jorge José Joseph Joshua Juan Judith Julia Julian Julie Julien Jürgen Justin Kamal Karen Karim Karin Karl Katharina Katherine Kathleen Kenneth Kevin Khadija Khalid Kimberly Klaus Kyle Lars Larry Latifa Laura Lauren Laurence Laurent Layla Leila Leon Leonie Lina Linda Lisa Lorenzo Louis Louise Luca Lucas Lucie Luis Lukas Lydia Mahmoud Malika Manfred Manuel Marc Marcel Marco Margaret Margot Maria Mariam Marie Marina Mario Marion Markus Martha Martin Martina Martine Mary Maryam Mathieu Matthew Matthias Maurice Megan Mehdi Melanie Melissa Michael Michel Michelle Miguel Mohamed Mohammad Mohammed Monika Monique Mounir Muhammad Mustafa Mustapha Nabil Nadia Najat Nancy Naoual Natalie Nathalie Nathan Nicholas Nicolas Nicole Nina Noah Noura Oliver Olivia Olivier Omar Oscar Otto Pablo Pamela Pascal Patricia Patrick Paul Paula Pauline Pedro Peter Petra Philipp Philippe Pierre Rachel Rachid Rachida Rainer Ralf Raymond Rebecca Rene René Renate Richard Rita Robert Roberto Roger Roland Romain Ronald Ruth Ryan Sabine Sabrina Said Saida Salma Sam Samantha Samir Samira Samuel Sandra Sara Sarah Sebastian Sébastien Serge Sergio Sharon Shirley Silvia Simon Simone Sofia Soufiane Sophia Sophie Stefan Stefanie Stephanie Stéphane Stephen Steven Stuart Susan Susanne Sven Sylvie Tarik Tariq Thérèse Theresa Thierry Thomas Timothy Tobias Tom Tomas Ulrich Ursula Uwe Valentin Valerie Valérie Vanessa Vincent Virginie Walter Werner William Wolfgang Xavier Yasmin Yasmina Yassine Youssef Yusuf Yves Yvonne Zakaria Zineb";
/// The same in Arabic script; these can stand alone.
const ARABIC: &str = "محمد أحمد احمد محمود مصطفى فاطمة خديجة عائشة زينب إبراهيم ابراهيم يوسف حسين خالد مريم سارة ليلى طارق هشام بلال حمزة يونس إسماعيل اسماعيل عثمان سمير نادية رنا ياسمين عبدالله";
/// What stands in capitals next to a first name without being a surname.
const PLAIN: &str = "All Work Colleague Colleagues Customer Customers Friend Friends Guest Hiring Madam Manager Member Members Monsieur Madame Both Sir There Tous Alle Zusammen Damen Herren Again Monday Tuesday Wednesday Thursday Friday Saturday Sunday January February March April May June July August September October November December Add And Api App Application Avenue Book Button Cancel Cart Changelog Class Close Code Column Component Copyright Create Data Database Day Default Delete Den Der Die Does Edit Error Everyone Example Feature File Files Form Git Github Has Header Home In Is Key License Licence List Login Menu Model Module New Not Note Of On Open Order Page Plan Please Price Print Project Project's Readme Release Remove Report Request Response Road Save Screen Search Send Server Service Show Sort Status Step Store Street Submit Table Team Test Tests That The This Title To Todo Type Update User Users Value Version View Was Will With World Yes You";
/// Letters of a word in a name, and up to three such words after another.
const CAP: &str = r"(?:\p{Lu}\p{Ll}+(?:[-'’]\p{Lu}\p{Ll}+)*|\p{Lu}['’]\p{Lu}\p{Ll}+|Mc\p{Lu}\p{Ll}+)";

struct Rules { forms: Vec<(&'static str, Regex)>, full: Regex, first: BTreeSet<&'static str>, plain: BTreeSet<&'static str>, bye: Regex, alone: Regex, loose: Regex, arabic: Regex }
fn rules() -> &'static Rules {
    static ALL: OnceLock<Rules> = OnceLock::new();
    ALL.get_or_init(|| {
        let r = |t: &str| Regex::new(t).expect("a fixed pattern");
        let name = format!(r"{CAP}(?: (?:\p{{Lu}}\. )?(?:(?:de|du|van|von|der|den|la|le|el|al|ben|bin) ){{0,2}}{CAP}){{0,2}}");
        // Only inside one line, and never across a line break.
        let s = r"[ \t]";
        let date = r"(?:\d{1,4}[./-]\d{1,2}[./-]\d{1,4}|\d{1,2}(?:st|nd|rd|th|er|\.)? \p{L}{3,10}\.? \d{4}|\p{L}{3,10} \d{1,2},? \d{4})";
        // Each rule takes out its first group.
        let forms = vec![
            ("name", r(&format!(r"\b(?:Mr|Mrs|Ms|Miss|Dr|Prof|Mme|Mlle|Monsieur|Madame|Mademoiselle|Herrn?|Frau)\.?{s}({name})"))),
            ("name", r(&format!(r"(?i:\bmy name is|\bje m['’]appelle|\bmon nom est|\bich hei(?:ß|ss)e|\bmein name ist){s}({name})"))),
            ("name", r(&format!(r"(?m)^{s}*(?i:dear|hi|hello|hey|bonjour|salut|cher|chère|chere|hallo|liebe|lieber){s}+({name}){s}*[,!.]?{s}*$"))),
            ("name", r(&format!(r#"(?i:\b(?:first|last|family|given|full|customer|client|patient|employee|contact)[ _-]?names?|\bsurname|\bpatiente?|\bemployee|\bprénom|\bnom(?: de famille| du client)?|\bvorname|\bnachname)["']?{s}*[:=]{s}*["']?({name})(?:["',;)\]]|{s}*(?:$|\n|\||<))"#))),
            ("name", r(r"(?:السيد|السيدة|الدكتور|الدكتورة|الأستاذ|الأستاذة|الآنسة|اسمي) (\p{Arabic}+(?: (?:بن |ال)?\p{Arabic}+)?)")),
            ("name", r(r"(?:الاسم|اسم العميل|اسم المريض|اسم الموظف)[ \t]*[:=][ \t]*(\p{Arabic}+(?: \p{Arabic}+){0,3})")),
            ("address", r(&format!(r"\b(\d{{1,5}}[a-zA-Z]?,? (?:{CAP} |\d+(?:st|nd|rd|th) |[NSEW]\.? ){{1,4}}(?:Street|St|Road|Rd|Avenue|Ave|Lane|Ln|Drive|Dr|Boulevard|Blvd|Court|Ct|Square|Sq|Terrace|Crescent|Close|Way|Highway|Hwy|Parkway|Pkwy)\b\.?(?:,? (?:Apt|Apartment|Suite|Unit|Flat|Floor)\.? ?#?\w+)?(?:,{s}*{CAP}(?: {CAP}){{0,2}})?(?:,?{s}*[A-Z]{{2}}\b)?(?:,?{s}*(?:\d{{4,5}}(?:-\d{{4}})?|[A-Z]{{1,2}}\d[A-Z0-9]? ?\d[A-Z]{{2}})\b)?)"))),
            ("address", r(&format!(r"\b(\d{{1,4}}(?: ?(?:bis|ter))?,? (?i:rue|avenue|boulevard|bd|place|chemin|impasse|quai|allée|allee|route|cours) (?:(?:de|du|des|la|le|les|l['’]|d['’]|et|\d+) ?){{0,3}}[\p{{Lu}}\d][\p{{L}}'’.-]*(?: [\p{{Lu}}][\p{{L}}'’.-]*){{0,3}}(?:,?{s}*\d{{5}} {CAP}(?: {CAP})?)?)"))),
            ("address", r(&format!(r"\b(\p{{Lu}}[\p{{L}}-]*(?:straße|strasse|str\.|weg|platz|gasse|allee|damm|ufer) \d{{1,4}}[a-z]?\b(?:,?{s}*\d{{5}} {CAP}(?: {CAP})?)?)"))),
            ("address", r(r"((?:\d{1,5}،? )?شارع \p{Arabic}+(?: \p{Arabic}+){0,2}(?:،? ?(?:رقم )?[\d٠-٩]{1,5})?)")),
            ("address", r(&format!(r#"(?i:\b(?:postal|home|street|billing|shipping|delivery|mailing)?[ _-]?address(?:e)?|\banschrift|\bwohnort|\bالعنوان)["']?{s}*[:=]{s}*["']?(\d{{1,5}}[a-zA-Z]?,? [^"'\n;|<>{{}}()=]*\p{{L}}{{3}}[^"'\n;|<>{{}}()=]*|\p{{Lu}}[^"'\n;|<>{{}}()=]* \d+[^"'\n;|<>{{}}()=]*)"#))),
            ("birth", r(&format!(r#"(?i:\bborn(?: on)?|\bdate of birth|\bbirth[ _-]?(?:date|day)|\bdob|\bnée? le|\bdate de naissance|\bgeboren(?: am)?|\bgeburtsdatum|\bتاريخ الميلاد|\bمواليد)["']?{s}*[:=]?{s}*["']?({date})"#))),
            ("id", r(r#"(?i:\bpassport|\bpasseport|\breisepass|\bssn|\bsocial security|\bnational id|\bidentity card|\bid card|\btax id|\bdriving licen[cs]e|\bsécurité sociale|\bcarte d['’]identité|\bcin|\bpersonalausweis|\bرقم الهوية|\bجواز السفر|\bالبطاقة الوطنية)[ \t]*(?i:no\.?|nr\.?|n°|number|numéro|nummer|رقم)?["']?[ \t]*[:=#]?[ \t]*["']?([A-Z]{0,3} ?\d[A-Z0-9]*(?:[ -][A-Z0-9]*\d[A-Z0-9]*){0,6})"#)),
            ("phone", r(r#"(?i:\btel(?:ephone|éphone|efon)?|\bphone|\bmobile|\bcell|\bfax|\bgsm|\bhandy|\bwhats ?app|\bportable|\bهاتف|\bالهاتف|\bجوال|\bرقم الهاتف)(?i: ?(?:no\.?|number|nr\.?|numéro))?["'.]?[ \t]*[:=]?[ \t]*["']?(\+?\(?[\d٠-٩](?:[ ().\-/]{0,2}[\d٠-٩]){5,14})"#)),
            ("phone", r(r#"(?:^|[\s"'(,;:|>])((?:\+|00)[1-9]\d{0,2}(?:[ ().\-/]{0,3}\d){7,12})\b"#)),
            ("phone", r(r#"(?:^|[\s"',;:|>])(\(\d{3}\) ?\d{3}[ -]\d{4}|0[1-9](?:[ .-]?\d{2}){4})(?:$|[\s"',;:|<.)])"#)),
        ];
        Rules { forms,
            full: r(&format!(r"\b({CAP}) ({name})")),
            first: FIRST.split(' ').collect(), plain: PLAIN.split(' ').collect(),
            bye: r(r"(?i)^\s*(?:(?:kind|best|warm|with kind)? ?regards|best(?: wishes)?|sincerely|yours(?: sincerely| truly)?|cheers|thanks|thank you|many thanks|cordialement|bien à vous|bien cordialement|merci|mit freundlichen grüßen|viele grüße|liebe grüße|مع التحية|تحياتي|شكرا)\s*[,،!.]?\s*$"),
            alone: r(&format!(r"^\s*({name})\s*$")),
            // "name:" alone says little: in code most of these are no people.
            loose: r(&format!(r#"(?i:\bname|\bauthor|\bcustomer|\bclient|\bcontact|\brecipient|\bsender|\bkunde)["']?{s}*[:=]{s}*["']?({CAP} {name})(?:["',;)\]]|{s}*(?:$|\n|\||<))"#)),
            arabic: r(&format!(r"(?:^|[^\p{{Arabic}}])((?:{}|عبد (?:الله|ال\p{{Arabic}}+))(?: (?:بن \p{{Arabic}}+|ال\p{{Arabic}}+|{}))?)", ARABIC.replace(' ', "|"), ARABIC.replace(' ', "|"))),
        }
    })
}
/// Whether a found place stands alone, not as a part of a longer word.
fn whole(t: &str, r: &Range<usize>) -> bool {
    let part = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    !part(t[..r.start].chars().next_back()) && !part(t[r.end..].chars().next())
}
/// A name without the ordinary words at its end; nothing if none is left.
fn trimmed(t: &str, r: Range<usize>) -> Range<usize> {
    let mut end = r.end;
    while let Some(last) = t[r.start..end].rsplit(' ').next().filter(|w| rules().plain.contains(w)) { end = (end - last.len()).max(r.start); end -= usize::from(end > r.start); }
    r.start..end
}
/// Every place that looks private, in order and without overlaps. Names in
/// `t` are remembered: once "Anna Schmidt" was seen, "Schmidt" alone counts.
pub(super) fn found(t: &str, words: &Words) -> Vec<(Range<usize>, &'static str)> {
    let rules = rules();
    let mut all: Vec<(Range<usize>, &'static str)> = Vec::new();
    for w in words.out.iter().filter(|w| w.trim().chars().count() > 1) {
        // Written in any case, and with any space between its words.
        let p = w.split_whitespace().map(regex::escape).collect::<Vec<_>>().join(r"[ \t]+");
        if let Ok(r) = Regex::new(&format!("(?i){p}")) { all.extend(r.find_iter(t).map(|m| m.range()).filter(|r| whole(t, r)).map(|r| (r, "own"))) }
    }
    for (what, rule) in &rules.forms { for c in rule.captures_iter(t) { if let Some(m) = c.get(1) { let r = if *what == "name" { trimmed(t, m.range()) } else { m.start()..m.start() + m.as_str().trim_end_matches([' ', ',', '\t']).len() }; all.push((r, what)) } } }
    let mut from = 0;
    while let Some(c) = rules.full.captures_at(t, from) {
        let (Some(first), Some(rest)) = (c.get(1), c.get(2)) else { break };
        if rules.first.contains(first.as_str().split(['-', '\'']).next().unwrap_or("")) && whole(t, &(first.start()..first.end())) {
            let r = trimmed(t, first.start()..rest.end());
            if r.end > first.end() { from = r.end; all.push((r, "name")); continue }
        }
        from = rest.start();
    }
    all.extend(rules.arabic.captures_iter(t).filter_map(|c| c.get(1)).map(|m| m.range()).filter(|r| whole(t, r)).map(|r| (r, "name")));
    let (mut at, mut bye) = (0, false);
    for l in t.split_inclusive('\n') {
        if bye { if let Some(m) = rules.alone.captures(l.trim_end()).and_then(|c| c.get(1)) { all.push((trimmed(t, at + m.start()..at + m.end()), "name")) } }
        if !l.trim().is_empty() { bye = rules.bye.is_match(l) }
        at += l.len();
    }
    all.retain(|(r, _)| !r.is_empty());
    let line = |n: usize| t[..n].matches('\n').count();
    let near: Vec<usize> = if rules.loose.is_match(t) { all.iter().map(|(r, _)| line(r.start)).collect() } else { vec![] };
    all.extend(rules.loose.captures_iter(t).filter_map(|c| c.get(1)).map(|m| trimmed(t, m.range())).filter(|r| { let l = line(r.start); near.iter().any(|n| n.abs_diff(l) <= 3) }).map(|r| (r, "name")));
    let parts: BTreeSet<&str> = all.iter().filter(|(_, k)| *k == "name").flat_map(|(r, _)| t[r.clone()].split(' ')).filter(|w| w.chars().count() > 2 && w.chars().next().is_some_and(|c| c.is_uppercase()) && !rules.plain.contains(w)).collect();
    if !parts.is_empty() {
        let mut at = 0;
        for w in t.split(|c: char| !(c.is_alphabetic() || c == '-' || c == '\'' || c == '’')) {
            if parts.contains(w) && whole(t, &(at..at + w.len())) { all.push((at..at + w.len(), "name")) }
            at += w.len(); at += t[at..].chars().next().map_or(0, char::len_utf8);
        }
    }
    all.retain(|(r, k)| !r.is_empty() && (*k == "own" || !words.keep.iter().any(|w| { let w = w.trim().to_lowercase(); let x = t[r.clone()].to_lowercase(); !w.is_empty() && (x == w || w.split_whitespace().any(|p| p == x)) })));
    // The longest of those that overlap.
    all.sort_by_key(|(r, k)| (*k != "own", std::cmp::Reverse(r.len()), r.start));
    let mut kept: Vec<(Range<usize>, &'static str)> = Vec::new();
    for x in all { if !kept.iter().any(|k| k.0.start < x.0.end && x.0.start < k.0.end) { kept.push(x) } }
    kept.sort_by_key(|(r, _)| r.start);
    kept
}
/// The text with a mark for each, and what was taken out on which line.
pub(super) fn hide(t: &str, words: &Words) -> (String, Vec<(usize, &'static str)>) {
    let (mut out, mut at, mut line, mut list) = (String::with_capacity(t.len()), 0, 1, Vec::new());
    for (r, what) in found(t, words) {
        line += t[at..r.start].matches('\n').count();
        out.push_str(&t[at..r.start]);
        out.push_str(match what { "name" => "[name]", "address" => "[address]", "phone" => "[phone]", "birth" => "[birth date]", "id" => "[id number]", _ => "[private]" });
        list.push((line, what));
        at = r.end;
    }
    out.push_str(&t[at..]);
    (out, list)
}
/// Whether a text looks like a record of people: at least two such things of
/// different kinds, not counting names alone.
pub(super) fn record(t: &str) -> bool {
    let kinds: BTreeSet<&str> = rules().forms.iter().filter(|(k, _)| *k != "name").filter(|(_, r)| r.is_match(t)).map(|(k, _)| *k).collect();
    kinds.len() > 1
}
#[cfg(test)]
mod tests {
    use super::*;
    fn h(t: &str) -> String { hide(t, &Words::default()).0 }
    #[test]
    fn people_are_recognised_in_four_languages() {
        for (text, clean) in [
            ("Ask Anna Schmidt about it. Schmidt knows; Anna too.", "Ask [name] about it. [name] knows; [name] too."),
            ("Mr. Okonkwo and Dr Li-Wang called", "Mr. [name] and Dr [name] called"),
            ("Dear Priya,\nyour order is late.\n\nKind regards,\nTendai Moyo", "Dear [name],\nyour order is late.\n\nKind regards,\n[name]"),
            ("Bonjour Zoé,\nMme Benali habite 12 bis rue de la Paix, 75002 Paris.", "Bonjour [name],\nMme [name] habite [address]."),
            ("Send it to 221B Baker Street, London, NW1 6XE today", "Send it to [address] today"),
            ("He lives at 1600 Amphitheatre Parkway, Mountain View, CA 94043.", "He lives at [address]."),
            ("Lindenstraße 5a, 10969 Berlin ist neu", "[address] ist neu"),
            ("السيد كريم العلوي يسكن شارع الحسن الثاني، رقم 12", "السيد [name] يسكن [address]"),
            ("اتصل محمد بن علي أمس", "اتصل [name] أمس"),
            ("call +212 612-345678 or (555) 123-4567 or 06 12 34 56 78.", "call [phone] or [phone] or [phone]."),
            ("Phone: 0612345678, born on 12 March 1984", "Phone: [phone], born on [birth date]"),
            ("Passport no: AB1234567; SSN 123-45-6789", "Passport no: [id number]; SSN [id number]"),
            ("{\"first_name\":\"Tendai\",\"last_name\":\"Moyo\",\"phone\":\"0612345678\"}", "{\"first_name\":\"[name]\",\"last_name\":\"[name]\",\"phone\":\"[phone]\"}"),
            ("name: Tendai Moyo\nphone: 0612345678", "name: [name]\nphone: [phone]"),
            ("my name is Nwosu Eze", "my name is [name]"),
        ] { assert_eq!(h(text), clean) }
        assert_eq!(hide("a\nDear Priya,\nb\ntel 0612345678", &Words::default()).1, [(2, "name"), (4, "phone")]);
    }
    #[test]
    fn code_and_ordinary_words_stay() {
        for t in [
            "export const name = 'Lent Books';\nconst actions = {'Add Button': {fields: ['title']}};",
            "Hello World\nHi Team,\nDear All,\nname: \"Seat Plan\"\nauthor = \"Open Source\"",
            "version 1.2.3-4567 +0100 2026-12-24T10:00:00 id=1234567890123456 port 11434",
            "let address = \"127.0.0.1:8080\"; address: 0xdeadbeef00; const address = getAddress(user, 5);",
            "The Test Page shows Mark Done and Will Run. In May Day 3 Way Merge. Max Value, Max Tokens",
            "phone: String, tel: null, birthday: Date, passport.use(new Strategy(1))",
            "Paul Test and Sam Button\nfn main() { let x = a + 12345678901; }",
            "import {Claude Error} from 'x'\nsha 00a1b2 0012345678901a",
        ] { assert_eq!(h(t), t) }
        let w = Words { out: vec!["blue falcon".into()], keep: vec!["Anna Schmidt".into(), "Priya".into()] };
        assert_eq!(hide("Blue  Falcon by Anna Schmidt for Schmidt, Paul Klee.\nDear Priya,", &w).0, "[private] by Anna Schmidt for Schmidt, [name].\nDear Priya,");
        assert!(record("Tel 0612345678, born 1984-03-12") && !record("Tel 0612345678 and +212 612 345678") && !record("Anna Schmidt"));
    }
    #[test]
    #[ignore = "shows what would be taken out of the files of this repository"]
    fn what_is_taken_out_here() {
        let out = std::process::Command::new("git").args(["ls-files", ".."]).output().unwrap();
        for f in String::from_utf8_lossy(&out.stdout).lines() { if let Ok(t) = std::fs::read_to_string(f) { for (r, k) in found(&t, &Words::default()) { println!("{k}\t{}\t{f}", &t[r]) } } }
    }
    #[test]
    fn a_long_text_is_done_quickly() {
        let t = "const total = items.reduce((a, b) => a + b.price * 1.2, 0); // Anna Schmidt, 12 High Street\n".repeat(2000);
        let began = std::time::Instant::now();
        assert_eq!(h(&t).matches("[address]").count(), 2000);
        assert!(began.elapsed() < std::time::Duration::from_secs(20), "{:?}", began.elapsed());
        println!("{:?}", began.elapsed());
    }
}
