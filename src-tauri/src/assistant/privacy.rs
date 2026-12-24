//! Recognises names, addresses, telephone numbers, birth dates and identity
//! numbers and companies in a text, in English, French, German, Arabic,
//! Spanish, Italian, Portuguese, Dutch, Turkish and Polish. It knows forms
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
const FIRST: &str = "Aaron Abdelaziz Abdelilah Abdelkader Abdellah Abderrahim Abderrahman Abdul Abdullah Achraf Adam Adele Adil Adrian Adrien Agata Agnes Agnieszka Ahmad Ahmed Aicha Aidan Aiko Aileen Aisha Akash Akira Alain Albert Alejandra Alejandro Aleksandra Alessandra Alessandro Alessia Alexander Alexandra Alexandre Alexis Alfonso Alfred Ali Alice Alicia Alina Alistair Alvaro Amanda Amandine Amelia Amelie Amina Amir Amit Amy Ana Anas Anastasia Anders Andrea Andreas Andrew Andrii Andrzej Angela Anil Anita Anja Anjali Anke Anna Anne Anneke Annie Annika Anouk Anthony Antoine Anton Antonella Antonia Antonio Anwar Arjun Arnaud Arnav Arthur Arturo Arun Asma Astrid Audrey Aurélie Aurélien Ayman Aymen Ayoub Ayse Ayşe Aziz Barbara Bartosz Bashir Bastian Beata Beatrice Beatriz Begoña Benjamin Benoît Bernard Bernd Bernhard Betty Bianca Bilal Birgit Birte Björn Bogdan Boris Bouchra Brahim Brahima Bram Brandon Brenda Brian Brigitte Britta Bruna Bruno Burak Caio Camila Camille Carla Carlos Carmen Carol Carolina Caroline Catherine Cecile Cedric Charles Charlotte Chiara Chinedu Chloe Chloé Christian Christina Christine Christophe Christopher Chukwuma Claire Clara Clarence Claudia Clément Cornelia Cristiano Cristina Cynthia Cyril Céline Daan Dagmar Dalila Damian Damien Daniel Daniela Danielle Danilo Daria David Deborah Declan Deepak Deirdre Denis Denise Deniz Dennis Dermot Derya Desmond Detlef Diana Didier Diego Dieter Dimitri Divya Dmitri Dmitry Dominik Dominique Donald Dorota Dorothy Dounia Driss Eberhard Edith Eduard Eduardo Edward Eileen Ekaterina Ekkehard Elena Eleonora Elias Elif Elijah Elisabeth Elizabeth Eloise Emeka Emil Emilia Emiliano Emilie Emily Emma Emmanuel Emre Enid Enrico Enrique Eoin Eric Erik Ernesto Esteban Esther Eszter Ethan Euan Eugene Eva Evelyn Ewa Fabien Fadi Fadwa Farah Farid Farida Fatiha Fatima Fatma Fatoumata Federica Federico Felipe Felix Femke Ferenc Fernanda Fernando Filippo Fiona Florence Florian Fouad Francesca Francesco Francisco Frank Franz François Françoise Frederik Fredrik Friedrich Frédéric Gabriel Gabriela Gabriele Gareth Gary Gaëlle Geoffrey George Georges Gerald Gerhard Gilles Gillian Gintaras Giorgio Giovanni Gisela Giulia Giuseppe Gonzalo Graciela Greg Gregory Greta Grzegorz Guadalupe Gudrun Guilherme Guillaume Gulsen Gustavo Gérard Günter Hafsa Hamid Hamish Hamza Hanna Hannah Hans Harold Hartmut Haruki Hasan Hassan Hassane Hayat Heather Heidrun Heike Heinz Helen Helene Helga Helmut Hendrik Henri Henrik Henry Hicham Hilary Hildegard Hiroshi Holger Houda Howard Hugo Hussein Hélène Hüseyin Ibrahim Idriss Ignacio Igor Ilaria Ilham Imane Imogen Ines Ingrid Inés Inês Irina Isabel Isabella Isabelle Ismail Ivan Iwona Jacek Jacob Jacqueline Jacques Jakub Jamal James Jamila Jan Janet Janina Jason Javier Jean Jeffrey Jennifer Jeremy Jeroen Jessica Jesús Joan Joana Joanna Joao Joaquín Johannes John Jonas Jonathan Joost Jorge Josefina Joseph Joshua José João Juan Judith Julia Julian Juliana Julie Julien Jurgen Justin Jutta Jérôme Józef Jörg Jürgen Kacper Kamal Kaoutar Karen Karim Karin Karl Karolina Katarzyna Katharina Katherine Kathleen Katja Kavita Kenji Kenneth Kerstin Kevin Khadija Khaled Khalid Kimberly Kirsten Kirsty Klaus Koen Konstantin Krzysztof Kyle Käthe Lachlan Laila Lamine Larry Lars Laszlo Latifa Laura Lauren Laurence Laurent Layla Leila Leon Leonardo Leonie Leticia Letícia Liam Lieke Lieselotte Lina Linda Lisa Lorenzo Louis Louise Luca Lucas Lucie Ludovic Luigi Luis Luiz Lukas Luísa Lydia László Maarten Maciej Magdalena Magnus Mahmoud Malcolm Malika Mamadou Manfred Manuel Manuela Marc Marcel Marcelo Marcin Marco Mareike Marek Margaret Margarita Margherita Margot Maria Mariam Mariana Marie Marijke Marina Mario Marion Marius Markus Marlies Marta Martha Martin Martina Martine Mary Maryam Mateo Mateusz Mathieu Matteo Matthew Matthias Maureen Maurice Mauricio Maxime Megan Mehdi Mehmet Melanie Melissa Meriem Michael Michał Michel Michele Michelle Miguel Mihai Mikael Mikhail Milan Mireille Mirjam Miroslav Mohamed Mohammad Mohammed Mohsin Monika Monique Mounir Moussa Muhammad Murat Muriel Mustafa Mustapha Nabil Nadia Naima Najat Nancy Naoual Natalia Natalie Natasha Nathalie Nathan Neha Niamh Nicholas Nicolas Nicole Nigel Nikhil Nikolai Nikolaus Nina Nisha Noah Norbert Noura Oleg Oleksandr Olga Oliver Olivia Olivier Olumide Omar Orhan Ortrud Oscar Otto Oumar Ousmane Pablo Pamela Paolo Pascal Patricia Patrick Patrizia Paul Paula Paulina Pauline Paulo Pavel Pawel Paweł Pedro Peter Petra Philipp Philippa Philippe Pierre Pieter Piotr Pooja Pradeep Pranav Priya Quentin Rachel Rachid Rachida Rafael Rafał Raffaele Rainer Raj Rajesh Ralf Ramón Raquel Rasmus Raymond Raúl Rebecca Reiner Reinhard Rekha Renate Rene René Rhys Ricardo Riccardo Richard Rita Robert Roberto Rodolfo Rodrigo Roger Roland Rolf Romain Ronald Rosalind Rosario Rowena Ruaridh Rubén Ruth Ruud Ryan Rüdiger Sabine Sabrina Safaa Said Saida Salim Salma Sam Samantha Samir Samira Samuel Sandra Sanjay Sanne Santiago Sara Sarah Sebastian Selin Selma Serena Serge Sergei Sergio Serhat Sharon Shauna Sheila Shirley Siegfried Sigrid Silke Silvia Simon Simone Sinéad Siobhan Slawomir Sofia Sophia Sophie Soraya Soren Soufiane Stanislav Stefan Stefanie Stefano Stephanie Stephen Steven Stijn Stuart Stéphane Sunil Suresh Susan Susanne Sven Svetlana Swati Sylvie Szymon Sébastien Søren Tadeusz Takashi Tamara Tarik Tariq Tatiana Tendai Teresa Thabo Theresa Thiago Thierry Thijs Thomas Thérèse Tiago Tilman Timothy Tobias Tom Tomas Tomasz Tomás Torsten Trevor Ulrich Umberto Ursula Ute Uwe Valentin Valentina Valerie Valérie Vanessa Vasco Veronica Verónica Vijay Vikram Viktor Viktoria Vincent Vincenzo Virginie Vittoria Vladimir Volker Wafaa Walter Waltraud Werner Wilhelm Willem William Winifred Wojciech Wolfgang Xavier Xiaoming Ximena Yann Yannick Yasin Yasmin Yasmina Yasser Yassine Yildiz Youness Youssef Yuki Yuri Yusuf Yves Yvonne Zahra Zakaria Zbigniew Zeynep Zineb Zofia Zoran Zoé Álvaro Émilie";
/// The same in Arabic script; these can stand alone.
const ARABIC: &str = "محمد أحمد احمد محمود مصطفى فاطمة خديجة عائشة زينب إبراهيم ابراهيم يوسف حسين خالد مريم سارة ليلى طارق هشام بلال حمزة يونس إسماعيل اسماعيل عثمان سمير نادية رنا ياسمين عبدالله عبدالرحمن عمر أيمن رشيد كريمة نجاة سعيد سعاد حليمة لطيفة جمال منير أنس زكرياء هناء سلمى إيمان ادريس إدريس رضوان نبيل نوال وفاء يحيى حسناء شيماء مروان غيثة سفيان أسامة هاجر";
/// What stands in capitals next to a first name without being a surname.
const PLAIN: &str = "Mundo Mondo Monde Welt Wereld Dünya All Work Colleague Colleagues Customer Customers Friend Friends Guest Hiring Madam Manager Member Members Monsieur Madame Both Sir There Tous Alle Zusammen Damen Herren Again Monday Tuesday Wednesday Thursday Friday Saturday Sunday January February March April May June July August September October November December Add And Api App Application Avenue Book Button Cancel Cart Changelog Class Close Code Column Component Copyright Create Data Database Day Default Delete Den Der Die Does Edit Error Everyone Example Feature File Files Form Git Github Has Header Home In Is Key License Licence List Login Menu Model Module New Not Note Of On Open Order Page Plan Please Price Print Project Project's Readme Release Remove Report Request Response Road Save Screen Search Send Server Service Show Sort Status Step Store Street Submit Table Team Test Tests That The This Title To Todo Type Update User Users Value Version View Was Will With World Yes You";
/// What follows the name of a company in many countries, longest first.
const FORMS: &str = r"GmbH & Co\. KG|GmbH|mbH|AG & Co\. KG|KGaA|OHG|e\. ?K\.|e\. ?V\.|Ltd\.? ?Şti\.|Pty\.? Ltd\.?|Pvt\.? Ltd\.?|Private Limited|Ltd\.?|Limited|L\.?L\.?C\.?|LLP|Inc\.?|Incorporated|Corp\.?|Corporation|PLC|plc|S\.? ?A\.? ?R\.? ?L\.?(?: ?A\.?U\.?)?|SASU?|EURL|S\. ?A\. ?S\.|S\. ?A\. de C\. ?V\.|S\. ?A\.|S\. ?r\. ?l\.|S\. ?p\. ?A\.|SpA|S\. ?L\. ?U?\.?|Ltda\.?|Lda\.?|B\. ?V\.|BV|N\. ?V\.|BVBA|ApS|A/S|Oyj?|Aktiebolag|Sp\. z o\. ?o\.|s\. ?r\. ?o\.|A\. ?Ş\.|Anonim Şirketi|Kft\.?|Zrt\.?|OOO|ООО";
/// Makers of programs that stand in licences and lists of packages. That a
/// project uses them says nothing about anybody.
const KNOWN: &str = "Microsoft Google Apple Amazon Meta Facebook Oracle Mozilla Anthropic OpenAI Adobe IBM Intel Nvidia NVIDIA AMD GitHub GitLab Docker Vercel Netlify Render Neon Cloudflare HashiCorp JetBrains Canonical Twitter Netflix Yahoo Samsung Sony Automattic Elastic Elasticsearch MongoDB Redis Stripe PayPal Unity Sun Cisco Dropbox Slack Atlassian Bloomberg Uber Airbnb Tidelift Example Acme Your My This The Company Unicode Free";
/// What also says, asks and calls without being a person, and titles.
const THINGS: &str = "Studio Visual Bot Assistant Bank Office Department Company Group Council Agency Ministry Police University School Hospital Store Shop Support Sales Marketing Google Microsoft Amazon Apple News Times Post Court Union Party House State Mr Mrs Ms Miss Dr Prof Mme Mlle Herr Frau Sr Sra Signor Signora Senhor Senhora Pan Pani Dhr Mevrouw He She It They We If When Then But So Yes Well Today Yesterday My Our Your His Her Their Nobody Everybody Somebody Compiler Linter Browser Windows Linux Chrome Firefox Safari Edge Node Python Rust Docker";
/// Letters of a word in a name, and up to three such words after another.
const CAP: &str = r"(?:\p{Lu}\p{Ll}+(?:[-'’]\p{Lu}\p{Ll}+)*|\p{Lu}['’]\p{Lu}\p{Ll}+|Mc\p{Lu}\p{Ll}+)";

struct Rules { forms: Vec<(&'static str, Regex)>, full: Regex, first: BTreeSet<&'static str>, plain: BTreeSet<&'static str>, bye: Regex, alone: Regex, loose: Regex, arabic: Regex, mail: Regex, known: BTreeSet<&'static str> }
fn rules() -> &'static Rules {
    static ALL: OnceLock<Rules> = OnceLock::new();
    ALL.get_or_init(|| {
        let r = |t: &str| Regex::new(t).expect("a fixed pattern");
        let name = format!(r"{CAP}(?: (?:\p{{Lu}}\. )?(?:(?:de|du|van|von|der|den|la|le|el|al|ben|bin) ){{0,2}}{CAP}){{0,2}}");
        // Only inside one line, and never across a line break.
        let s = r"[ \t]";
        let date = r"(?:\d{1,4}[./-]\d{1,2}[./-]\d{1,4}|\d{1,2}(?:st|nd|rd|th|er|\.)? \p{L}{3,10}\.? \d{4}|\p{L}{3,10} \d{1,2},? \d{4})";
        // A part of the name of a company: `Müller`, `NOVA`, `1a`, `& Söhne`.
        let firm = r"(?:\p{Lu}[\p{L}\d'’.-]*|\d+\p{L}*)(?:(?: (?:&|und|and|et|e|y|of|de|du|der) | ?& ?| )(?:\p{Lu}[\p{L}\d'’-]*|\d+\p{L}*)){0,5}";
        // Each rule takes out its first group.
        let forms = vec![
            ("company", r(&format!(r"\b({firm},? (?:{FORMS}))(?:$|[^\p{{L}}\d])"))),
            ("company", r(&format!(r"\b((?:SARL|SAS|SASU|EURL|Société|Ets|Établissements|Cabinet|Fa\.|OOO|ООО|PT|CV) [«„“]?{firm})"))),
            ("company", r(&format!(r#"(?i:\b(?:company|employer|organi[sz]ation|supplier|vendor)(?:[ _-]?name)?|\bfirma|\bfirmenname|\barbeitgeber|\blieferant|\bsociété|\bentreprise|\bemployeur|\bfournisseur|\bempresa|\bazienda|\bbedrijf|\bşirket)["']?{s}*[:=]{s}*["']?({firm})(?:["',;)\]]|{s}*(?:$|\n|\||<))"#))),
            ("company", r(r"(?:شركة|مؤسسة|مكتب) (ال\p{Arabic}+(?: لل\p{Arabic}+)?)")),
            ("company", r(r"(?:اسم الشركة|الشركة)[ \t]*[:=][ \t]*(\p{Arabic}+(?: \p{Arabic}+){0,3})")),
            // Spanish, Italian, Portuguese, Dutch, Turkish and Polish.
            ("name", r(&format!(r"\b(?:Sr|Sra|Srta|Señora?|Don|Doña|Sig|Sig\.ra|Signora?|Dott|Dott\.ssa|Senhora?|Dhr|Mevr|Mevrouw|Meneer|Pan|Pani|Sayın)\.?{s}({name})"))),
            ("name", r(&format!(r"\b({CAP}) (?:Bey|Hanım)\b"))),
            ("name", r(&format!(r"(?i:\bme llamo|\bmi nombre es|\bmi chiamo|\bil mio nome è|\b(?:o )?meu nome é|\bchamo-me|\bmijn naam is|\bik heet|\bbenim adım|\badım|\bnazywam się){s}({name})"))),
            ("name", r(&format!(r"(?m)^{s}*(?i:hola|querid[oa]|estimad[oa]|ciao|car[oa]|gentile|olá|prezad[oa]|caro|beste|geachte|hoi|merhaba|sevgili|cześć|drogi|droga){s}+({name}){s}*[,!.:]?{s}*$"))),
            ("name", r(&format!(r#"(?i:\b(?:nombre|apellidos?|cliente|paciente|nome|cognome|sobrenome|apelido|voornaam|achternaam|klant|soyadı?|müşteri|imię|nazwisko))["']?{s}*[:=]{s}*["']?({name})(?:["',;)\]]|{s}*(?:$|\n|\||<))"#))),
            // Two such words and then something only a person does.
            ("did", r(&format!(r"\b({CAP} (?:(?:de|du|van|von|der|den|la|al|ben|bin) ){{0,2}}{CAP})(?:,? (?:who|qui|der|die|que|che) )? ?(?i:said|wrote|called (?:me|us|you|today|yesterday)|asked|replied|lives|phoned|told|complained|paid|agreed|is (?:married|ill|sick|pregnant|my|our|his|her)|was born|has (?:paid|asked|called|left)|a dit|a écrit|a appelé|a demandé|a payé|habite|est née?|hat (?:gesagt|geschrieben|angerufen|gefragt|bezahlt)|schrieb|sagte|wohnt|ha dicho|ha llamado|escribió|dijo|vive en|ha detto|ha scritto|abita|disse|escreveu|mora em|heeft gebeld|zei|schreef|woont)\b"))),
            ("address", r(&format!(r"\b((?:Calle|C/|Avda\.?|Avenida|Plaza|Paseo|Via|Viale|Piazza|Corso|Rua|Travessa|Praça|Largo) (?:(?:de|del|della|dei|di|da|do|dos|das|la|las|los|el) ){{0,2}}{CAP}(?: (?:(?:de|del|di|da|do|la) ){{0,2}}{CAP}){{0,3}},?{s}*(?:n\.?º? ?|nº ?)?\d{{1,4}}[a-zA-Z]?\b(?:,?{s}*\d{{4,5}}(?:-\d{{3}})? {CAP}(?: {CAP})?)?)"))),
            ("address", r(&format!(r"\b(\p{{Lu}}[\p{{L}}-]*(?:straat|laan|gracht|plein|kade|dijk|singel|steeg|hof) \d{{1,4}}(?: ?[a-zA-Z]|-\d+)?\b(?:,?{s}*\d{{4}} ?[A-Z]{{2}} {CAP}(?: {CAP})?)?)"))),
            ("address", r(&format!(r"((?:{CAP} ){{1,3}}(?:Mah(?:allesi|\.)|Cad(?:desi|\.)|Sok(?:ak|ağı|\.))(?: (?:{CAP} ){{1,3}}(?:Cad(?:desi|\.)|Sok(?:ak|ağı|\.)))?,? (?:No ?[:.]? ?)?\d{{1,4}}(?:/\d+)?)"))),
            ("address", r(&format!(r"\b((?:ul\.|al\.|pl\.|ulica|aleja) {CAP}(?: {CAP}){{0,2}} \d{{1,4}}[a-zA-Z]?(?:/\d+)?\b(?:,?{s}*\d{{2}}-\d{{3}} {CAP}(?: {CAP})?)?)"))),
            ("birth", r(&format!(r#"(?i:\bnacid[oa](?: el)?|\bfecha de nacimiento|\bnat[oa](?: il)?|\bdata di nascita|\bnascid[oa](?: em)?|\bdata de nascimento|\bgeboren op|\bgeboortedatum|\bdoğum tarihi|\burodzon[ya]|\bdata urodzenia)["']?{s}*[:=]?{s}*["']?({date}|\d{{1,2}} de \p{{L}}{{3,10}} de \d{{4}})"#))),
            ("id", r(r#"(?i:\bdni|\bnie|\bnif|\bpasaporte|\bcodice fiscale|\bpassaporto|\bcarta d['’]identità|\bpassaporte|\bcpf|\bcartão de cidadão|\bbsn|\bpaspoort|\bburgerservicenummer|\bt\.?c\.? kimlik|\bpasaport|\bpesel|\bdowód osobisty)[ \t]*(?i:no\.?|nº|n\.º?|número|numero|nummer|nr\.?)?["']?[ \t]*[:=#]?[ \t]*["']?([A-Z]{0,6} ?\d[A-Z0-9]*(?:[ .-][A-Z0-9]*\d[A-Z0-9]*){0,6}(?:-?[A-Z]\b)?)"#)),
            ("phone", r(r#"(?i:\bteléfono|\bmóvil|\btelefono|\bcellulare|\btelefone|\btelemóvel|\bcelular|\btelefoon|\bmobiel|\bcep(?: telefonu)?|\btelefon)(?i: ?(?:no\.?|nº|numarası|nummer))?["'.]?[ \t]*[:=]?[ \t]*["']?(\+?\(?\d(?:[ ().\-/]{0,2}\d){6,14})"#)),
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
            mail: r(r"\b(\p{L}{2,20})[._-](\p{L}{2,30})@[\w-]+\.[\w.-]+"),
            known: KNOWN.split(' ').collect(),
            full: r(&format!(r"\b({CAP}) ({name})")),
            first: FIRST.split(' ').collect(), plain: PLAIN.split(' ').collect(),
            bye: r(r"(?i)^\s*(?:(?:kind|best|warm|with kind)? ?regards|best(?: wishes)?|sincerely|yours(?: sincerely| truly)?|cheers|thanks|thank you|many thanks|cordialement|bien à vous|bien cordialement|merci|mit freundlichen grüßen|viele grüße|liebe grüße|مع التحية|تحياتي|شكرا|(?:un )?(?:cordial )?saludos?|atentamente|cordiali saluti|distinti saluti|saluti|grazie|gracias|obrigad[oa]|atenciosamente|cumprimentos|met vriendelijke groet(?:en)?|groet(?:en|jes)?|bedankt|saygılarımla|teşekkürler|z poważaniem|pozdrawiam|dzięki|med vänlig hälsning|venlig hilsen)\s*[,،!.]?\s*$"),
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
    for (what, rule) in &rules.forms { for c in rule.captures_iter(t) { if let Some(m) = c.get(1) { let r = if ["name", "did"].contains(what) { trimmed(t, m.range()) } else { m.start()..m.start() + m.as_str().trim_end_matches([' ', ',', '\t']).len() }; let what = if *what == "did" { if m.as_str().split(' ').any(|w| rules.plain.contains(w) || THINGS.split(' ').any(|x| x == w)) { continue } &"name" } else { what }; if *what == "company" && t[r.clone()].split([' ', ',']).next().is_some_and(|w| rules.known.contains(w)) { continue }
        // "Via Port 443" is no street.
        if *what == "address" && t[r.clone()].strip_prefix("Via ").and_then(|x| x.split(' ').next()).is_some_and(|w| rules.plain.contains(w) || ["Http", "Https", "Port", "Proxy", "Vpn", "Ssh"].contains(&w)) { continue }
        // "Speed Limited to 5" is no company.
        if *what == "company" && t[r.clone()].ends_with(" Limited") && t[r.clone()].split(' ').count() < 3 && t[r.end..].starts_with(' ') { continue }
         all.push((r, what)) } } }
    // `zebulon.harker@…` says that Zebulon Harker is somebody.
    if t.contains('@') {
        let cap = |w: &str| { let mut c = w.chars(); c.next().map(|f| f.to_uppercase().chain(c.flat_map(char::to_lowercase)).collect::<String>()).unwrap_or_default() };
        let who: BTreeSet<String> = rules.mail.captures_iter(t).map(|c| (cap(&c[1]), cap(&c[2]))).filter(|(a, b)| !rules.plain.contains(a.as_str()) && !rules.plain.contains(b.as_str()) && !["No", "Info", "Support", "Sales"].contains(&a.as_str())).map(|(a, b)| format!("{a} {b}")).collect();
        for w in who { all.extend(t.match_indices(&w).map(|(i, _)| i..i + w.len()).filter(|r| whole(t, r)).map(|r| (r, "name"))) }
    }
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
        out.push_str(match what { "name" => "[name]", "address" => "[address]", "phone" => "[phone]", "birth" => "[birth date]", "id" => "[id number]", "company" => "[company]", _ => "[private]" });
        list.push((line, what));
        at = r.end;
    }
    out.push_str(&t[at..]);
    (out, list)
}
/// Whether a text looks like a record of people: at least two such things of
/// different kinds, not counting names alone.
pub(super) fn record(t: &str) -> bool {
    let kinds: BTreeSet<&str> = rules().forms.iter().filter(|(k, _)| !["name", "company"].contains(k)).filter(|(_, r)| r.is_match(t)).map(|(k, _)| *k).collect();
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
    fn companies_are_recognised() {
        for (text, clean) in [
            ("We sold it to Müller & Söhne GmbH in May.", "We sold it to [company] in May."),
            ("Invoice for Harker Tools Ltd., 3 items", "Invoice for [company], 3 items"),
            ("Bright Path Consulting, Inc. and NOVA 7 LLC pay late", "[company] and [company] pay late"),
            ("La SARL Dupont Frères a payé", "La [company] a payé"),
            ("Contrato con Hermanos Ruiz S.L. firmado", "Contrato con [company] firmado"),
            ("Rossi Impianti S.r.l. e Jansen Bouw B.V. e Yıldız Tekstil A.Ş.", "[company] e [company] e [company]"),
            ("Company: Blue Harbour\nFirma: Nordlicht Verlag", "Company: [company]\nFirma: [company]"),
            ("وقعت شركة النور العقد", "وقعت شركة [company] العقد"),
        ] { assert_eq!(h(text), clean) }
        for t in ["Copyright (c) Microsoft Corporation. Google LLC, Example Ltd", "class Inc { }  let total = Limited;", "company: string; employer = getEmployer()", "Speed Limited to 5", "const AG = 1; A.B.V. x"] { assert_eq!(h(t), t) }
        let keep = Words { out: vec![], keep: vec!["Harker Tools Ltd".into()] };
        assert_eq!(hide("Harker Tools Ltd pays", &keep).0, "Harker Tools Ltd pays");
        assert_eq!(hide("x\nHarker Tools Ltd pays", &Words::default()).1, [(2, "company")]);
    }
    #[test]
    fn rarer_names_and_more_languages_are_recognised() {
        for (text, clean) in [
            ("Zebulon Harker wrote yesterday. Harker is angry.", "[name] wrote yesterday. [name] is angry."),
            ("Mail zebulon.harker@firm.example; Zebulon Harker knows", "Mail zebulon.harker@firm.example; [name] knows"),
            ("Oluwaseun Adeyemi a appelé hier", "[name] a appelé hier"),
            ("Krzysztof Nowak and Siobhan Byrne", "[name] and [name]"),
            ("Hola Lucía,\nel Sr. Ibáñez vive en Calle de Alcalá 45, 28014 Madrid.\nSaludos,\nIker Etxeberria", "Hola [name],\nel Sr. [name] vive en [address].\nSaludos,\n[name]"),
            ("Me llamo Itziar Goñi, DNI: 12345678Z, móvil 612 345 678", "Me llamo [name], DNI: [id number], móvil [phone]"),
            ("Gentile Ornella,\nVia Garibaldi 12, 20121 Milano. Nato il 3/4/1971", "Gentile [name],\n[address]. Nato il [birth date]"),
            ("Prezada Iracema,\nRua das Flores 88. Data de nascimento: 12 de março de 1980", "Prezada [name],\n[address]. Data de nascimento: [birth date]"),
            ("Beste Joke,\nPrinsengracht 263, 1016 GV Amsterdam. BSN 123456782", "Beste [name],\n[address]. BSN [id number]"),
            ("Sayın Demirtaş, Ertuğrul Bey aradı. TC Kimlik No: 12345678901", "Sayın [name], [name] Bey aradı. TC Kimlik No: [id number]"),
            ("Pani Wiśniewska, ul. Długa 5/3, 31-147 Kraków, PESEL 80010112345", "Pani [name], [address], PESEL [id number]"),
            ("راسل أيمن السعيد اليوم", "راسل [name] اليوم"),
        ] { assert_eq!(h(text), clean) }
        for t in ["Visual Studio said no", "The Build Server asked again", "Hola Mundo\nVia Http 2", "import java.util.Date; support.team@x.example Support Team"] { assert_eq!(h(t), t) }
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
