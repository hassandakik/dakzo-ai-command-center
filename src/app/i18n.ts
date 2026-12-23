import {ERRORS,LABELS,STRINGS,TITLES} from './strings.ts';
export type Language='en'|'ar'|'fr';
export const LANGUAGES:[Language,string][]=[['en','English'],['ar','العربية'],['fr','Français']];
let current:Language='en';
const table=new Map(STRINGS.map(([en,ar,fr])=>[en,{en,ar,fr}]));
const index={en:0,ar:1,fr:2};
export const language=()=>current;
/** Empty means follow the system, when that is a language DAKZO has. */
export function setLanguage(value:string):Language{
 const wanted=value||(typeof navigator==='undefined'?'en':navigator.language.slice(0,2));
 return current=wanted==='ar'||wanted==='fr'?wanted:'en';
}
export function t(key:string,values:Record<string,string|number>={}):string{
 const text=table.get(key)?.[current]??key;
 return text.replace(/\{(\w+)\}/g,(whole,name)=>name in values?String(values[name]):whole);
}
export const label=(code:string)=>LABELS[code]?.[index[current]]??code;
/** Known codes become an explanation; other engine text is shown as recorded. */
export function explain(text:string):string{
 if(ERRORS[text])return ERRORS[text][index[current]];
 const scheduled=/^([^:]+): ([A-Z_]+)$/.exec(text);
 if(scheduled&&ERRORS[scheduled[2]])return `${scheduled[1]}: ${ERRORS[scheduled[2]][index[current]]}`;
 return title(text);
}
const patterns=TITLES.map(([en,ar,fr])=>({match:new RegExp(`^${en.split('*').map(p=>p.replace(/[.*+?^${}()|[\]\\]/g,'\\$&')).join('(.*)')}$`,'s'),ar,fr}));
export function title(text:string):string{
 const scheduled=/^[^:]+: [A-Z_]+$/.test(text);
 if(scheduled&&ERRORS[text.slice(text.lastIndexOf(' ')+1)])return explain(text);
 if(current==='en')return text;
 for(const p of patterns){const m=p.match.exec(text);if(m){let n=1;return p[current].replace(/\*/g,()=>m[n++]??'')}}
 return text;
}
export const format=(options:Intl.DateTimeFormatOptions)=>new Intl.DateTimeFormat(current,options);
export const clock=(ms:number,seconds=false)=>format({hour:'2-digit',minute:'2-digit',...(seconds?{second:'2-digit' as const}:{})}).format(ms);
export const date=(ms:number)=>format({dateStyle:'medium',timeStyle:'short'}).format(ms);
export const dayName=(day:string)=>format({dateStyle:'full',timeZone:'UTC'}).format(Date.parse(`${day}T00:00:00Z`));
export const weekday=(day:number)=>format({weekday:'long',timeZone:'UTC'}).format(Date.UTC(2023,0,1+day));
export function relative(ms:number,now=Date.now()):string{
 const minutes=Math.round((ms-now)/60000),f=new Intl.RelativeTimeFormat(current,{numeric:'auto'});
 if(Math.abs(minutes)<60)return f.format(minutes,'minute');
 const hours=Math.round(minutes/60);
 return Math.abs(hours)<24?f.format(hours,'hour'):Math.abs(hours)<24*7?f.format(Math.round(hours/24),'day'):date(ms);
}
