/** Reads and writes calendar files (.ics, RFC 5545). What cannot be kept is counted, not hidden. */
export type Repeat={every:'day'|'week'|'month'|'year';interval:number;count:number|null;until_ms:number|null;days:number[];on?:[number,number][];dates?:number[];pos?:number[];months?:number[]};
export type CalendarEvent={uid:string|null;title:string;start_ms:number;end_ms:number;all_day:boolean;place:string;note:string;remind:number|null;repeat:Repeat|null;except:number[];moved?:OneDate[]};
/** A single date of a repeat that is different; `at_ms` is the time it would have had. */
export type OneDate={at_ms:number}&Pick<CalendarEvent,'title'|'start_ms'|'end_ms'|'all_day'|'place'|'note'|'remind'>;
export type Read={events:CalendarEvent[];zones:string[];rules:number;skipped:number;alarms?:number};
type Line={name:string;params:Record<string,string>;value:string};
const DAYS=['MO','TU','WE','TH','FR','SA','SU'];
/** Names that Windows and Outlook use for time zones. */
const WINDOWS:Record<string,string>={'UTC':'UTC','GMT Standard Time':'Europe/London','W. Europe Standard Time':'Europe/Berlin','Romance Standard Time':'Europe/Paris','Central Europe Standard Time':'Europe/Budapest','Central European Standard Time':'Europe/Warsaw','E. Europe Standard Time':'Europe/Chisinau','FLE Standard Time':'Europe/Helsinki','GTB Standard Time':'Europe/Bucharest','Turkey Standard Time':'Europe/Istanbul','Eastern Standard Time':'America/New_York','Central Standard Time':'America/Chicago','Mountain Standard Time':'America/Denver','Pacific Standard Time':'America/Los_Angeles','Arab Standard Time':'Asia/Riyadh','Arabian Standard Time':'Asia/Dubai','Middle East Standard Time':'Asia/Beirut','Jordan Standard Time':'Asia/Amman','Syria Standard Time':'Asia/Damascus','Egypt Standard Time':'Africa/Cairo','Morocco Standard Time':'Africa/Casablanca','W. Central Africa Standard Time':'Africa/Algiers','India Standard Time':'Asia/Kolkata'};
export const here=()=>Intl.DateTimeFormat().resolvedOptions().timeZone;
const formats=new Map<string,Intl.DateTimeFormat>();
/** The wall clock in a zone at one moment, as if it were UTC. */
function wall(ms:number,zone:string){
 let f=formats.get(zone);if(!f){f=new Intl.DateTimeFormat('en-US',{timeZone:zone,hourCycle:'h23',year:'numeric',month:'numeric',day:'numeric',hour:'numeric',minute:'numeric',second:'numeric'});formats.set(zone,f)}
 const p=Object.fromEntries(f.formatToParts(ms).map(x=>[x.type,Number(x.value)]));return Date.UTC(p.year,p.month-1,p.day,p.hour,p.minute,p.second);
}
/** The moment at which the clock of a zone shows this time. */
export function moment(clock:number,zone:string){
 // Sample offsets on both sides of a possible transition. RFC 5545 uses
 // the first occurrence in a fold and the pre-transition offset in a gap.
 const second=Math.floor(clock/1000)*1000,span=36*3_600_000;
 const candidates=[...new Set([-span,0,span].map(delta=>{
  const probe=second+delta;return second-(wall(probe,zone)-probe);
 }))].sort((a,b)=>a-b);
 const exact=candidates.find(ms=>wall(ms,zone)===second);
 const after=candidates.map(ms=>({ms,clock:wall(ms,zone)})).filter(x=>x.clock>second).sort((a,b)=>a.clock-b.clock)[0];
 return (exact??after?.ms??candidates[candidates.length-1])+clock-second;
}
const known=(name:string)=>{const zone=WINDOWS[name]??name.replace(/^\/[^/]+\/[^/]+\//,'');try{new Intl.DateTimeFormat('en',{timeZone:zone});return zone}catch{return null}};
function lines(text:string,completeSnapshot=false):Line[]{
 return text.replace(/\r?\n[ \t]/g,'').split(/\r?\n/).filter(Boolean).flatMap(l=>{
  const m=/^([A-Za-z0-9-]+)((?:;[^=;:]+=(?:"[^"]*"|[^;:"]*)(?:,(?:"[^"]*"|[^;:",]*))*)*):(.*)$/s.exec(l);if(!m){
   // A malformed boundary must not vanish before the component integrity check.
   if(/^(?:BEGIN|END)(?:[^A-Za-z0-9-]|$)/i.test(l))throw Error('CALENDAR_FILE_REJECTED');
   // Preserve malformed override identity as invalid instead of treating it as a master.
   const invalidDate=/^(RECURRENCE-ID|EXDATE|UID|DTSTART|DTEND|DURATION|STATUS|RRULE|RDATE|METHOD)(?:[^A-Za-z0-9-]|$)/i.exec(l);if(invalidDate)return [{name:invalidDate[1].toUpperCase(),params:{},value:''}];
   if(completeSnapshot)throw Error('CALENDAR_FILE_REJECTED');
   return [];
  }
  // Consume the complete parameter value list, not merely its first quoted value.
  const name=m[1].toUpperCase(),raw=[...m[2].matchAll(/;([^=;:]+)=((?:"[^"]*"|[^;:"]*)(?:,(?:"[^"]*"|[^;:",]*))*)/g)];
  const entries=raw.map(x=>[x[1].toUpperCase(),x[2].replace(/^"|"$/g,'')]);
  const params=Object.fromEntries(entries),invalidIdentity=['RECURRENCE-ID','EXDATE','UID','DTSTART','DTEND','DURATION','STATUS','RRULE','RDATE','METHOD'].includes(name)&&(Object.keys(params).length!==entries.length||entries.some(([key])=>!/^[A-Z0-9-]+$/.test(key))||raw.some(x=>['VALUE','TZID','RANGE'].includes(x[1].toUpperCase())&&!/^(?:"[^"]*"|[^;:",]*)$/.test(x[2])));
  return [{name,value:invalidIdentity?'':m[3],params}];
 });
}
const plain=(v:string)=>v.replace(/\\([\\;,nN])/g,(_,c:string)=>c==='n'||c==='N'?'\n':c).trim();
const oneLine=(v:string,most:number)=>plain(v).replace(/[\u0000-\u001f\u007f]+/g,' ').slice(0,most).trim();
/** Milliseconds, whether it is a whole day, or null when it is no date. */
function when(l:Line,zone:string,missing:Set<string>):{ms:number;day:boolean;clock:number;zone:string}|null{
 const m=/^(\d{4})(\d{2})(\d{2})(?:T(\d{2})(\d{2})(\d{2})(Z?))?$/.exec(l.value.trim());if(!m)return null;
 const valueType=l.params.VALUE?.toUpperCase();
 if(valueType!==undefined&&valueType!==(!m[4]?'DATE':'DATE-TIME'))return null;
 if(Object.hasOwn(l.params,'TZID')){
  const tz=l.params.TZID,k=tz&&known(tz);if(tz&&!k)missing.add(tz);
  if(!tz||!m[4]||m[7]||!k&&['RECURRENCE-ID','EXDATE'].includes(l.name))return null;
 }
 const clock=Date.UTC(+m[1],+m[2]-1,+m[3],+(m[4]??0),+(m[5]??0),+(m[6]??0)),d=new Date(clock);
 if(d.getUTCFullYear()!==+m[1]||d.getUTCMonth()!==+m[2]-1||d.getUTCDate()!==+m[3]||d.getUTCHours()!==+(m[4]??0)||d.getUTCMinutes()!==+(m[5]??0)||d.getUTCSeconds()!==+(m[6]??0))return null;
 if(!m[4])return {ms:moment(clock,zone),day:true,clock,zone};if(m[7])return {ms:clock,day:false,clock,zone:'UTC'};
 let own=zone;if(l.params.TZID){const k=known(l.params.TZID);if(k)own=k;else missing.add(l.params.TZID)}
 return {ms:moment(clock,own),day:false,clock,zone:own};
}
function durationParts(v:string){
 // RFC 5545: weeks stand alone, a time needs a unit, and seconds after hours need minutes.
 const m=/^([+-]?)P(?:(\d+)W|(?=\d+D|T)(?:(\d+)D)?(?:T(?=\d+[HMS])(?:(\d+)H)?(?:(\d+)M)?(?:(\d+)S)?)?)$/i.exec(v.trim());
 if(!m||m[4]!==undefined&&m[5]===undefined&&m[6]!==undefined)return null;
 const sign=m[1]==='-'?-1:1,days=+(m[2]??0)*7+ +(m[3]??0),elapsed=(+(m[4]??0)*3600+ +(m[5]??0)*60+ +(m[6]??0))*1000;
 return {sign,days,elapsed,total:sign*(days*86_400_000+elapsed)};
}
/** RDATE is not stored yet, but a malformed date list must not replace a feed. */
function snapshotDatesValid(l:Line,day:boolean|undefined,zone:string,missing:Set<string>):boolean{
 const type=(l.params.VALUE??'DATE-TIME').toUpperCase();
 if(!['DATE','DATE-TIME','PERIOD'].includes(type)||day!==undefined&&day!==(type==='DATE'))return false;
 const params={...l.params,VALUE:type==='PERIOD'?'DATE-TIME':type};
 return l.value.split(',').every(value=>{
  if(type!=='PERIOD')return !!when({...l,params,value},zone,missing);
  const pair=value.split('/');if(pair.length!==2)return false;
  const start=when({...l,params,value:pair[0]},zone,missing);if(!start)return false;
  const duration=durationParts(pair[1]);if(duration)return Number.isSafeInteger(duration.total)&&duration.total>0;
  const end=when({...l,params,value:pair[1]},zone,missing);return !!end&&end.ms>start.ms;
 });
}
/** A nominal day is not always 1440 elapsed minutes. The native calendar
 * stores one fixed minute offset, so varying series offsets are not retained. */
function alarmMinutes(parts:NonNullable<ReturnType<typeof durationParts>>,start:NonNullable<ReturnType<typeof when>>,recurring:boolean):number|null{
 if(parts.days&&(recurring&&start.zone!=='UTC'||parts.days>28||parts.elapsed>40320*60000))return null;
 const minutes=parts.days?(start.ms-(moment(start.clock-parts.days*86_400_000,start.zone)-parts.elapsed))/60000:-parts.total/60000;
 // Do not silently clip long alarms or round away seconds: the native offset is an integer.
 return Number.isInteger(minutes)&&minutes>=0&&minutes<=40320?(minutes===0?0:minutes):null;
}
/** The days of a month that a repeat names. */
function monthDays(y:number,m:number,r:Repeat){
 const long=new Date(Date.UTC(y,m+1,0)).getUTCDate(),all=Array.from({length:long},(_,i)=>i+1).filter(d=>{const w=(new Date(Date.UTC(y,m,d)).getUTCDay()+6)%7;
  return (!r.on||r.on.some(([n,x])=>x===w&&(!n||(n>0?Math.ceil(d/7)===n:Math.floor((long-d)/7)+1===-n))))&&(!r.dates||r.dates.includes(d)||r.dates.includes(d-long-1))});
 return r.pos?all.filter((_,i)=>r.pos!.includes(i+1)||r.pos!.includes(i-all.length)):all;
}
const whole=(v:string|undefined,least:number,most:number,syntax:RegExp)=>v?v.split(',').filter(x=>syntax.test(x)).map(Number).filter(n=>Number.isInteger(n)&&n!==0&&n>=least&&n<=most):[];
/** Days inside months: the second Tuesday, the last working day, the 1st and the 15th. */
function inside(r:Record<string,string>,every:'month'|'year',d:Date):Partial<Repeat>|null{
 const days=(r.BYDAY?r.BYDAY.split(','):[]).map(x=>/^([+-]?\d{1,2})?(MO|TU|WE|TH|FR|SA|SU)$/.exec(x)),out:Partial<Repeat>={};
 if(days.some(m=>!m||Math.abs(+(m[1]??0))>5||m[1]&&!+m[1]))return null;
 const on=days.map(m=>[+(m![1]??0),DAYS.indexOf(m![2])] as [number,number]),dates=whole(r.BYMONTHDAY,-31,31,/^[+-]?\d{1,2}$/),pos=whole(r.BYSETPOS,-31,31,/^[+-]?\d{1,3}$/),months=whole(r.BYMONTH,1,12,/^\d{1,2}$/);
 for(const [k,l] of [['BYMONTHDAY',dates],['BYSETPOS',pos],['BYMONTH',months]] as const)if(r[k]&&r[k].split(',').length!==l.length)return null;
 // Without a month, days are counted through the whole year; that is not followed.
 if(every==='year'&&(on.length||dates.length)&&!months.length||pos.length&&!on.length&&!dates.length)return null;
 // YEARLY positions select across the entire year, not separately per month.
 if(every==='year'&&pos.length&&new Set(months).size>1)return null;
 if(on.length===1&&!on[0][0]&&pos.length===1&&Math.abs(pos[0])<=5&&!dates.length)out.on=[[pos[0],on[0][1]]];
 else{if(on.length)out.on=on;if(pos.length)out.pos=pos}
 const own=d.getUTCDate(),month=d.getUTCMonth();
 if(dates.length&&!(dates.length===1&&dates[0]===own&&!on.length&&!pos.length))out.dates=dates;
 if(months.length&&!(every==='year'&&months.length===1&&months[0]===month+1&&!out.on&&!out.dates))out.months=months;
 // The first date has to be one of them, or the rule means something else.
 const full={on:out.on,dates:out.dates,pos:out.pos} as Repeat;
 return (!out.months||out.months.includes(month+1))&&((!out.on&&!out.dates)||monthDays(d.getUTCFullYear(),month,full).includes(own))?out:null;
}
/** Structural recurrence validation is separate from native representability. */
function ruleFields(value:string):Record<string,string>|null{
 const r:Record<string,string>=Object.create(null);
 for(const part of value.split(';')){const m=/^([A-Z]+)=([^=;]+)$/.exec(part);if(!m||Object.hasOwn(r,m[1]))return null;r[m[1]]=m[2]}
 if(!['SECONDLY','MINUTELY','HOURLY','DAILY','WEEKLY','MONTHLY','YEARLY'].includes(r.FREQ)||r.COUNT&&r.UNTIL)return null;
 for(const key of ['COUNT','INTERVAL'])if(Object.hasOwn(r,key)&&(!/^\d+$/.test(r[key])||!/[1-9]/.test(r[key])))return null;
 return r;
}
/** Validate RFC selector syntax independently of the smaller native rule model. */
function snapshotRuleValid(value:string,start:Line|undefined):boolean{
 const r=ruleFields(value);if(!r)return false;
 if(r.WKST&&!DAYS.includes(r.WKST))return false;
 const ranges:[string,number,number,RegExp][]=[
  ['BYSECOND',0,60,/^\d{1,2}$/],['BYMINUTE',0,59,/^\d{1,2}$/],['BYHOUR',0,23,/^\d{1,2}$/],
  ['BYMONTH',1,12,/^\d{1,2}$/],['BYMONTHDAY',-31,31,/^[+-]?\d{1,2}$/],
  ['BYYEARDAY',-366,366,/^[+-]?\d{1,3}$/],['BYWEEKNO',-53,53,/^[+-]?\d{1,2}$/],['BYSETPOS',-366,366,/^[+-]?\d{1,3}$/],
 ];
 for(const [key,min,max,syntax] of ranges)if(r[key]&&r[key].split(',').some(v=>!syntax.test(v)||+v<min||+v>max||min<0&&+v===0))return false;
 if(r.BYDAY&&r.BYDAY.split(',').some(v=>{
  const m=/^([+-]?\d{1,2})?(MO|TU|WE|TH|FR|SA|SU)$/.exec(v);
  return !m||!!m[1]&&(!+m[1]||Math.abs(+m[1])>53||!['MONTHLY','YEARLY'].includes(r.FREQ)||!!r.BYWEEKNO);
 }))return false;
 if(r.BYMONTHDAY&&r.FREQ==='WEEKLY'||r.BYYEARDAY&&['DAILY','WEEKLY','MONTHLY'].includes(r.FREQ)||r.BYWEEKNO&&r.FREQ!=='YEARLY'||r.BYSETPOS&&!Object.keys(r).some(k=>k.startsWith('BY')&&k!=='BYSETPOS'))return false;
 if(r.UNTIL){
  const m=/^(\d{4})(\d{2})(\d{2})(?:T(\d{2})(\d{2})(\d{2})(Z?))?$/.exec(r.UNTIL);if(!m)return false;
  const d=new Date(0);d.setUTCFullYear(+m[1],+m[2]-1,+m[3]);
  if(d.getUTCFullYear()!==+m[1]||d.getUTCMonth()!==+m[2]-1||d.getUTCDate()!==+m[3]||m[4]&&(+m[4]>23||+m[5]>59||+m[6]>60))return false;
  if(start&&(/T/.test(start.value)!==!!m[4]))return false;
 }
 return true;
}
/** A rule DAKZO can follow exactly, or null. */
function rule(value:string,start:{ms:number;day:boolean},zone:string):Repeat|null{
 const r=ruleFields(value);if(!r)return null;
 const frequencies={DAILY:'day',WEEKLY:'week',MONTHLY:'month',YEARLY:'year'} as const;
 if(!Object.hasOwn(frequencies,r.FREQ))return null;
 const every=frequencies[r.FREQ as keyof typeof frequencies];
 if((r.INTERVAL&&!/^\d+$/.test(r.INTERVAL))||(r.COUNT&&!/^\d+$/.test(r.COUNT))||(r.WKST&&!DAYS.includes(r.WKST)))return null;
 const days=r.BYDAY?r.BYDAY.split(','):[],d=new Date(wall(start.ms,zone));
 const within=every==='month'||every==='year'?inside(r,every,d):{};
 if(!every||Object.keys(r).some(k=>!['FREQ','INTERVAL','COUNT','UNTIL','BYDAY','WKST','BYMONTHDAY','BYMONTH','BYSETPOS'].includes(k))||!within||(r.BYMONTHDAY||r.BYMONTH||r.BYSETPOS)&&every!=='month'&&every!=='year')return null;
 if(every==='day'&&days.length||every==='week'&&(days.some(x=>!DAYS.includes(x))||days.length>0&&!days.includes(DAYS[(d.getUTCDay()+6)%7]))||r.WKST&&r.WKST!=='MO'&&+(r.INTERVAL??1)>1&&days.length>1)return null;
 const until=r.UNTIL?when({name:'UNTIL',params:{},value:r.UNTIL},zone,new Set()):null;if(r.UNTIL&&(!until||until.day!==start.day))return null;
 // A DATE limit includes its whole local calendar day, not a fixed 24 hours.
 const until_ms=until?(until.day?moment(wall(until.ms,zone)+86_400_000,zone)-1000:until.ms):null;
 if(until_ms!==null&&until_ms<start.ms)return null;
 const interval=+(r.INTERVAL??1),count=r.COUNT?+r.COUNT:null;if(!Number.isInteger(interval)||interval<1||interval>400||count!==null&&(!Number.isInteger(count)||count<1||count>10000))return null;
 return {every,interval,count,until_ms,days:every==='week'?days.map(x=>DAYS.indexOf(x)):[],...within};
}
/** The simple ways to repeat within a month that fit this date: its number, its weekday, and the last ones. */
export function choices(ms:number):{key:string;rule:Partial<Repeat>}[]{
 const d=new Date(ms),n=d.getDate(),w=(d.getDay()+6)%7,long=new Date(d.getFullYear(),d.getMonth()+1,0).getDate(),nth=Math.ceil(n/7);
 return [{key:'date',rule:{}},...(nth<5?[{key:`${nth}`,rule:{on:[[nth,w]] as [number,number][]}}]:[]),...(n+7>long?[{key:'-1',rule:{on:[[-1,w]] as [number,number][]}}]:[]),...(n===long?[{key:'end',rule:{dates:[-1]}}]:[])];
}
export function readCalendar(text:string,zone=here(),completeSnapshot=false):Read{
 const all=lines(text,completeSnapshot),missing=new Set<string>(),events:CalendarEvent[]=[],moved:{uid:string;at:number;day:boolean;event?:CalendarEvent}[]=[];let rules=0,skipped=0,alarms=0,cancelled=0,unsafeIdentity=false;
 // A feed refresh replaces its saved events. Reject truncated or mismatched
 // component streams before producing any partial (possibly empty) snapshot.
 const stack:string[]=[];let calendars=0,methods=0,versions=0;
 const reject=()=>{throw Error('CALENDAR_FILE_REJECTED')};
 for(const l of all){
  const kind=l.value.trim().toUpperCase(),parent=stack[stack.length-1];
  if((l.name==='BEGIN'||l.name==='END')&&(Object.keys(l.params).length||!/^[A-Z0-9-]+$/.test(kind)))reject();
  if(l.name==='BEGIN'){
   if(!kind||(!parent&&kind!=='VCALENDAR')||(parent&&kind==='VCALENDAR')||(kind==='VEVENT'&&parent!=='VCALENDAR'))reject();
   if(!parent){methods=0;versions=0}
   stack.push(kind);
  }else if(l.name==='END'){
   if(!parent||parent!==kind)reject();
   stack.pop();if(kind==='VCALENDAR'){if(completeSnapshot&&versions!==1)reject();calendars++}
  }else if(!parent)reject();
  else if(completeSnapshot&&l.name==='VERSION'){
   // A complete feed must identify its calendar format before it can replace
   // stored data, including when the provider returns an empty calendar.
   if(parent!=='VCALENDAR'||++versions>1||Object.keys(l.params).length||kind!=='2.0')reject();
  }
  else if(completeSnapshot&&l.name==='METHOD'){
   // iTIP scheduling messages are updates, not complete feed snapshots (RFC 5546).
   if(parent!=='VCALENDAR'||++methods>1||Object.keys(l.params).length||kind!=='PUBLISH')reject();
  }
 }
 if(stack.length||!calendars)reject();
 let mine:Line[]|null=null,eventAlarms:Line[][]=[];
 const masterCounts=new Map<string,number>(),sourceUids=new Map<CalendarEvent,string>();
 // The validated component stream can contain nested extension components.
 // Only direct event fields and direct VALARM properties belong to the event.
 const inner:string[]=[];
 for(const l of all){
  const what=l.value.trim().toUpperCase();
  if(l.name==='BEGIN'){
   if(what==='VEVENT'){mine=[];eventAlarms=[]}
   else if(mine){if(!inner.length&&what==='VALARM')eventAlarms.push([]);inner.push(what)}
   continue
  }
  if(l.name==='END'&&inner.length){inner.pop();continue}
  if(mine&&inner.length===1&&inner[0]==='VALARM'){
   if(['TRIGGER','ACTION','REPEAT','DURATION'].includes(l.name))eventAlarms[eventAlarms.length-1].push(l);
   continue
  }
  if(l.name!=='END'||what!=='VEVENT'){if(mine&&!inner.length)mine.push(l);continue}
  if(!mine)continue;
  const got=mine;mine=null;const one=(n:string)=>got.find(x=>x.name===n);
  // A malformed or unsupported override must not become a second master or
  // silently cancel a valid occurrence. Only an explicit cancellation does that.
  const uids=got.filter(x=>x.name==='UID');
  if(uids.length>1){skipped++;continue}
  // Never truncate an external identity: a prefix can identify another event.
  const sourceUid=uids[0]?.value;
  // Missing UIDs retain legacy fallback behavior; malformed explicit UIDs do not.
  // Whitespace is part of a TEXT identity, not a normalization rule.
  if(sourceUid!==undefined&&(!sourceUid.trim()||new TextEncoder().encode(sourceUid).length>400||/[\u0000-\u001f\u007f-\u009f]/.test(sourceUid)||(uids[0].params.VALUE??'TEXT').toUpperCase()!=='TEXT')){skipped++;continue}
  const identities=got.filter(x=>x.name==='RECURRENCE-ID'),identity=identities[0],instead=identity&&when(identity,zone,missing);
  // Even an invalid or cancelled competing master makes revision selection ambiguous.
  if(!identity&&sourceUid)masterCounts.set(sourceUid,(masterCounts.get(sourceUid)??0)+1);
  if(identities.length>1||identity&&(!instead||!sourceUid||Object.hasOwn(identity.params,'RANGE'))){skipped++;continue}
  // Singleton fields cannot safely be interpreted by taking the first value.
  if(['DTSTART','DTEND','DURATION','STATUS'].some(n=>got.filter(x=>x.name===n).length>1)){skipped++;continue}
  const recurrence=got.filter(x=>x.name==='RRULE');
  // A malformed rule is not a valid singleton snapshot. Keep the earlier
  // stored series rather than silently replacing it with a one-off event.
  if(completeSnapshot&&(recurrence.length>1||recurrence.some(x=>(x.params.VALUE??'RECUR').toUpperCase()!=='RECUR'||!snapshotRuleValid(x.value,one('DTSTART')))))reject();
  const start=one('DTSTART')&&when(one('DTSTART')!,zone,missing);
  if(completeSnapshot&&got.some(x=>x.name==='RDATE'&&!snapshotDatesValid(x,(start??instead)?.day,zone,missing)))reject();
  const statuses=got.filter(x=>x.name==='STATUS');if(statuses.length&&!['TENTATIVE','CONFIRMED','CANCELLED'].includes(statuses[0].value.trim().toUpperCase())){skipped++;continue}
  const end=one('DTEND')&&when(one('DTEND')!,zone,missing),duration=one('DURATION'),parts=duration?durationParts(duration.value):null,long=parts?.total??null;
  if(statuses[0]?.value.trim().toUpperCase()==='CANCELLED'){
   // Cancellation may omit DTSTART, but supplied fields must not be malformed.
   if(one('DTSTART')&&!start||one('DTEND')&&!end||start&&end&&(start.day!==end.day||end.ms<start.ms)||end&&duration||duration&&(long===null||!Number.isFinite(long)||long<=0||long>367*86_400_000)){skipped++;continue}
   if(sourceUid)cancelled++;if(instead&&sourceUid)moved.push({uid:sourceUid,at:instead.ms,day:instead.day});skipped++;continue
  }
  if(!start){skipped++;continue}
  if((one('DTEND')&&(!end||end.day!==start.day))||(duration&&(long===null||!Number.isFinite(long)||long<=0||long>367*86_400_000))||(end&&duration)){skipped++;continue}
  // A DATE event spans local calendar days, which may have 23 or 25 hours.
  if(start.day&&duration&&(!/^\+?P(?:\d+W|\d+D)$/i.test(duration.value.trim())||long===null||long<=0||long>366*86_400_000)){skipped++;continue}
  // Nominal days/weeks advance the original start clock in its own zone;
  // hours, minutes and seconds then advance the resulting instant.
  const days=parts?.days??(start.day?1:0),elapsed=parts?.elapsed??0;
  const end_ms=end?end.ms:(days?moment(start.clock+days*86_400_000,start.zone):start.ms)+elapsed;
  if(end_ms<start.ms||end_ms-start.ms>366*86_400_000||start.day&&end_ms===start.ms){skipped++;continue}
  const uid=sourceUid||`${start.ms}-${oneLine(one('SUMMARY')?.value??'',80)}`;
  let repeat:Repeat|null=null;
  if(recurrence.length&&!instead){
   if(recurrence.length===1)repeat=rule(recurrence[0].value,start,start.zone);
   if(!repeat)rules++;
   else {
    // Native recurrence advances the host wall clock, not the source clock.
    // Only equivalent zone identities can be kept as a repeating event.
    const canonical=(z:string)=>new Intl.DateTimeFormat('en',{timeZone:z}).resolvedOptions().timeZone;
    const unknown=!!one('DTSTART')!.params.TZID&&!known(one('DTSTART')!.params.TZID);
    if(unknown||canonical(start.zone)!==canonical(zone)){
     if(unknown||repeat.count!==1&&repeat.until_ms!==start.ms)rules++;
     repeat=null;
    }
   }
  }
  if(got.some(x=>x.name==='RDATE'))rules++;
  // The native calendar stores only one start-relative reminder. Count each
  // affected event once, including invalid, ambiguous and additional alarms.
  let remind:number|null=null,lossyRepeat=false;
  for(const fields of eventAlarms){
   const triggers=fields.filter(l=>l.name==='TRIGGER'),actions=fields.filter(l=>l.name==='ACTION');
   // Keep legacy trigger-only imports, but never convert an explicit non-display action.
   if(triggers.length!==1||actions.length>1||actions.length===1&&actions[0].value.trim().toUpperCase()!=='DISPLAY')continue;
   const trigger=triggers[0];
   if((trigger.params.RELATED??'START').toUpperCase()!=='START'||(trigger.params.VALUE??'DURATION').toUpperCase()!=='DURATION')continue;
   const early=durationParts(trigger.value);
   if(!early||!Number.isFinite(early.total)||early.total>0)continue;
   remind=alarmMinutes(early,start,!!repeat&&repeat.count!==1);
   if(remind!==null){
    const counts=fields.filter(l=>l.name==='REPEAT'),delays=fields.filter(l=>l.name==='DURATION');
    const delay=delays.length===1?durationParts(delays[0].value):null;
    // Only the initial notification is representable. A valid zero count adds none.
    lossyRepeat=!!(counts.length||delays.length)&&!(counts.length===1&&/^[+-]?0+$/.test(counts[0].value)&&delay&&Number.isFinite(delay.total)&&delay.total>0);
    break;
   }
  }
  if(lossyRepeat||eventAlarms.length>(remind===null?0:1))alarms++;
  const exclusions=got.filter(x=>x.name==='EXDATE').flatMap(x=>x.value.split(',').map(v=>when({...x,value:v},zone,missing)));
  const except=exclusions.filter((x):x is NonNullable<typeof x>=>!!x&&x.day===start.day).map(x=>x.ms);
  if(except.length!==exclusions.length||except.length>1000){rules++;unsafeIdentity=true}
  const event:CalendarEvent={uid:instead?`${uid}#${instead.ms}`:uid,title:oneLine(one('SUMMARY')?.value??'',120)||'—',start_ms:start.ms,end_ms,all_day:start.day,place:oneLine(one('LOCATION')?.value??'',250),note:plain(one('DESCRIPTION')?.value??'').slice(0,5000),remind,repeat,
   except:except.slice(0,1000)};
  events.push(event);if(sourceUid)sourceUids.set(event,sourceUid);if(instead)moved.push({uid,at:instead.ms,day:instead.day,event});
 }
 // No revision reconciliation is implemented. Discard ambiguous UID groups
 // before associating any overrides, so one series cannot modify another.
 const ambiguous=(uid:string)=>(masterCounts.get(uid)??0)>1;
 for(let i=events.length-1;i>=0;i--){
  const uid=sourceUids.get(events[i]);if(uid&&ambiguous(uid)){events.splice(i,1);skipped++}
 }
 // Multiple overrides of the same occurrence are ambiguous without revision
 // reconciliation. Discard them all, retaining the master's original schedule
 // (including its explicit exclusions), rather than letting file order decide.
 const occurrenceKey=(m:typeof moved[number])=>JSON.stringify([m.uid,m.at,m.day]);
 const counts=new Map<string,number>();
 for(const m of moved){const key=occurrenceKey(m);counts.set(key,(counts.get(key)??0)+1)}
 for(const m of moved){
  if(ambiguous(m.uid))continue; // Already counted during parsing or removal.
  if(counts.get(occurrenceKey(m))!>1){
   unsafeIdentity=true;
   // Cancellations were already counted when parsed; count discarded moves once.
   if(m.event){const own=events.indexOf(m.event);if(own>=0){events.splice(own,1);skipped++}}
   continue;
  }
  const series=events.filter(e=>sourceUids.get(e)===m.uid&&e.uid===m.uid&&e.repeat);
  // A DATE and a DATE-TIME can resolve to the same instant without identifying the same occurrence.
  if(series.length&&!series.some(e=>e.all_day===m.day)){
   unsafeIdentity=true;
   if(m.event){const own=events.indexOf(m.event);if(own>=0){events.splice(own,1);skipped++}}
   continue;
  }
  for(const e of series)if(e.all_day===m.day&&!e.except.includes(m.at)){
  // A replacement must not silently lose an override beyond native limits.
  // Ordinary file imports still keep the representable subset and report loss.
  const own=m.event?events.indexOf(m.event):-1;
  // Exclusions and moved dates have independent native storage limits.
  if(own<0){if(e.except.length>=1000){rules++;unsafeIdentity=true}else e.except.push(m.at);continue}
  if((e.moved?.length??0)>=1000){
   rules++;unsafeIdentity=true;
   // A partial file import keeps the detached move and suppresses the old date if possible.
   if(e.except.length<1000)e.except.push(m.at);
   continue;
  }
  const [{title,start_ms,end_ms,all_day,place,note,remind}]=events.splice(own,1);(e.moved??=[]).push({at_ms:m.at,title,start_ms,end_ms,all_day,place,note,remind});
  }
 }
 // Only standalone identities reach storage. Prefer a unique explicit master
 // over a colliding derived identity; without one, no selection is justified.
 const byUid=new Map<string|null,CalendarEvent[]>();
 for(const e of events){const group=byUid.get(e.uid);if(group)group.push(e);else byUid.set(e.uid,[e])}
 const discard=new Set<CalendarEvent>();
 for(const [uid,group] of byUid)if(group.length>1){
  const explicit=group.filter(e=>uid!==null&&sourceUids.get(e)===uid);
  for(const e of group)if(explicit.length!==1||e!==explicit[0])discard.add(e);
 }
 for(let i=events.length-1;i>=0;i--)if(discard.has(events[i])){events.splice(i,1);skipped++}
 // File imports can report partial results; feed replacement must not erase
 // the previous snapshot because malformed identities or limits lost events.
 // A valid cancellation is intentionally absent, not a parsing failure.
 if(completeSnapshot&&(missing.size||skipped!==cancelled||unsafeIdentity||[...masterCounts.values()].some(n=>n>1)||events.length>5000))reject();
 return {events,zones:[...missing],rules,skipped,...(alarms?{alarms}:{})};
}
const two=(n:number)=>String(n).padStart(2,'0');
const stamp=(ms:number,day=false)=>{const d=new Date(ms),s=`${d.getUTCFullYear()}${two(d.getUTCMonth()+1)}${two(d.getUTCDate())}`;return day?s:`${s}T${two(d.getUTCHours())}${two(d.getUTCMinutes())}${two(d.getUTCSeconds())}`};
const safe=(v:string)=>v.replace(/\r/g,'').replace(/[\\;,]/g,c=>`\\${c}`).replace(/\n/g,'\\n');
/** Lines of at most 75 bytes, without cutting a letter. */
function fold(line:string){const out:string[]=[];let part='',size=0;for(const c of line){const n=new TextEncoder().encode(c).length;if(size+n>74){out.push(part);part=' ';size=1}part+=c;size+=n}out.push(part);return out.join('\r\n')}
export function writeCalendar(events:CalendarEvent[],now=Date.now(),zone=here()){
 const out=['BEGIN:VCALENDAR','VERSION:2.0','PRODID:-//DAKZO//Local calendar//EN',`X-WR-TIMEZONE:${zone}`];
 for(const e of events.flatMap(e=>[{...e,of:null as number|null,like:e},...(e.moved??[]).map(m=>({...m,uid:e.uid,repeat:null,except:[],of:m.at_ms,like:e}))])){
  // Repeats need the local clock, or they would move when clocks change.
  const at=(n:string,ms:number,day=e.all_day)=>day?`${n};VALUE=DATE:${stamp(wall(ms,zone),true)}`:e.like.repeat&&zone!=='UTC'?`${n};TZID=${zone}:${stamp(wall(ms,zone))}`:`${n}:${stamp(ms)}Z`;
  out.push('BEGIN:VEVENT',`UID:${e.uid??''}`,`DTSTAMP:${stamp(now)}Z`,at('DTSTART',e.start_ms),at('DTEND',e.end_ms),`SUMMARY:${safe(e.title)}`);
  if(e.of!==null)out.push(at('RECURRENCE-ID',e.of,e.like.all_day));
  if(e.place)out.push(`LOCATION:${safe(e.place)}`);if(e.note)out.push(`DESCRIPTION:${safe(e.note)}`);
  if(e.repeat){const r=e.repeat;out.push(`RRULE:FREQ=${({day:'DAILY',week:'WEEKLY',month:'MONTHLY',year:'YEARLY'})[r.every]}${r.interval>1?`;INTERVAL=${r.interval}`:''}${r.count?`;COUNT=${r.count}`:''}${r.until_ms?`;UNTIL=${e.all_day?stamp(wall(r.until_ms,zone),true):`${stamp(r.until_ms)}Z`}`:''}${r.days.length?`;BYDAY=${r.days.map(d=>DAYS[d]).join(',')}`:''}${r.months?`;BYMONTH=${r.months.join(',')}`:''}${r.dates?`;BYMONTHDAY=${r.dates.join(',')}`:''}${r.on?`;BYDAY=${r.on.map(([n,d])=>`${n||''}${DAYS[d]}`).join(',')}`:''}${r.pos?`;BYSETPOS=${r.pos.join(',')}`:''}`)}
  for(const x of e.except)out.push(at('EXDATE',x));
  if(e.remind!==null)out.push('BEGIN:VALARM','ACTION:DISPLAY',`DESCRIPTION:${safe(e.title)}`,`TRIGGER:-PT${e.remind}M`,'END:VALARM');
  out.push('END:VEVENT');
 }
 return [...out,'END:VCALENDAR'].map(fold).join('\r\n')+'\r\n';
}
