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
  // A malformed reply or failed publication must revoke the previous observation.
  // Apply is synchronous and may already have published part of the snapshot or
  // advanced the revision to latch a stop; neither is a reason to retain admission.
  try{apply(value,observedAt)}catch{unavailable()}
 }finally{state.refreshing.current=false;}
}

// A full refresh waits for the current controller read. Timer ticks never queue.
// Retain only the latest queued registry revision, settling superseded callers
// immediately. In-flight native IPC is never cancelled or overlapped.
type QueuedRead = {revision:number;run:()=>Promise<void>;promise:Promise<void>;resolve:()=>void;reject:(error:unknown)=>void};
export type ControllerReads = {
 active?: Promise<void>;
 registryRevision?: number;
 queued?: QueuedRead;
};

export async function coordinateReads(
 reads:ControllerReads,
 state:Pick<PollState,'pending'|'stopPending'|'revision'>,
 registry:boolean,
 steps:ReadonlyArray<(current:()=>boolean)=>Promise<void>>,
):Promise<void>{
 const revision=state.revision.current;
 const current=()=>revision===state.revision.current&&!state.pending.current&&!state.stopPending.current;
 // Timer ticks also retire invalidated registry callers, even during a stop.
 // Keep the active IPC reservation until the actual call settles.
 const queued=reads.queued;
 if(queued&&(queued.revision!==revision||!current())){
  delete reads.queued;queued.resolve();
 }
 if(!current())return;
 if(reads.active){
  if(!registry)return;
  // Coalesced manual refreshes must observe the same completion or failure.
  if(reads.registryRevision===revision)return reads.active;
  if(reads.queued?.revision===revision)return reads.queued.promise;
  let resolve!:()=>void,reject!:(error:unknown)=>void;
  const promise=new Promise<void>((done,failed)=>{resolve=done;reject=failed});
  reads.queued={revision,run:execute,promise,resolve,reject};
  return promise;
 }
 return execute();
 function execute():Promise<void>{
  if(registry)reads.registryRevision=revision;
  const active=Promise.resolve().then(async()=>{
   for(const step of steps){
    if(!current())return;
    await step(current);
   }
  });
  reads.active=active;
  return active.finally(()=>{
   delete reads.active;
   delete reads.registryRevision;
   const next=reads.queued;
   delete reads.queued;
   if(next)void next.run().then(next.resolve,next.reject);
  });
 }
}

// Reserve a UI mutation synchronously; this is not native authorization.
export function beginStatusMutation(state:Pick<PollState,'pending'|'stopPending'|'revision'>):number|null{
 if(state.pending.current||state.stopPending.current)return null;
 state.pending.current=true;
 return ++state.revision.current;
}
export function currentStatusMutation(state:Pick<PollState,'pending'|'stopPending'|'revision'>,revision:number,scope?:{mounted:boolean;stopLatched:boolean;allowStop?:boolean}):boolean{
 return (!scope||(scope.mounted&&(!scope.stopLatched||scope.allowStop===true)))&&state.pending.current&&!state.stopPending.current&&state.revision.current===revision;
}
