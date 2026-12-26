//! Recognises names, addresses, telephone numbers, birth dates and identity
//! numbers and companies in a text, in English, French, German, Arabic,
//! Spanish, Italian, Portuguese, Dutch, Turkish and Polish, and the usual
//! forms in Swedish, Danish, Norwegian, Finnish, Czech, Romanian, Russian,
//! Ukrainian, Greek, Hebrew, Hindi, Persian, Chinese, Japanese and Korean. It knows forms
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

/// Surnames that are common somewhere and hardly ever ordinary words: with a
/// word in capitals before them they mean a person, whatever the first name is.
const LAST: &str = "Nguyen Nguyễn Tran Trần Pham Phạm Huynh Huỳnh Vuong Truong Hernandez Hernández Rodriguez Rodríguez Gonzalez González Fernandez Fernández Martinez Martínez Sanchez Sánchez Ramirez Ramírez Gutierrez Gutiérrez Vazquez Vázquez Dominguez Domínguez Oliveira Ferreira Rodrigues Fernandes Gonçalves Carvalho Kowalski Kowalska Nowak Wiśniewski Wójcik Kamiński Lewandowski Zieliński Szymański Ivanov Ivanova Petrov Petrova Smirnov Smirnova Kuznetsov Volkov Sokolov Popov Popova Shevchenko Bondarenko Kovalenko Tkachenko Johansson Andersson Karlsson Nilsson Eriksson Gustafsson Svensson Nielsen Jensen Hansen Olsen Larsen Pedersen Kristensen Rasmussen Korhonen Virtanen Mäkinen Nieminen Papadopoulos Papadopoulou Georgiou Novák Nováková Svoboda Dvořák Dvořáková Popescu Ionescu Okafor Okeke Okonkwo Adeyemi Adebayo Ogunleye Balogun Mensah Boateng Diallo Traoré Traore Coulibaly Ndiaye Kamau Mwangi Otieno Wanjiru Tesfaye Singh Kaur Patel Sharma Gupta Iyer Chowdhury Chatterjee Mukherjee Banerjee Deshmukh Hussain Siddiqui Malik Khan Yamamoto Tanaka Suzuki Watanabe Takahashi Kobayashi Nakamura Hashimoto Yılmaz Yildiz Öztürk Demir Şahin Müller Schneider Hoffmann Schröder Krüger Zimmermann Dubois Lefebvre Lefèvre Moreau Benali Bouzid Benjelloun Alaoui Bennani O'Connor O'Brien O'Sullivan Horvath Horváth Szabó Tóth Kovács Nagy Jovanović Petrović Nikolić Marković";
struct Rules { last: Regex, moved: Regex, forms: Vec<(&'static str, Regex)>, full: Regex, first: BTreeSet<&'static str>, plain: BTreeSet<&'static str>, bye: Regex, alone: Regex, loose: Regex, arabic: Regex, mail: Regex, known: BTreeSet<&'static str> }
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
            // Northern and eastern Europe, Greek, Hebrew, Hindi and Persian.
            ("name", r(&format!(r"\b(?:Fröken|Fru|Hr|Domnul|Doamna|Dl|Dna|Paní|Г-н|г-н|Г-жа|г-жа|[Гг]осподин|[Гг]оспожа|[Пп]ан|[Пп]ані|[Κκ]ύριος|[Κκ]ύριε|[Κκ]υρία|κος|κα)\.?{s}({name})"))),
            ("name", r(&format!(r"(?i:\bjag heter|\bmitt namn är|\bjeg he(?:dd|t)er|\bmi(?:t|tt) navn er|\bnimeni on|\bmă numesc|\bnumele meu este|\bjmenuji se|\bменя зовут|\bмене звати|\bмоё имя|\bмо[єе] ім['’]я|\bμε λένε|\bονομάζομαι){s}({name})"))),
            ("name", r(&format!(r"(?m)^{s}*(?i:hej|kära|bästa|kære|kjære|hei|rakas|hyvä|bună|stimat[ăe]|dragă|ahoj|vážen[ýá]|mil[ýá]|привет|здравствуйте|уважаем(?:ый|ая)|дорог(?:ой|ая|ий|а)|привіт|шановн(?:ий|а)|γεια σου|αγαπητ(?:έ|ή)),?{s}+(?:pane |paní )?({name}){s}*[,!.]?{s}*$"))),
            ("name", r(&format!(r#"(?i:\b(?:(?:för|efter|for|etter)?na(?:mn|vn)|nimi|sukunimi|nume(?: de familie)?|prenume|jméno|příjmení|имя|фамилия|фио|клиент|пациент|ім['’]я|прізвище|клієнт|όνομα|επώνυμο|πελάτης))["']?{s}*[:=]{s}*["']?({name})(?:["',;)\]]|{s}*(?:$|\n|\||<))"#))),
            // Иван Петрович Сидоров, Сидоров Иван Петрович, Сидоров И. П., И. П. Сидоров.
            ("name", r(r"\b((?:\p{Lu}\p{Ll}+ )?\p{Lu}\p{Ll}+ \p{Lu}\p{Ll}+(?:ович|евич|ьич|овна|евна|ична|івна|ївна)(?: \p{Lu}\p{Ll}+)?)\b")),
            ("name", r(r"\b([А-ЯЁІЇЄ][а-яёіїє]{2,} [А-ЯЁІЇЄ]\. ?[А-ЯЁІЇЄ]\.|[А-ЯЁІЇЄ]\. ?[А-ЯЁІЇЄ]\. ?[А-ЯЁІЇЄ][а-яёіїє]{2,})")),
            ("name", r(r"\b([А-ЯЁІЇЄ][а-яёіїє]{2,} [А-ЯЁІЇЄ][а-яёіїє]{2,}(?:ов|ова|ев|ева|енко|чук))\b")),
            ("name", r(r#"(?:^|[^\p{Hebrew}])(?:מר|גב['׳]|גברת|ד["״]ר|פרופ['׳]|שמי|קוראים לי) (\p{Hebrew}+(?: \p{Hebrew}+)?)"#)),
            ("name", r(r"(?:שם מלא|שם פרטי|שם משפחה|שם הלקוח)[ \t]*[:=][ \t]*(\p{Hebrew}+(?: \p{Hebrew}+){0,2})")),
            ("name", r(r"(?:श्रीमती|श्री|सुश्री|डॉ\.) ([\p{Devanagari}--[।]]+(?: [\p{Devanagari}--[।]]+)?)")),
            ("name", r(r"मेरा नाम ([\p{Devanagari}--[।]]+(?: [\p{Devanagari}--[।]]+)?) है")),
            ("name", r(r"(?:नाम|ग्राहक)[ \t]*[:=][ \t]*([\p{Devanagari}--[।]]+(?: [\p{Devanagari}--[।]]+){0,2})")),
            ("name", r(r"(?:^|[^\p{Arabic}])(?:آقای|خانم|نام من) (\p{Arabic}+(?: \p{Arabic}+)?)")),
            ("name", r(r"(?:^|[^\p{Arabic}])(?:نام(?: خانوادگی)?|نام مشتری)[ \t]*[:=][ \t]*(\p{Arabic}+(?: \p{Arabic}+){0,2})")),
            // Chinese, Japanese and Korean, where no space parts the words.
            ("name", r(r"((?:欧阳|司马|上官|诸葛|[王李张刘陈杨赵黄周吴徐孙胡朱高林何郭马罗梁宋郑谢韩唐冯于董萧程曹袁邓许傅沈曾彭吕苏卢蒋蔡贾丁魏薛叶阎余潘杜戴夏钟汪田任姜范方石姚谭廖邹熊金陆郝孔白崔康毛邱秦江史顾侯邵孟龙万段雷钱汤尹黎易常武乔贺赖龚文])\p{Han}{0,2})(?:先生|女士|小姐|老师|教授|医生|经理)")),
            ("name", r(r"(?:姓名|客户|联系人|患者|收件人|姓名\(中文\))[ \t]*[:：=][ \t]*(\p{Han}{2,4})(?:$|[^\p{Han}])")),
            ("name", r(r"我(?:的名字)?(?:叫|是)((?:欧阳|司马|[王李张刘陈杨赵黄周吴徐孙胡朱高林何郭罗梁宋郑谢韩唐冯董程曹袁邓许傅沈曾彭吕苏卢蒋蔡贾魏薛])\p{Han}{1,2})(?:$|[^\p{Han}])")),
            ("name", r(r"(?:^|[^\p{Han}\p{Katakana}ー])((?:\p{Han}{1,5}|[\p{Katakana}ー]{2,8}))(?:さん|様|氏|くん|ちゃん)")),
            ("name", r(r"(?:氏名|名前|お名前|担当者|顧客名)[ \t]*[:：=][ \t]*([\p{Han}\p{Hiragana}\p{Katakana}ー]{1,8}(?:[ 　][\p{Han}\p{Hiragana}\p{Katakana}ー]{1,8})?)")),
            ("name", r(r"(?:私の名前は|私は|わたしは)([\p{Han}\p{Katakana}ー]{2,8})(?:です|と申します|といいます)")),
            ("name", r(r"(?:^|[^\p{Hangul}])([김이박최정강조윤장임한오서신권황안송류홍전고문양손배백허남심노하곽성차주우구민유나진지엄채원천방공현함변염여추도소석선설마길][\p{Hangul}]{2}) ?(?:씨|님)")),
            ("name", r(r"(?:이름|성함|성명|고객명|담당자)[ \t]*[:：=][ \t]*(\p{Hangul}{2,4})(?:$|[^\p{Hangul}])")),
            ("name", r(r"(?:제 이름은|저는) ([김이박최정강조윤장임한오서신권황안송류홍전고문양손배백허남심노하곽성차주우구민유나진지엄채원천방공현함변염여추도소석선설마길]\p{Hangul}{2})(?:입니다|이에요|예요)")),
            ("address", r(&format!(r"\b(\p{{Lu}}[\p{{L}}-]{{2,}}(?:gatan|vägen|gränd|gata|veien|vegen|gade|vej|katu|katu|torget|plads|allé|tie) \d{{1,4}}(?: ?[a-zA-Z])?\b(?:,?{s}*(?:\d{{3}} ?\d{{2}}|\d{{4}}) {CAP}(?: {CAP})?)?)"))),
            ("address", r(&format!(r"\b((?:Strada|Str\.|Bulevardul|Bd\.|Calea|Aleea|ulice|nám\.|náměstí|třída) (?:{CAP} ?){{1,3}},? ?(?:nr\. ?|č\. ?)?\d{{1,4}}(?:/\d+)?[a-zA-Z]?)"))),
            ("address", r(&format!(r"\b((?i:ул\.|улица|вул\.|вулиця|пр\.|просп\.|проспект|пер\.|переулок|провулок|пл\.|площадь|наб\.|набережная|бульвар|шоссе) (?:\d+-\p{{Ll}}+ )?{CAP}(?: {CAP}){{0,2}},? ?(?:д\. ?|дом |буд\. ?|будинок )?\d{{1,4}}(?:[а-я]\b|/\d+)?(?:,? ?(?:корп\.|к\.|стр\.) ?\d+)?(?:,? ?(?:кв\.|квартира|офис) ?\d+)?)"))),
            ("address", r(&format!(r"\b((?:[Οο]δός|[Λλ]εωφόρος|Λεωφ\.) {CAP}(?: {CAP}){{0,2}},? \d{{1,4}}(?:,?{s}*\d{{3}} ?\d{{2}}(?: {CAP})?)?)"))),
            ("address", r(r"((?:רחוב|רח['׳]|שדרות) \p{Hebrew}+(?: \p{Hebrew}+){0,2} \d{1,4})")),
            ("address", r(r"((?:\p{Han}{2,8}(?:省|市|区|县|镇)){0,4}\p{Han}{1,8}(?:路|街|大道|巷|弄)\d{1,5}号(?:[\p{Han}\d]{0,12}(?:室|楼|栋|单元))?)")),
            ("address", r(r"(〒\d{3}-\d{4}(?:[ 　]*[\p{Han}\p{Hiragana}\p{Katakana}ー]+[\p{Han}\p{Hiragana}\p{Katakana}ー\d０-９−-]*)?|(?:東京都|北海道|大阪府|京都府|\p{Han}{2,3}県)[\p{Han}\p{Hiragana}\p{Katakana}ー]{2,20}[\d０-９]{1,4}(?:[−丁目番地号-]{1,2}[\d０-９]{1,4}){0,3}号?)")),
            ("address", r(r"(\p{Hangul}{2,7}(?:시|도) (?:\p{Hangul}{1,6}(?:시|군|구) ){1,2}(?:\p{Hangul}{1,6}(?:읍|면|동) )?\p{Hangul}[\p{Hangul}\d]{0,8}(?:로|길|동) \d{1,4}(?:-\d{1,4})?)")),
            ("birth", r(&format!(r#"(?i:\bfödd|\bfødt|\bfødselsdato|\bfödelsedatum|\bsyntynyt|\bsyntymäaika|\bnăscută?(?: la| pe)?|\bdata nașterii|\bnarozen[aý]?|\bdatum narození|\bродил(?:ся|ась)|\bдата рождения|\bнароди(?:вся|лася)|\bдата народження|\bημερομηνία γέννησης|\bγεννήθηκ[εα](?: στις)?|תאריך לידה|जन्म ?तिथि|تاریخ تولد)["']?{s}*[:=]?{s}*["']?({date}|\d{{1,2}}\. \d{{1,2}}\. \d{{4}})"#))),
            ("birth", r(r"(?:出生日期|出生于|生日|生年月日|誕生日|생년월일|생일)[ \t]*[:：=]?[ \t]*(\d{4}(?:年|년|[./-]) ?\d{1,2}(?:月|월|[./-]) ?\d{1,2}(?:日|일)?)")),
            ("id", r(r#"(?i:\bpersonnummer|\bpersonnr|\bcpr(?:-nummer)?|\bfødselsnummer|\bhenkilötunnus|\bhetu|\bcnp|\brodné číslo|\bпаспорт|\bснилс|\bинн|\bαφμ|\bα\.φ\.μ|\baadhaar|身份证号码|身份证号|身份证|护照号|マイナンバー|パスポート番号|주민등록번호|여권번호|תעודת זהות|ת["״]ז|आधार|کد ملی|شماره ملی)[ \t]*(?i:no\.?|nr\.?|№|серия|номер|संख्या)?["'.]?[ \t]*[:：=#]?[ \t]*["']?([A-Z]{0,3} ?\d[A-Z0-9]*(?:[ .+/-]{1,2}[A-Z0-9]*\d[A-Z0-9]*){0,5})"#)),
            ("phone", r(r#"(?i:\bтелефон|\bтел|\bмоб|\bмобильный|\bτηλ|\bτηλέφωνο|\bκινητό|\bpuhelin|\bpuh|\bmobil(?:nummer)?|\btelefonnummer|\btlf|\bmobilní|电话|手机号码|手机号|手机|電話番号|電話|携帯|전화번호|전화|휴대폰|טלפון|נייד|फ़ोन|फोन|मोबाइल|تلفن|موبایل)["'.]?[ \t]*[:：=]?[ \t]*["']?(\+?\(?[\d۰-۹](?:[ ().\-/]{0,2}[\d۰-۹]){6,14})"#)),
            ("phone", r(r"(?:^|[^\d-])(01[016789]-\d{3,4}-\d{4}|0[789]0-\d{4}-\d{4})(?:$|[^\d-])")),
            ("company", r(r"((?:ООО|ОАО|ЗАО|ПАО|АО|ТОВ|ФОП|ИП) [«“\x22][^»”\x22\n]{2,60}[»”\x22])")),
            ("company", r(r"(\p{Han}{2,16}(?:股份有限公司|有限责任公司|有限公司|株式会社|有限会社|合同会社)|(?:株式会社|有限会社|合同会社)[\p{Han}\p{Katakana}ー]{2,16}|[\p{Katakana}ー]{2,16}(?:株式会社|有限会社)|(?:주식회사 |㈜ ?|\(주\) ?)[\p{Hangul}A-Za-z\d]{2,16}|[\p{Hangul}]{2,16}(?: 주식회사|㈜|\(주\)))")),
            ("company", r(&format!(r"\b({firm},? (?:Α\.? ?Ε\.?|Ε\.? ?Π\.? ?Ε\.?|a\. ?s\.|SRL|AB|Oy|ASA))(?:$|[^\p{{L}}\d])"))),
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
            last: r(&format!(r"\b({CAP}(?: (?:\p{{Lu}}\.|{CAP}))? (?:{}|\p{{Lu}}[\p{{Ll}}]{{2,}}(?:ović|ević|enko|shvili|opoulos|opoulou|oğlu|dóttir|sdottir|[^e]sson|czyk|owski|owska|ewski|ewska|escu)))\b", LAST.replace(' ', "|"))),
            moved: r(r"^(?:а|у|ы|е|ой|ом|ым|ых|ою|ю|и|ові|ем|ов|ову)$"),
            mail: r(r"\b(\p{L}{2,20})[._-](\p{L}{2,30})@[\w-]+\.[\w.-]+"),
            known: KNOWN.split(' ').collect(),
            full: r(&format!(r"\b({CAP}) ({name})")),
            first: FIRST.split(' ').collect(), plain: PLAIN.split(' ').collect(),
            bye: r(r"(?i)^\s*(?:(?:kind|best|warm|with kind)? ?regards|best(?: wishes)?|sincerely|yours(?: sincerely| truly)?|cheers|thanks|thank you|many thanks|cordialement|bien à vous|bien cordialement|merci|mit freundlichen grüßen|viele grüße|liebe grüße|مع التحية|تحياتي|شكرا|(?:un )?(?:cordial )?saludos?|atentamente|cordiali saluti|distinti saluti|saluti|grazie|gracias|obrigad[oa]|atenciosamente|cumprimentos|met vriendelijke groet(?:en)?|groet(?:en|jes)?|bedankt|saygılarımla|teşekkürler|z poważaniem|pozdrawiam|dzięki|med vänlig(?:a)? hälsning(?:ar)?|mvh|(?:med )?ven(?:n)?lig hilsen|ystävällisin terveisin|terveisin|cu stimă|s pozdravem|с уважением|з повагою|με εκτίμηση|此致|敬具|よろしくお願いします|감사합니다|בברכה|سادر|با احترام)\s*[,،!.]?\s*$"),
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
        // 仕様, 同様, 彼氏 and お客様 are words, not somebody.
        if *what == "name" && "客 皆 同 多 仕 有 模 某 何 一 異 神 仏 奥 嫁 彼 摂 華 両 姓 娘 王 息子 旦那 店員 医者 皆々 社長 部長 課長 各位 担当者 利用者 管理者 開発者 使用者 이용자 여러분 하느님 원장 고객 선생 주인공".split(' ').any(|w| w == &t[r.clone()]) { continue }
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
    for c in rules.last.captures_iter(t) { if let Some(m) = c.get(1) {
        // "The Khan Academy", "New Suzuki" and "In Singh": no first name.
        let mut from = m.start();
        while let Some((w, _)) = t[from..m.end()].split_once(' ').filter(|(w, _)| rules.plain.contains(w) || THINGS.split(' ').any(|x| x == *w) || ["The", "New", "In", "Of", "By", "For", "With", "From", "Old", "Our", "Their", "Read", "Ask", "Tell", "Call", "See", "Via", "Der", "Die", "Das", "Le", "La", "El", "Il"].contains(w)) { from += w.len() + 1 }
        if t[from..m.end()].contains(' ') { all.push((from..m.end(), "name")) }
    } }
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
    // Where no space parts the words, a whole name is looked for again; in
    // Russian and Ukrainian also with another ending: Сидорову, Сидоровым.
    let whole_names: BTreeSet<&str> = all.iter().filter(|(_, k)| *k == "name").map(|(r, _)| &t[r.clone()]).filter(|n| n.chars().count() > 1 && n.chars().all(|c| matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}'))).collect();
    let again: Vec<(Range<usize>, &'static str)> = whole_names.iter().flat_map(|n| t.match_indices(n).map(|(i, _)| (i..i + n.len(), "name"))).collect();
    let stems: BTreeSet<&str> = parts_of(t, &all).into_iter().filter(|w| w.chars().count() > 4 && w.chars().all(|c| matches!(c, '\u{400}'..='\u{52f}'))).map(|w| w.trim_end_matches(['а', 'я', 'й', 'ь'])).collect();
    all.extend(again);
    if !stems.is_empty() {
        let mut at = 0;
        for w in t.split(|c: char| !c.is_alphabetic()) {
            if stems.iter().any(|s| w.strip_prefix(s).is_some_and(|end| rules.moved.is_match(end))) { all.push((at..at + w.len(), "name")) }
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
/// Words of the names that were found.
fn parts_of<'a>(t: &'a str, all: &[(Range<usize>, &'static str)]) -> BTreeSet<&'a str> { all.iter().filter(|(_, k)| *k == "name").flat_map(|(r, _)| t[r.clone()].split(' ')).filter(|w| w.chars().next().is_some_and(char::is_uppercase)).collect() }
/// Facts about a person's life in ordinary words: health, money, family, faith,
/// age, home and work, said by or about somebody. Written for English, French
/// and Arabic. A help, not a proof: what is said in another way stays.
pub(super) fn facts(t: &str) -> Vec<Range<usize>> {
    static ALL: OnceLock<Vec<Regex>> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        const REST: &str = r"[^.!?؟\n]{0,80}";
        const WHO: &str = r"(?:i|he|she|my (?:wife|husband|son|daughter|mother|father|mom|mum|dad|child|partner|brother|sister|boss|girlfriend|boyfriend))";
        const QUI: &str = r"(?:je|j['’]|il|elle|(?:ma|mon) (?:femme|mari|fils|fille|mère|père|enfant|conjointe?|frère|sœur|soeur|patronn?e?|copine|copain))";
        const ILL: &str = r"(?:cancer|diabetes|depression|asthma|epilepsy|hiv|aids|adhd|autism|anxiety|migraines?|hepatitis|arthritis|dementia|alzheimer['’]?s|parkinson['’]?s|multiple sclerosis|bipolar disorder|schizophrenia|high blood pressure|an? (?:tumou?r|miscarriage|heart attack|stroke|heart condition|eating disorder|disability))";
        const MAL: &str = r"(?:(?:le |un |du |de l['’]|une |la )?(?:cancer|diabète|dépression|asthme|épilepsie|vih|sida|autisme|migraines?|hépatite|arthrose|démence|sclérose en plaques|tumeur|fausse couche|crise cardiaque|avc|hypertension|handicap))";
        const DAA: &str = r"(?:السكري|السرطان|سرطان|الاكتئاب|اكتئاب|الربو|الصرع|الإيدز|التوحد|القلق|الشقيقة|التهاب الكبد|ضغط الدم|الضغط|القلب|ورم|إعاقة)";
        [
            format!(r"(?i)\b{WHO}(?:['’]m|['’]s|['’]ve| am| is| was| have| has| had)?(?: been)?(?: just| recently)? (?:diagnosed with|suffer(?:s|ing)? from|(?:being )?treated for|allergic to|pregnant|hiv[- ]positive|disabled|depressed|in therapy|take antidepressants|on (?:antidepressants|insulin|chemo\w*))\b{REST}"),
            format!(r"(?i)\b{WHO}(?:['’]ve(?: got)?| have(?: got)?| has(?: got)?| had) (?:\w+ )?{ILL}\b"),
            format!(r"(?i)\b(?:my|his|her) (?:(?:monthly|yearly|annual|net|gross) )?(?:salary|income|wages?|mortgage|debts?|savings|pension) (?:is|was|are|were|of)\b{REST}"),
            r"(?i)\b(?:i|he|she) (?:earns?|makes?|owes?|inherited) (?:about |around |only |almost )?(?:[$€£] ?\d[\d,. ]*k?|\d[\d,. ]*k?(?: ?(?:dollars|euros|pounds|dirhams|dh|mad|usd|eur|gbp|a month|a year|per month|per year))+)(?: ?(?:a|per) (?:month|year|week|hour))?".into(),
            format!(r"(?i)\b(?:i['’]m|i am|he['’]s|he is|she['’]s|she is) (?:getting )?(?:divorced|widowed|separated from|gay|lesbian|bisexual|transgender|muslim|christian|catholic|jewish|hindu|buddhist|an atheist|unemployed|bankrupt|undocumented|in prison|\d{{1,3}} years old)\b"),
            r"(?i)\bmy (?:son|daughter|child|wife|husband|mother|father) is (?:\d{1,3}\b(?: years old)?|adopted|dead|dying|in hospital)".into(),
            r"(?i)\bi (?:live|was born|grew up) (?:in|at|near|on) [^.!?,;\n]{2,60}".into(),
            r"(?i)\bi (?:work|worked) (?:at|for) (?:the )?\p{L}[^.!?,;\n]{1,60}".into(),
            format!(r"(?i)\b{QUI} ?(?:suis|est|ai|a|avais|avait|souffre|prends) ?(?:été |récemment )?(?:diagnostiquée? |atteinte? |allergique |enceinte\b|séropositi(?:f|ve)\b|handicapée?\b|dépressi(?:f|ve)\b|des antidépresseurs|de l['’]insuline|(?:d['’]|de |du ){MAL}){REST}"),
            format!(r"(?i)\b{QUI} ?(?:ai|a|avais|avait|ai eu|a eu) {MAL}\b"),
            format!(r"(?i)\b(?:mon|son) (?:salaire|revenu|loyer|crédit)(?: (?:mensuel|annuel|net|brut))? (?:est|était)\b{REST}|\b(?:mes|ses) (?:dettes|économies|revenus) (?:sont|étaient)\b{REST}"),
            r"(?i)\b(?:je gagne|il gagne|elle gagne|je dois|j['’]ai hérité de) (?:environ |seulement |presque )?\d[\d,. ]*(?: ?(?:€|euros?|dirhams?|dh|dollars?|mad))(?: (?:par|net par|brut par) (?:mois|an))?".into(),
            r"(?i)\bje suis (?:en instance de divorce|divorcée?|veuf|veuve|gay|homosexuel(?:le)?|lesbienne|bisexuel(?:le)?|musulmane?|chrétien(?:ne)?|catholique|jui(?:f|ve)|hindoue?|bouddhiste|athée|au chômage|sans papiers)\b|\bj['’]ai \d{1,3} ans\b".into(),
            r"(?i)\b(?:j['’]habite|je vis|je suis née?|je travaille) (?:à|au|aux|en|dans|chez|pour|près de|le) [^.!?,;\n]{2,60}".into(),
            format!(r"(?:أنا |انا )?(?:أعاني|اعاني|يعاني|تعاني|أصبت|اصبت|مصاب|مصابة|مريض|مريضة)(?: من| ب)? ?(?:مرض |ب)?{DAA}{REST}"),
            r"(?:زوجتي|زوجي|ابني|ابنتي|أمي|امي|أبي|ابي|أخي|أختي) (?:مريضة?|حاملا?|متوفاة?|مصابة?|في المستشفى)[^.!?؟\n]{0,80}|(?:أنا|انا) (?:حامل|معاقة?|مطلقة?|أرملة?|مسلمة?|مسيحية?|يهودية?|ملحدة?|عاطلة?)\b".into(),
            format!(r"(?:راتبي|دخلي|معاشي|ديوني|مدخراتي|راتبه|راتبها)(?: الشهري| السنوي)? (?:هو |هي )?\S{REST}|(?:أكسب|اكسب|أتقاضى) (?:حوالي )?[\d٠-٩]{REST}"),
            r"(?:أسكن|اسكن|أعيش|اعيش|ولدت|وُلدت|أعمل|اعمل) (?:في|بـ?|لدى|عند|قرب) ?[^.!?؟،,;\n]{2,60}|عمري [\d٠-٩]{1,3}(?: سنة| عاما| عامًا)?".into(),
        ].iter().map(|p| Regex::new(p).expect("a fixed pattern")).collect()
    });
    let mut out: Vec<Range<usize>> = all.iter().flat_map(|r| r.find_iter(t)).map(|m| m.start()..m.start() + m.as_str().trim_end().len()).filter(|r| whole(t, r)).collect();
    out.sort_by_key(|r| (r.start, std::cmp::Reverse(r.end)));
    let mut kept: Vec<Range<usize>> = Vec::new();
    for r in out { match kept.last_mut() { Some(k) if r.start < k.end => k.end = k.end.max(r.end), _ => kept.push(r) } }
    kept
}
/// The text without such facts, and how many there were.
pub(super) fn hide_facts(t: &str) -> (String, usize) {
    let (mut out, mut at) = (String::with_capacity(t.len()), 0);
    let all = facts(t);
    for r in &all { out.push_str(&t[at..r.start]); out.push_str("[private]"); at = r.end }
    out.push_str(&t[at..]);
    (out, all.len())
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
    fn facts_of_a_life_in_ordinary_words_are_recognised_in_three_languages() {
        for (text, clean) in [
            ("I was diagnosed with diabetes last year. Fix the menu.", "[private]. Fix the menu."),
            ("My wife has cancer, so I need a calendar", "[private], so I need a calendar"),
            ("My salary is 3200 a month. Make a budget.", "[private]. Make a budget."),
            ("I earn $4,000 a month and want to save", "[private] and want to save"),
            ("I'm 43 years old and I live in Casablanca, near the sea", "[private] and [private], near the sea"),
            ("My son is 7. I work for the city council.", "[private]. [private]."),
            ("Je suis enceinte de trois mois. Fais un plan.", "[private]. Fais un plan."),
            ("J'ai le diabète et j'habite à Rabat, au centre", "[private] et [private], au centre"),
            ("Mon salaire est de 9000 dirhams. Aide-moi", "[private]. Aide-moi"),
            ("أعاني من السكري منذ سنة. اكتب خطة", "[private]. اكتب خطة"),
            ("راتبي 9000 درهم. اعمل ميزانية", "[private]. اعمل ميزانية"),
            ("أسكن في الرباط، قرب البحر", "[private]، قرب البحر"),
        ] { assert_eq!(hide_facts(text).0, clean, "{text}") }
        // Ordinary work stays readable.
        for text in ["The salary field is empty", "Fix the pregnancy calculator", "This works for me", "const age = 43 // years old", "I have a bug in cart.js", "She has the file", "It lives in src/app", "I am sure", "What is diabetes?", "Je travaille sur le panier", "J'ai un problème avec le total", "Le salaire est affiché en double", "أضف حقل الراتب", "أعمل على السلة", "let income = salary * 12;", "The cancer research page is slow", "I make 3 copies"] { assert_eq!(hide_facts(text), (text.to_owned(), 0)) }
        let long = "I have a bug and the total is wrong. ".repeat(6000);
        let began = std::time::Instant::now();
        assert_eq!(facts(&long).len(), 0);
        assert!(began.elapsed().as_secs() < 5, "{:?}", began.elapsed());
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
    fn names_of_many_more_languages_are_recognised() {
        for (text, clean) in [
            ("Hej Ingrid,\nFru Sjöberg bor på Storgatan 12, 114 55 Stockholm. Personnummer: 850312-1234\nMed vänliga hälsningar\nTorbjörn Ek", "Hej [name],\nFru [name] bor på [address]. Personnummer: [id number]\nMed vänliga hälsningar\n[name]"),
            ("Kære Solveig,\njeg hedder Asbjørn Friis, tlf. 20 12 34 56, født 3. marts 1980", "Kære [name],\njeg hedder [name], tlf. [phone], født [birth date]"),
            ("Nimeni on Aino Lehtovaara, Mannerheimintie 5, puh. 040 123 4567", "Nimeni on [name], [address], puh. [phone]"),
            ("Vážený pane Hrubeš,\njmenuji se Zdeňka Bílá, narozena 3. 4. 1971, rodné číslo 715403/1234", "Vážený pane [name],\njmenuji se [name], narozena [birth date], rodné číslo [id number]"),
            ("Mă numesc Ilinca Mureșan, Strada Lungă nr. 14, CNP 2850312123456", "Mă numesc [name], [address], CNP [id number]"),
            ("Меня зовут Сергей Сидоров, ул. Ленина, д. 5, кв. 12. Тел.: +7 912 345-67-89. Напишите Сидорову завтра.", "Меня зовут [name], [address]. Тел.: [phone]. Напишите [name] завтра."),
            ("Договор подписал Орлов Пётр Ильич, дата рождения 12.03.1984, паспорт 4510 123456, ООО «Ромашка»", "Договор подписал [name], дата рождения [birth date], паспорт [id number], [company]"),
            ("Шановна Оксано,\nпан Гриценко живе: вул. Шевченка, 12", "Шановна [name],\nпан [name] живе: [address]"),
            ("Αγαπητέ Λευτέρη,\nμε λένε Ελένη Βλάχου, οδός Ερμού 15, τηλ. 2101234567, ΑΦΜ 123456789", "Αγαπητέ [name],\nμε λένε [name], [address], τηλ. [phone], ΑΦΜ [id number]"),
            ("שמי דוד לוי, רחוב הרצל 12, טלפון 03-1234567", "שמי [name], [address], טלפון [phone]"),
            ("मेरा नाम अनिल कुमार है, मोबाइल 98765 43210", "मेरा नाम [name] है, मोबाइल [phone]"),
            ("آقای رضایی، تلفن ۰۲۱۱۲۳۴۵۶۷۸", "آقای [name]، تلفن [phone]"),
            ("姓名：李小明，手机：13812345678，北京市朝阳区建国路88号。李小明在家", "姓名：[name]，手机：[phone]，[address]。[name]在家"),
            ("请联系王芳女士，出生日期：1984年3月12日", "请联系[name]女士，出生日期：[birth date]"),
            ("田中さんの電話は090-1234-5678です。〒100-0001 東京都千代田区千代田1-1", "[name]さんの電話は[phone]です。[address]"),
            ("氏名：佐藤 花子\n生年月日：1984年3月12日", "氏名：[name]\n生年月日：[birth date]"),
            ("김민수 씨 전화 010-1234-5678, 서울특별시 강남구 테헤란로 123", "[name] 씨 전화 [phone], [address]"),
            ("Thaddeus Nguyen, Winnifred Okafor and Blerta Jovanović; the Singh file", "[name], [name] and [name]; the Singh file"),
        ] { assert_eq!(h(text), clean) }
        for t in ["Новая версия программы готова. Проверка связи прошла", "Hej alla,\nny version", "お客様へ 皆様 すべての設定", "사용자님 고객님 선생님", "用户姓名不能为空，请输入电话", "Khan Academy and the New Suzuki", "Αρχείο και Επεξεργασία", "Installera Programmet Nu", "First Lesson and Water Ski", "שלום עולם", "नया संस्करण तैयार है", "customer name and phone: none"] { assert_eq!(h(t), t) }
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
