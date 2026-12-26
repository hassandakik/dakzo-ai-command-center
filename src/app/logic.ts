import type {Conversation,Message,Run,Summary} from './api.ts';

export const FINISHED=new Set(['completed','failed','cancelled','interrupted']);
export const isActive=(status:string|null|undefined)=>!!status&&!FINISHED.has(status);
export type Delta={conversation_id:string;message_id:string;text:string;length:number};

/** Adds only the part of streamed text that is not on screen yet; never guesses at a gap. */
export function applyDelta(conversation:Conversation,delta:Delta):{conversation:Conversation;gap:boolean}{
 if(conversation.id!==delta.conversation_id)return {conversation,gap:false};
 const index=conversation.messages.findIndex(m=>m.id===delta.message_id);
 const message=conversation.messages[index];
 if(!message)return {conversation,gap:true};
 if(message.role!=='assistant'||message.status!=='streaming')return {conversation,gap:false};
 if(!Number.isSafeInteger(delta.length)||delta.length<delta.text.length)return {conversation,gap:true};
 const start=delta.length-delta.text.length;
 if(start>message.content.length)return {conversation,gap:true};
 const overlap=Math.min(message.content.length-start,delta.text.length);
 if(message.content.slice(start,start+overlap)!==delta.text.slice(0,overlap))return {conversation,gap:true};
 if(message.content.length>=delta.length)return {conversation,gap:false};
 const messages=conversation.messages.slice();
 messages[index]={...message,content:message.content+delta.text.slice(overlap)};
 return {conversation:{...conversation,messages},gap:false};
}
/** A fetch that started before the newest streamed text must not shorten it. */
export function mergeConversation(old:Conversation|null,next:Conversation):Conversation{
 if(!old||old.id!==next.id)return next;
 const known=new Map(old.messages.map(m=>[m.id,m]));
 return {...next,messages:next.messages.map(m=>{
  const before=known.get(m.id);
  return m.status==='streaming'&&before&&before.content.length>m.content.length&&before.content.startsWith(m.content)?{...m,content:before.content}:m;
 })};
}
export function runFor(conversation:Conversation,message:Message):Run|undefined{return conversation.runs.find(r=>r.message_id===message.id)}

export function duration(ms:number):string{
 const s=Math.max(0,ms)/1000;
 if(s<10)return `${s.toFixed(1)}s`;
 if(s<60)return `${Math.floor(s)}s`;
 const m=Math.floor(s/60);
 return m<60?`${m}m ${Math.floor(s%60)}s`:`${Math.floor(m/60)}h ${m%60}m`;
}
export function bytes(n:number):string{
 if(n<1024)return `${n} B`;
 const units=['KB','MB','GB','TB'];let v=n,i=-1;
 do{v/=1024;i++}while(v>=1024&&i<units.length-1);
 return `${v<10?v.toFixed(1):Math.round(v)} ${units[i]}`;
}
export type Period='Today'|'Yesterday'|'Previous 7 days'|'Previous 30 days'|'Older';
export function groupByDay(items:Summary[],now:Date):[Period,Summary[]][]{
 const day=(offset:number)=>new Date(now.getFullYear(),now.getMonth(),now.getDate()-offset).getTime();
 const limits:[Period,number][]=[['Today',day(0)],['Yesterday',day(1)],['Previous 7 days',day(7)],['Previous 30 days',day(30)],['Older',-Infinity]];
 const groups=new Map<Period,Summary[]>();
 for(const item of items){
  const period=limits.find(([,start])=>item.updated_ms>=start)![0];
  groups.set(period,[...(groups.get(period)??[]),item]);
 }
 return limits.flatMap(([p])=>groups.has(p)?[[p,groups.get(p)!] as [Period,Summary[]]]:[]);
}
export function diffStat(diff:string):{added:number;removed:number}{
 let added=0,removed=0,oldLines=0,newLines=0;
 for(const line of diff.split('\n')){
  if(line.startsWith('diff --git ')){oldLines=newLines=0;continue}
  const hunk=/^@@ -\d+(?:,(\d+))? \+\d+(?:,(\d+))? @@/.exec(line);
  if(hunk){oldLines=Number(hunk[1]??1);newLines=Number(hunk[2]??1);continue}
  // Native edit summaries use an unbounded @@ line N @@ hunk.
  if(line==='@@'||/^@@ line \d+ @@/.test(line)){oldLines=newLines=Infinity;continue}
  if(oldLines>0||newLines>0){
   if(line.startsWith('+')&&newLines>0){added++;newLines--}
   else if(line.startsWith('-')&&oldLines>0){removed++;oldLines--}
   else if(line.startsWith(' ')&&oldLines>0&&newLines>0){oldLines--;newLines--}
  }else if(line.startsWith('+')&&!line.startsWith('+++'))added++;
  else if(line.startsWith('-')&&!line.startsWith('---'))removed++;
 }
 return {added,removed};
}
/** Text for speech: code, links and Markdown marks are not worth hearing. */
export function speakable(markdown:string):string{
 return markdown.replace(/```[\s\S]*?(```|$)/g,' ').replace(/`([^`]*)`/g,'$1').replace(/!?\[([^\]]*)\]\([^)]*\)/g,'$1').replace(/^[#>\-*\d.\s|]+/gm,'').replace(/[*_~|]/g,'').replace(/\s+/g,' ').trim();
}
export function speechLanguage(text:string,fallback:string):string{return /[\u0600-\u06ff]/.test(text)?'ar':fallback}
/** Dictated words after what is already written; only a new sentence gets a capital letter. */
export function dictated(text:string,words:string){
 const w=words.trim();if(!w)return text;
 const start=!text.trim()||/[.!?؟\n]\s*$/.test(text);
 return `${text}${!text||/\s$/.test(text)?'':' '}${start?w[0].toLocaleUpperCase()+w.slice(1):w}`;
}
