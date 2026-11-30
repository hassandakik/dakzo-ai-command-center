// Read-only polling coordinator. Does not authorize any effect or retry a mutation.
type Ref<T> = {current:T};
export type PollState = {pending:Ref<boolean>,stopPending:Ref<boolean>,refreshing:Ref<boolean>,revision:Ref<number>};
export async function runStatusPoll<T>(state:PollState,load:()=>Promise<T>,apply:(value:T)=>void,unavailable:()=>void):Promise<void>{
 if(state.refreshing.current||state.pending.current||state.stopPending.current)return;
 state.refreshing.current=true;
 const revision=state.revision.current;
 const current=()=>revision===state.revision.current&&!state.pending.current&&!state.stopPending.current;
 try{
  let value:T;
  try{value=await load()}catch{if(current())unavailable();return;}
  if(current())apply(value);
 }finally{state.refreshing.current=false;}
}
