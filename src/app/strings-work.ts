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
`);
export const WORK_TITLES=table(`
Checking the coding standards|فحص معايير كتابة الكود|Vérification des règles de code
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
};
