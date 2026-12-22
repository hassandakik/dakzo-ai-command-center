// Read-only polling coordinator. Does not authorize any effect or retry a mutation.
type Ref<T> = {current:T};
export type PollState = {pending:Ref<boolean>,stopPending:Ref<boolean>,refreshing:Ref<boolean>,revision:Ref<number>};
// Elapsed observation time must not become younger after a wall-clock correction.
// Use the larger elapsed delta so sleep is conservative even when one clock pauses.
// Invalid or regressing monotonic time requires a fresh UI session, never reuse.
export function createObservationClock(wall=()=>Date.now(),monotonic=()=>performance.now()):()=>number{
 let last:{wall:number;mono:number}|undefined,elapsed=0,invalid=false;
 return ()=>{
  if(invalid)return NaN;
  const w=wall(),m=monotonic();
  if(!Number.isFinite(w)||!Number.isFinite(m)||m<0||(last&&m<last.mono)){invalid=true;return NaN}
  if(last)elapsed+=Math.max(0,w-last.wall,m-last.mono);
  if(!Number.isFinite(elapsed)){invalid=true;return NaN}
  last={wall:w,mono:m};return elapsed;
 };
}
export const observationNow=createObservationClock();

export async function runStatusPoll<T>(state:PollState,load:()=>Promise<T>,apply:(value:T,observedAt:number)=>void,unavailable:()=>void,clock:()=>number=observationNow):Promise<void>{
 if(state.refreshing.current||state.pending.current||state.stopPending.current)return;
 state.refreshing.current=true;
 const revision=state.revision.current;
 const current=()=>revision===state.revision.current&&!state.pending.current&&!state.stopPending.current;
 try{
  // A queued IPC reply is not a new observation at receipt time.
  const observedAt=clock();
  if(!Number.isFinite(observedAt)){if(current())unavailable();return;}
  let value:T;
  try{value=await load()}catch{if(current())unavailable();return;}
  if(!current())return;
  const age=clock()-observedAt;
  if(!Number.isFinite(age)||age<0||age>3_000){unavailable();return;}
  apply(value,observedAt);
 }finally{state.refreshing.current=false;}
}

// A full refresh waits for the current controller read. Timer ticks never queue.
// A newer revision supersedes a queued refresh without cancelling native IPC.
export type ControllerReads = {
 active?: Promise<void>;
 registryRevision?: number;
};

export async function coordinateReads(
 reads:ControllerReads,
 state:Pick<PollState,'pending'|'stopPending'|'revision'>,
 registry:boolean,
 steps:ReadonlyArray<(current:()=>boolean)=>Promise<void>>,
):Promise<void>{
 const revision=state.revision.current;
 const current=()=>revision===state.revision.current&&!state.pending.current&&!state.stopPending.current;
 if(!current()||(!registry&&reads.active)||(registry&&reads.registryRevision===revision))return;
 const previous=reads.active;
 if(registry)reads.registryRevision=revision;
 const active=(async()=>{
  // The original caller handles errors. A failed earlier read cannot poison this one.
  await previous?.catch(()=>{});
  for(const step of steps){
   if(!current())return;
   await step(current);
  }
 })();
 reads.active=active;
 try{await active}finally{
  if(reads.active===active)delete reads.active;
  if(registry&&reads.registryRevision===revision)delete reads.registryRevision;
 }
}

// Reserve a UI mutation synchronously; this is not native authorization.
export function beginStatusMutation(state:Pick<PollState,'pending'|'stopPending'|'revision'>):number|null{
 if(state.pending.current||state.stopPending.current)return null;
 state.pending.current=true;
 return ++state.revision.current;
}
export function currentStatusMutation(state:Pick<PollState,'pending'|'stopPending'|'revision'>,revision:number):boolean{
 return state.pending.current&&!state.stopPending.current&&state.revision.current===revision;
}
