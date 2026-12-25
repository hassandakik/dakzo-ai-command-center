/** Texts of the online services. English | Arabic | French, joined into strings.ts. */
const table=(text:string)=>text.split('\n').filter(l=>l).map(l=>l.split('|') as [string,string,string]);
export const SERVICE_STRINGS=table(`
Online services|الخدمات عبر الإنترنت|Services en ligne
These services are simulated inside DAKZO. Nothing is sent to the internet, deployed or paid for.|هذه الخدمات محاكاة داخل DAKZO. لا يُرسل شيء إلى الإنترنت ولا يُنشر شيء ولا يُدفع أي مبلغ.|Ces services sont simulés dans DAKZO. Rien n’est envoyé sur Internet, déployé ou payé.
Add a project first|أضف مشروعًا أولًا|Ajoutez d’abord un projet
Waiting for your approval|بانتظار موافقتك|En attente de votre approbation
Your approval covers exactly what is shown here, once, within 24 hours.|تشمل موافقتك ما هو معروض هنا بالضبط، مرة واحدة، خلال 24 ساعة.|Votre approbation couvre exactement ce qui est affiché ici, une seule fois, pendant 24 heures.
Earlier changes|التغييرات السابقة|Modifications précédentes
Issue tracker|متتبع المهام|Suivi des tickets
Shows started roadmaps as milestones, their steps as issues, and important project findings. Pushed branches become pull requests.|يعرض خرائط الطريق التي بدأت كمراحل، وخطواتها كتذاكر، ونتائج فحص المشروع المهمة. وتصبح الفروع المرفوعة طلبات دمج.|Présente les feuilles de route démarrées comme jalons, leurs étapes comme tickets, et les résultats importants du contrôle. Les branches envoyées deviennent des demandes de fusion.
Include roadmaps and steps|تضمين خرائط الطريق والخطوات|Inclure les feuilles de route et leurs étapes
Include project findings|تضمين نتائج فحص المشروع|Inclure les résultats du contrôle
Compare now|قارن الآن|Comparer
Both sides match.|الجانبان متطابقان.|Les deux côtés correspondent.
Changes to approve: {n}|تغييرات تحتاج إلى موافقة: {n}|Modifications à approuver : {n}
News taken over from the tracker: {n}|مستجدات مأخوذة من المتتبع: {n}|Nouveautés reprises du suivi : {n}
Changed on both sides|تغيّر على الجانبين|Modifié des deux côtés
Deleted in the tracker|محذوف من المتتبع|Supprimé dans le suivi
Use the text from DAKZO|استخدام نص DAKZO|Utiliser le texte de DAKZO
Create it again|إنشاؤه من جديد|Le recréer
Last compared {time}|آخر مقارنة {time}|Dernière comparaison {time}
Nothing in the tracker yet|لا شيء في المتتبع بعد|Rien dans le suivi pour l’instant
Close in the tracker|إغلاق في المتتبع|Fermer dans le suivi
Reopen in the tracker|إعادة فتح في المتتبع|Rouvrir dans le suivi
Mark as merged|وضع علامة مدموج|Marquer comme fusionnée
Changed: {names}|تغيّر: {names}|Modifié : {names}
Create|إنشاء|Créer
Update|تحديث|Mettre à jour
Hosting|الاستضافة|Hébergement
Connect a hosting resource|ربط مورد استضافة|Connecter une ressource d’hébergement
Provider|المزوّد|Fournisseur
Can do: {names}|يستطيع: {names}|Permet : {names}
Not available there: {names}|غير متاح هناك: {names}|Non disponible : {names}
Address at the provider|العنوان لدى المزوّد|Adresse chez le fournisseur
For example {text}|مثال: {text}|Par exemple {text}
Used for|الاستخدام|Utilisation
This cannot be changed later, so production can never be treated as staging.|لا يمكن تغيير هذا لاحقًا، حتى لا تُعامل بيئة الإنتاج أبدًا كبيئة تجريبية.|Ce choix est définitif : la production ne peut ainsi jamais passer pour de la préproduction.
Branch it follows (optional)|الفرع الذي يتبعه (اختياري)|Branche suivie (facultatif)
Connect|ربط|Connecter
Disconnect|قطع الربط|Déconnecter
Disconnect this resource?|قطع ربط هذا المورد؟|Déconnecter cette ressource ?
DAKZO forgets it and its release history. The resource itself stays as it is.|ينسى DAKZO المورد وسجل إصداراته. يبقى المورد نفسه كما هو.|DAKZO l’oublie, ainsi que l’historique de ses versions. La ressource elle-même reste telle quelle.
Show logs|عرض السجلات|Afficher les journaux
Logs|السجلات|Journaux
The setting {name} is missing.|الإعداد {name} مفقود.|Le réglage {name} est absent.
The app does not listen on the port the provider expects.|لا يستمع التطبيق على المنفذ الذي يتوقعه المزوّد.|L’application n’écoute pas sur le port attendu par le fournisseur.
The app ran out of memory.|نفدت ذاكرة التطبيق.|L’application a manqué de mémoire.
The package {name} is used but not installed. This needs a change in the code.|الحزمة {name} مستخدمة لكنها غير مثبتة. يتطلب هذا تغييرًا في الشيفرة.|Le paquet {name} est utilisé mais pas installé. Il faut modifier le code.
A database migration failed. This needs a change in the code.|فشل ترحيل قاعدة البيانات. يتطلب هذا تغييرًا في الشيفرة.|Une migration de la base a échoué. Il faut modifier le code.
The log does not show a cause DAKZO knows.|لا يُظهر السجل سببًا يعرفه DAKZO.|Le journal ne montre aucune cause connue de DAKZO.
Deploy|نشر|Déployer
Deploy to {name}|النشر إلى {name}|Déployer sur {name}
Commit or branch|الإيداع أو الفرع|Commit ou branche
Commit|الإيداع|Commit
Empty means the current commit of the project.|تركه فارغًا يعني الإيداع الحالي للمشروع.|Vide : le commit actuel du projet.
Settings to change|الإعدادات المراد تغييرها|Réglages à modifier
Values are kept only until you decide and are never saved by DAKZO.|تُحفظ القيم حتى تقرر فقط ولا يخزنها DAKZO أبدًا.|Les valeurs ne sont gardées que jusqu’à votre décision et DAKZO ne les enregistre jamais.
Value|القيمة|Valeur
Add a setting|إضافة إعداد|Ajouter un réglage
Production accepts only a commit and settings that already ran healthy in staging.|لا يقبل الإنتاج إلا إيداعًا وإعدادات عملت بسلامة في البيئة التجريبية.|La production n’accepte qu’un commit et des réglages déjà éprouvés en préproduction.
Prepare deployment|تجهيز النشر|Préparer le déploiement
A deployment failed. Find the cause in the project and fix it:|فشل نشر. ابحث عن السبب في المشروع وأصلحه:|Un déploiement a échoué. Trouvez la cause dans le projet et corrigez-la :
Prepare the fix|تجهيز الإصلاح|Préparer la correction
Try the fix here|جرّب الإصلاح هنا|Essayer la correction ici
Fix it in a chat|إصلاحه في محادثة|Corriger dans une discussion
Practice a failure|محاكاة عطل|Simuler une panne
No failure|بلا عطل|Aucune panne
Remove|إزالة|Retirer
One name, or for example {text} for all branches below it.|اسم واحد، أو مثلًا {text} لكل الفروع تحته.|Un nom, ou par exemple {text} pour toutes les branches en dessous.
Restart|إعادة التشغيل|Redémarrer
Copy the database|نسخ قاعدة البيانات|Copier la base de données
Provider: stop deploying pushes|المزوّد: إيقاف نشر الدفعات|Fournisseur : ne plus déployer les envois
Provider: deploy every push|المزوّد: نشر كل دفعة|Fournisseur : déployer chaque envoi
The provider itself deploys every push to this branch to production. DAKZO refuses such pushes, because they would skip your approval.|ينشر المزوّد نفسه كل دفعة إلى هذا الفرع في الإنتاج. يرفض DAKZO هذه الدفعات لأنها تتجاوز موافقتك.|Le fournisseur déploie lui-même en production chaque envoi vers cette branche. DAKZO refuse ces envois, car ils contourneraient votre approbation.
Deploy confirmed pushes without asking|نشر الدفعات المؤكدة دون سؤال|Déployer les envois confirmés sans demander
Only here, only for {branch}. Secret settings are still asked for. Production always asks.|هنا فقط، وللفرع {branch} فقط. يُسأل دائمًا عن الإعدادات السرية. الإنتاج يسأل دائمًا.|Seulement ici et pour {branch}. Les réglages secrets restent soumis à approbation. La production demande toujours.
Deployed without asking, as you chose for this place.|نُشر دون سؤال، كما اخترت لهذا المكان.|Déployé sans demander, comme vous l’avez choisi pour cet endroit.
without asking, as you chose|دون سؤال، كما اخترت|sans demander, comme choisi
From|من|De
Back to|الرجوع إلى|Retour à
Settings that go back too|إعدادات ترجع أيضًا|Réglages également rétablis
Rehearsed in staging|جُرّب في البيئة التجريبية|Répété en préproduction
Not yet|ليس بعد|Pas encore
The earlier release answered correctly and the provider still has it. Changes to the database are not undone.|كان الإصدار السابق يستجيب بشكل صحيح ولا يزال المزوّد يحتفظ به. لا يتم التراجع عن تغييرات قاعدة البيانات.|La version précédente répondait correctement et le fournisseur l’a encore. Les modifications de la base ne sont pas annulées.
Rehearsal passed|نجحت التجربة|Répétition réussie
Check health now|فحص السلامة الآن|Vérifier l’état maintenant
Go back|الرجوع للسابق|Revenir en arrière
Rehearse going back|تجربة الرجوع|Répéter le retour en arrière
Allow emergency rollback|السماح برجوع طارئ|Autoriser le retour d’urgence
DAKZO may go back by itself if this release stops answering: {n} more, until {time}.|يمكن لـ DAKZO الرجوع من تلقاء نفسه إذا توقف هذا الإصدار عن الاستجابة: {n} متبقية، حتى {time}.|DAKZO peut revenir en arrière seul si cette version ne répond plus : encore {n}, jusqu’au {time}.
Withdraw|سحب الإذن|Retirer
Only for {name}, only back to the last release that answered correctly, and only while the current one does not. Everything else still asks you.|لـ {name} فقط، وإلى آخر إصدار استجاب بشكل صحيح فقط، وفقط ما دام الحالي لا يستجيب. كل ما عدا ذلك يسألك.|Seulement pour {name}, seulement vers la dernière version qui répondait correctement, et seulement tant que l’actuelle ne répond pas. Tout le reste vous est demandé.
How often|كم مرة|Combien de fois
For how many days|لكم يوم|Pendant combien de jours
Allow|السماح|Autoriser
with your advance permission|بإذنك المسبق|avec votre autorisation préalable
Replace the keys|استبدال المفاتيح|Remplacer les clés
Keys replaced. The old ones no longer work.|تم استبدال المفاتيح. لم تعد القديمة تعمل.|Clés remplacées. Les anciennes ne fonctionnent plus.
Each place has its own two keys. DAKZO and the chat look with one that cannot change anything; the other is used only while a change you allowed is carried out.|لكل موقع مفتاحان خاصان به. ينظر DAKZO والمحادثة بمفتاح لا يستطيع تغيير شيء، ولا يُستخدم الآخر إلا أثناء تنفيذ تغيير سمحت به.|Chaque emplacement a ses deux propres clés. DAKZO et la discussion consultent avec une clé qui ne peut rien modifier ; l’autre ne sert que pendant une modification que vous avez autorisée.
Email|البريد الإلكتروني|E-mail
To|إلى|À
Subject|الموضوع|Objet
New draft|مسودة جديدة|Nouveau brouillon
Change the draft|تعديل المسودة|Modifier le brouillon
Save draft|حفظ المسودة|Enregistrer le brouillon
Delete this draft?|حذف هذه المسودة؟|Supprimer ce brouillon ?
written in a chat|كُتبت في محادثة|écrit dans une discussion
Really sent|أُرسلت فعلًا|Vraiment envoyés
This is a real email. After your approval it is sent and cannot be called back.|هذه رسالة حقيقية. بعد موافقتك تُرسل ولا يمكن استرجاعها.|C’est un véritable e-mail. Après votre accord, il est envoyé et ne peut pas être rappelé.
Simulated: this reaches nobody.|محاكاة: لا تصل إلى أحد.|Simulation : cela n’atteint personne.
The chat can write drafts. Sending needs your approval of the exact text. Approved emails are really sent through Gmail.|تستطيع المحادثة كتابة المسودات. يحتاج الإرسال إلى موافقتك على النص بعينه. تُرسل الرسائل الموافق عليها فعلًا عبر Gmail.|La discussion peut rédiger des brouillons. L’envoi exige votre accord sur le texte exact. Les e-mails approuvés sont vraiment envoyés par Gmail.
Being sent. If this stays, DAKZO was closed meanwhile: look in the Sent folder of Gmail.|قيد الإرسال. إذا بقي هذا، فقد أُغلق DAKZO أثناء ذلك: انظر في مجلد المرسل في Gmail.|Envoi en cours. Si cela reste, DAKZO a été fermé entre-temps : regardez dans le dossier Envoyés de Gmail.
It is not certain that it was sent. Look in the Sent folder of Gmail before you write it again.|ليس مؤكدًا أنها أُرسلت. انظر في مجلد المرسل في Gmail قبل كتابتها مجددًا.|L’envoi n’est pas certain. Regardez dans le dossier Envoyés de Gmail avant de le réécrire.
Simulated outbox|صندوق صادر محاكى|Boîte d’envoi simulée
Sent with your advance permission|أُرسلت بإذنك المسبق|Envoyé avec votre autorisation préalable
Up to 10 plain addresses, separated by commas.|حتى 10 عناوين بسيطة تفصل بينها فواصل.|Jusqu’à 10 adresses simples, séparées par des virgules.
This text looks as if it contains a password or key. Read it closely.|يبدو أن هذا النص يحتوي على كلمة مرور أو مفتاح. اقرأه بعناية.|Ce texte semble contenir un mot de passe ou une clé. Lisez-le attentivement.
The chat can write drafts. Sending needs your approval of the exact text. Sent emails stay in a simulated outbox and reach nobody.|تستطيع المحادثة كتابة المسودات. يحتاج الإرسال إلى موافقتك على النص بعينه. تبقى الرسائل المرسلة في صندوق صادر محاكى ولا تصل إلى أحد.|La discussion peut rédiger des brouillons. L’envoi exige votre accord sur le texte exact. Les e-mails envoyés restent dans une boîte d’envoi simulée et n’atteignent personne.
Allow certain emails in advance|السماح مسبقًا برسائل معينة|Autoriser certains e-mails à l’avance
DAKZO may then send matching emails of this project without asking. Texts that look like a password or key still ask.|يستطيع DAKZO عندها إرسال رسائل هذا المشروع المطابقة دون سؤال. أما النصوص التي تبدو ككلمة مرور أو مفتاح فتظل بحاجة إلى سؤالك.|DAKZO peut alors envoyer les e-mails correspondants de ce projet sans demander. Les textes ressemblant à un mot de passe ou une clé demandent toujours.
Only to|إلى هؤلاء فقط|Uniquement à
Only if the subject begins with|فقط إذا بدأ الموضوع بـ|Uniquement si l’objet commence par
At least 5 characters, for example “Weekly report”.|5 أحرف على الأقل، مثل «Weekly report».|Au moins 5 caractères, par exemple « Weekly report ».
May be sent without asking: to {names}, subject beginning “{text}”, {n} more, until {time}.|يمكن الإرسال دون سؤال: إلى {names}، بموضوع يبدأ بـ«{text}»، {n} مرات أخرى، حتى {time}.|Envoi possible sans demander : à {names}, objet commençant par « {text} », encore {n}, jusqu’au {time}.
Acceptance|القبول|Réception
For systems built with DAKZO. Each requirement keeps its number for good. Everything below belongs to one commit. Once there are requirements, only the commit you accepted can go to production.|للأنظمة المبنية باستخدام DAKZO. يحتفظ كل متطلب برقمه دائمًا. كل ما يلي يخص إيداعًا واحدًا. ومتى وُجدت متطلبات، لا يصل إلى الإنتاج إلا الإيداع الذي قبلته.|Pour les systèmes créés avec DAKZO. Chaque exigence garde son numéro pour toujours. Tout ce qui suit concerne un seul commit. Dès qu’il y a des exigences, seul le commit que vous avez accepté peut aller en production.
business rule|قاعدة عمل|règle métier
No test names it yet|لا يذكره أي اختبار بعد|Aucun test ne la nomme encore
Retire|إيقاف|Retirer
Retire this requirement?|إيقاف هذا المتطلب؟|Retirer cette exigence ?
Its number stays taken and is never used again.|يبقى رقمه محجوزًا ولا يُستخدم مرة أخرى.|Son numéro reste pris et ne sera jamais réutilisé.
Retired: {n}|متوقفة: {n}|Retirées : {n}
Add a requirement|إضافة متطلب|Ajouter une exigence
Build them in a chat|بناؤها في محادثة|Les réaliser dans une discussion
Build these requirements in this project. Write at least one automated test for each, with its number in the test name, for example REQ-001. For every business rule also test the forbidden case and name that test like REQ-001-REFUSED. Let the tests write a JUnit XML report.|نفّذ هذه المتطلبات في هذا المشروع. اكتب اختبارًا آليًا واحدًا على الأقل لكل منها، ورقمه في اسم الاختبار، مثل REQ-001. ولكل قاعدة عمل اختبر أيضًا الحالة الممنوعة وسمِّ الاختبار مثل REQ-001-REFUSED. اجعل الاختبارات تكتب تقرير JUnit XML.|Réalise ces exigences dans ce projet. Écris au moins un test automatisé pour chacune, avec son numéro dans le nom du test, par exemple REQ-001. Pour chaque règle métier, teste aussi le cas interdit et nomme ce test comme REQ-001-REFUSED. Fais écrire aux tests un rapport JUnit XML.
This system has no business rules|لا يحتوي هذا النظام على قواعد عمل|Ce système n’a pas de règles métier
This is a business rule|هذه قاعدة عمل|C’est une règle métier
Rules decide what is allowed, for example who may see or change something.|تحدد القواعد ما هو مسموح، مثل من يمكنه رؤية شيء أو تغييره.|Les règles décident de ce qui est permis, par exemple qui peut voir ou modifier quelque chose.
Belongs to an earlier commit or requirement. Do it again.|يخص إيداعًا أو متطلبًا سابقًا. أعد تنفيذه.|Concerne un commit ou une exigence antérieurs. À refaire.
Tests name unknown requirements: {names}|تذكر الاختبارات متطلبات غير معروفة: {names}|Des tests nomment des exigences inconnues : {names}
Read a test report first.|اقرأ تقرير اختبار أولًا.|Lisez d’abord un rapport de tests.
Write down at least one requirement.|اكتب متطلبًا واحدًا على الأقل.|Notez au moins une exigence.
Every requirement needs a passing test with its number in the name.|يحتاج كل متطلب إلى اختبار ناجح يحمل رقمه في اسمه.|Chaque exigence doit avoir un test réussi portant son numéro.
Not reviewed yet.|لم تُراجع بعد.|Pas encore examinée.
The review found problems.|وجدت المراجعة مشكلات.|L’examen a trouvé des problèmes.
Tests failed, or none passed.|فشلت اختبارات، أو لم ينجح أي منها.|Des tests ont échoué, ou aucun n’a réussi.
Not checked yet.|لم يُفحص بعد.|Pas encore vérifié.
The project check found important problems or could not finish. See above.|وجد فحص المشروع مشكلات مهمة أو تعذر إكماله. انظر أعلاه.|La vérification du projet a trouvé des problèmes importants ou n’a pas pu se terminer. Voir plus haut.
Mark the business rules, or state that there are none, and read a test report.|حدد قواعد العمل أو صرّح بعدم وجودها، ثم اقرأ تقرير اختبار.|Marquez les règles métier, ou indiquez qu’il n’y en a pas, puis lisez un rapport de tests.
Every business rule needs two passing tests: one for the allowed case and one named {text} for the forbidden case.|تحتاج كل قاعدة عمل إلى اختبارين ناجحين: واحد للحالة المسموحة وآخر باسم {text} للحالة الممنوعة.|Chaque règle métier exige deux tests réussis : un pour le cas permis et un nommé {text} pour le cas interdit.
{n} passed, {f} failed, {k} skipped, read {time}|نجح {n}، فشل {f}، تُخطي {k}، قُرئ {time}|{n} réussis, {f} échoués, {k} ignorés, lu le {time}
Test report (JUnit XML) in this project|تقرير الاختبار (JUnit XML) في هذا المشروع|Rapport de tests (JUnit XML) dans ce projet
Read test report|قراءة تقرير الاختبار|Lire le rapport de tests
DAKZO reads the report your test tool wrote and does not run the tests here. It must be newer than the code.|يقرأ DAKZO التقرير الذي كتبته أداة الاختبار ولا يشغّل الاختبارات هنا. يجب أن يكون أحدث من الشيفرة.|DAKZO lit le rapport écrit par votre outil de test et ne lance pas les tests ici. Il doit être plus récent que le code.
You accepted commit {id} on {time}.|قبلت الإيداع {id} في {time}.|Vous avez accepté le commit {id} le {time}.
Your acceptance of {id} no longer covers the current state.|قبولك للإيداع {id} لم يعد يشمل الحالة الحالية.|Votre réception de {id} ne couvre plus l’état actuel.
Accept|قبول|Accepter
Accept this system?|قبول هذا النظام؟|Accepter ce système ?
You confirm that you tried commit {id} and that it does what the {n} requirements say.|تؤكد أنك جرّبت الإيداع {id} وأنه يفعل ما تنص عليه المتطلبات ({n}).|Vous confirmez avoir essayé le commit {id} et qu’il fait ce que disent les {n} exigences.
Review the architecture of this project. Do not change anything. Answer in four short parts: structure; data and who may see it; what happens on failures; outside services and packages. Name real problems with file and reason.|راجع بنية هذا المشروع دون تغيير أي شيء. أجب في أربعة أجزاء قصيرة: البنية؛ البيانات ومن يمكنه رؤيتها؛ ما يحدث عند الأعطال؛ الخدمات والحزم الخارجية. اذكر المشكلات الحقيقية مع الملف والسبب.|Examine l’architecture de ce projet sans rien modifier. Réponds en quatre parties courtes : structure ; données et qui peut les voir ; comportement en cas de panne ; services et paquets externes. Nomme les vrais problèmes avec le fichier et la raison.
What must be true|ما الذي يجب أن يتحقق|Ce qui doit être vrai
One sentence that a test can prove.|جملة واحدة يستطيع اختبار إثباتها.|Une phrase qu’un test peut prouver.
Review|مراجعة|Examiner
Architecture review|مراجعة البنية|Examen de l’architecture
Your own conclusion about commit {id}. A chat can prepare it, but it does not count as a review by someone independent.|استنتاجك أنت حول الإيداع {id}. تستطيع محادثة تحضيره، لكنه لا يُعد مراجعة من جهة مستقلة.|Votre propre conclusion sur le commit {id}. Une discussion peut la préparer, mais elle ne vaut pas un examen indépendant.
Prepare it in a chat|تحضيرها في محادثة|La préparer dans une discussion
It has problems|فيها مشكلات|Elle a des problèmes
It is sound|البنية سليمة|Elle est solide
No log lines|لا توجد أسطر في السجل|Aucune ligne de journal
`);
export const SERVICE_LABELS:Record<string,[string,string,string]>={
 issue:['Issue','تذكرة','Ticket'],milestone:['Milestone','مرحلة','Jalon'],pull_request:['Pull request','طلب دمج','Demande de fusion'],
 open:['Open','مفتوح','Ouvert'],closed:['Closed','مغلق','Fermé'],merged:['Merged','مدموج','Fusionné'],unknown:['Unknown','غير معروف','Inconnu'],
 field_title:['title','العنوان','titre'],field_body:['text','النص','texte'],field_state:['state','الحالة','état'],field_status:['progress','التقدم','avancement'],field_priority:['priority','الأولوية','priorité'],field_milestone:['milestone','المرحلة','jalon'],field_branch:['branch','الفرع','branche'],can_status:['status','الحالة','état'],can_releases:['release list','قائمة الإصدارات','liste des versions'],can_logs:['logs','السجلات','journaux'],can_deploy:['deploy','النشر','déploiement'],can_restore:['go back to a release','الرجوع إلى إصدار','retour à une version'],can_settings:['settings','الإعدادات','réglages'],can_restart:['restart','إعادة التشغيل','redémarrage'],can_snapshot:['database copy','نسخة من قاعدة البيانات','copie de la base'],
 env_development:['Development','تطوير','Développement'],env_staging:['Staging','بيئة تجريبية','Préproduction'],env_production:['Production','إنتاج','Production'],
 state_running:['Running','قيد التشغيل','En marche'],state_stopped:['Stopped','متوقف','Arrêté'],
 health_healthy:['answers correctly','يستجيب بشكل صحيح','répond correctement'],health_unhealthy:['does not answer correctly','لا يستجيب بشكل صحيح','ne répond pas correctement'],
 fault_missing_setting:['Missing setting','إعداد مفقود','Réglage absent'],fault_wrong_port:['Wrong port','منفذ خاطئ','Mauvais port'],fault_out_of_memory:['Out of memory','نفاد الذاكرة','Mémoire insuffisante'],fault_missing_module:['Missing package','حزمة مفقودة','Paquet absent'],fault_failed_migration:['Failed migration','ترحيل فاشل','Migration échouée'],fault_broken_now:['Live release stops answering','توقف الإصدار الحالي عن الاستجابة','La version en ligne ne répond plus'],fault_unhealthy:['App answers with errors','التطبيق يجيب بأخطاء','L’application répond par des erreurs'],
 release_building:['Building','قيد البناء','En construction'],release_live:['Live','يعمل الآن','En ligne'],release_failed:['Failed','فشل','Échec'],release_replaced:['Replaced','استُبدل','Remplacée'],release_rolled_back:['Rolled back','تم التراجع عنه','Annulée'],
 gate_requirements:['Requirements proven by tests','متطلبات مثبتة بالاختبارات','Exigences prouvées par des tests'],gate_architecture:['Architecture review','مراجعة البنية','Examen de l’architecture'],gate_tests:['Functional tests','الاختبارات الوظيفية','Tests fonctionnels'],gate_security:['Security check','فحص الأمان','Contrôle de sécurité'],gate_rules:['Business rules','قواعد العمل','Règles métier'],
 gate_ok:['Done','تم','Fait'],gate_missing:['Open','مفتوح','À faire'],gate_stale:['Outdated','قديم','Périmé'],gate_failed:['Not passed','لم ينجح','Non réussi'],
 proof_passed:['proven','مثبت','prouvée'],proof_failed:['test failed','فشل الاختبار','test échoué'],proof_untested:['not proven','غير مثبت','non prouvée'],
 review_structure:['Structure: are the parts and their tasks clear?','البنية: هل الأجزاء ومهامها واضحة؟','Structure : les parties et leurs rôles sont-ils clairs ?'],review_data:['Data: what is stored, and who may see it?','البيانات: ما الذي يُخزَّن ومن يمكنه رؤيته؟','Données : que conserve-t-on et qui peut le voir ?'],review_failures:['Failures: what happens when something breaks?','الأعطال: ماذا يحدث عند تعطل شيء؟','Pannes : que se passe-t-il quand quelque chose casse ?'],review_services:['Outside services and packages: are they needed and safe?','الخدمات والحزم الخارجية: هل هي ضرورية وآمنة؟','Services et paquets externes : sont-ils nécessaires et sûrs ?'],
 field_issue:['linked issue','التذكرة المرتبطة','ticket lié'],
};
export const SERVICE_ERRORS:Record<string,[string,string,string]>={
 SERVICE_ACTION_CHANGED:['The recorded change no longer matches what was approved. Nothing was done.','لم يعد التغيير المسجل مطابقًا لما تمت الموافقة عليه. لم يُنفذ شيء.','La modification enregistrée ne correspond plus à ce qui a été approuvé. Rien n’a été fait.'],
 HOSTING_UNSUPPORTED:['This provider cannot do that. Nothing was changed.','لا يستطيع هذا المزوّد فعل ذلك. لم يتغير شيء.','Ce fournisseur ne permet pas cela. Rien n’a été modifié.'],
 HOSTING_KEY_REFUSED:['The key for this resource does not allow that. Nothing was changed.','مفتاح هذا المورد لا يسمح بذلك. لم يتغير شيء.','La clé de cette ressource ne le permet pas. Rien n’a été modifié.'],
 HOSTING_TARGET_REJECTED:['Check the name and address. The address must have the form of the example.','تحقق من الاسم والعنوان. يجب أن يكون العنوان بصيغة المثال.','Vérifiez le nom et l’adresse. L’adresse doit avoir la forme de l’exemple.'],
 HOSTING_RESOURCE_TAKEN:['This resource is already connected.','هذا المورد مرتبط بالفعل.','Cette ressource est déjà connectée.'],
 HOSTING_ENVIRONMENT_DIFFERS:['The provider lists this resource under another environment. Choose that one.','يصنّف المزوّد هذا المورد ضمن بيئة أخرى. اختر تلك البيئة.','Le fournisseur classe cette ressource dans un autre environnement. Choisissez celui-là.'],
 HOSTING_NOT_FOUND:['The provider does not know this resource or release.','لا يعرف المزوّد هذا المورد أو الإصدار.','Le fournisseur ne connaît pas cette ressource ou cette version.'],
 HOSTING_ANSWER_UNREADABLE:['The provider gave an answer DAKZO does not understand.','أعطى المزوّد إجابة لا يفهمها DAKZO.','Le fournisseur a donné une réponse que DAKZO ne comprend pas.'],
 RELEASE_NOT_AUTOMATIC:['This always needs your approval, or a branch to follow first. Nothing was changed.','يحتاج هذا دائمًا إلى موافقتك، أو إلى فرع يتبعه أولًا. لم يتغير شيء.','Cela exige toujours votre approbation, ou d’abord une branche à suivre. Rien n’a été modifié.'],
 ROLLBACK_NOTHING_BEFORE:['There is no earlier release that answered correctly and that the provider still has.','لا يوجد إصدار سابق استجاب بشكل صحيح ولا يزال لدى المزوّد.','Aucune version antérieure n’a répondu correctement tout en étant encore chez le fournisseur.'],
 ROLLBACK_CHANGED:['The releases changed since this plan was made. Nothing was done; make a new plan.','تغيرت الإصدارات منذ وضع هذه الخطة. لم يُنفذ شيء؛ ضع خطة جديدة.','Les versions ont changé depuis ce plan. Rien n’a été fait ; préparez un nouveau plan.'],
 ROLLBACK_REHEARSE_ELSEWHERE:['Rehearse in staging, not in production.','جرّب في البيئة التجريبية وليس في الإنتاج.','Répétez en préproduction, pas en production.'],
 ROLLBACK_REHEARSAL_FAILED:['The app did not answer correctly during the rehearsal.','لم يستجب التطبيق بشكل صحيح أثناء التجربة.','L’application n’a pas répondu correctement pendant la répétition.'],
 ROLLBACK_NOT_REHEARSED:['First rehearse going back in staging at the same provider.','جرّب الرجوع أولًا في البيئة التجريبية لدى المزوّد نفسه.','Répétez d’abord le retour en arrière en préproduction chez le même fournisseur.'],
 GRANT_REJECTED:['Choose 1 to 3 uses and 1 to 30 days.','اختر من 1 إلى 3 مرات ومن 1 إلى 30 يومًا.','Choisissez 1 à 3 utilisations et 1 à 30 jours.'],
 GRANT_NOT_VALID:['The advance permission does not cover this. It waits for your approval.','الإذن المسبق لا يشمل هذا. بانتظار موافقتك.','L’autorisation préalable ne couvre pas cela. En attente de votre approbation.'],
 RELEASE_NEEDS_STAGING:['Production needs a release with the same commit and settings that ran healthy in staging first.','يحتاج الإنتاج أولًا إلى إصدار بالإيداع والإعدادات نفسها عمل بسلامة في البيئة التجريبية.','La production exige d’abord une version avec le même commit et les mêmes réglages, éprouvée en préproduction.'],
 RELEASE_REVISION_UNKNOWN:['This commit or branch does not exist in the project.','هذا الإيداع أو الفرع غير موجود في المشروع.','Ce commit ou cette branche n’existe pas dans le projet.'],
 RELEASE_SETTINGS_REJECTED:['Setting names use capital letters, digits and underscores, and every setting needs a value.','تُكتب أسماء الإعدادات بأحرف كبيرة وأرقام وشرطات سفلية، ويحتاج كل إعداد إلى قيمة.','Les noms de réglages utilisent des majuscules, des chiffres et des tirets bas, et chacun exige une valeur.'],
 RELEASE_VALUES_GONE:['The typed values are no longer in memory. Prepare the deployment again. Nothing was changed.','لم تعد القيم المكتوبة في الذاكرة. جهّز النشر من جديد. لم يتغير شيء.','Les valeurs saisies ne sont plus en mémoire. Préparez à nouveau le déploiement. Rien n’a été modifié.'],
 HOSTING_KEY_MISSING:['The keys for this resource are not on this computer, for example after restoring a backup. Choose “Replace the keys” in its options.','مفاتيح هذا المورد غير موجودة على هذا الكمبيوتر، مثلًا بعد استعادة نسخة احتياطية. اختر «استبدال المفاتيح» من خياراته.','Les clés de cette ressource ne sont pas sur cet ordinateur, par exemple après la restauration d’une sauvegarde. Choisissez « Remplacer les clés » dans ses options.'],
 HOSTING_KEY_NOT_SAVED:['The keys could not be saved. Check the free disk space.','تعذر حفظ المفاتيح. تحقق من المساحة الحرة على القرص.','Les clés n’ont pas pu être enregistrées. Vérifiez l’espace disque libre.'],
 EMAIL_ADDRESS_REJECTED:['Use 1 to 10 plain addresses such as name@example.com.','استخدم من 1 إلى 10 عناوين بسيطة مثل name@example.com.','Utilisez de 1 à 10 adresses simples comme name@example.com.'],
 EMAIL_TEXT_REJECTED:['The subject must be one line of at most 200 characters, and neither subject nor text may be empty or contain invisible characters.','يجب أن يكون الموضوع سطرًا واحدًا لا يتجاوز 200 حرف، وألا يكون الموضوع أو النص فارغًا أو محتويًا على أحرف غير مرئية.','L’objet doit tenir sur une ligne de 200 caractères au plus ; ni l’objet ni le texte ne peuvent être vides ou contenir des caractères invisibles.'],
 EMAIL_ALREADY_SENT:['This email was already sent or no longer exists.','أُرسلت هذه الرسالة من قبل أو لم تعد موجودة.','Cet e-mail a déjà été envoyé ou n’existe plus.'],
 EMAIL_KEY_SHAPE:['This is not an app password. It has 16 small letters. Do not use your normal password.','هذه ليست كلمة مرور تطبيق. تتكون من 16 حرفًا صغيرًا. لا تستخدم كلمة مرورك العادية.','Ce n’est pas un mot de passe d’application. Il a 16 lettres minuscules. N’utilisez pas votre mot de passe habituel.'],
 EMAIL_KEY_REFUSED:['Gmail refused the address or app password. Nothing was sent.','رفض Gmail العنوان أو كلمة مرور التطبيق. لم يُرسل شيء.','Gmail a refusé l’adresse ou le mot de passe d’application. Rien n’a été envoyé.'],
 EMAIL_KEY_MISSING:['The app password for this address is missing. Connect Gmail again.','كلمة مرور التطبيق لهذا العنوان مفقودة. صِل Gmail مجددًا.','Le mot de passe d’application de cette adresse manque. Reliez Gmail à nouveau.'],
 EMAIL_NOT_REACHABLE:['Gmail cannot be reached. Nothing was sent; the draft is still there.','تعذر الوصول إلى Gmail. لم يُرسل شيء؛ والمسودة ما زالت موجودة.','Gmail est injoignable. Rien n’a été envoyé ; le brouillon est toujours là.'],
 EMAIL_TRY_LATER:['Gmail does not take emails at the moment. Nothing was sent; try again later.','لا يقبل Gmail الرسائل حاليًا. لم يُرسل شيء؛ حاول لاحقًا.','Gmail n’accepte pas d’e-mails pour le moment. Rien n’a été envoyé ; réessayez plus tard.'],
 EMAIL_LIMIT_REACHED:['The daily limit of Gmail is reached. Nothing was sent.','بُلغ الحد اليومي لـ Gmail. لم يُرسل شيء.','La limite quotidienne de Gmail est atteinte. Rien n’a été envoyé.'],
 EMAIL_RECIPIENT_REFUSED:['Gmail refused one of the addresses. Nobody got the email.','رفض Gmail أحد العناوين. لم تصل الرسالة إلى أحد.','Gmail a refusé une des adresses. Personne n’a reçu l’e-mail.'],
 EMAIL_REFUSED:['Gmail did not accept the email. Nothing was sent.','لم يقبل Gmail الرسالة. لم يُرسل شيء.','Gmail n’a pas accepté l’e-mail. Rien n’a été envoyé.'],
 EMAIL_UNSURE:['The connection broke. The email may have been sent. Look in the Sent folder of Gmail.','انقطع الاتصال. ربما أُرسلت الرسالة. انظر في مجلد المرسل في Gmail.','La connexion a été coupée. L’e-mail est peut-être parti. Regardez dans le dossier Envoyés de Gmail.'],
 EMAIL_GRANT_REJECTED:['Name how the subject begins with at least 5 characters, 1 to 20 uses and 1 to 30 days.','حدد بداية الموضوع بخمسة أحرف على الأقل، ومن 1 إلى 20 مرة، ومن 1 إلى 30 يومًا.','Indiquez un début d’objet d’au moins 5 caractères, 1 à 20 utilisations et 1 à 30 jours.'],
 DELIVERY_NEEDS_GIT:['Acceptance needs a Git project with at least one commit, so that everything belongs to one exact state.','يحتاج القبول إلى مشروع Git فيه إيداع واحد على الأقل، ليخص كل شيء حالة محددة واحدة.','La réception exige un projet Git avec au moins un commit, pour que tout concerne un état précis.'],
 DELIVERY_UNCOMMITTED:['Commit the changed files first. Only committed work can be reviewed and accepted.','أودع الملفات المتغيرة أولًا. لا يمكن مراجعة وقبول إلا العمل المودَع.','Validez d’abord les fichiers modifiés. Seul un travail validé peut être examiné et accepté.'],
 DELIVERY_TEXT_REJECTED:['Write between 5 and 2000 characters. A project can hold 500 requirements.','اكتب ما بين 5 و2000 حرف. يتسع المشروع لـ500 متطلب.','Écrivez entre 5 et 2000 caractères. Un projet peut contenir 500 exigences.'],
 DELIVERY_HAS_RULES:['Some requirements are marked as business rules.','بعض المتطلبات محددة كقواعد عمل.','Certaines exigences sont marquées comme règles métier.'],
 DELIVERY_REVIEW_INCOMPLETE:['Write at least 10 characters for each of the four points.','اكتب 10 أحرف على الأقل لكل من النقاط الأربع.','Écrivez au moins 10 caractères pour chacun des quatre points.'],
 DELIVERY_REPORT_UNREADABLE:['This is not a complete JUnit XML report.','هذا ليس تقرير JUnit XML مكتملًا.','Ce n’est pas un rapport JUnit XML complet.'],
 DELIVERY_REPORT_OLD:['Code was changed after this report was written. Run the tests again.','تغيرت الشيفرة بعد كتابة هذا التقرير. شغّل الاختبارات من جديد.','Du code a changé après l’écriture de ce rapport. Relancez les tests.'],
 DELIVERY_NOT_READY:['Not every point above is done.','لم تكتمل كل النقاط أعلاه.','Tous les points ci-dessus ne sont pas faits.'],
 DELIVERY_CHANGED:['Something changed since you looked. Look again before accepting.','تغير شيء منذ أن نظرت. انظر مرة أخرى قبل القبول.','Quelque chose a changé depuis. Regardez à nouveau avant d’accepter.'],
 DELIVERY_NOT_ACCEPTED:['This project has requirements, so production takes only the commit you accepted. Open the project and finish “Acceptance” first.','لهذا المشروع متطلبات، لذلك لا يقبل الإنتاج إلا الإيداع الذي قبلته. افتح المشروع وأكمل «القبول» أولًا.','Ce projet a des exigences : la production ne prend que le commit que vous avez accepté. Ouvrez le projet et terminez d’abord la « Réception ».'],
 SERVICE_UNSUPPORTED:['This service does not offer that.','هذه الخدمة لا توفر ذلك.','Ce service ne propose pas cela.'],
};
export const SERVICE_TITLES=table(`
Update the issue tracker: * change(s)|تحديث متتبع المهام: * من التغييرات|Mettre à jour le suivi des tickets : * modification(s)
Deploy * to *|نشر * إلى *|Déployer * sur *
Restart *|إعادة تشغيل *|Redémarrer *
Copy the database *|نسخ قاعدة البيانات *|Copier la base de données *
Go back to the previous release of *|الرجوع إلى الإصدار السابق من *|Revenir à la version précédente de *
Rehearse going back on *|تجربة الرجوع على *|Répéter le retour en arrière sur *
Went back to the previous release|تم الرجوع إلى الإصدار السابق|Retour à la version précédente effectué
Going back did not help|لم يفد الرجوع|Le retour en arrière n’a rien résolu
Going back did not start|لم يبدأ الرجوع|Le retour en arrière n’a pas démarré
Looking at the hosting, read-only|النظر إلى الاستضافة، للقراءة فقط|Consultation de l’hébergement, en lecture seule
Send an email to *|إرسال رسالة إلى *|Envoyer un e-mail à *
Writing an email draft|كتابة مسودة رسالة|Rédaction d’un brouillon d’e-mail
Deployment failed|فشل النشر|Échec du déploiement
A release does not answer correctly|إصدار لا يستجيب بشكل صحيح|Une version ne répond pas correctement
`);
