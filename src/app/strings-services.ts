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
Where this project runs. Looking at it uses a key that cannot change anything.|حيث يعمل هذا المشروع. الاطلاع عليه يستخدم مفتاحًا لا يمكنه تغيير أي شيء.|Là où ce projet fonctionne. La consultation utilise une clé qui ne peut rien modifier.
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
No log lines|لا توجد أسطر في السجل|Aucune ligne de journal
`);
export const SERVICE_LABELS:Record<string,[string,string,string]>={
 issue:['Issue','تذكرة','Ticket'],milestone:['Milestone','مرحلة','Jalon'],pull_request:['Pull request','طلب دمج','Demande de fusion'],
 open:['Open','مفتوح','Ouvert'],closed:['Closed','مغلق','Fermé'],merged:['Merged','مدموج','Fusionné'],unknown:['Unknown','غير معروف','Inconnu'],
 field_title:['title','العنوان','titre'],field_body:['text','النص','texte'],field_state:['state','الحالة','état'],field_status:['progress','التقدم','avancement'],field_priority:['priority','الأولوية','priorité'],field_milestone:['milestone','المرحلة','jalon'],field_branch:['branch','الفرع','branche'],can_status:['status','الحالة','état'],can_releases:['release list','قائمة الإصدارات','liste des versions'],can_logs:['logs','السجلات','journaux'],can_deploy:['deploy','النشر','déploiement'],can_restore:['go back to a release','الرجوع إلى إصدار','retour à une version'],can_settings:['settings','الإعدادات','réglages'],can_restart:['restart','إعادة التشغيل','redémarrage'],can_snapshot:['database copy','نسخة من قاعدة البيانات','copie de la base'],
 env_development:['Development','تطوير','Développement'],env_staging:['Staging','بيئة تجريبية','Préproduction'],env_production:['Production','إنتاج','Production'],
 state_running:['Running','قيد التشغيل','En marche'],state_stopped:['Stopped','متوقف','Arrêté'],
 release_building:['Building','قيد البناء','En construction'],release_live:['Live','يعمل الآن','En ligne'],release_failed:['Failed','فشل','Échec'],release_replaced:['Replaced','استُبدل','Remplacée'],release_rolled_back:['Rolled back','تم التراجع عنه','Annulée'],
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
 SERVICE_UNSUPPORTED:['This service does not offer that.','هذه الخدمة لا توفر ذلك.','Ce service ne propose pas cela.'],
};
export const SERVICE_TITLES=table(`
Update the issue tracker: * change(s)|تحديث متتبع المهام: * من التغييرات|Mettre à jour le suivi des tickets : * modification(s)
`);
