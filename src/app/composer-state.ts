// Scope drafts by both conversation and project; null is a new conversation.
export const draftScope=(id:string|null,project:string|null|undefined)=>JSON.stringify([id,project||null]);
type Draft=Readonly<{text:string}>;
function observable(){
 const listeners=new Set<()=>void>();
 return {subscribe:(fn:()=>void)=>{listeners.add(fn);return()=>{listeners.delete(fn)}},notify:()=>{for(const fn of [...listeners])fn()}};
}
export function createDraftStore(){
 const entries=new Map<string,Draft>(),empty:Draft={text:''},events=observable();
 const get=(key:string)=>entries.get(key)??empty;
 const write=(key:string,text:string)=>{
  if(text)entries.set(key,{text});else entries.delete(key);
  events.notify();
 };
 // Text already waiting at the destination is kept in front of the moved text.
 const move=(from:string,to:string)=>{
  const {text}=get(from);if(!text||from===to)return;
  const waiting=get(to).text.trimEnd();
  entries.delete(from);write(to,waiting?`${waiting}\n\n${text}`:text);
 };
 return {get,write,move,subscribe:events.subscribe,clearIfCurrent:(key:string,submitted:Draft)=>{
  if(get(key)!==submitted)return false;
  write(key,'');return true;
 }};
}
// Reservations are synchronous, including uploads not yet reflected in React.
export function createAttachmentQueue<T extends {id:string}>(limit=10){
 let state:{files:readonly T[];pending:number}={files:[],pending:0};
 const events=observable();
 const update=(files:readonly T[],pending:number)=>{state={files,pending};events.notify()};
 return {get:()=>state,subscribe:events.subscribe,
  reserve<F>(list:Iterable<F>){
   const accepted=[...list].slice(0,Math.max(0,limit-state.files.length-state.pending));
   if(accepted.length)update(state.files,state.pending+accepted.length);
   return accepted.map(file=>{
    let settled=false;
    return {file,settle:(saved?:T)=>{
     if(settled)return;settled=true;
     update(saved&&!state.files.some(f=>f.id===saved.id)?[...state.files,saved]:state.files,state.pending-1);
    }};
   });
  },
  remove:(id:string)=>update(state.files.filter(f=>f.id!==id),state.pending),
  clear:()=>update([],state.pending),
 };
}
