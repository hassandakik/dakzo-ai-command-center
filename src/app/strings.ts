/** English text | Arabic | French. tests/frontend/app-strings.test.ts checks completeness. */
import {SERVICE_ERRORS,SERVICE_LABELS,SERVICE_STRINGS,SERVICE_TITLES} from './strings-services.ts';
import {WORK_ERRORS,WORK_LABELS,WORK_STRINGS,WORK_TITLES} from './strings-work.ts';
export const STRINGS:[string,string,string][]=`
Pause when the computer gets this hot|التوقف مؤقتًا عند بلوغ الحاسوب هذه الحرارة|Faire une pause quand l’ordinateur atteint cette température
Background work waits, and running tasks pause between steps for up to 10 minutes, until it is 10 degrees cooler.|ينتظر عمل الخلفية، وتتوقف المهام الجارية بين الخطوات حتى 10 دقائق، إلى أن تنخفض الحرارة 10 درجات.|Le travail en arrière-plan attend et les tâches en cours font une pause entre les étapes, 10 minutes au plus, jusqu’à ce qu’il fasse 10 degrés de moins.
Never pause|عدم التوقف|Ne jamais faire de pause
Graphics card: {n} °C|بطاقة الرسوميات: {n} °م|Carte graphique : {n} °C
Computer: {n} °C|الحاسوب: {n} °م|Ordinateur : {n} °C
No temperature available now. DAKZO reads system sensors, and NVIDIA cards while a task runs. Many computers report neither.|لا تتوفر حرارة الآن. يقرأ DAKZO مستشعرات النظام، وبطاقات NVIDIA أثناء تشغيل مهمة. كثير من الحواسيب لا يبلغ عن أي منهما.|Aucune température disponible pour le moment. DAKZO lit les capteurs du système, et les cartes NVIDIA pendant une tâche. Beaucoup d’ordinateurs ne donnent ni l’un ni l’autre.
Probably unused: {name}|غير مستخدم على الأرجح: {name}|Probablement inutilisé : {name}
Its name appears nowhere else in this project. Check before removing it.|لا يظهر اسمه في أي مكان آخر في هذا المشروع. تحقق قبل إزالته.|Son nom n’apparaît nulle part ailleurs dans ce projet. Vérifiez avant de le supprimer.
Nothing in this project uses it, but it is exported, so another project might.|لا شيء في هذا المشروع يستخدمه، لكنه مُصدَّر، فقد يستخدمه مشروع آخر.|Rien dans ce projet ne l’utilise, mais il est exporté : un autre projet pourrait s’en servir.
Power profile|وضع الطاقة|Profil d’alimentation
Normal sleep|سكون عادي|Veille normale
Keep working while plugged in|متابعة العمل أثناء الشحن|Continuer à travailler sur secteur
Protect the battery|حماية البطارية|Protéger la batterie
While plugged in, DAKZO keeps this computer from falling asleep as long as a task is running or a schedule is due within 12 hours. The screen may turn off. Closing the lid can still put it to sleep.|أثناء الشحن، يمنع DAKZO هذا الحاسوب من السكون ما دامت مهمة تعمل أو كان جدول مستحقًا خلال 12 ساعة. قد تنطفئ الشاشة. وقد يؤدي إغلاق الغطاء إلى السكون رغم ذلك.|Sur secteur, DAKZO empêche cet ordinateur de se mettre en veille tant qu’une tâche tourne ou qu’une planification est prévue dans les 12 heures. L’écran peut s’éteindre. Fermer le capot peut quand même le mettre en veille.
Schedules, roadmap steps and automatic checks wait until you plug in.|تنتظر الجداول وخطوات خرائط الطريق والفحوص التلقائية حتى تصل الشاحن.|Les planifications, étapes et contrôles automatiques attendent que vous branchiez l’ordinateur.
This computer sleeps as usual. Work that was due meanwhile follows your schedule settings.|يدخل هذا الحاسوب في السكون كالمعتاد. ويتبع العمل المستحق أثناء ذلك إعدادات جداولك.|Cet ordinateur se met en veille comme d’habitude. Le travail prévu entre-temps suit les réglages de vos planifications.
Keeping the computer awake works only on Windows.|إبقاء الحاسوب مستيقظًا يعمل على Windows فقط.|Garder l’ordinateur éveillé ne fonctionne que sous Windows.
DAKZO is keeping this computer awake now.|يُبقي DAKZO هذا الحاسوب مستيقظًا الآن.|DAKZO garde cet ordinateur éveillé en ce moment.
Nothing needs this computer to stay awake right now.|لا شيء يحتاج إلى بقاء هذا الحاسوب مستيقظًا الآن.|Rien n’exige que cet ordinateur reste éveillé pour le moment.
No Windows power setting is changed.|لا يُغيَّر أي إعداد طاقة في Windows.|Aucun réglage d’alimentation de Windows n’est modifié.
Step aside while you use the computer heavily|إفساح المجال عند استخدامك المكثف للحاسوب|S’effacer quand vous utilisez l’ordinateur intensivement
New background work waits while a full-screen app is open or other programs keep the processor busy.|ينتظر عمل الخلفية الجديد أثناء فتح تطبيق بملء الشاشة أو انشغال المعالج ببرامج أخرى.|Le nouveau travail en arrière-plan attend tant qu’une application est en plein écran ou que d’autres programmes occupent le processeur.
Another installed model looks at significant changes, two reviews at critical ones such as sign-in or payments. This takes extra time.|يفحص نموذج مثبت آخر التغييرات المهمة، ومراجعتان للتغييرات الحرجة مثل تسجيل الدخول أو المدفوعات. يستغرق ذلك وقتًا إضافيًا.|Un autre modèle installé examine les changements importants, avec deux relectures pour les changements critiques comme la connexion ou les paiements. Cela prend plus de temps.
Protected rules|القواعد المحمية|Règles protégées
For files where a mistake is costly, such as prices or taxes. DAKZO can then change them only on an isolated copy, with passing tests and a check by another local model.|للملفات التي يكلّف الخطأ فيها كثيرًا، مثل الأسعار أو الضرائب. لا يستطيع DAKZO عندئذ تغييرها إلا على نسخة معزولة، مع نجاح الاختبارات وفحص من نموذج محلي آخر.|Pour les fichiers où une erreur coûte cher, comme les prix ou les taxes. DAKZO ne peut alors les modifier que sur une copie isolée, avec des tests réussis et un contrôle par un autre modèle local.
Remove rule|إزالة القاعدة|Retirer la règle
Remove this rule?|إزالة هذه القاعدة؟|Retirer cette règle ?
DAKZO can then change these files after your normal approval.|يستطيع DAKZO عندئذ تغيير هذه الملفات بعد موافقتك المعتادة.|DAKZO pourra alors modifier ces fichiers après votre approbation habituelle.
File or folder|ملف أو مجلد|Fichier ou dossier
What must stay true|ما يجب أن يبقى صحيحًا|Ce qui doit rester vrai
A discount never makes the total negative|لا يجعل الخصم المجموع سالبًا أبدًا|Une remise ne rend jamais le total négatif
Add rule|إضافة قاعدة|Ajouter la règle
Hand over to another AI|تسليم إلى ذكاء اصطناعي آخر|Transmettre à une autre IA
Read this text, then copy it into the other AI. DAKZO sends nothing itself. Passwords and keys it recognises are masked, but check for anything else private.|اقرأ هذا النص ثم انسخه إلى الذكاء الاصطناعي الآخر. لا يرسل DAKZO شيئًا بنفسه. تُخفى كلمات المرور والمفاتيح التي يتعرف عليها، لكن تحقق من عدم وجود أي شيء خاص آخر.|Lisez ce texte, puis copiez-le dans l’autre IA. DAKZO n’envoie rien lui-même. Les mots de passe et clés reconnus sont masqués, mais vérifiez qu’il ne reste rien d’autre de privé.
Handover text|نص التسليم|Texte de transmission
Answer from the other AI|إجابة الذكاء الاصطناعي الآخر|Réponse de l’autre IA
Paste its whole answer. DAKZO compares the commit and files it names with your project.|الصق إجابته كاملة. يقارن DAKZO الإيداع والملفات التي يذكرها بمشروعك.|Collez sa réponse entière. DAKZO compare le commit et les fichiers cités avec votre projet.
Compare with the project|المقارنة بالمشروع|Comparer au projet
Compare it first|قارنها أولًا|Comparez-la d’abord
Continue here with this answer|المتابعة هنا بهذه الإجابة|Continuer ici avec cette réponse
Another AI worked on this. Check its claims against the files, then continue:|عمل ذكاء اصطناعي آخر على هذا. تحقق من أقواله بمقارنتها بالملفات ثم تابع:|Une autre IA y a travaillé. Vérifiez ses affirmations dans les fichiers, puis continuez :
What it names matches your project. This does not prove that the work is right.|ما يذكره يطابق مشروعك. هذا لا يثبت أن العمل صحيح.|Ce qu’elle cite correspond à votre projet. Cela ne prouve pas que le travail est juste.
Not everything matches your project.|ليس كل شيء مطابقًا لمشروعك.|Tout ne correspond pas à votre projet.
The project is at the commit it names.|المشروع عند الإيداع الذي يذكره.|Le projet est au commit cité.
The project has newer commits than the one it names.|يحتوي المشروع على إيداعات أحدث من الذي يذكره.|Le projet a des commits plus récents que celui cité.
Its commit exists here, but on another branch.|الإيداع موجود هنا لكن على فرع آخر.|Son commit existe ici, mais sur une autre branche.
Its commit is not on this computer. Get the latest changes first.|الإيداع غير موجود على هذا الحاسوب. اجلب أحدث التغييرات أولًا.|Son commit n’est pas sur cet ordinateur. Récupérez d’abord les derniers changements.
It names no commit.|لا يذكر أي إيداع.|Elle ne cite aucun commit.
Matches|مطابق|Identique
Different here|مختلف هنا|Différent ici
Not here|غير موجود هنا|Absent ici
Could not be checked|تعذر التحقق منه|N’a pas pu être vérifié
Learning from your corrections|التعلم من تصحيحاتك|Apprendre de vos corrections
When you repeat a request in another mode, DAKZO notes it. Once a day it compares possible improvements with the present version, on this computer. Approvals and safety rules are never part of this.|عندما تعيد طلبًا بوضع آخر يلاحظ DAKZO ذلك. ومرة في اليوم يقارن التحسينات الممكنة بالنسخة الحالية على هذا الحاسوب. لا تدخل الموافقات وقواعد الأمان في ذلك أبدًا.|Quand vous refaites une demande dans un autre mode, DAKZO le note. Une fois par jour, il compare sur cet ordinateur les améliorations possibles à la version actuelle. Les approbations et les règles de sécurité n’en font jamais partie.
Mode chosen as you wanted|اختيار الوضع كما أردت|Mode choisi comme vous le vouliez
{n} of {all} of your requests|{n} من {all} من طلباتك|{n} de vos {all} demandes
No requests to measure yet|لا طلبات لقياسها بعد|Pas encore de demandes à mesurer
Fixed examples|أمثلة ثابتة|Exemples fixes
{n} of {all}|{n} من {all}|{n} sur {all}
Search found the edited file|عثر البحث على الملف المعدّل|La recherche a trouvé le fichier modifié
No edits to measure yet|لا تعديلات لقياسها بعد|Pas encore de modifications à mesurer
Last compared|آخر مقارنة|Dernière comparaison
Suggestion|اقتراح|Suggestion
Use {mode} mode for requests that begin with “{word}”?|هل تريد استخدام وضع {mode} للطلبات التي تبدأ بـ “{word}”؟|Utiliser le mode {mode} pour les demandes qui commencent par « {word} » ?
Use the other way of searching project files?|هل تريد استخدام الطريقة الأخرى للبحث في ملفات المشروع؟|Utiliser l’autre façon de chercher dans les fichiers du projet ?
Right for {after} instead of {before} of {all} measured requests.|صحيح في {after} بدلًا من {before} من أصل {all} من الطلبات المقاسة.|Juste pour {after} demandes mesurées sur {all}, au lieu de {before}.
Fixed examples: {after} of {all}, before {before}.|الأمثلة الثابتة: {after} من {all}، وكانت {before}.|Exemples fixes : {after} sur {all}, contre {before} avant.
No, thanks|لا، شكرًا|Non merci
Accept|قبول|Accepter
No improvement to suggest right now.|لا يوجد تحسين لاقتراحه الآن.|Aucune amélioration à proposer pour le moment.
Forget “{word}”|نسيان “{word}”|Oublier « {word} »
Compare versions now|مقارنة النسخ الآن|Comparer les versions maintenant
You accepted this mode for such requests|قبلتَ هذا الوضع لمثل هذه الطلبات|Vous avez accepté ce mode pour ce type de demande
DAKZO suggests an improvement|يقترح DAKZO تحسينًا|DAKZO propose une amélioration
Nothing changes until you accept it in Settings.|لا يتغير شيء حتى تقبله في الإعدادات.|Rien ne change tant que vous ne l’acceptez pas dans les réglages.
No result.|لا نتيجة.|Aucun résultat.
Independent reviews still missing: {n}. Install another model for that.|مراجعات مستقلة ناقصة: {n}. ثبّت نموذجًا آخر لذلك.|Relectures indépendantes manquantes : {n}. Installez un autre modèle pour cela.
No problems found|لم يُعثر على مشكلات|Aucun problème trouvé
No second review was made.|لم تُجرَ مراجعة ثانية.|Aucune seconde relecture n’a été faite.
Only automatic checks were made. Review by another model is turned off in Settings.|أُجريت فحوص تلقائية فقط. المراجعة بنموذج آخر متوقفة في الإعدادات.|Seuls des contrôles automatiques ont été faits. La relecture par un autre modèle est désactivée dans les réglages.
Only the first part of the change was reviewed.|رُوجع الجزء الأول فقط من التغيير.|Seule la première partie du changement a été relue.
Reported problems. Check each one, reviewers can be wrong:|أبلغ عن مشكلات. تحقق من كل واحدة، فقد يخطئ المراجعون:|Problèmes signalés. Vérifiez chacun, un relecteur peut se tromper :
Second look|نظرة ثانية|Second regard
Second review before larger commits|مراجعة ثانية قبل الإيداعات الأكبر|Seconde relecture avant les commits importants
Small change: automatic checks found nothing.|تغيير صغير: لم تجد الفحوص التلقائية شيئًا.|Petit changement : les contrôles automatiques n’ont rien trouvé.
The reviewers disagree. Decide after looking at the change yourself.|المراجعون مختلفون. قرر بعد أن تنظر في التغيير بنفسك.|Les relecteurs ne sont pas d’accord. Décidez après avoir regardé le changement vous-même.
the same model in a fresh conversation, so not independent|النموذج نفسه في محادثة جديدة، لذا فهي غير مستقلة|le même modèle dans une nouvelle conversation, donc pas indépendant
Browser testing|اختبار المتصفح|Test dans le navigateur
In Execute mode, DAKZO can test an app that runs on this computer in {browser}. You approve the steps. The browser starts empty, without your sign-ins, and cannot reach other sites.|في وضع التنفيذ يستطيع DAKZO اختبار تطبيق يعمل على هذا الكمبيوتر في {browser}. أنت توافق على الخطوات. يبدأ المتصفح فارغًا دون تسجيلات دخولك ولا يستطيع الوصول إلى مواقع أخرى.|En mode Exécuter, DAKZO peut tester dans {browser} une application qui tourne sur cet ordinateur. Vous approuvez les étapes. Le navigateur démarre vide, sans vos connexions, et ne peut pas atteindre d’autres sites.
Install Microsoft Edge or Google Chrome to test your apps in a browser.|ثبّت Microsoft Edge أو Google Chrome لاختبار تطبيقاتك في المتصفح.|Installez Microsoft Edge ou Google Chrome pour tester vos applications dans un navigateur.
App lock|قفل التطبيق|Verrouillage
Asks for a passcode when DAKZO starts, and after a pause. It protects this window, not the files on this computer: also lock Windows and use disk encryption.|يطلب رمز مرور عند بدء DAKZO وبعد فترة توقف. يحمي هذه النافذة وليس الملفات على هذا الكمبيوتر: اقفل Windows أيضًا واستخدم تشفير القرص.|Demande un code au démarrage de DAKZO et après une pause. Protège cette fenêtre, pas les fichiers de cet ordinateur : verrouillez aussi Windows et chiffrez le disque.
At least 6 characters.|6 أحرف على الأقل.|Au moins 6 caractères.
Change passcode|تغيير رمز المرور|Changer le code
Current passcode or recovery code|رمز المرور الحالي أو رمز الاسترداد|Code actuel ou code de secours
DAKZO is locked|DAKZO مقفل|DAKZO est verrouillé
I have written it down|لقد دوّنته|Je l’ai noté
It opens DAKZO if you forget the passcode. It is shown only now, and an earlier code no longer works.|يفتح DAKZO إذا نسيت رمز المرور. يظهر الآن فقط، ولم يعد أي رمز سابق صالحًا.|Il ouvre DAKZO si vous oubliez le code. Il n’est affiché que maintenant, et un ancien code ne fonctionne plus.
Keep it outside this computer. DAKZO cannot recover it for you.|احتفظ به خارج هذا الكمبيوتر. لا يستطيع DAKZO استعادته لك.|Gardez-le hors de cet ordinateur. DAKZO ne peut pas le retrouver pour vous.
Lock DAKZO, if a passcode is set|قفل DAKZO إذا كان رمز المرور محددًا|Verrouiller DAKZO, si un code est défini
Lock now|قفل الآن|Verrouiller
Lock when unused for|القفل عند عدم الاستخدام لمدة|Verrouiller après une inactivité de
New passcode|رمز المرور الجديد|Nouveau code
Only at start and by hand|عند البدء ويدويًا فقط|Seulement au démarrage et à la main
Passcode or recovery code|رمز المرور أو رمز الاسترداد|Code ou code de secours
Repeat the new passcode|كرر رمز المرور الجديد|Répétez le nouveau code
Running and scheduled work continues.|يستمر العمل الجاري والمجدول.|Le travail en cours et planifié continue.
Set a passcode|تعيين رمز مرور|Définir un code
The two passcodes are different.|رمزا المرور مختلفان.|Les deux codes sont différents.
Too many wrong tries. Try again in {n} seconds.|محاولات خاطئة كثيرة. حاول مجددًا بعد {n} ثانية.|Trop d’essais erronés. Réessayez dans {n} secondes.
Turn off lock|إيقاف القفل|Désactiver le verrouillage
Unlock|فتح القفل|Déverrouiller
Write down your recovery code|دوّن رمز الاسترداد|Notez votre code de secours
{n} min|{n} دقيقة|{n} min
About {n} repeated lines|نحو {n} سطرًا مكررًا|Environ {n} lignes répétées
A file for secrets is stored in Git|ملف مخصص للأسرار محفوظ في Git|Un fichier de secrets est enregistré dans Git
Allow for this project|السماح لهذا المشروع|Autoriser pour ce projet
Also check online|التحقق عبر الإنترنت أيضًا|Vérifier aussi en ligne
Also in {path}|موجود أيضًا في {path}|Aussi dans {path}
Ask DAKZO about it|اسأل DAKZO عنها|Demander à DAKZO
Back to open problems|العودة إلى المشكلات المفتوحة|Revenir aux problèmes ouverts
Check automatically|التحقق تلقائيًا|Vérifier automatiquement
Check now|تحقق الآن|Vérifier maintenant
Check online?|التحقق عبر الإنترنت؟|Vérifier en ligne ?
Checked {time}, {n} files|تم التحقق {time}، الملفات: {n}|Vérifié le {time}, {n} fichiers
Consider splitting it by responsibility.|فكّر في تقسيمه حسب المسؤولية.|Envisagez de le découper par responsabilité.
Every hour|كل ساعة|Toutes les heures
Failed check on GitHub|فحص فاشل على GitHub|Vérification échouée sur GitHub
For commit {id}|للإيداع {id}|Pour le commit {id}
Ignore|تجاهل|Ignorer
Ignored: {n}|المتجاهلة: {n}|Ignorés : {n}
Known vulnerabilities from osv.dev, and failed builds of public GitHub projects. Free.|الثغرات المعروفة من osv.dev، وعمليات البناء الفاشلة لمشاريع GitHub العامة. مجاني.|Vulnérabilités connues d’osv.dev et builds échoués des projets GitHub publics. Gratuit.
Large file: {n} lines|ملف كبير: {n} سطرًا|Fichier volumineux : {n} lignes
Lock file could not be read|تعذرت قراءة ملف القفل|Fichier de verrouillage illisible
Look into this problem in the project and suggest a fix:|افحص هذه المشكلة في المشروع واقترح إصلاحًا:|Examine ce problème dans le projet et propose une correction :
Looks for leaked secrets, unfinished merges, risky packages and code that is hard to maintain. It reads files only: no AI, and no project code is run.|يبحث عن أسرار مكشوفة وعمليات دمج غير مكتملة وحزم خطرة وشيفرة صعبة الصيانة. يقرأ الملفات فقط: دون ذكاء اصطناعي ودون تشغيل شيفرة المشروع.|Cherche des secrets exposés, des fusions inachevées, des paquets à risque et du code difficile à maintenir. Lecture seule : sans IA et sans exécuter le code du projet.
Many decisions in one file: {n}|قرارات كثيرة في ملف واحد: {n}|Beaucoup de décisions dans un fichier : {n}
Move it out of the code and replace it at the service, because older copies may keep it.|انقله خارج الشيفرة واستبدله لدى الخدمة، لأن النسخ الأقدم قد تحتفظ به.|Sortez-le du code et remplacez-le auprès du service, car d’anciennes copies peuvent le garder.
Names and versions of this project’s public packages are sent to osv.dev, and its GitHub address is looked up on GitHub. Code, file names and private packages are never sent.|تُرسل أسماء وإصدارات الحزم العامة لهذا المشروع إلى osv.dev، ويُبحث عن عنوانه على GitHub. لا تُرسل الشيفرة ولا أسماء الملفات ولا الحزم الخاصة أبدًا.|Les noms et versions des paquets publics de ce projet sont envoyés à osv.dev, et son adresse GitHub est consultée sur GitHub. Le code, les noms de fichiers et les paquets privés ne sont jamais envoyés.
Never|أبدًا|Jamais
No problems found. This does not prove there are none.|لم يُعثر على مشكلات. هذا لا يثبت عدم وجودها.|Aucun problème trouvé. Cela ne prouve pas qu’il n’y en a pas.
Once a day|مرة يوميًا|Une fois par jour
Once a week|مرة أسبوعيًا|Une fois par semaine
Open details|فتح التفاصيل|Ouvrir les détails
Package versions are not fixed|إصدارات الحزم غير مثبتة|Les versions des paquets ne sont pas figées
Package with known vulnerabilities|حزمة بها ثغرات معروفة|Paquet avec des vulnérabilités connues
Packages from outside the public registry: {n}|حزم من خارج السجل العام: {n}|Paquets hors du registre public : {n}
Packages that run code when installed: {n}|حزم تشغّل شيفرة عند التثبيت: {n}|Paquets exécutant du code à l’installation : {n}
Possible password or key in a file|كلمة مرور أو مفتاح محتمل في ملف|Mot de passe ou clé possible dans un fichier
Project check|فحص المشروع|Vérification du projet
Remove it from Git, ignore it, and replace the secrets inside.|أزله من Git وتجاهله واستبدل الأسرار التي بداخله.|Retirez-le de Git, ignorez-le et remplacez les secrets qu’il contient.
Report files longer than|الإبلاغ عن الملفات الأطول من|Signaler les fichiers de plus de
Show again|إظهار مجددًا|Afficher à nouveau
Show all {n}|إظهار الكل: {n}|Tout afficher ({n})
Show fewer|إظهار أقل|Afficher moins
Tells you only about new important problems.|ينبهك فقط إلى المشكلات المهمة الجديدة.|Vous avertit seulement des nouveaux problèmes importants.
The file still contains conflict markers.|ما زال الملف يحتوي على علامات تعارض.|Le fichier contient encore des marqueurs de conflit.
Unfinished merge|دمج غير مكتمل|Fusion inachevée
Without a lock file, every install can bring different versions.|دون ملف قفل قد يجلب كل تثبيت إصدارات مختلفة.|Sans fichier de verrouillage, chaque installation peut apporter d’autres versions.
Worth simplifying where it changes often.|يستحق التبسيط حيث يتغير كثيرًا.|À simplifier là où il change souvent.
{n} lines|{n} سطر|{n} lignes
Add to project|إضافة إلى مشروع|Ajouter au projet
Approved by you|وافقت عليها|Approuvées par vous
Approved memories that contradict each other are not used until you choose.|لا تُستخدم الذكريات المعتمدة المتعارضة حتى تختار.|Les souvenirs approuvés qui se contredisent ne sont pas utilisés tant que vous n’avez pas choisi.
Both are right|كلاهما صحيح|Les deux sont justes
Cancelled|ملغاة|Annulées
Chats imported: {n}|المحادثات المستوردة: {n}|Discussions importées : {n}
Commits|الإيداعات|Commits
Daily summary|الملخص اليومي|Résumé quotidien
Export your data in ChatGPT or Claude, save the file in Downloads, then choose it here. It is read on this computer and is not changed.|صدّر بياناتك من ChatGPT أو Claude، واحفظ الملف في التنزيلات، ثم اختره هنا. يُقرأ على هذا الحاسوب ولا يتغير.|Exportez vos données depuis ChatGPT ou Claude, enregistrez le fichier dans Téléchargements, puis choisissez-le ici. Il est lu sur cet ordinateur et n’est pas modifié.
Files and tests it depends on|الملفات والاختبارات التي تعتمد عليها|Fichiers et tests dont il dépend
Files changed|الملفات المتغيرة|Fichiers modifiés
Files saved|الملفات المحفوظة|Fichiers enregistrés
Import|استيراد|Importer
Import chats|استيراد المحادثات|Importer des discussions
Imported from {source} on {time}|مستوردة من {source} في {time}|Importée de {source} le {time}
May be outdated. Changed since saving: {files}|قد تكون قديمة. تغيّر منذ الحفظ: {files}|Peut-être obsolète. Modifié depuis l’enregistrement : {files}
Messages: {n}|الرسائل: {n}|Messages : {n}
Next day|اليوم التالي|Jour suivant
No ZIP or JSON files in Downloads|لا توجد ملفات ZIP أو JSON في التنزيلات|Aucun fichier ZIP ou JSON dans Téléchargements
No finished tasks on this day|لا مهام منتهية في هذا اليوم|Aucune tâche terminée ce jour-là
Not finished|لم تكتمل|Non terminées
One notification a day with finished work and blockers. Counted from your records, without AI.|إشعار واحد يوميًا بالعمل المنجز والعوائق. يُحسب من سجلاتك دون ذكاء اصطناعي.|Une notification par jour avec le travail terminé et les blocages. Calculée depuis vos données, sans IA.
Optional, one path per line. DAKZO warns you when one of them changes.|اختياري، مسار واحد في كل سطر. ينبهك DAKZO عند تغير أحدها.|Facultatif, un chemin par ligne. DAKZO vous avertit quand l’un d’eux change.
Previous day|اليوم السابق|Jour précédent
Pushes|عمليات الرفع|Envois
Reading the export…|جارٍ قراءة ملف التصدير…|Lecture de l’export…
Rejected by you|رفضتها|Refusées par vous
Replaced|مستبدلة|Remplacés
Roadmaps that need you: {names}|خرائط طريق تحتاج إليك: {names}|Feuilles de route qui vous attendent : {names}
Secrets were hidden|أُخفيت الأسرار|Les secrets ont été masqués
Secrets will be hidden|ستُخفى الأسرار|Les secrets seront masqués
Select all|تحديد الكل|Tout sélectionner
Showing 300 of {n}. Search to find others.|يُعرض 300 من {n}. ابحث للعثور على غيرها.|300 sur {n} affichées. Cherchez pour trouver les autres.
These say the same|هذه تقول الشيء نفسه|Ceux-ci disent la même chose
Only one of them is sent to the AI.|تُرسل واحدة منها فقط إلى الذكاء الاصطناعي.|Un seul d’entre eux est envoyé à l’IA.
Keep this one|الاحتفاظ بهذه|Garder celui-ci
Keep both|الاحتفاظ بالاثنتين|Garder les deux
Summarise chats by itself|تلخيص المحادثات تلقائيًا|Résumer les discussions automatiquement
A local model writes a short summary of longer chats half an hour after their last message, while nothing else runs. History shows and searches it.|يكتب نموذج محلي ملخصًا قصيرًا للمحادثات الأطول بعد نصف ساعة من آخر رسالة، عندما لا يعمل شيء آخر. يعرضه السجل ويبحث فيه.|Un modèle local écrit un court résumé des longues discussions une demi-heure après leur dernier message, quand rien d’autre ne tourne. L’historique l’affiche et y cherche.
Processor {n}% busy|المعالج مشغول بنسبة {n}%|Processeur occupé à {n} %
{n} free on this disk|{n} متاحة على هذا القرص|{n} libres sur ce disque
Still right|ما زالت صحيحة|Toujours juste
Suggested choice|الاختيار المقترح|Choix suggéré
These may contradict each other|قد تتعارض هذه|Ceux-ci peuvent se contredire
Untitled chat|محادثة بلا عنوان|Discussion sans titre
Use again|استخدامها من جديد|Réutiliser
Use this one|استخدم هذه|Utiliser celui-ci
{n} selected|المحدد: {n}|{n} sélectionnées
AI and models|الذكاء الاصطناعي والنماذج|IA et modèles
AI execution|تنفيذ الذكاء الاصطناعي|Exécution de l’IA
AI model|نموذج الذكاء الاصطناعي|Modèle d’IA
AI usage|استخدام الذكاء الاصطناعي|Utilisation de l’IA
AI work is blocked in this window, but the controller did not confirm the stop. Use Emergency stop again.|عمل الذكاء الاصطناعي محظور في هذه النافذة، لكن وحدة التحكم لم تؤكد الإيقاف. استخدم الإيقاف الطارئ مرة أخرى.|Le travail de l’IA est bloqué dans cette fenêtre, mais le contrôleur n’a pas confirmé l’arrêt. Utilisez à nouveau l’arrêt d’urgence.
AI work is blocked.|عمل الذكاء الاصطناعي محظور.|Le travail de l’IA est bloqué.
Accent colour|لون التمييز|Couleur d’accent
Account|الحساب|Compte
Active tasks|المهام النشطة|Tâches actives
Activity|النشاط|Activité
Add a folder to start. Nothing in it is changed.|أضف مجلدًا للبدء. لن يتغير أي شيء فيه.|Ajoutez un dossier pour commencer. Rien n’y est modifié.
Add a project|إضافة مشروع|Ajouter un projet
Add a project whose Git remote is on GitHub. DAKZO uses the sign-in already saved in Git and never asks for your password.|أضف مشروعًا مستودعه البعيد على GitHub. يستخدم DAKZO تسجيل الدخول المحفوظ في Git ولا يطلب كلمة مرورك أبدًا.|Ajoutez un projet dont le dépôt distant est sur GitHub. DAKZO utilise la connexion déjà enregistrée dans Git et ne demande jamais votre mot de passe.
Add an instruction while DAKZO works…|أضف تعليمات أثناء عمل DAKZO…|Ajoutez une instruction pendant que DAKZO travaille…
Add instruction|إضافة تعليمات|Ajouter une instruction
Add memory|إضافة إلى الذاكرة|Ajouter à la mémoire
Add preferences or facts you do not want to repeat.|أضف تفضيلات أو معلومات لا تريد تكرارها.|Ajoutez des préférences ou des faits que vous ne voulez pas répéter.
Added while working|أضيفت أثناء العمل|Ajouté pendant le travail
Advanced|متقدم|Avancé
All cards are hidden|جميع البطاقات مخفية|Toutes les cartes sont masquées
All chats|كل المحادثات|Toutes les discussions
All projects|كل المشاريع|Tous les projets
Allow all file edits in this task|السماح بجميع تعديلات الملفات في هذه المهمة|Autoriser toutes les modifications de fichiers dans cette tâche
Allowed|مسموح|Autorisée
Answers questions; changes nothing|يجيب عن الأسئلة ولا يغير شيئًا|Répond aux questions ; ne modifie rien
Appearance|المظهر|Apparence
Approval needed|الموافقة مطلوبة|Approbation requise
Approve|موافقة|Approuver
Archive|أرشفة|Archiver
Ask DAKZO to save a document, table or code file.|اطلب من DAKZO حفظ مستند أو جدول أو ملف برمجي.|Demandez à DAKZO d’enregistrer un document, un tableau ou un fichier de code.
Attach files|إرفاق ملفات|Joindre des fichiers
Attaching…|جارٍ الإرفاق…|Ajout en cours…
Automatic model|نموذج تلقائي|Modèle automatique
Automatic picks an installed model for each request.|يختار الوضع التلقائي نموذجًا مثبتًا لكل طلب.|Le mode automatique choisit un modèle installé pour chaque demande.
Back|رجوع|Retour
Behaviour|السلوك|Comportement
Branch|الفرع|Branche
Cancel|إلغاء|Annuler
Cancel all|إلغاء الكل|Tout annuler
Cancel all running tasks?|إلغاء جميع المهام الجارية؟|Annuler toutes les tâches en cours ?
Cancel stops one task. Emergency stop blocks all AI work and stays on, even after a restart.|يوقف الإلغاء مهمة واحدة. أما الإيقاف الطارئ فيحظر كل عمل الذكاء الاصطناعي ويبقى مفعّلًا حتى بعد إعادة التشغيل.|Annuler arrête une tâche. L’arrêt d’urgence bloque tout le travail de l’IA et reste actif, même après un redémarrage.
Cancellation requested for {n} task(s)|طُلب إلغاء {n} من المهام|Annulation demandée pour {n} tâche(s)
Cancelling…|جارٍ الإلغاء…|Annulation…
Change undone|تم التراجع عن التغيير|Modification annulée
Changed files|الملفات المتغيرة|Fichiers modifiés
Chat options|خيارات المحادثة|Options de la discussion
Chat title|عنوان المحادثة|Titre de la discussion
Chats|المحادثات|Discussions
Check again|تحقق مرة أخرى|Vérifier à nouveau
Checking…|جارٍ التحقق…|Vérification…
Checks and environment|الفحوصات والبيئة|Vérifications et environnement
Checks work; changes nothing|يفحص العمل ولا يغير شيئًا|Vérifie le travail ; ne modifie rien
Choose a folder on this computer. DAKZO reads it only when you chat about it, and never changes a file without your approval.|اختر مجلدًا على هذا الحاسوب. يقرأه DAKZO فقط عندما تتحدث عنه، ولا يغير أي ملف دون موافقتك.|Choisissez un dossier sur cet ordinateur. DAKZO ne le lit que lorsque vous en parlez et ne modifie aucun fichier sans votre approbation.
Chooses the mode from your request|يختار الوضع حسب طلبك|Choisit le mode selon votre demande
Close|إغلاق|Fermer
Connect a folder so DAKZO can read, search, review and change its files with you.|اربط مجلدًا ليتمكن DAKZO من قراءة ملفاته والبحث فيها ومراجعتها وتغييرها معك.|Connectez un dossier pour que DAKZO puisse lire, rechercher, réviser et modifier ses fichiers avec vous.
Connect a project|ربط مشروع|Connecter un projet
Connect a project to this chat so DAKZO can change files.|اربط مشروعًا بهذه المحادثة ليتمكن DAKZO من تغيير الملفات.|Connectez un projet à cette discussion pour que DAKZO puisse modifier des fichiers.
Connect your AI|ربط الذكاء الاصطناعي|Connecter votre IA
Connected|متصل|Connecté
Connected applications|التطبيقات المتصلة|Applications connectées
Context size (tokens)|حجم السياق (رموز)|Taille du contexte (jetons)
Continue in a new chat from here|المتابعة من هنا في محادثة جديدة|Continuer d’ici dans une nouvelle discussion
Conversation|المحادثة|Conversation
Copied|تم النسخ|Copié
Copy|نسخ|Copier
Copy code|نسخ الكود|Copier le code
Copy failed|فشل النسخ|Échec de la copie
Created a separate chat from this point|تم إنشاء محادثة منفصلة من هذه النقطة|Discussion distincte créée à partir de ce point
Customise|تخصيص|Personnaliser
DAKZO accepts no connections from other devices. Remote access needs a separate security approval first.|لا يقبل DAKZO أي اتصال من أجهزة أخرى. يحتاج الوصول عن بُعد إلى موافقة أمنية منفصلة أولًا.|DAKZO n’accepte aucune connexion d’autres appareils. L’accès à distance nécessite d’abord une approbation de sécurité distincte.
DAKZO could not open its saved data|تعذر على DAKZO فتح بياناته المحفوظة|DAKZO n’a pas pu ouvrir ses données enregistrées
You can connect Claude, ChatGPT, Grok and DeepSeek with a key of your own, in a project under Cloud AI. They are paid by use. Groq has a free plan and can be connected there too. Gemini is not available.|يمكنك وصل Claude وChatGPT وGrok وDeepSeek بمفتاح خاص بك، في مشروع ضمن ذكاء سحابي. الدفع حسب الاستخدام. لدى Groq خطة مجانية ويمكن وصله هناك أيضًا. Gemini غير متاح.|Vous pouvez relier Claude, ChatGPT, Grok et DeepSeek avec votre propre clé, dans un projet, sous IA en ligne. Ils sont payés à l’usage. Groq propose une offre gratuite et peut y être relié aussi. Gemini n’est pas disponible.
With your own key|بمفتاحك الخاص|Avec votre clé
DAKZO has no online account. Chats, files, memory and settings stay on this computer.|لا يوجد حساب عبر الإنترنت في DAKZO. تبقى المحادثات والملفات والذاكرة والإعدادات على هذا الحاسوب.|DAKZO n’a pas de compte en ligne. Les discussions, fichiers, la mémoire et les réglages restent sur cet ordinateur.
DAKZO picks one for each request.|يختار DAKZO واحدًا لكل طلب.|DAKZO en choisit un pour chaque demande.
Dark|داكن|Sombre
Dashboard|لوحة المعلومات|Tableau de bord
Date and time|التاريخ والوقت|Date et heure
Day|اليوم|Jour
Default mode|الوضع الافتراضي|Mode par défaut
Default model|النموذج الافتراضي|Modèle par défaut
Delete|حذف|Supprimer
Delete chat|حذف المحادثة|Supprimer la discussion
Delete this chat?|حذف هذه المحادثة؟|Supprimer cette discussion ?
Delete this file?|حذف هذا الملف؟|Supprimer ce fichier ?
Delete this schedule?|حذف هذا الجدول؟|Supprimer cette planification ?
Detached|غير مرتبط بفرع|Détachée
Dismiss|تجاهل|Ignorer
Do not store passwords or keys.|لا تحفظ كلمات مرور أو مفاتيح.|N’enregistrez ni mots de passe ni clés.
Documents and code that DAKZO created for you. Each save keeps the earlier versions.|مستندات وأكواد أنشأها DAKZO لك. يحتفظ كل حفظ بالإصدارات السابقة.|Documents et code créés par DAKZO pour vous. Chaque enregistrement conserve les versions précédentes.
Done|تم|Terminé
Double-click to rename|انقر مرتين لإعادة التسمية|Double-cliquez pour renommer
Drop files to attach them|أفلت الملفات لإرفاقها|Déposez les fichiers pour les joindre
Edit|تعديل|Modifier
Edit memory|تعديل الذاكرة|Modifier la mémoire
Edit message|تعديل الرسالة|Modifier le message
Edit schedule|تعديل الجدول|Modifier la planification
Emergency stop|إيقاف طارئ|Arrêt d’urgence
Emergency stop is not confirmed|لم يتم تأكيد الإيقاف الطارئ|L’arrêt d’urgence n’est pas confirmé
Emergency stop is on|الإيقاف الطارئ مفعّل|L’arrêt d’urgence est actif
Enabled|مفعّل|Activé
Engine room|غرفة المحرك|Salle des machines
Error|خطأ|Erreur
Every day at {time}|كل يوم في {time}|Tous les jours à {time}
Every file edit, commit and push waits for your approval and shows the exact change.|ينتظر كل تعديل ملف أو إيداع أو دفع موافقتك ويعرض التغيير بدقة.|Chaque modification, commit et push attend votre approbation et montre le changement exact.
Every {day} at {time}|كل {day} في {time}|Chaque {day} à {time}
Every {n} minutes|كل {n} دقيقة|Toutes les {n} minutes
Example: review uncommitted changes every weekday evening.|مثال: مراجعة التغييرات غير المودعة كل مساء.|Exemple : réviser les modifications non validées chaque soir.
Execution is blocked. You can still read your history.|التنفيذ محظور. ما زال بإمكانك قراءة السجل.|L’exécution est bloquée. Vous pouvez toujours lire votre historique.
Explain a project|شرح مشروع|Expliquer un projet
Files|الملفات|Fichiers
Files & artifacts|الملفات والمخرجات|Fichiers et créations
Files go with your next message, once this answer is finished.|تُرسل الملفات مع رسالتك التالية بعد انتهاء هذه الإجابة.|Les fichiers partent avec votre prochain message, une fois cette réponse terminée.
This chat is being changed. Attach the file again in a moment.|يجري تعديل هذه المحادثة. أرفق الملف مجددًا بعد لحظة.|Cette conversation est en cours de modification. Joignez à nouveau le fichier dans un instant.
Files created|الملفات المنشأة|Fichiers créés
Filter files|تصفية الملفات|Filtrer les fichiers
Finished|انتهى|Fin
Folder path|مسار المجلد|Chemin du dossier
Forget|نسيان|Oublier
Forget this?|نسيان هذا؟|Oublier ceci ?
Free and private: models run on this computer at 127.0.0.1:11434.|مجاني وخاص: تعمل النماذج على هذا الحاسوب عبر 127.0.0.1:11434.|Gratuit et privé : les modèles s’exécutent sur cet ordinateur à l’adresse 127.0.0.1:11434.
Git repository found|تم العثور على مستودع Git|Dépôt Git trouvé
Give me a clear overview of this project: what it does, how it is organised, and where to start.|أعطني نظرة واضحة على هذا المشروع: ماذا يفعل، وكيف هو منظم، ومن أين أبدأ.|Donne-moi un aperçu clair de ce projet : ce qu’il fait, comment il est organisé et par où commencer.
Good answer|إجابة جيدة|Bonne réponse
Help me write a short, clear message about |ساعدني في كتابة رسالة قصيرة وواضحة عن |Aide-moi à écrire un message court et clair sur 
Hide sidebar|إخفاء الشريط الجانبي|Masquer la barre latérale
History|السجل|Historique
In the Ollama app, choose a model that fits your computer and download it.|في تطبيق Ollama، اختر نموذجًا يناسب حاسوبك ونزّله.|Dans l’application Ollama, choisissez un modèle adapté à votre ordinateur et téléchargez-le.
Input|المدخلات|Entrée
Install Git for Windows to use history, commits and branches.|ثبّت Git for Windows لاستخدام السجل والإيداعات والفروع.|Installez Git pour Windows afin d’utiliser l’historique, les commits et les branches.
Open the download page|فتح صفحة التنزيل|Ouvrir la page de téléchargement
Git was not found. Chats work without it, but changes cannot be committed, compared or taken back through Git.|لم يُعثر على Git. تعمل المحادثات بدونه، لكن لا يمكن حفظ التغييرات أو مقارنتها أو التراجع عنها عبر Git.|Git est introuvable. Les discussions marchent sans lui, mais les modifications ne peuvent pas être enregistrées, comparées ou annulées avec Git.
Install Ollama from ollama.com and start it.|ثبّت Ollama من ollama.com وشغّله.|Installez Ollama depuis ollama.com et démarrez-le.
Instruction added. It applies at the next step.|أضيفت التعليمات. ستطبق في الخطوة التالية.|Instruction ajoutée. Elle s’applique à la prochaine étape.
Instructions for every chat|تعليمات لكل محادثة|Instructions pour toutes les discussions
Instructions for this project|تعليمات لهذا المشروع|Instructions pour ce projet
Isolated test sandbox|بيئة اختبار معزولة|Bac à sable de test isolé
It is not known whether the stop was saved. Do not close DAKZO.|من غير المعروف ما إذا كان الإيقاف قد حُفظ. لا تغلق DAKZO.|On ne sait pas si l’arrêt a été enregistré. Ne fermez pas DAKZO.
Its messages, activity and attachments are removed from this computer. Saved files stay in Files.|تُحذف رسائلها ونشاطها ومرفقاتها من هذا الحاسوب. تبقى الملفات المحفوظة في الملفات.|Ses messages, son activité et ses pièces jointes sont supprimés de cet ordinateur. Les fichiers enregistrés restent dans Fichiers.
Jump to the latest message|الانتقال إلى أحدث رسالة|Aller au dernier message
Keep running in the tray when the window closes|الاستمرار في علبة النظام عند إغلاق النافذة|Continuer dans la zone de notification à la fermeture de la fenêtre
Keyboard shortcuts|اختصارات لوحة المفاتيح|Raccourcis clavier
Language|اللغة|Langue
Languages|اللغات|Langages
Larger values remember more of a chat but need more memory and are slower.|القيم الأكبر تتذكر المزيد من المحادثة لكنها تحتاج ذاكرة أكبر وأبطأ.|Des valeurs plus grandes retiennent davantage la discussion, mais demandent plus de mémoire et sont plus lentes.
Last: {time}|الأخير: {time}|Dernière : {time}
Latest commit|آخر إيداع|Dernier commit
Light|فاتح|Clair
Loading…|جارٍ التحميل…|Chargement…
Local AI (Ollama)|ذكاء اصطناعي محلي (Ollama)|IA locale (Ollama)
Main navigation|التنقل الرئيسي|Navigation principale
Makes changes after your approval|ينفذ التغييرات بعد موافقتك|Effectue des modifications après votre approbation
Manage AI models|إدارة نماذج الذكاء الاصطناعي|Gérer les modèles d’IA
Memory|الذاكرة|Mémoire
Message|الرسالة|Message
Message DAKZO|راسل DAKZO|Écrire à DAKZO
Minutes between runs|الدقائق بين مرات التشغيل|Minutes entre les exécutions
Mode|الوضع|Mode
More tasks share the same processor and memory.|تتشارك المهام الإضافية المعالج والذاكرة نفسيهما.|Plusieurs tâches partagent le même processeur et la même mémoire.
Move {name} down|نقل {name} إلى الأسفل|Descendre {name}
Move {name} up|نقل {name} إلى الأعلى|Monter {name}
Name|الاسم|Nom
New chat|محادثة جديدة|Nouvelle discussion
New chat in this project|محادثة جديدة في هذا المشروع|Nouvelle discussion dans ce projet
New schedule|جدول جديد|Nouvelle planification
Next|التالي|Suivant
Next scheduled|المجدول التالي|Prochaines planifications
Next version|الإصدار التالي|Version suivante
Next: {time}|التالي: {time}|Prochaine : {time}
No approvals are waiting|لا توجد موافقات معلقة|Aucune approbation en attente
No chats in this project yet|لا توجد محادثات في هذا المشروع بعد|Aucune discussion dans ce projet pour l’instant
No chats match your search|لا توجد محادثات تطابق بحثك|Aucune discussion ne correspond à votre recherche
No chats yet|لا توجد محادثات بعد|Aucune discussion pour l’instant
No cost: runs on this computer|بلا تكلفة: يعمل على هذا الحاسوب|Gratuit : s’exécute sur cet ordinateur
No files yet|لا توجد ملفات بعد|Aucun fichier pour l’instant
No models|لا توجد نماذج|Aucun modèle
No notifications|لا توجد إشعارات|Aucune notification
No project|بلا مشروع|Aucun projet
No projects yet|لا توجد مشاريع بعد|Aucun projet pour l’instant
No remote|لا يوجد مستودع بعيد|Aucun dépôt distant
No scheduled tasks|لا توجد مهام مجدولة|Aucune tâche planifiée
No subfolders here|لا توجد مجلدات فرعية هنا|Aucun sous-dossier ici
No usage recorded yet|لم يُسجل أي استخدام بعد|Aucune utilisation enregistrée
No voice for this language is installed on this computer. Add one in Windows Settings › Time & language › Speech.|لا يوجد صوت مثبت لهذه اللغة على هذا الحاسوب. أضف صوتًا من إعدادات Windows › الوقت واللغة › الكلام.|Aucune voix pour cette langue n’est installée sur cet ordinateur. Ajoutez-en une dans Paramètres Windows › Heure et langue › Voix.
None detected|لم يُكتشف شيء|Aucun détecté
Not available|غير متاح|Non disponible
Not connected|غير متصل|Non connecté
Not done|لم يتم|Non terminé
Not found|غير موجود|Introuvable
Not reachable|تعذر الوصول|Injoignable
Not started|لم يبدأ|Non démarrée
Nothing found|لم يُعثر على شيء|Aucun résultat
Nothing is running|لا يوجد شيء قيد التشغيل|Rien n’est en cours
Nothing remembered yet|لا يوجد شيء في الذاكرة بعد|Rien en mémoire pour l’instant
Nothing was deleted. Close other DAKZO windows, then try again.|لم يُحذف أي شيء. أغلق نوافذ DAKZO الأخرى ثم حاول مرة أخرى.|Rien n’a été supprimé. Fermez les autres fenêtres DAKZO, puis réessayez.
Notifications|الإشعارات|Notifications
Off|متوقف|Désactivée
Only approved memories are used in chats. They stay on this computer.|تُستخدم الذكريات الموافق عليها فقط في المحادثات، وتبقى على هذا الحاسوب.|Seuls les souvenirs approuvés sont utilisés dans les discussions. Ils restent sur cet ordinateur.
Only running work can be paused|يمكن إيقاف العمل الجاري فقط مؤقتًا|Seul un travail en cours peut être mis en pause
Only the first files are listed. Use the filter or ask DAKZO to search.|تُعرض الملفات الأولى فقط. استخدم التصفية أو اطلب من DAKZO البحث.|Seuls les premiers fichiers sont affichés. Utilisez le filtre ou demandez à DAKZO de chercher.
Open|فتح|Ouvrir
Open DAKZO on|افتح DAKZO على|Ouvrir DAKZO sur
Open Engine room|فتح غرفة المحرك|Ouvrir la salle des machines
Open link|فتح الرابط|Ouvrir le lien
Open results|فتح النتائج|Ouvrir les résultats
Open the chat|فتح المحادثة|Ouvrir la discussion
Open this link in your browser?|هل تريد فتح هذا الرابط في المتصفح؟|Ouvrir ce lien dans votre navigateur ?
Options|الخيارات|Options
Parent folder|المجلد الأصل|Dossier parent
Pause|إيقاف مؤقت|Pause
Pauses after the current step|يتوقف مؤقتًا بعد الخطوة الحالية|Met en pause après l’étape en cours
Pin|تثبيت|Épingler
Pinned|المثبتة|Épinglées
Plan a change|التخطيط لتغيير|Planifier un changement
Plan the next improvement for this project. List the steps, the files involved and how to check the result.|خطط للتحسين التالي لهذا المشروع. اذكر الخطوات والملفات المعنية وكيفية التحقق من النتيجة.|Planifie la prochaine amélioration de ce projet. Liste les étapes, les fichiers concernés et comment vérifier le résultat.
Poor answer|إجابة ضعيفة|Mauvaise réponse
Previous version|الإصدار السابق|Version précédente
Project|المشروع|Projet
Project name (optional)|اسم المشروع (اختياري)|Nom du projet (facultatif)
Project settings|إعدادات المشروع|Réglages du projet
Projects|المشاريع|Projets
Pushes use the sign-in already saved in Git on this computer, and each push needs your approval.|يستخدم الدفع تسجيل الدخول المحفوظ في Git على هذا الحاسوب، ويحتاج كل دفع إلى موافقتك.|Les pushs utilisent la connexion déjà enregistrée dans Git sur cet ordinateur, et chacun nécessite votre approbation.
Read aloud|قراءة بصوت عالٍ|Lire à voix haute
Read answers aloud when they finish|قراءة الإجابات بصوت عالٍ عند انتهائها|Lire les réponses à voix haute une fois terminées
Ready|جاهز|Prêt
Reason or guidance (optional)|السبب أو التوجيه (اختياري)|Raison ou conseil (facultatif)
Recent|الأخيرة|Récentes
Recent chats|المحادثات الأخيرة|Discussions récentes
Redirect now|إعادة التوجيه الآن|Rediriger maintenant
Redirected|تمت إعادة التوجيه|Redirigé
Regenerate|إعادة الإنشاء|Régénérer
Reading…|جارٍ القراءة…|Lecture…
Similar in meaning|مشابهة في المعنى|Sens proche
Find by meaning|البحث حسب المعنى|Rechercher par le sens
Chats, memories and files of recent projects are read by a small model on this computer. Turning it off deletes what was kept for it.|يقرأ نموذج صغير على هذا الحاسوب المحادثات والذكريات وملفات المشاريع الحديثة. إيقافه يحذف ما حُفظ من أجله.|Un petit modèle sur cet ordinateur lit les conversations, les souvenirs et les fichiers des projets récents. Le désactiver supprime ce qui a été conservé pour cela.
{model} is used. {n} parts are ready.|يُستخدم {model}. {n} من الأجزاء جاهزة.|{model} est utilisé. {n} parties sont prêtes.
No embedding model is installed in Ollama, so only words are searched. A small one such as nomic-embed-text is enough.|لا يوجد نموذج تضمين مثبت في Ollama، لذلك يُبحث عن الكلمات فقط. يكفي نموذج صغير مثل nomic-embed-text.|Aucun modèle d’embedding n’est installé dans Ollama ; seuls les mots sont recherchés. Un petit modèle comme nomic-embed-text suffit.
Continue|متابعة|Continuer
Goes on from the recorded steps instead of starting again|يكمل من الخطوات المسجلة بدل البدء من جديد|Reprend à partir des étapes enregistrées au lieu de recommencer
Reject|رفض|Refuser
Remember|تذكّر|Mémoriser
Remote|المستودع البعيد|Dépôt distant
Remote found|تم العثور على مستودع بعيد|Dépôt distant trouvé
Remove project|إزالة المشروع|Retirer le projet
Remove this project from DAKZO?|إزالة هذا المشروع من DAKZO؟|Retirer ce projet de DAKZO ?
Remove {name}|إزالة {name}|Retirer {name}
Rename|إعادة تسمية|Renommer
Repeat|التكرار|Répétition
Restore from archive|استعادة من الأرشيف|Restaurer depuis les archives
Result|النتيجة|Résultat
Resume|استئناف|Reprendre
Return here and select Check again.|عد إلى هنا واختر تحقق مرة أخرى.|Revenez ici et sélectionnez Vérifier à nouveau.
Review my changes|مراجعة تغييراتي|Réviser mes modifications
Review my uncommitted changes. Point out bugs, risks and missing tests.|راجع تغييراتي غير المودعة. أشر إلى الأخطاء والمخاطر والاختبارات الناقصة.|Révise mes modifications non validées. Signale les bugs, les risques et les tests manquants.
Review the exact change|مراجعة التغيير بدقة|Examiner le changement exact
Run late if DAKZO was closed|التشغيل متأخرًا إذا كان DAKZO مغلقًا|Exécuter en retard si DAKZO était fermé
Runs on this computer with your own AI models. Check important answers.|يعمل على هذا الحاسوب بنماذجك الخاصة. تحقق من الإجابات المهمة.|S’exécute sur cet ordinateur avec vos propres modèles d’IA. Vérifiez les réponses importantes.
Runs your project’s tests in a container without network access.|يشغّل اختبارات مشروعك في حاوية دون اتصال بالشبكة.|Exécute les tests de votre projet dans un conteneur sans accès réseau.
Same as Windows|مثل Windows|Comme Windows
Save|حفظ|Enregistrer
Save chat as Markdown|حفظ المحادثة بصيغة Markdown|Enregistrer la discussion en Markdown
Save to Downloads|حفظ في التنزيلات|Enregistrer dans Téléchargements
Saved|تم الحفظ|Enregistré
Saved to {path}|حُفظ في {path}|Enregistré dans {path}
Scheduled tasks|المهام المجدولة|Tâches planifiées
Scheduled tasks run while DAKZO is open or in the tray. They can read and report, but never change files.|تعمل المهام المجدولة أثناء فتح DAKZO أو وجوده في علبة النظام. يمكنها القراءة وإعداد التقارير، لكنها لا تغير الملفات أبدًا.|Les tâches planifiées s’exécutent lorsque DAKZO est ouvert ou dans la zone de notification. Elles peuvent lire et rendre compte, mais ne modifient jamais de fichiers.
Search|بحث|Rechercher
Search and commands|البحث والأوامر|Recherche et commandes
Search chats|البحث في المحادثات|Rechercher dans les discussions
Search chats or type a command|ابحث في المحادثات أو اكتب أمرًا|Recherchez une discussion ou tapez une commande
Search titles and message text. Archived chats appear in search results.|ابحث في العناوين ونص الرسائل. تظهر المحادثات المؤرشفة في نتائج البحث.|Recherchez dans les titres et les messages. Les discussions archivées apparaissent dans les résultats.
Select Customise to show some.|اختر تخصيص لإظهار بعضها.|Sélectionnez Personnaliser pour en afficher.
Send|إرسال|Envoyer
Sent with every chat in this project.|تُرسل مع كل محادثة في هذا المشروع.|Envoyées avec chaque discussion de ce projet.
Settings|الإعدادات|Réglages
Show Engine room in the sidebar|إظهار غرفة المحرك في الشريط الجانبي|Afficher la salle des machines dans la barre latérale
Show pop-up messages for finished tasks and approvals|إظهار رسائل منبثقة للمهام المنتهية والموافقات|Afficher des messages pour les tâches terminées et les approbations
Show sidebar|إظهار الشريط الجانبي|Afficher la barre latérale
Show the introduction again|عرض المقدمة مرة أخرى|Revoir l’introduction
Skip to content|التخطي إلى المحتوى|Aller au contenu
Start chatting|ابدأ المحادثة|Commencer à discuter
Started|بدأ|Début
Stop reading|إيقاف القراءة|Arrêter la lecture
Stopping…|جارٍ الإيقاف…|Arrêt…
Stops all AI work now and keeps it blocked, even after a restart. To stop one task, use Cancel in its chat.|يوقف كل عمل الذكاء الاصطناعي الآن ويبقيه محظورًا حتى بعد إعادة التشغيل. لإيقاف مهمة واحدة، استخدم إلغاء في محادثتها.|Arrête tout le travail de l’IA maintenant et le garde bloqué, même après un redémarrage. Pour arrêter une seule tâche, utilisez Annuler dans sa discussion.
Stops the current answer and continues with this instruction (Ctrl+Enter)|يوقف الإجابة الحالية ويتابع بهذه التعليمات (Ctrl+Enter)|Arrête la réponse en cours et continue avec cette instruction (Ctrl+Entrée)
Suggested by DAKZO|اقترحها DAKZO|Suggérés par DAKZO
System|النظام|Système
THE STOP WAS NOT SAVED. Do not close DAKZO.|لم يُحفظ الإيقاف. لا تغلق DAKZO.|L’ARRÊT N’A PAS ÉTÉ ENREGISTRÉ. Ne fermez pas DAKZO.
Tasks and schedules continue. Quit from the tray icon.|تستمر المهام والجداول. قم بالإنهاء من أيقونة علبة النظام.|Les tâches et planifications continuent. Quittez depuis l’icône de la zone de notification.
Automatic, by what this computer has left|تلقائي، حسب الموارد المتاحة في هذا الحاسوب|Automatique, selon les ressources disponibles
This task is already running|هذه المهمة قيد التشغيل بالفعل|Cette tâche est déjà en cours
Another chat is working on the same request. You find it under Active tasks.|تعمل محادثة أخرى على الطلب نفسه. تجدها ضمن المهام النشطة.|Une autre discussion travaille sur la même demande. Vous la trouvez sous Tâches actives.
Start it again|تشغيلها مرة أخرى|La relancer
Tasks that can run at the same time|المهام التي يمكن تشغيلها في الوقت نفسه|Tâches pouvant s’exécuter en même temps
Tasks you start in a chat appear here.|تظهر هنا المهام التي تبدأها في محادثة.|Les tâches lancées dans une discussion apparaissent ici.
Text|نص|Texte
The activity rail shows only operations that really happened.|يعرض مسار النشاط العمليات التي حدثت فعلًا فقط.|Le fil d’activité ne montre que les opérations réellement effectuées.
The controller confirmed the stop. All AI work is blocked.|أكدت وحدة التحكم الإيقاف. كل عمل الذكاء الاصطناعي محظور.|Le contrôleur a confirmé l’arrêt. Tout le travail de l’IA est bloqué.
The controller acknowledged the stop. This does not prove that workers have exited.|أقرت وحدة التحكم بطلب الإيقاف. لا يثبت ذلك انتهاء عمليات العاملين.|Le contrôleur a accusé réception de l’arrêt. Cela ne prouve pas que les processus de travail sont terminés.
The stop receipt reports saved storage. Restart behavior has not been verified by this receipt.|يشير إيصال الإيقاف إلى حفظ حالته. لا يثبت هذا الإيصال سلوك التطبيق بعد إعادة التشغيل.|Le reçu d’arrêt indique un enregistrement. Ce reçu ne vérifie pas le comportement après redémarrage.
Development cancellation was acknowledged.|تم الإقرار بطلب إلغاء التطوير.|L’annulation du développement a été prise en compte.
Development cancellation is unconfirmed. Use Emergency stop again.|لم يتم تأكيد إلغاء التطوير. استخدم الإيقاف الطارئ مرة أخرى.|L’annulation du développement n’est pas confirmée. Utilisez à nouveau l’arrêt d’urgence.
The folder and its files are not touched. Chats are kept. You can add the folder again later.|لا يُمس المجلد وملفاته. تُحفظ المحادثات. يمكنك إضافة المجلد مرة أخرى لاحقًا.|Le dossier et ses fichiers ne sont pas touchés. Les discussions sont conservées. Vous pourrez rajouter le dossier plus tard.
The original control panel: isolated development, supervisor, recovery and diagnostics.|لوحة التحكم الأصلية: التطوير المعزول والمشرف والاستعادة والتشخيص.|Le panneau de contrôle d’origine : développement isolé, superviseur, récupération et diagnostics.
The stop is saved and stays on after a restart.|تم حفظ الإيقاف ويبقى مفعّلًا بعد إعادة التشغيل.|L’arrêt est enregistré et reste actif après un redémarrage.
Their activity and partial answers are kept.|يُحتفظ بنشاطها وإجاباتها الجزئية.|Leur activité et leurs réponses partielles sont conservées.
Theme|السمة|Thème
This folder is not a Git repository|هذا المجلد ليس مستودع Git|Ce dossier n’est pas un dépôt Git
This format cannot be previewed|لا يمكن معاينة هذا التنسيق|Ce format ne peut pas être prévisualisé
This screen stopped working. Your data is safe.|توقفت هذه الشاشة عن العمل. بياناتك آمنة.|Cet écran a cessé de fonctionner. Vos données sont intactes.
Time|الوقت|Heure
Tool|الأداة|Outil
Try again|حاول مرة أخرى|Réessayer
Turning AI work back on needs the protected recovery process. DAKZO never does this by itself.|تحتاج إعادة تشغيل عمل الذكاء الاصطناعي إلى عملية الاستعادة المحمية. لا يفعل DAKZO ذلك بنفسه أبدًا.|Réactiver le travail de l’IA nécessite la procédure de récupération protégée. DAKZO ne le fait jamais de lui-même.
Type|النوع|Type
Uncommitted files|ملفات غير مودعة|Fichiers non validés
Undo this change|التراجع عن هذا التغيير|Annuler cette modification
Unpin|إلغاء التثبيت|Désépingler
Use in|الاستخدام في|Utiliser dans
Use this folder|استخدام هذا المجلد|Utiliser ce dossier
Use your system dictation. DAKZO does not record audio.|استخدم الإملاء في نظامك. لا يسجل DAKZO الصوت.|Utilisez la dictée de votre système. DAKZO n’enregistre pas le son.
Uses only voices installed on this computer.|يستخدم فقط الأصوات المثبتة على هذا الحاسوب.|Utilise uniquement les voix installées sur cet ordinateur.
Version|الإصدار|Version
Voice input|الإدخال الصوتي|Saisie vocale
Wait for the current task or cancel it|انتظر المهمة الحالية أو ألغها|Attendez la tâche en cours ou annulez-la
Waiting for you|بانتظارك|En attente de votre part
Welcome to DAKZO|مرحبًا بك في DAKZO|Bienvenue dans DAKZO
What DAKZO can reach right now. Each status is checked when you open this page.|ما يمكن لـ DAKZO الوصول إليه الآن. يتم التحقق من كل حالة عند فتح هذه الصفحة.|Ce que DAKZO peut atteindre maintenant. Chaque état est vérifié à l’ouverture de cette page.
What should DAKZO do?|ماذا يجب أن يفعل DAKZO؟|Que doit faire DAKZO ?
What should DAKZO remember?|ماذا يجب أن يتذكر DAKZO؟|Que doit retenir DAKZO ?
What should we work on?|على ماذا سنعمل؟|Sur quoi travaillons-nous ?
No word yet. The model is being loaded or is reading. Without a suitable graphics card this can take minutes, above all for the first answer. A smaller model is faster.|لا كلمة بعد. النموذج قيد التحميل أو القراءة. دون بطاقة رسوميات مناسبة قد يستغرق ذلك دقائق، خصوصًا للإجابة الأولى. النموذج الأصغر أسرع.|Pas encore de réponse. Le modèle se charge ou lit. Sans carte graphique adaptée, cela peut prendre des minutes, surtout pour la première réponse. Un modèle plus petit est plus rapide.
Work continues while you use other chats. Closing DAKZO completely interrupts it.|يستمر العمل أثناء استخدامك محادثات أخرى. إغلاق DAKZO بالكامل يقاطعه.|Le travail continue pendant que vous utilisez d’autres discussions. Fermer complètement DAKZO l’interrompt.
Wrap|التفاف|Retour à la ligne
Write something|كتابة شيء|Écrire quelque chose
Writes a plan; changes nothing|يكتب خطة ولا يغير شيئًا|Rédige un plan ; ne modifie rien
You|أنت|Vous
You can attach up to 10 files to a message.|يمكنك إرفاق ما يصل إلى 10 ملفات بالرسالة.|Vous pouvez joindre jusqu’à 10 fichiers à un message.
You can skip this and add one later.|يمكنك تخطي هذا وإضافة مشروع لاحقًا.|Vous pouvez passer cette étape et en ajouter un plus tard.
You stay in control|أنت المتحكم دائمًا|Vous gardez le contrôle
Your earlier version and its answer are kept.|يُحتفظ بنسختك السابقة وإجابتها.|Votre version précédente et sa réponse sont conservées.
Your private AI workspace. Chat, plan, review and change projects on this computer.|مساحة عمل خاصة بالذكاء الاصطناعي. تحدث وخطط وراجع وغيّر المشاريع على هذا الحاسوب.|Votre espace de travail IA privé. Discutez, planifiez, révisez et modifiez des projets sur cet ordinateur.
iPhone and remote access|iPhone والوصول عن بُعد|iPhone et accès à distance
{a} in / {b} out tokens|{a} رموز داخلة / {b} خارجة|{a} jetons en entrée / {b} en sortie
{name} is attached, but DAKZO cannot read this format. It reads text, images, PDF, Word, Excel, PowerPoint and ZIP files.|تم إرفاق {name}، لكن لا يمكن لـ DAKZO قراءة هذا التنسيق. يقرأ النصوص والصور وملفات PDF وWord وExcel وPowerPoint وZIP.|{name} est joint, mais DAKZO ne peut pas lire ce format. Il lit les textes, images, PDF, Word, Excel, PowerPoint et ZIP.
Roadmaps|خرائط الطريق|Feuilles de route
New roadmap|خارطة طريق جديدة|Nouvelle feuille de route
Edit roadmap|تعديل خارطة الطريق|Modifier la feuille de route
No roadmaps|لا توجد خرائط طريق|Aucune feuille de route
Step {n}|الخطوة {n}|Étape {n}
Starts after|تبدأ بعد|Commence après
after step {list}|بعد الخطوة {list}|après l’étape {list}
Summarise|تلخيص|Résumer
Summarise again|التلخيص مجددًا|Résumer à nouveau
Summary|الملخص|Résumé
Writing a summary…|جارٍ كتابة ملخص…|Rédaction d’un résumé…
older than the newest messages|أقدم من أحدث الرسائل|plus ancien que les derniers messages
Space for automatic backups|المساحة المخصصة للنسخ التلقائية|Espace pour les sauvegardes automatiques
The oldest automatic ones go first. The two newest and those you made always stay.|تُحذف أقدم النسخ التلقائية أولًا. تبقى أحدث نسختين والنسخ التي أنشأتها دائمًا.|Les plus anciennes sauvegardes automatiques partent d’abord. Les deux plus récentes et les vôtres restent toujours.
No limit|بلا حد|Sans limite
Chats, memory and settings|المحادثات والذاكرة والإعدادات|Discussions, mémoire et réglages
Copies for undo|نسخ للتراجع|Copies pour annuler
Free on this disk|المساحة الحرة على هذا القرص|Libre sur ce disque
Done when|تكتمل عندما|Terminée quand
Optional. Another check reads the result and the files, and the next step waits until it agrees.|اختياري. يقرأ فحص آخر النتيجة والملفات، وتنتظر الخطوة التالية حتى يوافق.|Facultatif. Un autre contrôle lit le résultat et les fichiers, et l’étape suivante attend son accord.
cannot change any more|لم يعد يمكن تغييرها|ne peut plus changer
Checking the result|جارٍ فحص النتيجة|Contrôle du résultat
Open check|فتح الفحص|Ouvrir le contrôle
Priority, deadline and repeats|الأولوية والموعد النهائي والتكرار|Priorité, échéance et répétitions
Repeat a failed step by itself|تكرار الخطوة الفاشلة تلقائيًا|Répéter d’elle-même une étape échouée
The next attempt learns what went wrong, and the last of several uses another local model if there is one. Steps you cancelled or refused are never repeated.|تعرف المحاولة التالية ما الخطأ الذي حدث، وتستخدم الأخيرة من عدة محاولات نموذجًا محليًا آخر إن وُجد. لا تُكرر أبدًا الخطوات التي ألغيتها أو رفضتها.|L’essai suivant sait ce qui a échoué, et le dernier de plusieurs utilise un autre modèle local s’il y en a un. Les étapes que vous avez annulées ou refusées ne sont jamais répétées.
Up to {n} times|حتى {n} مرات|Jusqu’à {n} fois
Attempt {n}|المحاولة {n}|Essai {n}
again at {time}|مرة أخرى في {time}|nouvel essai à {time}
Ways to go on|طرق المتابعة|Façons de continuer
Choose how to go on. The damaged file is kept in every case. Schedules are turned off and roadmaps paused. If you used a passcode and DAKZO opens without asking for it, set it again.|اختر كيفية المتابعة. يُحتفظ بالملف التالف في كل الأحوال. تُوقف الجداول وتُعلّق خرائط الطريق. إن كنت تستخدم رمز مرور وفُتح DAKZO دون طلبه، فعيّنه من جديد.|Choisissez comment continuer. Le fichier endommagé est conservé dans tous les cas. Les planifications sont désactivées et les feuilles de route mises en pause. Si vous utilisiez un code et que DAKZO s’ouvre sans le demander, définissez-le de nouveau.
Save what can still be read|حفظ ما يمكن قراءته|Sauver ce qui est encore lisible
Best first try. Usually brings back everything or nearly everything.|أفضل محاولة أولى. تعيد عادةً كل شيء أو معظمه.|Le meilleur premier essai. Ramène en général tout ou presque tout.
Go back to the backup of {time}|العودة إلى النسخة الاحتياطية بتاريخ {time}|Revenir à la sauvegarde du {time}
{size}. Anything newer is not in it.|{size}. لا تتضمن أي شيء أحدث.|{size}. Rien de plus récent ne s’y trouve.
Start with empty data|البدء ببيانات فارغة|Commencer avec des données vides
Chats, memory and settings start again. Your project folders are not touched.|تبدأ المحادثات والذاكرة والإعدادات من جديد. لا تُمس مجلدات مشاريعك.|Discussions, mémoire et réglages repartent de zéro. Vos dossiers de projet ne sont pas touchés.
Really start empty? Select the button again to confirm.|هل تريد البدء فارغًا حقًا؟ اختر الزر مرة أخرى للتأكيد.|Vraiment commencer à vide ? Sélectionnez de nouveau le bouton pour confirmer.
Go on|متابعة|Continuer ainsi
Everything could be read.|أمكنت قراءة كل شيء.|Tout a pu être lu.
DAKZO opens again. Some data may be missing.|يفتح DAKZO من جديد. قد تكون بعض البيانات مفقودة.|DAKZO s’ouvre de nouveau. Des données peuvent manquer.
Priority|الأولوية|Priorité
Deadline|الموعد النهائي|Échéance
Decides which roadmap gets the next free place. Among equals, projects take turns, and waiting raises the rank.|يحدد أي خارطة طريق تحصل على المكان الشاغر التالي. عند التساوي تتناوب المشاريع، والانتظار يرفع الترتيب.|Détermine quelle feuille de route obtient la prochaine place libre. À égalité, les projets alternent, et l’attente fait monter le rang.
Optional. It moves ahead in the last three days, and again on the last day.|اختياري. تتقدم في الأيام الثلاثة الأخيرة، ثم مرة أخرى في اليوم الأخير.|Facultatif. Elle avance pendant les trois derniers jours, puis encore le dernier jour.
due {time}|الموعد {time}|échéance {time}
Earlier versions|الإصدارات السابقة|Versions précédentes
Using a version opens it in the editor. Nothing changes until you save.|يفتح استخدام إصدار ما في المحرر. لا يتغير شيء حتى تحفظ.|Utiliser une version l’ouvre dans l’éditeur. Rien ne change avant l’enregistrement.
Pause the roadmap to use an earlier version.|أوقف خارطة الطريق مؤقتًا لاستخدام إصدار سابق.|Mettez la feuille de route en pause pour utiliser une version précédente.
Until {time}|حتى {time}|Jusqu’au {time}
Then a task added a step|ثم أضافت مهمة خطوة|Puis une tâche a ajouté une étape
Then you changed it|ثم غيّرتها أنت|Puis vous l’avez modifiée
Use this version|استخدام هذا الإصدار|Utiliser cette version
Use again|استخدام مرة أخرى|Réutiliser
Pause to edit|أوقفها مؤقتًا للتعديل|Mettre en pause pour modifier
Add this step?|إضافة هذه الخطوة؟|Ajouter cette étape ?
This prompt has not been changed yet.|لم تتغير هذه المطالبة بعد.|Cette invite n’a pas encore été modifiée.
Remove step|إزالة الخطوة|Retirer l’étape
Add step|إضافة خطوة|Ajouter une étape
Steps that change files need a project.|تحتاج الخطوات التي تغيّر الملفات إلى مشروع.|Les étapes qui modifient des fichiers nécessitent un projet.
Open chat|فتح المحادثة|Ouvrir la discussion
Split a larger goal into steps. Each step runs as its own chat, in order, and still asks before it changes anything.|قسّم هدفًا أكبر إلى خطوات. تعمل كل خطوة في محادثتها الخاصة وبالترتيب، وتطلب الإذن قبل تغيير أي شيء.|Divisez un objectif en étapes. Chaque étape s’exécute dans sa propre discussion, dans l’ordre, et demande toujours avant de modifier quoi que ce soit.
Create one here, or ask in Plan mode: “Make a roadmap for…”.|أنشئ واحدة هنا، أو اطلب في وضع التخطيط: «أنشئ خارطة طريق لـ…».|Créez-en une ici, ou demandez en mode Planifier : « Fais une feuille de route pour… ».
{done} of {all} steps done|اكتملت {done} من {all} خطوات|{done} étape(s) sur {all} terminée(s)
Steps already running finish; no new step starts.|تكتمل الخطوات الجارية ولا تبدأ خطوة جديدة.|Les étapes en cours se terminent ; aucune nouvelle étape ne démarre.
Start|بدء|Démarrer
Delete this roadmap?|حذف خارطة الطريق هذه؟|Supprimer cette feuille de route ?
Chats from its steps stay in History.|تبقى محادثات خطواتها في السجل.|Les discussions de ses étapes restent dans l’historique.
Saved prompts|المطالبات المحفوظة|Invites enregistrées
New prompt|مطالبة جديدة|Nouvelle invite
Edit prompt|تعديل المطالبة|Modifier l’invite
Insert|إدراج|Insérer
Save text you use often and insert it into any chat.|احفظ النصوص التي تستخدمها كثيرًا وأدرجها في أي محادثة.|Enregistrez les textes que vous utilisez souvent et insérez-les dans n’importe quelle discussion.
Backups|النسخ الاحتياطية|Sauvegardes
Replace your data with this backup?|استبدال بياناتك بهذه النسخة؟|Remplacer vos données par cette sauvegarde ?
Chats, files, memory and settings return to {time}. Your current data is backed up first. Schedules are turned off and roadmaps paused. The emergency stop is not changed.|تعود المحادثات والملفات والذاكرة والإعدادات إلى {time}. تُنسخ بياناتك الحالية احتياطيًا أولًا. تُوقف الجداول وتُعلّق خرائط الطريق. لا يتغير الإيقاف الطارئ.|Les discussions, fichiers, mémoire et réglages reviennent au {time}. Vos données actuelles sont d’abord sauvegardées. Les planifications sont désactivées et les feuilles de route mises en pause. L’arrêt d’urgence ne change pas.
Restore|استعادة|Restaurer
Backup restored|تمت استعادة النسخة|Sauvegarde restaurée
A backup holds your chats, files, memory and settings, not your project folders. Copies for another place can have a password.|تحتوي النسخة على محادثاتك وملفاتك وذاكرتك وإعداداتك، لا على مجلدات مشاريعك. يمكن حماية النسخ المخصصة لمكان آخر بكلمة مرور.|Une sauvegarde contient vos discussions, fichiers, mémoire et réglages, pas vos dossiers de projet. Les copies destinées à un autre endroit peuvent avoir un mot de passe.
Encryption|التشفير|Chiffrement
Encrypts chats, memory, settings, attachments, saved files and the backups kept here. DAKZO still opens by itself under your Windows account. Your project folders, copies in Downloads, the separate browser profile and the data of the Engine room are not included.|يشفّر المحادثات والذاكرة والإعدادات والمرفقات والملفات المحفوظة والنسخ الاحتياطية المحفوظة هنا. يظل DAKZO يفتح تلقائيًا تحت حسابك في Windows. لا يشمل ذلك مجلدات مشاريعك ولا النسخ في مجلد التنزيلات ولا ملف تعريف المتصفح المنفصل ولا بيانات غرفة المحرك.|Chiffre les discussions, la mémoire, les réglages, les pièces jointes, les fichiers enregistrés et les sauvegardes conservées ici. DAKZO s’ouvre toujours tout seul sous votre compte Windows. Vos dossiers de projet, les copies dans Téléchargements, le profil de navigateur séparé et les données de la salle des machines ne sont pas inclus.
Encryption needs Windows.|يتطلب التشفير نظام Windows.|Le chiffrement nécessite Windows.
Encryption is on|التشفير مفعّل|Le chiffrement est activé
{n} files still have to be changed. Everything stays usable meanwhile.|ما زال يجب تحويل {n} من الملفات. يبقى كل شيء قابلًا للاستخدام في هذه الأثناء.|Il reste {n} fichiers à convertir. Tout reste utilisable entre-temps.
All files are changed|حُوّلت كل الملفات|Tous les fichiers sont convertis
Continue now|تابع الآن|Continuer maintenant
Make a new recovery code|إنشاء رمز استرداد جديد|Créer un nouveau code de secours
Turn on encryption|تفعيل التشفير|Activer le chiffrement
Turn off encryption|إيقاف التشفير|Désactiver le chiffrement
Turn off encryption?|إيقاف التشفير؟|Désactiver le chiffrement ?
Everything is saved unencrypted again. Nothing is lost. The recovery code is then no longer needed.|يُحفظ كل شيء دون تشفير من جديد. لا يضيع شيء. ولن تحتاج بعدها إلى رمز الاسترداد.|Tout est de nouveau enregistré sans chiffrement. Rien n’est perdu. Le code de secours n’est alors plus nécessaire.
Your data is encrypted|بياناتك مشفرة|Vos données sont chiffrées
Your data is no longer encrypted|لم تعد بياناتك مشفرة|Vos données ne sont plus chiffrées
The new recovery code is in force|رمز الاسترداد الجديد ساري المفعول|Le nouveau code de secours est en vigueur
Write down the recovery code for your data|دوّن رمز الاسترداد لبياناتك|Notez le code de secours de vos données
You need it if you reinstall Windows, change the computer or lose your Windows account. It is shown only now.|تحتاج إليه إذا أعدت تثبيت Windows أو غيّرت الحاسوب أو فقدت حسابك في Windows. لا يظهر إلا الآن.|Il vous le faut si vous réinstallez Windows, changez d’ordinateur ou perdez votre compte Windows. Il n’est affiché que maintenant.
If you lose both your Windows account and this code, your chats are gone. Nobody can bring them back, not even DAKZO.|إذا فقدت حسابك في Windows وهذا الرمز معًا فستضيع محادثاتك. لا أحد يستطيع إعادتها، ولا حتى DAKZO.|Si vous perdez à la fois votre compte Windows et ce code, vos discussions sont perdues. Personne ne peut les récupérer, pas même DAKZO.
Copies of the data folder you made earlier still open with the earlier code.|نسخ مجلد البيانات التي أنشأتها سابقًا تظل تُفتح بالرمز السابق.|Les copies du dossier de données faites auparavant s’ouvrent toujours avec l’ancien code.
Type the recovery code|اكتب رمز الاسترداد|Saisissez le code de secours
This makes sure that your note is right.|يضمن هذا أن ما دوّنته صحيح.|Cela garantit que votre note est juste.
This makes sure that your note is right. DAKZO then makes a backup, checks it and encrypts your data. This can take a few minutes.|يضمن هذا أن ما دوّنته صحيح. ثم ينشئ DAKZO نسخة احتياطية ويتحقق منها ويشفّر بياناتك. قد يستغرق ذلك بضع دقائق.|Cela garantit que votre note est juste. DAKZO crée ensuite une sauvegarde, la vérifie et chiffre vos données. Cela peut prendre quelques minutes.
Recovery code for your data|رمز الاسترداد لبياناتك|Code de secours de vos données
Show the code again|إظهار الرمز مرة أخرى|Afficher de nouveau le code
Use this code|استخدام هذا الرمز|Utiliser ce code
Encrypt now|شفّر الآن|Chiffrer maintenant
Made before encryption|أُنشئت قبل التشفير|Créée avant le chiffrement
This happens after Windows was reinstalled, on another computer or under another account. Nothing was changed.|يحدث هذا بعد إعادة تثبيت Windows أو على حاسوب آخر أو تحت حساب آخر. لم يتغير شيء.|Cela arrive après une réinstallation de Windows, sur un autre ordinateur ou sous un autre compte. Rien n’a été modifié.
Open my data|فتح بياناتي|Ouvrir mes données
DAKZO opens again under this account.|يفتح DAKZO من جديد تحت هذا الحساب.|DAKZO s’ouvre de nouveau sous ce compte.
I no longer have the code|لم يعد الرمز لدي|Je n’ai plus le code
DAKZO starts with empty data. The encrypted data is moved aside and kept, in case you find the code later.|يبدأ DAKZO ببيانات فارغة. تُنقل البيانات المشفرة جانبًا وتبقى محفوظة تحسبًا لعثورك على الرمز لاحقًا.|DAKZO démarre avec des données vides. Les données chiffrées sont mises de côté et conservées, au cas où vous retrouveriez le code.
DAKZO started with empty data.|بدأ DAKZO ببيانات فارغة.|DAKZO a démarré avec des données vides.
Second place for backups|مكان ثانٍ للنسخ الاحتياطية|Deuxième emplacement des sauvegardes
Choose a folder on another disk, for example a USB drive. Every backup is also copied there, protected by your password. If a cloud program such as OneDrive watches the folder, it uploads the protected copies.|اختر مجلدًا على قرص آخر، مثل محرك USB. تُنسخ كل نسخة احتياطية إليه أيضًا، محمية بكلمة مرورك. إذا كان برنامج سحابي مثل OneDrive يراقب المجلد، فإنه يرفع النسخ المحمية.|Choisissez un dossier sur un autre disque, par exemple une clé USB. Chaque sauvegarde y est aussi copiée, protégée par votre mot de passe. Si un programme cloud comme OneDrive surveille ce dossier, il envoie les copies protégées.
Copies go to {path}.|تذهب النسخ إلى {path}.|Les copies vont dans {path}.
Last copy: {time}|آخر نسخة: {time}|Dernière copie : {time}
Copy now|انسخ الآن|Copier maintenant
Choose another folder|اختيار مجلد آخر|Choisir un autre dossier
Choose a folder|اختيار مجلد|Choisir un dossier
Stop copying|إيقاف النسخ|Arrêter les copies
Stop copying backups there?|إيقاف نسخ النسخ الاحتياطية إلى هناك؟|Ne plus copier les sauvegardes à cet endroit ?
Copies that are there already stay. DAKZO forgets the password.|تبقى النسخ الموجودة هناك. وينسى DAKZO كلمة المرور.|Les copies déjà présentes restent. DAKZO oublie le mot de passe.
The first copy is there and was checked|النسخة الأولى موجودة هناك وتم التحقق منها|La première copie est en place et vérifiée
The newest backup is there|أحدث نسخة احتياطية موجودة هناك|La sauvegarde la plus récente y est
DAKZO makes its own folder inside the one you choose and changes nothing else there.|ينشئ DAKZO مجلدًا خاصًا به داخل المجلد الذي تختاره ولا يغير شيئًا آخر هناك.|DAKZO crée son propre dossier dans celui que vous choisissez et n’y change rien d’autre.
Password for the copies|كلمة مرور النسخ|Mot de passe des copies
You need this password to restore a copy, also on a new computer. Write it down and keep it away from this computer. Here Windows keeps it for your account, so copies are made by themselves.|تحتاج إلى كلمة المرور هذه لاستعادة نسخة، حتى على كمبيوتر جديد. دوّنها واحفظها بعيدًا عن هذا الكمبيوتر. هنا يحفظها Windows لحسابك، لذلك تُنشأ النسخ تلقائيًا.|Ce mot de passe est nécessaire pour restaurer une copie, même sur un nouvel ordinateur. Notez-le et gardez-le loin de cet ordinateur. Ici, Windows le conserve pour votre compte afin que les copies se fassent toutes seules.
At least 10 characters. Without it, nobody can open the copies, not even you.|10 أحرف على الأقل. من دونها لا يستطيع أحد فتح النسخ، ولا حتى أنت.|Au moins 10 caractères. Sans lui, personne ne peut ouvrir les copies, pas même vous.
Start copying|بدء النسخ|Commencer les copies
In the second place|في المكان الثاني|Dans le deuxième emplacement
Details of the rule (optional)|تفاصيل القاعدة (اختياري)|Détails de la règle (facultatif)
What it is about|موضوعها|Son sujet
For example: VAT rate|مثال: نسبة الضريبة|Par exemple : taux de TVA
Its value|قيمتها|Sa valeur
For example: 21 %|مثال: 21 %|Par exemple : 21 %
Two rules about the same thing with different values are reported, whatever their wording.|يُبلَّغ عن قاعدتين حول الموضوع نفسه بقيمتين مختلفتين مهما كانت صياغتهما.|Deux règles sur le même sujet avec des valeurs différentes sont signalées, quelle que soit leur formulation.
Where it comes from|مصدرها|Son origine
For example a contract, a law or a person.|مثل عقد أو قانون أو شخص.|Par exemple un contrat, une loi ou une personne.
Holds from|تسري من|Valable à partir du
Holds until|تسري حتى|Valable jusqu’au
Tests that guard it|الاختبارات التي تحميها|Tests qui la protègent
One path per line. DAKZO warns you when one of them changes.|مسار واحد في كل سطر. ينبهك DAKZO عندما يتغير أحدها.|Un chemin par ligne. DAKZO vous avertit quand l’un d’eux change.
What happened (optional)|ما الذي حدث (اختياري)|Ce qui s’est passé (facultatif)
The problem|المشكلة|Le problème
Its cause|سببها|Sa cause
What did not help|ما لم ينفع|Ce qui n’a pas aidé
One attempt per line.|محاولة واحدة في كل سطر.|Une tentative par ligne.
Not in force yet, so it is not used.|لم تسرِ بعد، لذلك لا تُستخدم.|Pas encore en vigueur, donc pas utilisée.
No longer in force, so it is not used.|لم تعد سارية، لذلك لا تُستخدم.|N’est plus en vigueur, donc pas utilisée.
Recorded by DAKZO while it worked, not taken from an answer:|سجله DAKZO أثناء العمل، وليس مأخوذًا من إجابة:|Enregistré par DAKZO pendant le travail, pas repris d’une réponse :
Your rules for this file|قواعدك لهذا الملف|Vos règles pour ce fichier
Load the AI model when I start typing|حمّل نموذج الذكاء الاصطناعي عندما أبدأ الكتابة|Charger le modèle d’IA dès que je commence à écrire
The first answer comes sooner. Nothing you type is sent for this. Not while the battery is low or another program needs the computer.|تصل الإجابة الأولى أسرع. لا يُرسل شيء مما تكتبه لهذا الغرض. لا يحدث ذلك عندما تكون البطارية منخفضة أو يحتاج برنامج آخر إلى الحاسوب.|La première réponse arrive plus vite. Rien de ce que vous écrivez n’est envoyé pour cela. Pas quand la batterie est faible ou qu’un autre programme a besoin de l’ordinateur.
Start DAKZO again after a crash|تشغيل DAKZO مجددًا بعد تعطله|Relancer DAKZO après un plantage
A small separate process waits beside DAKZO and starts it again if it ends unexpectedly, at most three times in a row. Not after you quit it, and never after an emergency stop.|تنتظر عملية صغيرة منفصلة بجانب DAKZO وتشغله مجددًا إذا انتهى فجأة، ثلاث مرات متتالية على الأكثر. لا يحدث ذلك بعد أن تغلقه بنفسك، ولا أبدًا بعد إيقاف طارئ.|Un petit processus séparé attend à côté de DAKZO et le relance s’il s’arrête de façon inattendue, trois fois de suite au plus. Pas après que vous l’avez quitté, et jamais après un arrêt d’urgence.
DAKZO ended unexpectedly and started again by itself|انتهى DAKZO فجأة وبدأ مجددًا من تلقاء نفسه|DAKZO s’est arrêté de façon inattendue et a redémarré tout seul
Continue interrupted tasks after a restart|متابعة المهام المنقطعة بعد إعادة التشغيل|Reprendre les tâches interrompues après un redémarrage
If DAKZO was closed or crashed during a task, it goes on once by itself from the recorded steps. Changes still wait for your approval. After an emergency stop nothing goes on by itself.|إذا أُغلق DAKZO أو تعطل أثناء مهمة، فإنها تتابع مرة واحدة تلقائيًا من الخطوات المسجلة. تظل التغييرات بانتظار موافقتك. بعد الإيقاف الطارئ لا يتابع شيء تلقائيًا.|Si DAKZO a été fermé ou a planté pendant une tâche, elle reprend une fois d’elle-même à partir des étapes enregistrées. Les modifications attendent toujours votre accord. Après un arrêt d’urgence, rien ne reprend tout seul.
AI models|نماذج الذكاء الاصطناعي|Modèles d’IA
Storage|التخزين|Stockage
Tell me when everything together takes more than|أخبرني عندما يتجاوز المجموع|Me prévenir quand le tout dépasse
Counts DAKZO’s data, AI models and workspaces. Nothing is deleted by itself.|يحسب بيانات DAKZO ونماذج الذكاء الاصطناعي ومساحات العمل. لا يُحذف شيء تلقائيًا.|Compte les données de DAKZO, les modèles d’IA et les espaces de travail. Rien n’est supprimé tout seul.
Remove this AI model?|إزالة نموذج الذكاء الاصطناعي هذا؟|Retirer ce modèle d’IA ?
{model} is deleted from this computer and frees {size}. Other programs that use it lose it too. You can download it again with Ollama.|يُحذف {model} من هذا الحاسوب ويحرر {size}. تفقده أيضًا البرامج الأخرى التي تستخدمه. يمكنك تنزيله مرة أخرى باستخدام Ollama.|{model} est supprimé de cet ordinateur et libère {size}. Les autres programmes qui l’utilisent le perdent aussi. Vous pourrez le retélécharger avec Ollama.
Remove model|إزالة النموذج|Retirer le modèle
Model removed|أُزيل النموذج|Modèle retiré
Together this is {total}, more than your limit of {limit}.|المجموع {total}، وهو أكثر من حدك البالغ {limit}.|Le tout prend {total}, plus que votre limite de {limit}.
Ollama is not running, so AI models are not counted.|Ollama لا يعمل، لذلك لا تُحسب نماذج الذكاء الاصطناعي.|Ollama n’est pas lancé, les modèles d’IA ne sont donc pas comptés.
Last used {time}|آخر استخدام {time}|Dernière utilisation : {time}
Not used in DAKZO yet|لم يُستخدم في DAKZO بعد|Pas encore utilisé dans DAKZO
{n} workspaces are finished and merged and take {size}.|{n} من مساحات العمل منتهية ومدمجة وتشغل {size}.|{n} espaces de travail sont terminés et fusionnés et prennent {size}.
{n} workspaces closed. Their branches stay in Git.|أُغلقت {n} من مساحات العمل. تبقى فروعها في Git.|{n} espaces de travail fermés. Leurs branches restent dans Git.
Close finished workspaces|إغلاق مساحات العمل المنتهية|Fermer les espaces terminés
Moving to another computer|الانتقال إلى حاسوب آخر|Changer d’ordinateur
1. Here, copy a backup to Downloads with a password and save your projects as files. 2. Take the files to the other computer’s Downloads folder and install DAKZO there. 3. There, restore the backup and connect your projects below.|1. هنا، انسخ نسخة احتياطية إلى التنزيلات بكلمة مرور واحفظ مشاريعك كملفات. 2. انقل الملفات إلى مجلد التنزيلات في الحاسوب الآخر وثبّت DAKZO هناك. 3. هناك، استعد النسخة الاحتياطية واربط مشاريعك أدناه.|1. Ici, copiez une sauvegarde dans Téléchargements avec un mot de passe et enregistrez vos projets en fichiers. 2. Placez les fichiers dans le dossier Téléchargements de l’autre ordinateur et installez-y DAKZO. 3. Là-bas, restaurez la sauvegarde et reliez vos projets ci-dessous.
Logins are never copied. Sign in to GitHub and other services again on the new computer.|لا تُنسخ بيانات تسجيل الدخول أبدًا. سجّل الدخول إلى GitHub والخدمات الأخرى من جديد على الحاسوب الجديد.|Les connexions ne sont jamais copiées. Reconnectez-vous à GitHub et aux autres services sur le nouvel ordinateur.
Folders that are not here|مجلدات غير موجودة هنا|Dossiers absents d’ici
Choose its folder|اختيار مجلده|Choisir son dossier
Open its file|فتح ملفه|Ouvrir son fichier
These AI models were used before but are not installed here: {models}|استُخدمت هذه النماذج من قبل لكنها غير مثبتة هنا: {models}|Ces modèles d’IA ont déjà servi mais ne sont pas installés ici : {models}
After a restore, {a} schedules are off and {b} roadmaps are paused. Turn on what you want to go on.|بعد الاستعادة، {a} من الجداول متوقفة و{b} من خرائط الطريق متوقفة مؤقتًا. شغّل ما تريد متابعته.|Après une restauration, {a} planifications sont désactivées et {b} feuilles de route en pause. Réactivez ce qui doit continuer.
Save a project as one file|حفظ مشروع في ملف واحد|Enregistrer un projet dans un seul fichier
Save as a file|حفظ كملف|Enregistrer en fichier
Save {name} as a file|حفظ {name} كملف|Enregistrer {name} en fichier
Open a project file as a new project|فتح ملف مشروع كمشروع جديد|Ouvrir un fichier de projet comme nouveau projet
Open the file of {name}|فتح ملف {name}|Ouvrir le fichier de {name}
Where is {name} now?|أين {name} الآن؟|Où se trouve {name} maintenant ?
Chats, memory and rules of this project stay connected to it.|تبقى محادثات هذا المشروع وذاكرته وقواعده مرتبطة به.|Les discussions, la mémoire et les règles de ce projet y restent liées.
All branches and commits go into one file in Downloads, sealed with a password. Files that Git ignores, Git LFS files and submodules are not in it.|تُجمع كل الفروع والإيداعات في ملف واحد في التنزيلات محمي بكلمة مرور. لا يتضمن الملفات التي يتجاهلها Git ولا ملفات Git LFS ولا الوحدات الفرعية.|Toutes les branches et tous les commits vont dans un fichier de Téléchargements, scellé par mot de passe. Les fichiers ignorés par Git, les fichiers Git LFS et les sous-modules n’y sont pas.
File in Downloads|ملف في التنزيلات|Fichier dans Téléchargements
A new folder is made in|يُنشأ مجلد جديد في|Un nouveau dossier est créé dans
Choose where the project folder is made.|اختر مكان إنشاء مجلد المشروع.|Choisissez où créer le dossier du projet.
Is this the right folder?|هل هذا هو المجلد الصحيح؟|Est-ce le bon dossier ?
None of the files DAKZO changed in {name} are in this folder.|لا يوجد في هذا المجلد أي من الملفات التي غيّرها DAKZO في {name}.|Aucun des fichiers modifiés par DAKZO dans {name} ne se trouve dans ce dossier.
Use it anyway|استخدامه على أي حال|L’utiliser quand même
Project connected|تم ربط المشروع|Projet relié
Some work is not committed|بعض العمل غير مودع|Du travail n’est pas validé
The file holds only what is committed in Git. Changes that are not committed stay on this computer.|لا يحتوي الملف إلا على ما أُودع في Git. تبقى التغييرات غير المودعة على هذا الحاسوب.|Le fichier ne contient que ce qui est validé dans Git. Les modifications non validées restent sur cet ordinateur.
Continue without them|المتابعة بدونها|Continuer sans elles
Update to version {version}?|التحديث إلى الإصدار {version}؟|Passer à la version {version} ?
Go back to version {version}?|الرجوع إلى الإصدار {version}؟|Revenir à la version {version} ?
DAKZO makes a backup, closes, and opens again as the new version. Your data stays.|يُنشئ DAKZO نسخة احتياطية، ثم يُغلق ويُفتح من جديد بالإصدار الجديد. تبقى بياناتك.|DAKZO fait une sauvegarde, se ferme et se rouvre dans la nouvelle version. Vos données restent.
DAKZO makes a backup, closes, and opens again as the older version. If that version cannot read today’s data, it shows its own last copy; the newer data stays in the backup.|يُنشئ DAKZO نسخة احتياطية، ثم يُغلق ويُفتح من جديد بالإصدار الأقدم. إن لم يستطع ذلك الإصدار قراءة بيانات اليوم فسيعرض آخر نسخة خاصة به؛ وتبقى البيانات الأحدث في النسخة الاحتياطية.|DAKZO fait une sauvegarde, se ferme et se rouvre dans l’ancienne version. Si elle ne peut pas lire les données d’aujourd’hui, elle montre sa propre dernière copie ; les données plus récentes restent dans la sauvegarde.
The installer is running. DAKZO closes now.|يعمل المثبّت الآن. سيُغلق DAKZO.|Le programme d’installation est lancé. DAKZO se ferme.
This is version {version}.|هذا هو الإصدار {version}.|Vous utilisez la version {version}.
This build has no update key, so it accepts no update files. Install a newer version with its own installer; your data stays.|لا يحتوي هذا الإصدار على مفتاح تحديث، لذلك لا يقبل ملفات تحديث. ثبّت الإصدار الأحدث بمثبّته الخاص؛ تبقى بياناتك.|Cette version n’a pas de clé de mise à jour et n’accepte donc aucun fichier de mise à jour. Installez une version plus récente avec son propre programme d’installation ; vos données restent.
Put an update file in your Downloads folder and look again. Only files signed with your update key are accepted, and DAKZO never downloads one by itself.|ضع ملف تحديث في مجلد التنزيلات وانظر من جديد. تُقبل فقط الملفات الموقّعة بمفتاح التحديث الخاص بك، ولا ينزّل DAKZO أي ملف بنفسه.|Placez un fichier de mise à jour dans le dossier Téléchargements et regardez à nouveau. Seuls les fichiers signés avec votre clé sont acceptés, et DAKZO n’en télécharge jamais lui-même.
No update files were found.|لم يُعثر على ملفات تحديث.|Aucun fichier de mise à jour trouvé.
Kept by DAKZO|محفوظ لدى DAKZO|Conservé par DAKZO
In use|قيد الاستخدام|Utilisée
Keep an AI model ready after an answer|إبقاء نموذج الذكاء الاصطناعي جاهزًا بعد الإجابة|Garder un modèle d’IA prêt après une réponse
The next answer starts sooner while the model stays in memory. When memory runs short and nothing is running, DAKZO lets its models go at once.|تبدأ الإجابة التالية أسرع ما دام النموذج في الذاكرة. عندما تقل الذاكرة ولا يعمل شيء، يحررها DAKZO من نماذجه فورًا.|La réponse suivante démarre plus vite tant que le modèle reste en mémoire. Si la mémoire manque et que rien ne tourne, DAKZO libère aussitôt ses modèles.
In memory now|في الذاكرة الآن|En mémoire actuellement
not loaded by DAKZO since it started|لم يحمّله DAKZO منذ بدء تشغيله|non chargé par DAKZO depuis son démarrage
Free the memory|تحرير الذاكرة|Libérer la mémoire
Tasks are running|هناك مهام قيد التشغيل|Des tâches sont en cours
Document reader|قارئ المستندات|Lecteur de documents
Opens PDF and Office files in a separate process, so a damaged or hostile file cannot stop DAKZO. It starts when needed and starts again after a failure.|يفتح ملفات PDF وOffice في عملية منفصلة، فلا يستطيع ملف تالف أو ضار إيقاف DAKZO. يبدأ عند الحاجة ويعيد التشغيل بعد أي عطل.|Ouvre les fichiers PDF et Office dans un processus séparé : un fichier endommagé ou hostile ne peut pas arrêter DAKZO. Il démarre au besoin et redémarre après une panne.
It ended unexpectedly|توقف بشكل غير متوقع|Il s’est arrêté de façon inattendue
It stopped answering|توقف عن الاستجابة|Il ne répondait plus
A document took too long|استغرق أحد المستندات وقتًا طويلًا|Un document a pris trop de temps
Not started again after several failures|لم يُعد تشغيله بعد عدة أعطال|Non relancé après plusieurs pannes
It could not be started|تعذر بدء تشغيله|Il n’a pas pu démarrer
The document reader works|قارئ المستندات يعمل|Le lecteur de documents fonctionne
What happened|ما الذي حدث|Ce qui s’est passé
Test it|اختباره|Le tester
Delete old copies automatically?|هل تريد حذف النسخ القديمة تلقائيًا؟|Supprimer automatiquement les anciennes copies ?
Now {versions} earlier versions of saved files and {undo} copies for undo are older than {days} days. The newest version of every file, the records of what was changed, and your project files stay. Changes that old can then no longer be undone here.|يوجد الآن {versions} إصدارات سابقة من الملفات المحفوظة و{undo} نسخ للتراجع أقدم من {days} يومًا. يبقى أحدث إصدار من كل ملف وسجلات ما تغير وملفات مشاريعك. ولن يمكن بعدها التراجع هنا عن تغييرات بهذا القدم.|Actuellement, {versions} versions antérieures de fichiers enregistrés et {undo} copies d’annulation ont plus de {days} jours. La dernière version de chaque fichier, l’historique des modifications et vos fichiers de projet restent. Des modifications aussi anciennes ne pourront plus être annulées ici.
Delete old copies|حذف النسخ القديمة|Supprimer les anciennes copies
Delete old copies after|حذف النسخ القديمة بعد|Supprimer les anciennes copies après
Earlier versions of saved files, and copies for undo.|الإصدارات السابقة من الملفات المحفوظة ونسخ التراجع.|Versions antérieures des fichiers enregistrés et copies d’annulation.
What it took to find|ما تطلبه العثور عليه|Ce qu’il a fallu pour la trouver
{time}, {steps} steps, {tokens} tokens|{time}، {steps} خطوات، {tokens} رموز|{time}, {steps} étapes, {tokens} jetons
What came of it later|ما نتج عنه لاحقًا|Ce que cela a donné ensuite
Helped with a passed test: {helped} · Ended without a test: {used} · Failed: {failed}|ساعد مع نجاح اختبار: {helped} · انتهى دون اختبار: {used} · فشل: {failed}|Utile, test réussi : {helped} · Terminé sans test : {used} · Échec : {failed}
Stopped|متوقف|Arrêté
Processor for the AI|المعالج المخصص للذكاء الاصطناعي|Processeur pour l’IA
Now: no limit. Ollama decides by itself.|الآن: بلا حد. يقرر Ollama بنفسه.|Actuellement : aucune limite. Ollama décide lui-même.
Now: {n} threads on a computer with {all} processors.|الآن: {n} من مسارات العمل على جهاز فيه {all} معالجات.|Actuellement : {n} fils sur un ordinateur à {all} processeurs.
Automatic: less on battery|تلقائي: أقل عند العمل على البطارية|Automatique : moins sur batterie
No limit|بلا حد|Aucune limite
Leave room for other programs|اترك مجالًا للبرامج الأخرى|Laisser de la place aux autres programmes
Gentle: slow answers, quiet computer|هادئ: إجابات بطيئة وجهاز هادئ|Doux : réponses lentes, ordinateur silencieux
Memory to keep free for other programs|الذاكرة التي تبقى متاحة للبرامج الأخرى|Mémoire à laisser libre pour les autres programmes
Automatic choice prefers a model that leaves this much free, and DAKZO lets idle models go first. A model you choose yourself is still used.|يفضل الاختيار التلقائي نموذجًا يترك هذا القدر متاحًا، ويحرر DAKZO النماذج الخاملة أولًا. أما النموذج الذي تختاره بنفسك فيُستخدم على أي حال.|Le choix automatique préfère un modèle qui laisse cette quantité libre, et DAKZO libère d’abord les modèles inactifs. Un modèle que vous choisissez vous-même est tout de même utilisé.
Automatic ({n})|تلقائي ({n})|Automatique ({n})
Work harder at night|العمل بطاقة أكبر ليلًا|Travailler davantage la nuit
While plugged in, the AI uses the whole processor, as many tasks run as fit, and DAKZO keeps the computer awake for due work. It stays quiet and pauses at 80 °C. On battery, background work waits. In the morning one notification sums it up.|عند التوصيل بالكهرباء يستخدم الذكاء الاصطناعي المعالج كله، ويعمل أكبر عدد ممكن من المهام، ويبقي DAKZO الجهاز مستيقظًا للأعمال المستحقة. يبقى صامتًا ويتوقف مؤقتًا عند 80 درجة مئوية. وعلى البطارية ينتظر العمل في الخلفية. وفي الصباح يلخص إشعار واحد ما حدث.|Sur secteur, l’IA utilise tout le processeur, autant de tâches que possible s’exécutent et DAKZO garde l’ordinateur éveillé pour le travail prévu. Il reste silencieux et se met en pause à 80 °C. Sur batterie, le travail en arrière-plan attend. Le matin, une notification résume le tout.
The night settings are in use now.|إعدادات الليل مستخدمة الآن.|Les réglages de nuit sont actifs.
A local model is writing the test. It waits for your approval among the drafts of this project.|يكتب نموذج محلي الاختبار. سينتظر موافقتك بين مسودات هذا المشروع.|Un modèle local rédige le test. Il attendra votre accord parmi les brouillons de ce projet.
A test guards this rule. DAKZO may not change that test.|يحرس اختبار هذه القاعدة. لا يجوز لـ DAKZO تغيير ذلك الاختبار.|Un test protège cette règle. DAKZO ne peut pas modifier ce test.
The chosen test is gone. Changes to these files are refused until you choose another.|الاختبار المختار لم يعد موجودًا. تُرفض التغييرات على هذه الملفات حتى تختار غيره.|Le test choisi n’existe plus. Les modifications de ces fichiers sont refusées jusqu’à ce que vous en choisissiez un autre.
Choose the test that shows this rule holds. DAKZO may then not change it.|اختر الاختبار الذي يبين أن هذه القاعدة سارية. عندها لا يجوز لـ DAKZO تغييره.|Choisissez le test qui montre que cette règle est respectée. DAKZO ne pourra alors plus le modifier.
Test for this rule|اختبار لهذه القاعدة|Test pour cette règle
No test|بلا اختبار|Aucun test
Function to test|الدالة المراد اختبارها|Fonction à tester
Draft a test for this rule|إعداد مسودة اختبار لهذه القاعدة|Rédiger un test pour cette règle
Another change to the same files came first, so this one can no longer be made as shown.|سبقه تغيير آخر للملفات نفسها، لذا لم يعد ممكنًا تنفيذه كما هو معروض.|Une autre modification des mêmes fichiers est passée avant ; celle-ci ne peut plus être faite telle quelle.
Prepare it again|جهّزه من جديد|La préparer à nouveau
Protected by a password|محمية بكلمة مرور|Protégée par un mot de passe
Protect the copy with a password|حماية النسخة بكلمة مرور|Protéger la copie par un mot de passe
Password|كلمة المرور|Mot de passe
Password again|كلمة المرور مرة أخرى|Mot de passe à nouveau
At least 10 characters. DAKZO does not store it. Without it, nobody can open the copy, not even you.|10 أحرف على الأقل. لا يحفظها DAKZO. بدونها لا يمكن لأحد فتح النسخة، ولا حتى أنت.|Au moins 10 caractères. DAKZO ne le conserve pas. Sans lui, personne ne peut ouvrir la copie, pas même vous.
The two passwords differ.|كلمتا المرور مختلفتان.|Les deux mots de passe diffèrent.
Anyone who gets this file can read your chats and memory.|يمكن لأي شخص يحصل على هذا الملف قراءة محادثاتك وذاكرتك.|Toute personne qui obtient ce fichier peut lire vos discussions et votre mémoire.
Do not bring back chats and memories I deleted since then|عدم إعادة المحادثات والذكريات التي حذفتها منذ ذلك الحين|Ne pas ramener les discussions et souvenirs supprimés depuis
Delete old chats automatically?|حذف المحادثات القديمة تلقائيًا؟|Supprimer automatiquement les anciennes discussions ?
Chats unused for {days} days are deleted with their attachments, now {count} of them. Saved files, memories, pinned chats and chats of unfinished roadmaps stay.|تُحذف المحادثات غير المستخدمة منذ {days} يومًا مع مرفقاتها، وعددها الآن {count}. تبقى الملفات المحفوظة والذكريات والمحادثات المثبتة ومحادثات خرائط الطريق غير المكتملة.|Les discussions inutilisées depuis {days} jours sont supprimées avec leurs pièces jointes, {count} actuellement. Les fichiers enregistrés, souvenirs, discussions épinglées et celles des feuilles de route inachevées restent.
Delete old chats|حذف المحادثات القديمة|Supprimer les anciennes discussions
Delete unused chats after|حذف المحادثات غير المستخدمة بعد|Supprimer les discussions inutilisées après
Pinned chats always stay.|تبقى المحادثات المثبتة دائمًا.|Les discussions épinglées restent toujours.
{n} days|{n} يومًا|{n} jours
Back up automatically every day|نسخ احتياطي تلقائي كل يوم|Sauvegarder automatiquement chaque jour
The seven newest automatic backups are kept.|يُحتفظ بأحدث سبع نسخ تلقائية.|Les sept sauvegardes automatiques les plus récentes sont conservées.
Backup created and checked|تم إنشاء النسخة والتحقق منها|Sauvegarde créée et vérifiée
Working…|جارٍ العمل…|En cours…
Back up now|نسخ احتياطي الآن|Sauvegarder maintenant
In Downloads|في التنزيلات|Dans Téléchargements
Automatic|تلقائي|Automatique
Made before a restore|أُنشئت قبل استعادة|Créée avant une restauration
Made by you|أنشأتها أنت|Créée par vous
Copy to Downloads|نسخ إلى التنزيلات|Copier dans Téléchargements
Delete this backup?|حذف هذه النسخة؟|Supprimer cette sauvegarde ?
Startup and background work|بدء التشغيل والعمل في الخلفية|Démarrage et travail en arrière-plan
Start with Windows is available in the installed Windows version of DAKZO.|يتوفر البدء مع Windows في نسخة DAKZO المثبتة على Windows.|Le démarrage avec Windows est disponible dans la version Windows installée de DAKZO.
Start with Windows|البدء مع Windows|Démarrer avec Windows
Opens in the tray when you sign in, so schedules can run.|يفتح في علبة النظام عند تسجيل دخولك حتى تعمل الجداول.|S’ouvre dans la zone de notification à la connexion, pour que les planifications s’exécutent.
Hold background work below this battery level|تأجيل عمل الخلفية تحت مستوى البطارية هذا|Suspendre le travail en arrière-plan sous ce niveau de batterie
Applies to schedules and roadmap steps while unplugged. Chats you start always run.|ينطبق على الجداول وخطوات خرائط الطريق دون شاحن. المحادثات التي تبدؤها تعمل دائمًا.|S’applique aux planifications et aux étapes sur batterie. Les discussions que vous lancez s’exécutent toujours.
Never hold|عدم التأجيل أبدًا|Ne jamais suspendre
No battery reported|لا توجد بطارية|Aucune batterie signalée
Battery {n}%, plugged in|البطارية {n}%، موصولة بالشاحن|Batterie {n} %, branchée
Battery {n}%, not plugged in|البطارية {n}%، غير موصولة|Batterie {n} %, non branchée
{free} of {all} memory free|{free} من {all} من الذاكرة متاحة|{free} de mémoire libre sur {all}
Quiet hours|ساعات الهدوء|Heures calmes
No pop-ups or taskbar signals. Notifications are still saved.|لا رسائل منبثقة ولا إشارات في شريط المهام. تبقى الإشعارات محفوظة.|Aucun message ni signal dans la barre des tâches. Les notifications restent enregistrées.
From|من|De
Until|حتى|Jusqu’à
Versions, settings, counts and error codes. No chats, memory, file names or paths.|الإصدارات والإعدادات والأعداد ورموز الأخطاء. بلا محادثات أو ذاكرة أو أسماء ملفات أو مسارات.|Versions, réglages, compteurs et codes d’erreur. Aucune discussion, mémoire, nom de fichier ni chemin.
Open a pull request on GitHub|فتح طلب سحب على GitHub|Ouvrir une pull request sur GitHub
What this version covers, taken from the project’s register. It is not an approval or an independent review.|ما تغطيه هذه النسخة حسب سجل المشروع. ليس اعتمادًا ولا مراجعة مستقلة.|Ce que couvre cette version, d’après le registre du projet. Ce n’est ni une approbation ni une revue indépendante.
Copy this list|نسخ هذه القائمة|Copier cette liste
List|القائمة|Liste
Original requirements ({n})|المتطلبات الأصلية ({n})|Exigences d’origine ({n})
Interface requirements ({n})|متطلبات الواجهة ({n})|Exigences d’interface ({n})
Status|الحالة|État
All|الكل|Tous
Acceptance check|اختبار القبول|Critère d’acceptation
Still missing|ما زال ناقصًا|Encore manquant
Tests|الاختبارات|Tests
Source|المصدر|Source
Requirement status|حالة المتطلبات|État des exigences
Save support report|حفظ تقرير الدعم|Enregistrer le rapport d’assistance
Web pages|صفحات الويب|Pages web
On|مفعّل|Activé
Lets DAKZO read a public web page after you approve its exact address. It sends no cookies, files or chat text. There is no web search.|يتيح لـ DAKZO قراءة صفحة ويب عامة بعد موافقتك على عنوانها الدقيق. لا يرسل ملفات تعريف ارتباط أو ملفات أو نص محادثة. لا يوجد بحث في الويب.|Permet à DAKZO de lire une page web publique après votre accord sur son adresse exacte. Aucun cookie, fichier ou texte de discussion n’est envoyé. Il n’y a pas de recherche web.
Allow DAKZO to ask to open web pages|السماح لـ DAKZO بطلب فتح صفحات الويب|Autoriser DAKZO à demander l’ouverture de pages web
Address|العنوان|Adresse
{name} is larger than 10 MB.|{name} أكبر من 10 ميغابايت.|{name} dépasse 10 Mo.
{n} failed|فشل {n}|{n} en échec
Installed models: {n}|النماذج المثبتة: {n}|Modèles installés : {n}
Connected projects: {n}|المشاريع المرتبطة: {n}|Projets connectés : {n}
{n} step|خطوة {n}|{n} étape
{n} steps|{n} خطوات|{n} étapes
Today|اليوم|Aujourd’hui
Yesterday|أمس|Hier
Previous 7 days|آخر 7 أيام|7 derniers jours
Previous 30 days|آخر 30 يومًا|30 derniers jours
Older|أقدم|Plus ancien
Search and commands|البحث والأوامر|Recherche et commandes
Show or hide the sidebar|إظهار الشريط الجانبي أو إخفاؤه|Afficher ou masquer la barre latérale
Send message or add instruction|إرسال رسالة أو إضافة تعليمات|Envoyer le message ou ajouter une instruction
New line|سطر جديد|Nouvelle ligne
Redirect the running task|إعادة توجيه المهمة الجارية|Rediriger la tâche en cours
Close a window or menu|إغلاق نافذة أو قائمة|Fermer une fenêtre ou un menu
File|الملف|Fichier
Commit|الإيداع|Commit
Commit message|رسالة الإيداع|Message de commit
Goal|الهدف|Objectif
Model|النموذج|Modèle
Tasks|المهام|Tâches
Completed|مكتملة|Terminées
Failed|فاشلة|Échouées
Input tokens|الرموز الداخلة|Jetons d’entrée
Output tokens|الرموز الخارجة|Jetons de sortie
Rating|التقييم|Évaluation
`.split('\n').filter(l=>l).map(l=>l.split('|') as [string,string,string]).concat(SERVICE_STRINGS,WORK_STRINGS);

/** Stored status and option codes. */
export const LABELS:Record<string,[string,string,string]>={...SERVICE_LABELS,...WORK_LABELS,
 req_implemented:['Implemented','منفّذ','Réalisé'],req_partial:['Partly','جزئي','En partie'],req_not_implemented:['Not yet','ليس بعد','Pas encore'],req_needs_outside_input:['Needs outside input','يحتاج إلى جهة خارجية','Dépend de l’extérieur'],req_review_or_release:['Review or release','مراجعة أو إصدار','Revue ou publication'],
 trust_high:['Reliable','موثوقة','Fiable'],trust_medium:['Probably right','صحيحة على الأرجح','Sans doute juste'],trust_low:['Check first','تحقق أولًا','À vérifier'],
 tested_passed:['Tested after the last change: passed','اختُبر بعد آخر تغيير: نجح','Testé après la dernière modification : réussi'],tested_failed:['Tested after the last change: a test failed','اختُبر بعد آخر تغيير: فشل اختبار','Testé après la dernière modification : un test a échoué'],tested_older:['Tested, but changed again afterwards','اختُبر، ثم تغيّر مجددًا','Testé, puis modifié à nouveau'],tested_none:['Not tested in this task','لم يُختبر في هذه المهمة','Non testé dans cette tâche'],why_tested:['a test passed in that task','نجح اختبار في تلك المهمة','un test a réussi dans cette tâche'],
 why_did_not_help:['failed more often than it helped','فشلت أكثر مما أفادت','a échoué plus souvent qu’elle n’a aidé'],
 why_owner:['you said so','أنت قلت ذلك','vous l’avez dit'],why_approved:['suggested by a chat, approved by you','اقترحتها محادثة ووافقت عليها','suggéré par une discussion, approuvé par vous'],why_files:['its files are unchanged','ملفاتها لم تتغير','ses fichiers n’ont pas changé'],why_changed:['its files changed','تغيرت ملفاتها','ses fichiers ont changé'],why_contradicted:['another memory disagrees','ذاكرة أخرى تخالفها','un autre souvenir le contredit'],why_suggested:['not approved yet','لم تتم الموافقة عليها بعد','pas encore approuvé'],why_old:['not confirmed for half a year','لم تُؤكد منذ نصف عام','pas confirmé depuis six mois'],
 priority_1:['High','عالية','Haute'],'priority_0':['Normal','عادية','Normale'],'priority_-1':['Low','منخفضة','Basse'],
 goal_draft:['Not started','لم تبدأ','Non démarrée'],goal_running:['Running','قيد التشغيل','En cours'],goal_paused:['Paused','متوقفة مؤقتًا','En pause'],goal_blocked:['Needs you','تحتاج إليك','Action requise'],goal_done:['Finished','انتهت','Terminée'],
 queued:['Queued','في الانتظار','En attente'],running:['Running','قيد التشغيل','En cours'],pausing:['Pausing after this step','سيتوقف مؤقتًا بعد هذه الخطوة','Pause après cette étape'],paused:['Paused','متوقف مؤقتًا','En pause'],waiting_approval:['Waiting for your approval','بانتظار موافقتك','En attente de votre approbation'],completed:['Completed','مكتمل','Terminé'],failed:['Failed','فشل','Échec'],cancelled:['Cancelled','ملغى','Annulé'],interrupted:['Interrupted','انقطع','Interrompu'],
 done:['Done','تم','Terminé'],waiting:['Waiting for you','بانتظارك','En attente de vous'],pending:['Waiting','معلّق','En attente'],approved:['Approved','تمت الموافقة','Approuvé'],rejected:['Rejected','مرفوض','Refusé'],expired:['Expired','منتهي الصلاحية','Expiré'],undone:['Undone','تم التراجع','Annulé'],
 auto:['Automatic','تلقائي','Automatique'],ask:['Ask','سؤال','Demander'],plan:['Plan','تخطيط','Planifier'],execute:['Execute','تنفيذ','Exécuter'],review:['Review','مراجعة','Réviser'],
 import_same:['Already imported','مستوردة من قبل','Déjà importée'],import_changed:['Newer than your copy; added as a second chat','أحدث من نسختك؛ تُضاف كمحادثة ثانية','Plus récente que votre copie ; ajoutée comme deuxième discussion'],
 risk_simple:['small change','تغيير صغير','petit changement'],risk_significant:['significant change','تغيير مهم','changement important'],risk_critical:['critical change','تغيير حرج','changement critique'],
 level_high:['Important','مهمة','Important'],level_medium:['Medium','متوسطة','Moyen'],level_low:['Minor','بسيطة','Mineur'],
 once:['Once','مرة واحدة','Une fois'],interval:['At an interval','على فترات','À intervalle régulier'],daily:['Every day','يوميًا','Tous les jours'],weekly:['Every week','أسبوعيًا','Toutes les semaines'],
 preference:['Preference','تفضيل','Préférence'],fact:['Fact','معلومة','Fait'],rule:['Rule','قاعدة','Règle'],lesson:['Lesson','درس','Leçon'],solution:['Solution','حل','Solution'],
 jade:['Jade','يشم','Jade'],cobalt:['Cobalt','كوبالت','Cobalt'],ember:['Ember','جمر','Braise'],plum:['Plum','برقوق','Prune'],
 IDLE:['Idle','خامل','Inactif'],READY:['Ready','جاهز','Prêt'],BLOCKED:['Blocked','محظور','Bloqué'],COMPLETED:['Completed','مكتمل','Terminé'],FAILED:['Failed','فشل','Échec'],CANCELLED:['Cancelled','ملغى','Annulé'],
};

/** Codes returned by the application. Each explains what happened and what to do. */
export const ERRORS:Record<string,[string,string,string]>={...SERVICE_ERRORS,...WORK_ERRORS,
 EMERGENCY_STOP_LATCHED:['Emergency stop is on. AI work stays blocked until the protected recovery process is completed.','الإيقاف الطارئ مفعّل. يبقى عمل الذكاء الاصطناعي محظورًا حتى تكتمل عملية الاستعادة المحمية.','L’arrêt d’urgence est actif. Le travail de l’IA reste bloqué jusqu’à la fin de la procédure de récupération protégée.'],
 CONTROLLER_LOST:['The safety controller is not running, so AI work is blocked. Close DAKZO and open it again.','وحدة التحكم بالأمان لا تعمل، لذلك عمل الذكاء الاصطناعي محظور. أغلق DAKZO وافتحه مرة أخرى.','Le contrôleur de sécurité ne fonctionne pas, le travail de l’IA est donc bloqué. Fermez puis rouvrez DAKZO.'],
 RECOVERY_BLOCKED:['The safety journal could not be verified, so AI work is blocked. Open Engine room for details.','تعذر التحقق من سجل الأمان، لذلك عمل الذكاء الاصطناعي محظور. افتح غرفة المحرك للتفاصيل.','Le journal de sécurité n’a pas pu être vérifié, le travail de l’IA est donc bloqué. Ouvrez la salle des machines pour plus de détails.'],
 DEVELOPMENT_STATE_UNAVAILABLE:['The safety state could not be read, so AI work is blocked. Close DAKZO and open it again.','تعذرت قراءة حالة الأمان، لذلك عمل الذكاء الاصطناعي محظور. أغلق DAKZO وافتحه مرة أخرى.','L’état de sécurité n’a pas pu être lu, le travail de l’IA est donc bloqué. Fermez puis rouvrez DAKZO.'],
 CONTAINER_RECOVERY_PENDING:['DAKZO is checking for test containers left by an earlier run.','يتحقق DAKZO من حاويات اختبار متبقية من تشغيل سابق.','DAKZO vérifie s’il reste des conteneurs de test d’une exécution précédente.'],
 CONTAINER_RECOVERY_FAILED:['The test sandbox could not be checked. Install or start WSL 2 with Podman, then open DAKZO again. Chat and file edits still work.','تعذر التحقق من بيئة الاختبار. ثبّت أو شغّل WSL 2 مع Podman ثم افتح DAKZO مرة أخرى. ما زالت المحادثة وتعديلات الملفات تعمل.','Le bac à sable de test n’a pas pu être vérifié. Installez ou démarrez WSL 2 avec Podman, puis rouvrez DAKZO. Les discussions et modifications de fichiers fonctionnent toujours.'],
 RULE_PROTECTED:['Your rules protect this file. It can only be changed on an isolated copy.','قواعدك تحمي هذا الملف. لا يمكن تغييره إلا على نسخة معزولة.','Vos règles protègent ce fichier. Il ne peut être modifié que sur une copie isolée.'],
 RULE_REVIEW_FAILED:['The change did not pass the check of your rules. Open the details.','لم يجتز التغيير فحص قواعدك. افتح التفاصيل.','La modification n’a pas passé le contrôle de vos règles. Ouvrez les détails.'],
 RULES_UNREADABLE:['The protected rules of this project cannot be read, so work on it stops.','تعذرت قراءة القواعد المحمية لهذا المشروع، لذا توقف العمل عليه.','Les règles protégées de ce projet sont illisibles, le travail s’arrête donc.'],
 RULE_TEST_UNCLEAR:['This test was not found, or its name appears twice in the file. Choose another one.','لم يُعثر على هذا الاختبار، أو أن اسمه مكرر في الملف. اختر غيره.','Ce test est introuvable, ou son nom apparaît deux fois dans le fichier. Choisissez-en un autre.'],
 RULE_INCOMPLETE:['Enter a file and a rule of up to 500 characters.','أدخل ملفًا وقاعدة لا تتجاوز 500 حرف.','Indiquez un fichier et une règle de 500 caractères au plus.'],
 TOO_MANY_RULES:['A project can have up to 30 protected rules.','يمكن أن يحتوي المشروع على 30 قاعدة محمية كحد أقصى.','Un projet peut avoir jusqu’à 30 règles protégées.'],
 TUNING_NOT_OFFERED:['This suggestion is no longer current. Compare again.','لم يعد هذا الاقتراح حاليًا. قارن مرة أخرى.','Cette suggestion n’est plus à jour. Comparez à nouveau.'],
 HANDOVER_NOT_FOUND:['The answer has no complete handover block. Ask the other AI to add it at the end.','لا تحتوي الإجابة على كتلة تسليم كاملة. اطلب من الذكاء الاصطناعي الآخر إضافتها في النهاية.','La réponse ne contient pas de bloc de transmission complet. Demandez à l’autre IA de l’ajouter à la fin.'],
 HANDOVER_NEEDS_PROJECT:['This chat has no project to compare with.','لا يوجد مشروع مرتبط بهذه المحادثة للمقارنة.','Cette discussion n’a pas de projet à comparer.'],
 MIGRATION_HAS_PROBLEMS:['The test found problems. Open the details.','وجد الاختبار مشكلات. افتح التفاصيل.','Le test a trouvé des problèmes. Ouvrez les détails.'],
 MIGRATION_TEST_FAILED:['The migration could not be tested.','تعذر اختبار الترحيل.','La migration n’a pas pu être testée.'],
 CONFLICT_NEEDS_OWNER:['The two changes contradict each other. You need to choose.','التغييران متعارضان. عليك أن تختار.','Les deux changements se contredisent. À vous de choisir.'],
 CONFLICT_ALREADY_EDITED:['This file was already edited after the conflict, so DAKZO leaves it alone.','عُدّل هذا الملف بعد التعارض، لذا يتركه DAKZO كما هو.','Ce fichier a déjà été modifié après le conflit, DAKZO n’y touche pas.'],
 CONFLICT_UNREADABLE:['The conflict in this file could not be read safely.','تعذرت قراءة التعارض في هذا الملف بأمان.','Le conflit dans ce fichier n’a pas pu être lu de façon sûre.'],
 NO_CONFLICT:['This file has no merge conflict.','لا يوجد تعارض دمج في هذا الملف.','Ce fichier ne contient aucun conflit de fusion.'],
 TOO_HOT:['Schedules and roadmap steps are waiting because the computer is too hot.','تنتظر الجداول وخطوات خرائط الطريق لأن الحاسوب ساخن جدًا.','Les planifications et étapes attendent car l’ordinateur est trop chaud.'],
 ON_BATTERY:['Schedules and roadmap steps are waiting because this computer runs on battery. Plug in to continue.','تنتظر الجداول وخطوات خرائط الطريق لأن الحاسوب يعمل على البطارية. صِل الشاحن للمتابعة.','Les planifications et étapes attendent car l’ordinateur est sur batterie. Branchez-le pour continuer.'],
 FULL_SCREEN_APP:['Schedules and roadmap steps are waiting while a full-screen app is open.','تنتظر الجداول وخطوات خرائط الطريق أثناء فتح تطبيق بملء الشاشة.','Les planifications et étapes attendent tant qu’une application est en plein écran.'],
 COMPUTER_BUSY:['Schedules and roadmap steps are waiting because other programs are using the processor heavily.','تنتظر الجداول وخطوات خرائط الطريق لأن برامج أخرى تستخدم المعالج بكثافة.','Les planifications et étapes attendent car d’autres programmes sollicitent fortement le processeur.'],
 LOW_BATTERY:['Schedules and roadmap steps are waiting because the battery is low. Plug in to continue.','تنتظر الجداول وخطوات خرائط الطريق لأن البطارية منخفضة. صِل الشاحن للمتابعة.','Les planifications et étapes attendent car la batterie est faible. Branchez l’ordinateur pour continuer.'],
 LOW_DISK:['Schedules and roadmap steps are waiting because less than 1 GB is free on this disk.','تنتظر الجداول وخطوات خرائط الطريق لأن المساحة الحرة على هذا القرص أقل من 1 غيغابايت.','Les planifications et les étapes attendent, car il reste moins de 1 Go sur ce disque.'],
 LOW_MEMORY:['Schedules and roadmap steps are waiting because less than 1 GB of memory is free.','تنتظر الجداول وخطوات خرائط الطريق لأن الذاكرة المتاحة أقل من 1 غيغابايت.','Les planifications et étapes attendent car moins de 1 Go de mémoire est libre.'],
 ROADMAP_REJECTED:['Every roadmap needs a name and 1 to 30 steps, each with a name and instructions.','تحتاج كل خارطة طريق إلى اسم ومن 1 إلى 30 خطوة، ولكل خطوة اسم وتعليمات.','Une feuille de route a besoin d’un nom et de 1 à 30 étapes, chacune avec un nom et des instructions.'],
 ROADMAP_ORDER_REJECTED:['A step can only wait for steps before it.','لا يمكن للخطوة أن تنتظر إلا خطوات قبلها.','Une étape ne peut attendre que des étapes précédentes.'],
 ROADMAP_NEEDS_PROJECT:['Steps in Execute mode change files, so choose a project first.','خطوات وضع التنفيذ تغيّر الملفات، لذا اختر مشروعًا أولًا.','Les étapes en mode Exécuter modifient des fichiers : choisissez d’abord un projet.'],
 ROADMAP_ALREADY_STARTED:['Pause this roadmap before editing it. A finished one can be used again as a new one.','أوقف خارطة الطريق مؤقتًا قبل تعديلها. يمكن استخدام المكتملة مجددًا كخارطة جديدة.','Mettez cette feuille de route en pause avant de la modifier. Une fois terminée, elle peut être réutilisée comme nouvelle.'],
 BACKUP_PASSWORD_WRONG:['The password is wrong, or this copy was changed.','كلمة المرور خاطئة أو تم تغيير هذه النسخة.','Le mot de passe est faux, ou cette copie a été modifiée.'],
 BACKUP_PASSWORD_SHORT:['Use a password of 10 to 256 characters.','استخدم كلمة مرور من 10 إلى 256 حرفًا.','Utilisez un mot de passe de 10 à 256 caractères.'],
 SUMMARY_EMPTY:['There is nothing to summarise, or the model gave no answer.','لا يوجد ما يمكن تلخيصه، أو لم يقدم النموذج إجابة.','Il n’y a rien à résumer, ou le modèle n’a pas répondu.'],
 SUMMARY_TOO_SLOW:['The summary took longer than five minutes and was stopped.','استغرق الملخص أكثر من خمس دقائق وتم إيقافه.','Le résumé a pris plus de cinq minutes et a été arrêté.'],
 SEARCH_NEEDS_WORDS:['Give at least one word to look for.','أدخل كلمة واحدة على الأقل للبحث.','Donnez au moins un mot à chercher.'],
 ROADMAP_STEP_FIXED:['Finished and running steps, and the project they used, cannot change. Edit only later steps.','لا يمكن تغيير الخطوات المكتملة والجارية ولا المشروع الذي استخدمته. عدّل الخطوات اللاحقة فقط.','Les étapes terminées ou en cours, et leur projet, ne peuvent pas changer. Modifiez seulement les étapes suivantes.'],
 ROADMAP_NOT_RUNNING:['This task does not belong to a running roadmap step.','لا تنتمي هذه المهمة إلى خطوة جارية في خارطة طريق.','Cette tâche n’appartient pas à une étape en cours.'],
 ROADMAP_UNREADABLE:['The saved details of this roadmap cannot be read. Restore a backup, or delete it.','تعذرت قراءة تفاصيل خارطة الطريق هذه. استعد نسخة احتياطية أو احذفها.','Les détails de cette feuille de route sont illisibles. Restaurez une sauvegarde ou supprimez-la.'],
 STEP_NOT_CONFIRMED:['The check found that this step did not reach its aim. Open the check to see why.','وجد الفحص أن هذه الخطوة لم تبلغ هدفها. افتح الفحص لمعرفة السبب.','Le contrôle a trouvé que cette étape n’a pas atteint son but. Ouvrez le contrôle pour savoir pourquoi.'],
 STEP_CHECK_UNCLEAR:['The check gave no clear answer, so the step does not count as done.','لم يعطِ الفحص إجابة واضحة، لذا لا تُعد الخطوة مكتملة.','Le contrôle n’a pas donné de réponse claire ; l’étape ne compte pas comme terminée.'],
 ROADMAP_RUNNING:['Pause this roadmap before deleting it.','أوقف خارطة الطريق مؤقتًا قبل حذفها.','Mettez cette feuille de route en pause avant de la supprimer.'],
 CHAT_DELETED:['The chat for this step was deleted.','حُذفت محادثة هذه الخطوة.','La discussion de cette étape a été supprimée.'],
 PROMPT_REJECTED:['Enter a name and text for the prompt.','أدخل اسمًا ونصًا للمطالبة.','Saisissez un nom et un texte pour l’invite.'],
 BACKUP_DAMAGED:['This backup is damaged or was changed, so it was not used. Your data is unchanged.','هذه النسخة تالفة أو معدّلة، لذلك لم تُستخدم. بياناتك لم تتغير.','Cette sauvegarde est endommagée ou modifiée et n’a pas été utilisée. Vos données sont inchangées.'],
 BACKUP_OTHER_VERSION:['This backup was made by a different version of DAKZO. Your data is unchanged.','أُنشئت هذه النسخة بإصدار مختلف من DAKZO. بياناتك لم تتغير.','Cette sauvegarde vient d’une autre version de DAKZO. Vos données sont inchangées.'],
 RESTORE_FAILED:['The backup could not be restored. Your previous data was put back.','تعذرت استعادة النسخة. أُعيدت بياناتك السابقة.','La sauvegarde n’a pas pu être restaurée. Vos données précédentes ont été remises.'],
 TASKS_RUNNING:['Cancel or finish running tasks first.','ألغِ المهام الجارية أو أكملها أولًا.','Annulez ou terminez d’abord les tâches en cours.'],
 AUTOSTART_UNAVAILABLE:['Start with Windows works only in the installed Windows version.','يعمل البدء مع Windows في النسخة المثبتة على Windows فقط.','Le démarrage avec Windows ne fonctionne que dans la version Windows installée.'],
 AUTOSTART_FAILED:['Windows did not save this startup setting.','لم يحفظ Windows إعداد بدء التشغيل.','Windows n’a pas enregistré ce réglage de démarrage.'],
 DOCUMENT_UNREADABLE:['This document could not be read. It may be damaged or password-protected.','تعذرت قراءة هذا المستند. قد يكون تالفًا أو محميًا بكلمة مرور.','Ce document est illisible. Il est peut-être endommagé ou protégé par mot de passe.'],
 DOCUMENT_HAS_NO_TEXT:['This document contains no text. It may be a scan.','لا يحتوي هذا المستند على نص. قد يكون ممسوحًا ضوئيًا.','Ce document ne contient aucun texte. Il s’agit peut-être d’une numérisation.'],
 WEB_ADDRESS_REJECTED:['Only public https addresses can be opened.','يمكن فتح عناوين https العامة فقط.','Seules les adresses https publiques peuvent être ouvertes.'],
 WEB_ADDRESS_HAS_SECRET:['This address appears to contain a password or key, so it was not opened.','يبدو أن هذا العنوان يحتوي على كلمة مرور أو مفتاح، لذلك لم يُفتح.','Cette adresse semble contenir un mot de passe ou une clé ; elle n’a pas été ouverte.'],
 WEB_PAGE_UNREACHABLE:['The web page could not be reached.','تعذر الوصول إلى صفحة الويب.','La page web est injoignable.'],
 WEB_PAGE_REFUSED:['The website did not return this page.','لم يُرجع الموقع هذه الصفحة.','Le site n’a pas renvoyé cette page.'],
 WEB_PAGE_NOT_TEXT:['This address is not a readable text page.','هذا العنوان ليس صفحة نصية قابلة للقراءة.','Cette adresse n’est pas une page de texte lisible.'],
 WEB_PAGE_TOO_LARGE:['This web page is too large to read.','صفحة الويب هذه أكبر من أن تُقرأ.','Cette page web est trop volumineuse.'],
 STATUS_UNAVAILABLE:['DAKZO cannot confirm its safety status.','لا يستطيع DAKZO تأكيد حالة الأمان.','DAKZO ne peut pas confirmer son état de sécurité.'],
 CANCELLED:['Cancelled. The partial result is kept.','تم الإلغاء. احتُفظ بالنتيجة الجزئية.','Annulé. Le résultat partiel est conservé.'],
 REDIRECTED:['Stopped to follow your new instruction.','توقف لاتباع تعليماتك الجديدة.','Arrêté pour suivre votre nouvelle instruction.'],
 INTERRUPTED:['DAKZO closed before this finished. Use Continue to go on from there.','أُغلق DAKZO قبل أن ينتهي هذا. استخدم «متابعة» للإكمال من حيث توقف.','DAKZO s’est fermé avant la fin. Utilisez Continuer pour reprendre.'],
 LOCAL_SERVER_UNAVAILABLE:['Ollama is not running on this computer. Start Ollama, then try again.','لا يعمل Ollama على هذا الحاسوب. شغّل Ollama ثم حاول مرة أخرى.','Ollama ne fonctionne pas sur cet ordinateur. Démarrez Ollama, puis réessayez.'],
 NO_LOCAL_MODELS:['No AI model is installed. Download a model in the Ollama app, then try again.','لا يوجد نموذج مثبت. نزّل نموذجًا في تطبيق Ollama ثم حاول مرة أخرى.','Aucun modèle d’IA n’est installé. Téléchargez-en un dans l’application Ollama, puis réessayez.'],
 NO_VISION_MODEL:['None of your installed models can read images. Install a vision model in Ollama or remove the image.','لا يستطيع أي من نماذجك المثبتة قراءة الصور. ثبّت نموذجًا للرؤية في Ollama أو أزل الصورة.','Aucun de vos modèles installés ne peut lire les images. Installez un modèle de vision dans Ollama ou retirez l’image.'],
 MODEL_UNAVAILABLE:['The selected model is not installed. Choose another model.','النموذج المحدد غير مثبت. اختر نموذجًا آخر.','Le modèle sélectionné n’est pas installé. Choisissez-en un autre.'],
 MODEL_OUT_OF_MEMORY:['This model needs more memory than is free. Choose a smaller model or close other apps.','يحتاج هذا النموذج إلى ذاكرة أكبر من المتاحة. اختر نموذجًا أصغر أو أغلق تطبيقات أخرى.','Ce modèle demande plus de mémoire que disponible. Choisissez un modèle plus petit ou fermez d’autres applications.'],
 MODEL_TOOLS_UNSUPPORTED:['This model cannot use tools. Choose another model for project work.','لا يستطيع هذا النموذج استخدام الأدوات. اختر نموذجًا آخر للعمل على المشاريع.','Ce modèle ne peut pas utiliser d’outils. Choisissez-en un autre pour travailler sur un projet.'],
 MODEL_CAPABILITY_REJECTED:['This model cannot chat. Choose a chat model.','لا يستطيع هذا النموذج المحادثة. اختر نموذج محادثة.','Ce modèle ne peut pas discuter. Choisissez un modèle de discussion.'],
 CLOUD_MODEL_NOT_AUTHORIZED:['This model runs in the cloud, which is not allowed. Choose a model stored on this computer.','يعمل هذا النموذج في السحابة وهذا غير مسموح. اختر نموذجًا مخزنًا على هذا الحاسوب.','Ce modèle s’exécute dans le cloud, ce qui n’est pas autorisé. Choisissez un modèle stocké sur cet ordinateur.'],
 MODEL_LIST_REJECTED:['Ollama returned a model list DAKZO could not read. Update Ollama, then try again.','أعاد Ollama قائمة نماذج تعذرت قراءتها. حدّث Ollama ثم حاول مرة أخرى.','Ollama a renvoyé une liste de modèles illisible. Mettez Ollama à jour, puis réessayez.'],
 MODEL_METADATA_REJECTED:['Ollama did not describe this model fully. Update Ollama or choose another model.','لم يصف Ollama هذا النموذج بالكامل. حدّث Ollama أو اختر نموذجًا آخر.','Ollama n’a pas entièrement décrit ce modèle. Mettez Ollama à jour ou choisissez un autre modèle.'],
 SERVER_REJECTED:['Ollama refused the request. Try again or choose another model.','رفض Ollama الطلب. حاول مرة أخرى أو اختر نموذجًا آخر.','Ollama a refusé la demande. Réessayez ou choisissez un autre modèle.'],
 TIMEOUT:['The model took too long to answer. Try a smaller model or a shorter request.','استغرق النموذج وقتًا طويلًا للرد. جرّب نموذجًا أصغر أو طلبًا أقصر.','Le modèle a mis trop de temps à répondre. Essayez un modèle plus petit ou une demande plus courte.'],
 TRANSPORT_ERROR:['The connection to Ollama was lost. Check that Ollama is running, then try again.','انقطع الاتصال بـ Ollama. تأكد من أنه يعمل ثم حاول مرة أخرى.','La connexion à Ollama a été perdue. Vérifiez qu’il fonctionne, puis réessayez.'],
 HTTP_PROTOCOL_REJECTED:['The local AI server sent an unexpected reply. Update Ollama, then try again.','أرسل خادم الذكاء الاصطناعي المحلي ردًا غير متوقع. حدّث Ollama ثم حاول مرة أخرى.','Le serveur d’IA local a envoyé une réponse inattendue. Mettez Ollama à jour, puis réessayez.'],
 INVALID_JSON:['The local AI server sent an unreadable reply. Try again.','أرسل خادم الذكاء الاصطناعي المحلي ردًا غير مقروء. حاول مرة أخرى.','Le serveur d’IA local a envoyé une réponse illisible. Réessayez.'],
 RESPONSE_INCOMPLETE:['The answer stopped before it was complete. Use Regenerate to try again.','توقفت الإجابة قبل اكتمالها. استخدم إعادة الإنشاء للمحاولة مرة أخرى.','La réponse s’est arrêtée avant la fin. Utilisez Régénérer pour réessayer.'],
 RESPONSE_LIMIT:['The answer was too large and was stopped.','كانت الإجابة كبيرة جدًا فتم إيقافها.','La réponse était trop volumineuse et a été arrêtée.'],
 REQUEST_TOO_LARGE:['This request is too large. Attach fewer or smaller files.','هذا الطلب كبير جدًا. أرفق ملفات أقل أو أصغر.','Cette demande est trop volumineuse. Joignez moins de fichiers ou des fichiers plus petits.'],
 EMPTY_RESPONSE:['The model returned an empty answer. Try again or choose another model.','أعاد النموذج إجابة فارغة. حاول مرة أخرى أو اختر نموذجًا آخر.','Le modèle a renvoyé une réponse vide. Réessayez ou choisissez un autre modèle.'],
 STEP_LIMIT_REACHED:['This task used all of its steps. Use Continue to go on from there.','استخدمت هذه المهمة كل خطواتها. استخدم «متابعة» للإكمال من حيث توقفت.','Cette tâche a utilisé toutes ses étapes. Utilisez Continuer pour reprendre.'],
 APPROVAL_EXPIRED:['Nobody answered in time.','لم يجب أحد في الوقت المحدد.','Personne n’a répondu à temps.'],
 RUN_NOT_UNFINISHED:['This task already finished.','انتهت هذه المهمة بالفعل.','Cette tâche est déjà terminée.'],
 REJECTED_BY_OWNER:['You rejected the change, so the task stopped.','رفضت التغيير، لذلك توقفت المهمة.','Vous avez refusé le changement, la tâche s’est donc arrêtée.'],
 ISOLATED_RUN_FAILED:['The isolated run did not finish. The answer above has the reason.','لم يكتمل التشغيل المعزول. السبب موضح في الإجابة أعلاه.','L’exécution isolée ne s’est pas terminée. La réponse ci-dessus en donne la raison.'],
 SAME_TASK_RUNNING:['The same task is already running in another chat.','المهمة نفسها قيد التشغيل في محادثة أخرى.','La même tâche est déjà en cours dans une autre discussion.'],
 CONVERSATION_BUSY:['This chat is still working. Wait for it or cancel it first.','ما زالت هذه المحادثة تعمل. انتظرها أو ألغها أولًا.','Cette discussion travaille encore. Attendez ou annulez-la d’abord.'],
 TASK_NOT_RUNNING:['This task has already finished.','انتهت هذه المهمة بالفعل.','Cette tâche est déjà terminée.'],
 APPROVAL_NOT_PENDING:['This approval was already decided or has expired.','تم البت في هذه الموافقة أو انتهت صلاحيتها.','Cette approbation a déjà été traitée ou a expiré.'],
 MESSAGE_EMPTY:['Write a message first.','اكتب رسالة أولًا.','Écrivez d’abord un message.'],
 MESSAGE_TOO_LARGE:['This text is too long. Shorten it or attach it as a file.','هذا النص طويل جدًا. اختصره أو أرفقه كملف.','Ce texte est trop long. Raccourcissez-le ou joignez-le en fichier.'],
 TITLE_REJECTED:['Enter a shorter name that is not empty.','أدخل اسمًا أقصر وغير فارغ.','Saisissez un nom plus court et non vide.'],
 FILE_TOO_LARGE:['This file is too large.','هذا الملف كبير جدًا.','Ce fichier est trop volumineux.'],
 FILE_NAME_REJECTED:['This file name is not allowed on Windows.','اسم الملف هذا غير مسموح في Windows.','Ce nom de fichier n’est pas autorisé sous Windows.'],
 ATTACHMENT_EMPTY:['This file is empty.','هذا الملف فارغ.','Ce fichier est vide.'],ATTACHMENT_REJECTED:['This file could not be attached.','تعذر إرفاق هذا الملف.','Ce fichier n’a pas pu être joint.'],
 ATTACHMENT_UNAVAILABLE:['This saved file is missing or was changed outside DAKZO.','هذا الملف المحفوظ مفقود أو تغير خارج DAKZO.','Ce fichier enregistré est manquant ou a été modifié en dehors de DAKZO.'],
 ATTACHMENT_WRITE_FAILED:['The file could not be saved. Check free disk space.','تعذر حفظ الملف. تحقق من مساحة القرص المتاحة.','Le fichier n’a pas pu être enregistré. Vérifiez l’espace disque.'],
 ARTIFACT_WRITE_FAILED:['The file could not be saved. Check free disk space.','تعذر حفظ الملف. تحقق من مساحة القرص المتاحة.','Le fichier n’a pas pu être enregistré. Vérifiez l’espace disque.'],
 ARTIFACT_UNAVAILABLE:['This saved file is missing or was changed outside DAKZO.','هذا الملف المحفوظ مفقود أو تغير خارج DAKZO.','Ce fichier enregistré est manquant ou a été modifié en dehors de DAKZO.'],
 DOWNLOADS_UNAVAILABLE:['Your Downloads folder could not be opened.','تعذر فتح مجلد التنزيلات.','Votre dossier Téléchargements n’a pas pu être ouvert.'],DOWNLOAD_FAILED:['The file could not be saved to Downloads.','تعذر حفظ الملف في التنزيلات.','Le fichier n’a pas pu être enregistré dans Téléchargements.'],
 PROJECT_UNAVAILABLE:['This project folder cannot be opened. It may have moved or its drive is disconnected.','تعذر فتح مجلد المشروع. ربما نُقل أو فُصل القرص.','Ce dossier de projet ne peut pas être ouvert. Il a peut-être été déplacé ou son disque est déconnecté.'],
 PROJECT_PATH_REJECTED:['This folder cannot be used as a project. Choose an ordinary folder on this computer.','لا يمكن استخدام هذا المجلد كمشروع. اختر مجلدًا عاديًا على هذا الحاسوب.','Ce dossier ne peut pas servir de projet. Choisissez un dossier ordinaire sur cet ordinateur.'],
 PROJECT_ROOT_TOO_BROAD:['This folder is too broad. Choose the project folder itself, not a drive or your whole user folder.','هذا المجلد واسع جدًا. اختر مجلد المشروع نفسه، لا قرصًا أو مجلد المستخدم بالكامل.','Ce dossier est trop large. Choisissez le dossier du projet, pas un disque ni tout votre dossier utilisateur.'],
 FOLDER_UNAVAILABLE:['This folder cannot be opened.','تعذر فتح هذا المجلد.','Ce dossier ne peut pas être ouvert.'],
 PATH_REJECTED:['This path is outside the project or is not allowed.','هذا المسار خارج المشروع أو غير مسموح.','Ce chemin est en dehors du projet ou n’est pas autorisé.'],PATH_REDIRECT_REFUSED:['This path is a link to another place, so it was not opened.','هذا المسار رابط إلى مكان آخر، لذلك لم يُفتح.','Ce chemin est un lien vers un autre emplacement ; il n’a pas été ouvert.'],
 SECRET_FILE_REFUSED:['This file may hold passwords or keys, so DAKZO does not open it.','قد يحتوي هذا الملف على كلمات مرور أو مفاتيح، لذلك لا يفتحه DAKZO.','Ce fichier peut contenir des mots de passe ou des clés ; DAKZO ne l’ouvre pas.'],
 FILE_NOT_FOUND:['The file does not exist.','الملف غير موجود.','Le fichier n’existe pas.'],FILE_READ_FAILED:['The file could not be read.','تعذرت قراءة الملف.','Le fichier n’a pas pu être lu.'],NOT_TEXT:['This is not a text file.','هذا ليس ملفًا نصيًا.','Ce n’est pas un fichier texte.'],NOT_A_FILE:['This is not a file.','هذا ليس ملفًا.','Ce n’est pas un fichier.'],NOT_A_DIRECTORY:['This is not a folder.','هذا ليس مجلدًا.','Ce n’est pas un dossier.'],
 FILE_ALREADY_EXISTS:['The file already exists.','الملف موجود بالفعل.','Le fichier existe déjà.'],FILE_WRITE_FAILED:['The file could not be changed. It may be open in another program or read-only.','تعذر تغيير الملف. ربما يكون مفتوحًا في برنامج آخر أو للقراءة فقط.','Le fichier n’a pas pu être modifié. Il est peut-être ouvert dans un autre programme ou en lecture seule.'],
 FILE_CHANGED_SINCE_APPROVAL:['The file changed after you approved this edit, so nothing was written.','تغير الملف بعد موافقتك على هذا التعديل، لذلك لم يُكتب شيء.','Le fichier a changé après votre approbation ; rien n’a été écrit.'],FILE_CHANGED_SINCE_EDIT:['The file changed after this edit, so it was not undone.','تغير الملف بعد هذا التعديل، لذلك لم يتم التراجع.','Le fichier a changé après cette modification ; elle n’a pas été annulée.'],
 BACKUP_FAILED:['A backup could not be saved, so the file was not changed.','تعذر حفظ نسخة احتياطية، لذلك لم يتغير الملف.','Aucune sauvegarde n’a pu être enregistrée ; le fichier n’a pas été modifié.'],BACKUP_UNAVAILABLE:['The backup for this change is missing, so it cannot be undone here.','النسخة الاحتياطية لهذا التغيير مفقودة، لذلك لا يمكن التراجع عنه هنا.','La sauvegarde de cette modification est manquante ; elle ne peut pas être annulée ici.'],
 FIND_TEXT_EMPTY:['The model did not say which text to replace.','لم يحدد النموذج النص المراد استبداله.','Le modèle n’a pas indiqué le texte à remplacer.'],FIND_TEXT_NOT_FOUND:['The text to replace was not found in the file.','لم يُعثر على النص المراد استبداله في الملف.','Le texte à remplacer est introuvable dans le fichier.'],FIND_TEXT_NOT_UNIQUE:['The text to replace appears more than once in the file.','يظهر النص المراد استبداله أكثر من مرة في الملف.','Le texte à remplacer apparaît plusieurs fois dans le fichier.'],EDIT_CHANGES_NOTHING:['The edit would change nothing.','لن يغير التعديل شيئًا.','La modification ne changerait rien.'],LINE_RANGE_OUTSIDE_FILE:['The requested lines are outside the file.','الأسطر المطلوبة خارج الملف.','Les lignes demandées sont en dehors du fichier.'],
 SEARCH_QUERY_REJECTED:['Enter at least two characters to search.','أدخل حرفين على الأقل للبحث.','Saisissez au moins deux caractères pour rechercher.'],
 GIT_ELSEWHERE:['The Git data of this folder points to another computer. DAKZO does not follow that, because it could reveal your sign-in. Clone the project again instead.','تشير بيانات Git في هذا المجلد إلى جهاز آخر. لا يتبع DAKZO ذلك لأنه قد يكشف بيانات دخولك. استنسخ المشروع من جديد بدلًا من ذلك.','Les données Git de ce dossier renvoient à un autre ordinateur. DAKZO ne les suit pas, car cela pourrait révéler votre identifiant. Clonez plutôt le projet à nouveau.'],
 GIT_UNAVAILABLE:['Git is not installed or could not start.','Git غير مثبت أو تعذر تشغيله.','Git n’est pas installé ou n’a pas pu démarrer.'],GIT_TIMEOUT:['Git took too long and was stopped. Check your connection and Git sign-in.','استغرق Git وقتًا طويلًا وتم إيقافه. تحقق من الاتصال وتسجيل الدخول في Git.','Git a mis trop de temps et a été arrêté. Vérifiez votre connexion et votre identification Git.'],
 MEMORY_REJECTED:['Enter a memory of up to 2,000 characters.','أدخل ذكرى لا تتجاوز 2000 حرف.','Saisissez un souvenir de 2 000 caractères maximum.'],
 SCHEDULE_REJECTED:['Check the schedule name, request and time. Intervals must be at least 15 minutes.','تحقق من اسم الجدول والطلب والوقت. يجب ألا تقل الفترات عن 15 دقيقة.','Vérifiez le nom, la demande et l’heure. Les intervalles doivent être d’au moins 15 minutes.'],SCHEDULE_IN_PAST:['Choose a time in the future.','اختر وقتًا في المستقبل.','Choisissez une heure future.'],
 MODE_REJECTED:['This mode is not available.','هذا الوضع غير متاح.','Ce mode n’est pas disponible.'],SETTING_REJECTED:['This setting could not be saved.','تعذر حفظ هذا الإعداد.','Ce réglage n’a pas pu être enregistré.'],
 LINK_REJECTED:['This link is not a safe web address.','هذا الرابط ليس عنوان ويب آمنًا.','Ce lien n’est pas une adresse web sûre.'],LINK_OPEN_FAILED:['The browser could not be opened.','تعذر فتح المتصفح.','Le navigateur n’a pas pu être ouvert.'],
 IMPORT_NOT_RECOGNISED:['This file has no readable ChatGPT or Claude chats. Choose the export ZIP, or its conversations.json.','لا يحتوي هذا الملف على محادثات ChatGPT أو Claude قابلة للقراءة. اختر ملف التصدير ZIP أو conversations.json.','Ce fichier ne contient aucune discussion ChatGPT ou Claude lisible. Choisissez le ZIP d’export ou son conversations.json.'],
 IMPORT_NOTHING_SELECTED:['Select at least one chat.','اختر محادثة واحدة على الأقل.','Sélectionnez au moins une discussion.'],
 IMPORT_FAILED:['A chat could not be stored correctly and was not kept. Chats imported before it are kept.','تعذر حفظ محادثة بشكل صحيح ولم تُحفظ. تبقى المحادثات المستوردة قبلها.','Une discussion n’a pas pu être enregistrée correctement et n’a pas été gardée. Celles importées avant sont conservées.'],
 MEMORY_FILE_NOT_FOUND:['A listed file was not found in the project, or DAKZO may not read it. Check the path.','لم يُعثر على ملف مذكور في المشروع، أو لا يُسمح لـ DAKZO بقراءته. تحقق من المسار.','Un fichier indiqué est introuvable dans le projet, ou DAKZO ne peut pas le lire. Vérifiez le chemin.'],
 MEMORY_NEEDS_PROJECT:['Choose a project before linking files.','اختر مشروعًا قبل ربط الملفات.','Choisissez un projet avant de lier des fichiers.'],
 BROWSER_NOT_FOUND:['Microsoft Edge or Google Chrome was not found on this computer.','لم يُعثر على Microsoft Edge أو Google Chrome في هذا الكمبيوتر.','Microsoft Edge ou Google Chrome est introuvable sur cet ordinateur.'],
 BROWSER_ADDRESS_REJECTED:['Browser tests open only apps on this computer, such as http://localhost:5173.','اختبارات المتصفح تفتح فقط تطبيقات على هذا الكمبيوتر، مثل http://localhost:5173.','Les tests n’ouvrent que des applications de cet ordinateur, comme http://localhost:5173.'],
 BROWSER_STEP_REJECTED:['A test step was not usable. At most 20 steps to fill, click or expect text are allowed.','خطوة اختبار غير صالحة. يُسمح بـ 20 خطوة كحد أقصى للتعبئة أو النقر أو توقع نص.','Une étape est inutilisable. 20 étapes au plus : remplir, cliquer ou attendre un texte.'],
 BROWSER_START_FAILED:['The browser did not start.','لم يبدأ المتصفح.','Le navigateur n’a pas démarré.'],
 BROWSER_FAILED:['The browser stopped answering during the test.','توقف المتصفح عن الاستجابة أثناء الاختبار.','Le navigateur a cessé de répondre pendant le test.'],
 BROWSER_TIMEOUT:['The page took too long to answer.','استغرقت الصفحة وقتًا طويلًا للاستجابة.','La page a mis trop de temps à répondre.'],
 BROWSER_PAGE_UNREACHABLE:['Nothing answered at that address. Start the app first, then test again.','لا رد من هذا العنوان. شغّل التطبيق أولًا ثم أعد الاختبار.','Rien n’a répondu à cette adresse. Lancez d’abord l’application, puis recommencez.'],
 REVIEW_SECRET:['The change adds something that looks like a password or key.','يضيف التغيير ما يبدو أنه كلمة مرور أو مفتاح.','Le changement ajoute ce qui ressemble à un mot de passe ou une clé.'],
 REVIEW_MERGE:['The change adds unfinished merge markers.','يضيف التغيير علامات دمج غير مكتمل.','Le changement ajoute des marqueurs de fusion inachevée.'],
 REVIEW_UNREADABLE:['The reviewer did not give a usable answer.','لم يقدم المراجع إجابة صالحة.','Le relecteur n’a pas donné de réponse exploitable.'],
 REVIEW_TOO_SLOW:['The reviewer took longer than 10 minutes.','استغرق المراجع أكثر من 10 دقائق.','Le relecteur a mis plus de 10 minutes.'],
 APP_LOCKED:['DAKZO is locked. Unlock it first.','DAKZO مقفل. افتح القفل أولًا.','DAKZO est verrouillé. Déverrouillez-le d’abord.'],
 LOCK_WRONG:['That passcode is not right.','رمز المرور غير صحيح.','Ce code n’est pas correct.'],
 LOCK_WAIT:['Too many wrong tries. Wait a moment.','محاولات خاطئة كثيرة. انتظر قليلًا.','Trop d’essais erronés. Patientez un instant.'],
 LOCK_TOO_SHORT:['Use at least 6 characters.','استخدم 6 أحرف على الأقل.','Utilisez au moins 6 caractères.'],
 LOCK_NOT_SET:['Set a passcode in Settings first.','عيّن رمز مرور في الإعدادات أولًا.','Définissez d’abord un code dans les réglages.'],
 LOCK_FAILED:['The passcode could not be saved. Nothing was changed.','تعذر حفظ رمز المرور. لم يتغير شيء.','Le code n’a pas pu être enregistré. Rien n’a changé.'],
 CHECK_RUNNING:['A project is already being checked. Try again in a moment.','يجري فحص مشروع بالفعل. حاول بعد قليل.','Une vérification est déjà en cours. Réessayez dans un instant.'],
 CHECK_SERVICE_UNREACHABLE:['The online check did not get an answer. Earlier online results are kept.','لم يصل رد من التحقق عبر الإنترنت. تبقى النتائج السابقة.','La vérification en ligne n’a pas obtenu de réponse. Les résultats précédents sont conservés.'],
 CHECK_BUILDS_NOT_PUBLIC:['GitHub shows build results without sign-in only for public projects and pushed commits. Open the project on GitHub to see them.','يعرض GitHub نتائج البناء دون تسجيل دخول للمشاريع العامة والإيداعات المرفوعة فقط. افتح المشروع على GitHub لرؤيتها.','GitHub n’affiche les résultats de build sans connexion que pour les projets publics et les commits envoyés. Ouvrez le projet sur GitHub pour les voir.'],
 CHECK_TOO_MANY_FILES:['This project is very large, so only part of it was checked.','هذا المشروع كبير جدًا، لذلك فُحص جزء منه فقط.','Ce projet est très grand ; seule une partie a été vérifiée.'],
 NOT_FOUND:['This item no longer exists.','لم يعد هذا العنصر موجودًا.','Cet élément n’existe plus.'],
 ASSISTANT_STORE_FAILED:['Saved data could not be read or written. Check free disk space.','تعذرت قراءة البيانات المحفوظة أو كتابتها. تحقق من مساحة القرص المتاحة.','Les données enregistrées n’ont pas pu être lues ou écrites. Vérifiez l’espace disque.'],
 ASSISTANT_STORE_DAMAGED:['The saved chat file is damaged. It was left unchanged so that it can be recovered.','ملف المحادثات المحفوظ تالف. تُرك دون تغيير ليمكن استرداده.','Le fichier des discussions est endommagé. Il n’a pas été modifié afin de pouvoir être récupéré.'],
 RESCUE_FAILED:['That did not work. Nothing was changed. Check free disk space or choose another way.','لم ينجح ذلك. لم يتغير شيء. تحقق من مساحة القرص الحرة أو اختر طريقة أخرى.','Cela n’a pas fonctionné. Rien n’a changé. Vérifiez l’espace libre ou choisissez une autre façon.'],
 RESCUE_NOTHING_READABLE:['Nothing in the file can be read any more. Choose a backup.','لم يعد يمكن قراءة أي شيء في الملف. اختر نسخة احتياطية.','Plus rien n’est lisible dans ce fichier. Choisissez une sauvegarde.'],
 VAULT_LOCKED:['Your data is encrypted, and Windows does not recognise the account it belongs to.','بياناتك مشفرة، ولا يتعرف Windows على الحساب الذي تنتمي إليه.','Vos données sont chiffrées et Windows ne reconnaît pas le compte auquel elles appartiennent.'],
 VAULT_CODE_WRONG:['That is not the right recovery code. Check each letter.','هذا ليس رمز الاسترداد الصحيح. تحقق من كل حرف.','Ce n’est pas le bon code de secours. Vérifiez chaque lettre.'],
 VAULT_UNAVAILABLE:['Windows could not protect the key. Nothing was encrypted.','تعذر على Windows حماية المفتاح. لم يُشفَّر شيء.','Windows n’a pas pu protéger la clé. Rien n’a été chiffré.'],
 VAULT_FAILED:['The change did not work. Your data stayed readable for DAKZO. Check free disk space and try again.','لم ينجح التحويل. ما زال DAKZO قادرًا على قراءة بياناتك. تحقق من مساحة القرص الحرة وحاول مرة أخرى.','La conversion n’a pas fonctionné. DAKZO peut toujours lire vos données. Vérifiez l’espace disque et réessayez.'],
 VAULT_UNFINISHED:['Some files are still in use and were not changed yet. DAKZO continues at the next start.','ما زالت بعض الملفات قيد الاستخدام ولم تُحوَّل بعد. يتابع DAKZO عند التشغيل التالي.','Certains fichiers sont encore utilisés et n’ont pas été convertis. DAKZO continuera au prochain démarrage.'],
 VAULT_CHANGING:['DAKZO is still turning encryption off. Finish that first.','ما زال DAKZO يوقف التشفير. أكمل ذلك أولًا.','DAKZO est encore en train de désactiver le chiffrement. Terminez d’abord.'],
 VAULT_NO_ROOM:['There is not enough free disk space for a safe change. Nothing was changed.','لا توجد مساحة حرة كافية لتحويل آمن. لم يتغير شيء.','Il n’y a pas assez d’espace disque pour une conversion sûre. Rien n’a changé.'],
 BACKUP_NEEDS_PASSWORD:['Your data is encrypted. Choose a password for this copy so that another computer can open it.','بياناتك مشفرة. اختر كلمة مرور لهذه النسخة كي يتمكن حاسوب آخر من فتحها.','Vos données sont chiffrées. Choisissez un mot de passe pour cette copie afin qu’un autre ordinateur puisse l’ouvrir.'],
 OUTSIDE_NOT_THERE:['The folder for the second copies cannot be reached. Connect the disk; DAKZO tries again by itself.','تعذر الوصول إلى مجلد النسخ الثانية. صِل القرص، وسيحاول DAKZO مجددًا تلقائيًا.','Le dossier des deuxièmes copies est inaccessible. Branchez le disque ; DAKZO réessaie tout seul.'],
 OUTSIDE_FAILED:['The copy could not be written or checked there. Check the free space of that disk.','تعذرت كتابة النسخة هناك أو التحقق منها. تحقق من المساحة الحرة على ذلك القرص.','La copie n’a pas pu y être écrite ou vérifiée. Vérifiez l’espace libre de ce disque.'],
 OUTSIDE_SAME_PLACE:['This folder belongs to DAKZO itself. Choose one on another disk.','هذا المجلد تابع لـ DAKZO نفسه. اختر مجلدًا على قرص آخر.','Ce dossier appartient à DAKZO. Choisissez-en un sur un autre disque.'],
 OUTSIDE_OTHER_ACCOUNT:['Windows no longer knows the password for the second copies, for example under a new account. Choose the folder again.','لم يعد Windows يعرف كلمة مرور النسخ الثانية، مثلًا تحت حساب جديد. اختر المجلد من جديد.','Windows ne connaît plus le mot de passe des deuxièmes copies, par exemple sous un nouveau compte. Choisissez de nouveau le dossier.'],
 RULE_NEEDS_VALUE:['Say both what the rule is about and its value, or leave both empty.','اذكر موضوع القاعدة وقيمتها معًا، أو اترك كليهما فارغين.','Indiquez à la fois le sujet de la règle et sa valeur, ou laissez les deux vides.'],
 RULE_DAYS_WRONG:['Check the days of the rule. The last day must not be before the first.','تحقق من أيام القاعدة. يجب ألا يسبق اليوم الأخير اليوم الأول.','Vérifiez les dates de la règle. La dernière ne peut pas précéder la première.'],
 PACK_NEEDS_GIT:['Only a project with its own Git history can be saved as a file. Copy the folder instead.','لا يمكن حفظ مشروع كملف إلا إذا كان له سجل Git خاص به. انسخ المجلد بدلًا من ذلك.','Seul un projet avec son propre historique Git peut être enregistré en fichier. Copiez plutôt le dossier.'],
 PACK_SHALLOW:['Only part of this project’s history is on this computer, so the file could not be opened again. Copy the folder instead.','يوجد جزء فقط من سجل هذا المشروع على هذا الحاسوب، لذلك لن يمكن فتح الملف مجددًا. انسخ المجلد بدلًا من ذلك.','Seule une partie de l’historique de ce projet est sur cet ordinateur, le fichier ne pourrait donc pas être rouvert. Copiez plutôt le dossier.'],
 PACK_UNCOMMITTED:['Some changes are not committed.','بعض التغييرات غير مودعة.','Certaines modifications ne sont pas validées.'],
 PACK_FAILED:['The project file could not be made or opened. The project was not changed.','تعذر إنشاء ملف المشروع أو فتحه. لم يتغير المشروع.','Le fichier du projet n’a pas pu être créé ou ouvert. Le projet n’a pas été modifié.'],
 PROJECT_PATH_USED:['Another project already uses this folder.','يستخدم مشروع آخر هذا المجلد بالفعل.','Un autre projet utilise déjà ce dossier.'],
 PROJECT_OTHER_FOLDER:['This folder does not look like that project. Nothing was changed.','لا يبدو أن هذا المجلد يخص ذلك المشروع. لم يتغير شيء.','Ce dossier ne semble pas être ce projet. Rien n’a été modifié.'],
 MODEL_NOT_REMOVED:['Ollama did not remove the model.','لم يُزل Ollama النموذج.','Ollama n’a pas retiré le modèle.'],
 UPDATE_KEY_MISSING:['This build has no update key and accepts no update files.','لا يحتوي هذا الإصدار على مفتاح تحديث ولا يقبل ملفات تحديث.','Cette version n’a pas de clé de mise à jour et n’accepte aucun fichier de mise à jour.'],
 UPDATE_NOT_SIGNED:['This file is not signed with your update key. Do not use it.','هذا الملف غير موقّع بمفتاح التحديث الخاص بك. لا تستخدمه.','Ce fichier n’est pas signé avec votre clé de mise à jour. Ne l’utilisez pas.'],
 UPDATE_DAMAGED:['This update file is damaged or incomplete. Download it again.','ملف التحديث هذا تالف أو غير مكتمل. نزّله من جديد.','Ce fichier de mise à jour est abîmé ou incomplet. Téléchargez-le à nouveau.'],
 UPDATE_CHANGED:['The update file changed since it was shown. Look again first.','تغيّر ملف التحديث منذ عرضه. انظر من جديد أولًا.','Le fichier de mise à jour a changé depuis son affichage. Regardez à nouveau d’abord.'],
 UPDATE_NOT_NEWER:['This file does not hold the version you chose.','لا يحتوي هذا الملف على الإصدار الذي اخترته.','Ce fichier ne contient pas la version choisie.'],
 UPDATE_NOT_PREPARED:['The update could not be prepared. Check the free space. Nothing was changed.','تعذّر تجهيز التحديث. تحقق من المساحة الفارغة. لم يتغير شيء.','La mise à jour n’a pas pu être préparée. Vérifiez l’espace libre. Rien n’a changé.'],
 UPDATE_NOT_STARTED:['The installer did not start. This version and your data are unchanged.','لم يبدأ المثبّت. هذا الإصدار وبياناتك دون تغيير.','Le programme d’installation n’a pas démarré. Cette version et vos données sont inchangées.'],
 UPDATE_ONLY_WINDOWS:['Updates from a file work on Windows only.','التحديث من ملف يعمل على Windows فقط.','La mise à jour depuis un fichier fonctionne seulement sous Windows.'],
 UPDATE_NOT_INSTALLED:['This copy was not put here by the EXE installer, so it cannot be updated from a file. Use the new installer.','لم تُثبَّت هذه النسخة بمثبّت EXE، لذلك لا يمكن تحديثها من ملف. استخدم المثبّت الجديد.','Cette copie ne vient pas du programme d’installation EXE et ne peut pas être mise à jour depuis un fichier. Utilisez le nouveau programme d’installation.'],
 UPDATE_DATA_TOO_NEW:['That older version cannot read your data, and no copy from its time was kept. Nothing was changed.','لا يستطيع ذلك الإصدار الأقدم قراءة بياناتك، ولم تُحفظ نسخة من وقته. لم يتغير شيء.','Cette ancienne version ne peut pas lire vos données et aucune copie de son époque n’a été gardée. Rien n’a changé.'],
 WORKER_STOPPED:['The document reader failed several times and stays off. Open Connected applications and select Test it to start it again.','فشل قارئ المستندات عدة مرات وسيبقى متوقفًا. افتح التطبيقات المتصلة واختر «اختباره» لتشغيله من جديد.','Le lecteur de documents a échoué plusieurs fois et reste arrêté. Ouvrez Applications connectées et choisissez Le tester pour le relancer.'],WORKER_FAILED:['The document reader could not be started. Try again.','تعذر بدء تشغيل قارئ المستندات. حاول مرة أخرى.','Le lecteur de documents n’a pas pu démarrer. Réessayez.'],
 RESCUE_NOT_NEEDED:['The saved data opens normally.','تُفتح البيانات المحفوظة بشكل طبيعي.','Les données enregistrées s’ouvrent normalement.'],
 ASSISTANT_STORE_NEWER_VERSION:['These chats were saved by a newer version of DAKZO. Install the newer version.','حُفظت هذه المحادثات بإصدار أحدث من DAKZO. ثبّت الإصدار الأحدث.','Ces discussions ont été enregistrées par une version plus récente de DAKZO. Installez cette version.'],
 WORKER_START_FAILED:['The task could not start. Close other apps and try again.','تعذر بدء المهمة. أغلق تطبيقات أخرى وحاول مرة أخرى.','La tâche n’a pas pu démarrer. Fermez d’autres applications et réessayez.'],
 UNEXPECTED_ERROR:['Something unexpected went wrong. Try again.','حدث خطأ غير متوقع. حاول مرة أخرى.','Une erreur inattendue s’est produite. Réessayez.'],
};

/** Activity and approval text written by the engine, translated for display. `*` keeps the original value. */
export const TITLES:[string,string,string][]=`
Waiting for one of * parallel task slots|بانتظار أحد * خانات المهام المتوازية|En attente de l’un des * emplacements de tâches
Looking for “*” by meaning|البحث عن «*» حسب المعنى|Recherche de « * » par le sens
Continuing from the recorded steps|المتابعة من الخطوات المسجلة|Reprise à partir des étapes enregistrées
Waiting until another chat is done with this folder|بانتظار أن تنتهي محادثة أخرى من هذا المجلد|En attente qu’une autre discussion ait fini avec ce dossier
The folder is free|المجلد متاح|Le dossier est libre
Going on beside the other chat, as you asked|المتابعة إلى جانب المحادثة الأخرى كما طلبت|Poursuite à côté de l’autre discussion, comme demandé
Paused until the computer is free|متوقف مؤقتًا حتى يتفرغ الحاسوب|En pause jusqu’à ce que l’ordinateur soit libre
Let this task take more steps|السماح لهذه المهمة بخطوات إضافية|Autoriser des étapes supplémentaires pour cette tâche
It has used all its allowed steps. Its other permissions stay the same.|استخدمت كل خطواتها المسموح بها. تبقى أذوناتها الأخرى كما هي.|Elle a utilisé toutes ses étapes autorisées. Ses autres permissions ne changent pas.
Paused by you|أوقفته مؤقتًا|Mis en pause par vous
Opening the connected project|فتح المشروع المرتبط|Ouverture du projet connecté
Automatic mode chose Ask|اختار الوضع التلقائي: سؤال|Le mode automatique a choisi Demander
Automatic mode chose Plan|اختار الوضع التلقائي: تخطيط|Le mode automatique a choisi Planifier
Automatic mode chose Execute|اختار الوضع التلقائي: تنفيذ|Le mode automatique a choisi Exécuter
Automatic mode chose Review|اختار الوضع التلقائي: مراجعة|Le mode automatique a choisi Réviser
This model has no tool support|هذا النموذج لا يدعم الأدوات|Ce modèle ne prend pas en charge les outils
Reading uncommitted changes|قراءة التغييرات غير المودعة|Lecture des modifications non validées
Reading recent commits|قراءة الإيداعات الأخيرة|Lecture des commits récents
The model is thinking|النموذج يفكر|Le modèle réfléchit
The model described the work but used no tool|وصف النموذج العمل لكنه لم يستخدم أي أداة|Le modèle a décrit le travail sans utiliser d’outil
Asking the local model|سؤال النموذج المحلي|Interrogation du modèle local
Getting a further tool|الحصول على أداة إضافية|Obtention d’un outil supplémentaire
Continuing with the results|المتابعة بالنتائج|Poursuite avec les résultats
Selecting the AI model|اختيار نموذج الذكاء الاصطناعي|Choix du modèle d’IA
Using * saved memory|استخدام ذكرى محفوظة: *|Utilisation de * souvenir enregistré
Using * saved memories|استخدام * ذكريات محفوظة|Utilisation de * souvenirs enregistrés
Searching for “*”|البحث عن “*”|Recherche de « * »
Reading attachment *|قراءة المرفق *|Lecture de la pièce jointe *
Reading image *|قراءة الصورة *|Lecture de l’image *
Reading *|قراءة *|Lecture de *
Left out * older message(s)|استُبعدت * من الرسائل الأقدم|* anciens messages omis
Added instruction|تعليمات مضافة|Instruction ajoutée
Unavailable tool “*”|أداة غير متاحة “*”|Outil indisponible « * »
Saving *|حفظ *|Enregistrement de *
Suggesting something to remember|اقتراح شيء لتذكره|Suggestion d’un élément à mémoriser
Listing project files|عرض ملفات المشروع|Liste des fichiers du projet
Listing *|عرض *|Liste de *
Preparing new file *|تجهيز ملف جديد *|Préparation du nouveau fichier *
Preparing edit to *|تجهيز تعديل على *|Préparation de la modification de *
Creating *|إنشاء *|Création de *
Editing *|تعديل *|Modification de *
Create *|إنشاء *|Créer *
Edit *|تعديل *|Modifier *
Preparing a commit|تجهيز إيداع|Préparation d’un commit
Committing to *|الإيداع في *|Commit dans *
Commit * file(s) to *|إيداع * من الملفات في *|Commit de * fichier(s) dans *
Pushing *|دفع *|Push de *
Push * to origin|دفع * إلى المستودع البعيد|Push de * vers origin
Checking the project for an isolated run|فحص المشروع للتشغيل المعزول|Vérification du projet pour une exécution isolée
Run an isolated coding task|تشغيل مهمة برمجية معزولة|Exécuter une tâche de code isolée
Changes one file in your project. You can undo it.|يغير ملفًا واحدًا في مشروعك. يمكنك التراجع عنه.|Modifie un fichier de votre projet. Vous pouvez l’annuler.
Creates a local commit. Nothing is uploaded.|ينشئ إيداعًا محليًا. لا يُرفع أي شيء.|Crée un commit local. Rien n’est envoyé.
Uploads these commits to the remote repository. It cannot be undone from DAKZO.|يرفع هذه الإيداعات إلى المستودع البعيد. لا يمكن التراجع عن ذلك من DAKZO.|Envoie ces commits vers le dépôt distant. Cela ne peut pas être annulé depuis DAKZO.
Works on a disposable copy without network access. Your project files are not changed.|يعمل على نسخة مؤقتة دون اتصال بالشبكة. لا تتغير ملفات مشروعك.|Travaille sur une copie jetable sans accès réseau. Les fichiers de votre projet ne sont pas modifiés.
Covered by your permission for all edits in this task|مشمول بإذنك لجميع التعديلات في هذه المهمة|Couvert par votre autorisation pour toutes les modifications de cette tâche
Approval needed|الموافقة مطلوبة|Approbation requise
Task failed|فشلت المهمة|Échec de la tâche
Task finished|انتهت المهمة|Tâche terminée
Little disk space is left|بقيت مساحة قليلة على القرص|Il reste peu d’espace disque
Schedules and roadmaps wait until more is free.|تنتظر الجداول وخرائط الطريق حتى تتوفر مساحة أكبر.|Les planifications et feuilles de route attendent plus d’espace.
An interrupted task goes on|مهمة منقطعة تتابع|Une tâche interrompue reprend
Project folders are missing|مجلدات مشاريع مفقودة|Des dossiers de projet manquent
Open Settings, Moving to another computer, and choose where they are now.|افتح الإعدادات، الانتقال إلى حاسوب آخر، واختر مكانها الحالي.|Ouvrez Réglages, Changer d’ordinateur, et choisissez leur emplacement actuel.
The storage limit is passed|تم تجاوز حد التخزين|La limite de stockage est dépassée
Nothing was deleted. Settings, Backups, shows what can go.|لم يُحذف شيء. يعرض قسم النسخ الاحتياطية في الإعدادات ما يمكن الاستغناء عنه.|Rien n’a été supprimé. Dans Réglages, la partie Sauvegardes montre ce qui peut partir.
DAKZO was updated|تم تحديث DAKZO|DAKZO a été mis à jour
Your data is unchanged. A backup from before is under Settings.|بياناتك لم تتغير. توجد نسخة احتياطية سابقة في الإعدادات.|Vos données sont inchangées. Une sauvegarde d’avant se trouve dans les réglages.
DAKZO was not updated|لم يُحدَّث DAKZO|DAKZO n’a pas été mis à jour
The installer did not finish. This is still the version from before, with your data.|لم يكتمل المثبّت. هذا ما زال الإصدار السابق مع بياناتك.|L’installation n’est pas allée au bout. C’est toujours la version d’avant, avec vos données.
The document reader stopped working|توقف قارئ المستندات عن العمل|Le lecteur de documents ne fonctionne plus
Left out * saved solution(s)|استُبعدت * حلول محفوظة|* solutions enregistrées écartées
Work done overnight|العمل المنجز ليلًا|Travail effectué pendant la nuit
Finished: *. Failed: *. Waiting for you: *.|المنجزة: *. الفاشلة: *. بانتظارك: *.|Terminées : *. Échouées : *. En attente de vous : *.
Interrupted work|عمل متقطع|Travail interrompu
Saved data was rescued|أُنقذت البيانات المحفوظة|Les données enregistrées ont été sauvées
Everything could be read.|أمكنت قراءة كل شيء.|Tout a pu être lu.
Some data may be missing. The damaged file was kept.|قد تكون بعض البيانات مفقودة. احتُفظ بالملف التالف.|Des données peuvent manquer. Le fichier endommagé a été conservé.
Scheduled task skipped|تم تخطي مهمة مجدولة|Tâche planifiée ignorée
Scheduled task skipped, the same task is already running|تم تخطي المهمة المجدولة، المهمة نفسها قيد التشغيل|Tâche planifiée ignorée, la même est déjà en cours
Scheduled task did not start|لم تبدأ المهمة المجدولة|La tâche planifiée n’a pas démarré
* was due while DAKZO was closed.|حان موعد * أثناء إغلاق DAKZO.|* devait s’exécuter pendant que DAKZO était fermé.
* task(s) were still running when DAKZO closed. Their recorded activity is kept; use Continue to go on from there.|كانت * من المهام قيد التشغيل عند إغلاق DAKZO. احتُفظ بنشاطها المسجل؛ استخدم «متابعة» للإكمال من حيث توقفت.|* tâche(s) étaient en cours à la fermeture de DAKZO. Leur activité est conservée ; utilisez Continuer pour les reprendre.
Suggested by the assistant after a passed test|اقترحها المساعد بعد اختبار ناجح|Suggéré par l’assistant après un test réussi
Suggested by the assistant|اقترحها المساعد|Suggéré par l’assistant
Checking the protected rules with *|فحص القواعد المحمية بواسطة *|Contrôle des règles protégées avec *
Testing the migration *|اختبار الترحيل *|Test de la migration *
Solving conflicts in *|حل التعارضات في *|Résolution des conflits dans *
Waiting for the computer to cool down|انتظار أن يبرد الحاسوب|En attente du refroidissement de l’ordinateur
Checking the change for obvious mistakes|فحص التغيير بحثًا عن أخطاء واضحة|Contrôle du changement pour repérer les erreurs évidentes
Second review by *|مراجعة ثانية بواسطة *|Seconde relecture par *
Test a page in the browser|اختبار صفحة في المتصفح|Tester une page dans le navigateur
Testing a page in the browser|جارٍ اختبار صفحة في المتصفح|Test d’une page dans le navigateur
Refusing a browser test|رفض اختبار متصفح|Refus d’un test dans le navigateur
Runs these steps on an app on this computer, which may change that app's own data. The browser has an empty profile and cannot reach other sites.|ينفذ هذه الخطوات على تطبيق في هذا الكمبيوتر، وقد يغيّر ذلك بيانات ذلك التطبيق. للمتصفح ملف شخصي فارغ ولا يستطيع الوصول إلى مواقع أخرى.|Exécute ces étapes sur une application de cet ordinateur, ce qui peut modifier ses données. Le navigateur a un profil vide et ne peut pas atteindre d’autres sites.
Open a web page|فتح صفحة ويب|Ouvrir une page web
Reading a web page|قراءة صفحة ويب|Lecture d’une page web
Refusing a web address|رفض عنوان ويب|Refus d’une adresse web
Sends this address to that website. No cookies, files or chat text are sent.|يرسل هذا العنوان إلى ذلك الموقع. لا تُرسل ملفات تعريف ارتباط أو ملفات أو نص محادثة.|Envoie cette adresse au site. Aucun cookie, fichier ou texte de discussion n’est envoyé.
Saving roadmap “*”|حفظ خارطة الطريق «*»|Enregistrement de la feuille de route « * »
Suggesting a further step: *|اقتراح خطوة إضافية: *|Suggestion d’une étape supplémentaire : *
A roadmap step was suggested|اقتُرحت خطوة لخارطة الطريق|Une étape de feuille de route a été suggérée
Searching earlier chats for “*”|البحث في المحادثات السابقة عن «*»|Recherche de « * » dans les discussions précédentes
Roadmap finished|انتهت خارطة الطريق|Feuille de route terminée
Roadmap needs you|خارطة الطريق تحتاج إليك|La feuille de route a besoin de vous
The second place for backups could not be reached for days|تعذر الوصول إلى المكان الثاني للنسخ الاحتياطية منذ أيام|Le deuxième emplacement des sauvegardes est inaccessible depuis des jours
Automatic backup failed|فشل النسخ الاحتياطي التلقائي|Échec de la sauvegarde automatique
Left out * contradicting memories|استُبعدت * ذكريات متعارضة|* souvenirs contradictoires écartés
They are about something else, or they did not help before.|تتناول موضوعًا آخر، أو لم تُفد من قبل.|Elles traitent d’autre chose, ou n’ont pas aidé auparavant.
Choose which one is right on the Memory page.|اختر الصحيحة في صفحة الذاكرة.|Choisissez le bon sur la page Mémoire.
Project check|فحص المشروع|Vérification du projet
New problems in *: *|مشكلات جديدة في *: *|Nouveaux problèmes dans * : *
Daily summary|الملخص اليومي|Résumé quotidien
Completed: * · Not finished: * · Files changed: * · Blocked roadmaps: *|المكتملة: * · غير المكتملة: * · الملفات المتغيرة: * · خرائط الطريق المتوقفة: *|Terminées : * · Non terminées : * · Fichiers modifiés : * · Feuilles de route bloquées : *
Added by you|أضفتها أنت|Ajouté par vous
Rejected by you|رفضته أنت|Refusé par vous
Rejected by you: *|رفضته أنت: *|Refusé par vous : *
`.split('\n').filter(l=>l).map(l=>l.split('|') as [string,string,string]).concat(SERVICE_TITLES,WORK_TITLES);
