// One monotonic UI-session latch, not a durable native stop record or permission.
export type SessionStopState='pending'|'confirmed'|null;
export function createSessionStop(){
 let state:SessionStopState=null;
 const listeners=new Set<()=>void>();
 const publish=(next:Exclude<SessionStopState,null>)=>{
  if(state===next||state==='confirmed')return;
  state=next;
  for(const listener of [...listeners])listener();
 };
 return {
  getSnapshot:()=>state,
  subscribe(listener:()=>void){listeners.add(listener);return ()=>{listeners.delete(listener)}},
  request:()=>publish('pending'),
  confirm:()=>publish('confirmed'),
 };
}
export const sessionStop=createSessionStop();
