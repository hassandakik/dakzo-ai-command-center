/** Texts of the project tools. English | Arabic | French, joined into strings.ts. */
const table=(text:string)=>text.split('\n').filter(l=>l).map(l=>l.split('|') as [string,string,string]);
export const WORK_STRINGS=table(`
Project tools|أدوات المشروع|Outils du projet
Standards|المعايير|Règles de code
Coding standards|معايير كتابة الكود|Règles de code
Naming, forbidden text, borders between folders, sizes and formatting. A chat cannot save or commit a file that newly breaks one of them.|التسمية والنصوص الممنوعة والحدود بين المجلدات والأحجام والتنسيق. لا يمكن لأي محادثة حفظ ملف يخالف أحدها مخالفة جديدة أو عمل commit له.|Noms, textes interdits, frontières entre dossiers, tailles et mise en forme. Une conversation ne peut ni enregistrer ni valider un fichier qui enfreint une nouvelle fois l’une d’elles.
Add a standard|إضافة معيار|Ajouter une règle
Suggest from this project|اقتراح من هذا المشروع|Proposer d’après ce projet
No clear habits were found in this project.|لم توجد عادات واضحة في هذا المشروع.|Aucune habitude claire n’a été trouvée dans ce projet.
Nearly all files already follow these. Nothing is added until you choose it.|تتبع معظم الملفات هذه المعايير بالفعل. لا يُضاف شيء حتى تختاره.|Presque tous les fichiers les respectent déjà. Rien n’est ajouté sans votre choix.
{n} of {all} files|{n} من {all} ملفات|{n} fichiers sur {all}
What must hold|ما يجب الالتزام به|Ce qui doit être respecté
For which files|لأي ملفات|Pour quels fichiers
One star stays inside a folder, two stars cross folders. Example: src/ui/**|نجمة واحدة تبقى داخل المجلد، ونجمتان تعبران المجلدات. مثال: src/ui/**|Une étoile reste dans un dossier, deux étoiles traversent les dossiers. Exemple : src/ui/**
Value|القيمة|Valeur
Files that must not be imported|ملفات لا يجوز استيرادها|Fichiers qui ne doivent pas être importés
All standards are met.|تم الالتزام بكل المعايير.|Toutes les règles sont respectées.
No standards yet. Suggestions come from what this project already does.|لا توجد معايير بعد. تأتي الاقتراحات مما يفعله هذا المشروع بالفعل.|Aucune règle pour l’instant. Les propositions viennent de ce que fait déjà ce projet.
Open violations: {n}|المخالفات المفتوحة: {n}|Écarts à corriger : {n}
Correct with a chat|التصحيح عبر محادثة|Corriger dans une conversation
Correct these violations of the coding standards without changing what the program does:|صحّح مخالفات معايير الكود هذه دون تغيير ما يفعله البرنامج:|Corrige ces écarts aux règles de code sans changer ce que fait le programme :
Breaks a coding standard|يخالف معيار كتابة الكود|Enfreint une règle de code
Remove|إزالة|Retirer
Add|إضافة|Ajouter
Profile|الملف التعريفي|Profil
{n} files, {lines} lines|{n} ملفات، {lines} أسطر|{n} fichiers, {lines} lignes
uses|يستخدم|utilise
Made by reading the files: nothing is run and no AI is used. Chats in this project know it.|يُنشأ بقراءة الملفات: لا يُشغَّل شيء ولا يُستخدم ذكاء اصطناعي. تعرفه المحادثات في هذا المشروع.|Établi en lisant les fichiers : rien n’est exécuté et aucune IA n’est utilisée. Les conversations de ce projet le connaissent.
Reading the project…|جارٍ قراءة المشروع…|Lecture du projet…
Make it again|إنشاؤه من جديد|Refaire
Make a project profile|إنشاء ملف تعريفي للمشروع|Établir un profil du projet
The project has new commits since this profile was made.|توجد commits جديدة في المشروع منذ إنشاء هذا الملف التعريفي.|Le projet a de nouveaux commits depuis l’établissement de ce profil.
The project is very large. Only a part of it was read.|المشروع كبير جدًا. قُرئ جزء منه فقط.|Le projet est très volumineux. Seule une partie a été lue.
Technologies|التقنيات|Technologies
Frameworks|أطر العمل|Frameworks
Parts and how they use each other|الأجزاء وكيف يستخدم بعضها بعضًا|Les parties et leurs liens
Starts in|يبدأ من|Démarre dans
Packages|الحزم|Paquets
Files with tests: {n}|ملفات تحتوي على اختبارات: {n}|Fichiers contenant des tests : {n}
Risks|المخاطر|Risques
Business rules you confirmed|قواعد العمل التي أكدتها|Règles métier que vous avez confirmées
Undo|تراجع|Annuler
Suspected business rules|قواعد عمل محتملة|Règles métier supposées
Found in comments, documents and checks. Say which are real: chats then keep them.|وُجدت في التعليقات والمستندات وعمليات التحقق. حدد الحقيقي منها لتلتزم به المحادثات.|Trouvées dans les commentaires, documents et contrôles. Indiquez lesquelles sont réelles : les conversations les respecteront.
written down|مكتوبة|écrite
checked in the code|يتحقق منها الكود|vérifiée dans le code
Real rule|قاعدة حقيقية|Vraie règle
No rule|ليست قاعدة|Pas une règle
None left to judge.|لم يبقَ شيء للحكم عليه.|Plus rien à évaluer.
Explain how this project works, from where it starts to where it keeps its data. Read the real files and name them.|اشرح كيف يعمل هذا المشروع من نقطة بدايته إلى مكان حفظ بياناته. اقرأ الملفات الحقيقية واذكر أسماءها.|Explique le fonctionnement de ce projet, de son point de départ à l’endroit où il garde ses données. Lis les vrais fichiers et nomme-les.
Explain with a chat|الشرح عبر محادثة|Expliquer dans une conversation
Clone a repository|استنساخ مستودع|Cloner un dépôt
Copies a repository into a new folder and makes a project profile. Your Git sign-in is used for private repositories. Hooks and submodules are left out, and no project code is run.|ينسخ مستودعًا إلى مجلد جديد وينشئ ملفًا تعريفيًا له. يُستخدم تسجيل دخولك في Git للمستودعات الخاصة. تُستبعد الـ hooks والوحدات الفرعية ولا يُشغَّل أي كود من المشروع.|Copie un dépôt dans un nouveau dossier et établit un profil du projet. Votre connexion Git sert pour les dépôts privés. Les hooks et sous-modules sont laissés de côté, et aucun code du projet n’est exécuté.
An https address, or the folder of a repository on this computer.|عنوان https أو مجلد مستودع على هذا الجهاز.|Une adresse https, ou le dossier d’un dépôt sur cet ordinateur.
Create the new folder in|إنشاء المجلد الجديد داخل|Créer le nouveau dossier dans
Cloning…|جارٍ الاستنساخ…|Clonage…
Clone|استنساخ|Cloner
Browser tests|اختبارات المتصفح|Tests de navigateur
Steps, one per line|الخطوات، واحدة في كل سطر|Étapes, une par ligne
Address on this computer|عنوان على هذا الجهاز|Adresse sur cet ordinateur
Steps begin with fill, click, expect or absent. Made-up values:|تبدأ الخطوات بإحدى الكلمات fill أو click أو expect أو absent. القيم المختلقة:|Les étapes commencent par fill, click, expect ou absent. Valeurs inventées :
Roles and how they sign in|الأدوار وكيف تسجّل الدخول|Rôles et leur connexion
Role|الدور|Rôle
Add a role|إضافة دور|Ajouter un rôle
Cases|الحالات|Cas
What is tested|ما الذي يُختبر|Ce qui est testé
Without signing in|بدون تسجيل الدخول|Sans connexion
Page|الصفحة|Page
Add a case|إضافة حالة|Ajouter un cas
Tests an app that already runs on this computer in an empty browser, as each role and with made-up data. Other websites cannot be reached.|يختبر تطبيقًا يعمل بالفعل على هذا الجهاز في متصفح فارغ، بكل دور وببيانات مختلقة. لا يمكن الوصول إلى مواقع أخرى.|Teste une application déjà lancée sur cet ordinateur dans un navigateur vide, pour chaque rôle et avec des données inventées. Aucun autre site n’est accessible.
Edge or Chrome was not found, so tests cannot run.|لم يُعثر على Edge أو Chrome، لذا لا يمكن تشغيل الاختبارات.|Edge ou Chrome est introuvable, les tests ne peuvent donc pas être lancés.
New browser tests|اختبارات متصفح جديدة|Nouveaux tests de navigateur
Testing…|جارٍ الاختبار…|Test en cours…
Run tests|تشغيل الاختبارات|Lancer les tests
Delete these browser tests?|هل تريد حذف اختبارات المتصفح هذه؟|Supprimer ces tests de navigateur ?
Passed|نجح|Réussi
The page at the end of this test|الصفحة في نهاية هذا الاختبار|La page à la fin de ce test
`);
export const WORK_TITLES=table(`
Checking the coding standards|فحص معايير كتابة الكود|Vérification des règles de code
Run saved browser tests|تشغيل اختبارات المتصفح المحفوظة|Lancer les tests de navigateur enregistrés
Running saved browser tests|تشغيل اختبارات المتصفح المحفوظة|Lancement des tests de navigateur enregistrés
`);
export const WORK_LABELS:Record<string,[string,string,string]>={
 std_file_names:['File names','أسماء الملفات','Noms de fichiers'],std_function_names:['Function names','أسماء الدوال','Noms de fonctions'],std_forbidden:['Forbidden text','نص ممنوع','Texte interdit'],std_boundary:['Border between folders','حد بين المجلدات','Frontière entre dossiers'],std_max_lines:['Most lines per file','أقصى عدد أسطر للملف','Lignes maximum par fichier'],std_max_width:['Longest line','أطول سطر','Ligne la plus longue'],std_indent:['Indentation','المسافة البادئة','Indentation'],std_clean_ends:['No spaces at line ends, one final line break','لا مسافات في نهاية الأسطر مع سطر أخير واحد','Pas d’espace en fin de ligne, un saut de ligne final'],
 risk_secret:['Possible password or key in a file','احتمال وجود كلمة مرور أو مفتاح في ملف','Mot de passe ou clé possible dans un fichier'],
 risk_secret_file:['A file for secrets is stored in Git','ملف للأسرار محفوظ في Git','Un fichier de secrets est enregistré dans Git'],
 risk_merge_marker:['Unfinished merge','دمج غير مكتمل','Fusion inachevée'],
 risk_no_lockfile:['Package versions are not fixed','إصدارات الحزم غير مثبتة','Les versions des paquets ne sont pas figées'],
 risk_install_scripts:['Packages run code when installed','حزم تشغّل كودًا عند تثبيتها','Des paquets exécutent du code à l’installation'],
 risk_no_tests:['No tests found','لم توجد اختبارات','Aucun test trouvé'],
 risk_no_ci:['No automatic builds found','لم توجد عمليات بناء تلقائية','Aucune intégration automatique trouvée'],
 risk_no_readme:['No README','لا يوجد README','Pas de README'],
 risk_no_git:['Not a Git repository','ليس مستودع Git','N’est pas un dépôt Git'],
};
export const WORK_ERRORS:Record<string,[string,string,string]>={
 STANDARD_BROKEN:['The change breaks a coding standard of this project and was refused.','يخالف التغيير معيارًا من معايير هذا المشروع فرُفض.','La modification enfreint une règle de code de ce projet et a été refusée.'],
 STANDARD_REJECTED:['Check the files and the value of this standard.','تحقق من الملفات ومن قيمة هذا المعيار.','Vérifiez les fichiers et la valeur de cette règle.'],
 STANDARDS_UNREADABLE:['The saved coding standards could not be read. Save them again before files are changed.','تعذرت قراءة معايير الكود المحفوظة. احفظها من جديد قبل تغيير الملفات.','Les règles de code enregistrées sont illisibles. Enregistrez-les à nouveau avant toute modification.'],
 CLONE_ADDRESS_REJECTED:['Use a public https address without a password, or the folder of a Git repository on this computer.','استخدم عنوان https عامًا بدون كلمة مرور، أو مجلد مستودع Git على هذا الجهاز.','Utilisez une adresse https publique sans mot de passe, ou le dossier d’un dépôt Git sur cet ordinateur.'],
 CLONE_FOLDER_EXISTS:['A folder with this name already exists there. Nothing was changed.','يوجد مجلد بهذا الاسم هناك بالفعل. لم يتغير شيء.','Un dossier de ce nom existe déjà à cet endroit. Rien n’a été modifié.'],
 CLONE_FAILED:['The repository could not be copied. Check the address and your Git sign-in. The new folder was removed again.','تعذر نسخ المستودع. تحقق من العنوان ومن تسجيل دخولك في Git. أُزيل المجلد الجديد.','Le dépôt n’a pas pu être copié. Vérifiez l’adresse et votre connexion Git. Le nouveau dossier a été supprimé.'],
 SUITE_STEP_REJECTED:['A step could not be understood. Write for example “fill Email = Sam”, “click Send”, “expect Hello” or “absent Delete”, at most 20 steps.','تعذر فهم إحدى الخطوات. اكتب مثلًا “fill Email = Sam” أو “click Send” أو “expect Hello” أو “absent Delete”، بحد أقصى 20 خطوة.','Une étape n’a pas été comprise. Écrivez par exemple « fill Email = Sam », « click Send », « expect Hello » ou « absent Delete », 20 étapes au maximum.'],
 SUITE_REJECTED:['Every role and case needs a name, and there can be at most 10 roles and 30 cases.','يحتاج كل دور وكل حالة إلى اسم، بحد أقصى 10 أدوار و30 حالة.','Chaque rôle et chaque cas a besoin d’un nom, avec au maximum 10 rôles et 30 cas.'],
 SUITE_HAS_SECRET:['A step contains what looks like a real password or key. Use made-up values such as {{password}}.','تحتوي إحدى الخطوات على ما يبدو أنه كلمة مرور أو مفتاح حقيقي. استخدم قيمًا مختلقة مثل {{password}}.','Une étape contient ce qui ressemble à un vrai mot de passe ou une vraie clé. Utilisez des valeurs inventées comme {{password}}.'],
 SUITE_NAME_TAKEN:['Browser tests with this name already exist in this project.','توجد اختبارات متصفح بهذا الاسم في هذا المشروع بالفعل.','Des tests de navigateur portent déjà ce nom dans ce projet.'],
};
