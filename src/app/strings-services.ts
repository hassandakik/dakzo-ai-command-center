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
`);
export const SERVICE_LABELS:Record<string,[string,string,string]>={
 issue:['Issue','تذكرة','Ticket'],milestone:['Milestone','مرحلة','Jalon'],pull_request:['Pull request','طلب دمج','Demande de fusion'],
 open:['Open','مفتوح','Ouvert'],closed:['Closed','مغلق','Fermé'],merged:['Merged','مدموج','Fusionné'],unknown:['Unknown','غير معروف','Inconnu'],
 field_title:['title','العنوان','titre'],field_body:['text','النص','texte'],field_state:['state','الحالة','état'],field_status:['progress','التقدم','avancement'],field_priority:['priority','الأولوية','priorité'],field_milestone:['milestone','المرحلة','jalon'],field_branch:['branch','الفرع','branche'],field_issue:['linked issue','التذكرة المرتبطة','ticket lié'],
};
export const SERVICE_ERRORS:Record<string,[string,string,string]>={
 SERVICE_ACTION_CHANGED:['The recorded change no longer matches what was approved. Nothing was done.','لم يعد التغيير المسجل مطابقًا لما تمت الموافقة عليه. لم يُنفذ شيء.','La modification enregistrée ne correspond plus à ce qui a été approuvé. Rien n’a été fait.'],
 SERVICE_UNSUPPORTED:['This service does not offer that.','هذه الخدمة لا توفر ذلك.','Ce service ne propose pas cela.'],
};
export const SERVICE_TITLES=table(`
Update the issue tracker: * change(s)|تحديث متتبع المهام: * من التغييرات|Mettre à jour le suivi des tickets : * modification(s)
`);
