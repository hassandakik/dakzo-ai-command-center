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
`);
export const WORK_TITLES=table(`
Checking the coding standards|فحص معايير كتابة الكود|Vérification des règles de code
`);
export const WORK_LABELS:Record<string,[string,string,string]>={
 std_file_names:['File names','أسماء الملفات','Noms de fichiers'],std_function_names:['Function names','أسماء الدوال','Noms de fonctions'],std_forbidden:['Forbidden text','نص ممنوع','Texte interdit'],std_boundary:['Border between folders','حد بين المجلدات','Frontière entre dossiers'],std_max_lines:['Most lines per file','أقصى عدد أسطر للملف','Lignes maximum par fichier'],std_max_width:['Longest line','أطول سطر','Ligne la plus longue'],std_indent:['Indentation','المسافة البادئة','Indentation'],std_clean_ends:['No spaces at line ends, one final line break','لا مسافات في نهاية الأسطر مع سطر أخير واحد','Pas d’espace en fin de ligne, un saut de ligne final'],
};
export const WORK_ERRORS:Record<string,[string,string,string]>={
 STANDARD_BROKEN:['The change breaks a coding standard of this project and was refused.','يخالف التغيير معيارًا من معايير هذا المشروع فرُفض.','La modification enfreint une règle de code de ce projet et a été refusée.'],
 STANDARD_REJECTED:['Check the files and the value of this standard.','تحقق من الملفات ومن قيمة هذا المعيار.','Vérifiez les fichiers et la valeur de cette règle.'],
 STANDARDS_UNREADABLE:['The saved coding standards could not be read. Save them again before files are changed.','تعذرت قراءة معايير الكود المحفوظة. احفظها من جديد قبل تغيير الملفات.','Les règles de code enregistrées sont illisibles. Enregistrez-les à nouveau avant toute modification.'],
};
