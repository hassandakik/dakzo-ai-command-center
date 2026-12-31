import {observationNow} from '../status-poll.ts';

// Serialize the provider-read plus snapshot-save pair in this webview. An
// initial subscription has no feed ID until its read returns, so a per-ID
// reservation would not cover it. Release even after a rejected IPC; never
// let a queued request use a renewed admission in place of its original one.
// Only waiting callers can time out. Never release a native read/save pair
// that may still be executing; a late save must not overtake a newer one.
const maxWait=60_000,maxQueued=10;
let active=false;
const waiting=new Map<()=>void,()=>void>();
class FeedQueueBusy extends Error {
 readonly code='FEED_REFRESH_BUSY';
 constructor(){super('FEED_REFRESH_BUSY')}
}
function drain(){if(!active)waiting.keys().next().value?.()}
async function coordinateFeedRead(allowed:()=>boolean,task:()=>Promise<void>):Promise<void>{
 if(!allowed())return;
 if(!active)return execute();
 // Retire invalidated admissions before testing capacity. Never release the active IPC.
 for(const retire of waiting.values())retire();
 if(waiting.size>=maxQueued)throw new FeedQueueBusy();
 const queuedAt=observationNow();
 if(!Number.isFinite(queuedAt))throw new FeedQueueBusy();
 return new Promise<void>((resolve,reject)=>{
  const expire=()=>{if(allowed())reject(new FeedQueueBusy());else resolve()};
  const start=()=>{
   clearTimeout(timer);waiting.delete(start);
   const age=observationNow()-queuedAt;
   if(!allowed()){resolve();drain();return}
   if(!Number.isFinite(age)||age<0||age>=maxWait){expire();drain();return}
   void execute().then(resolve,reject);
  };
  const timer=setTimeout(()=>{if(waiting.delete(start))expire()},maxWait);
  waiting.set(start,()=>{if(!allowed()&&waiting.delete(start)){clearTimeout(timer);resolve()}});
 });
 async function execute(){
  active=true;
  try{if(allowed())await task()}finally{active=false;drain()}
 }
}

/** A cancelled watch may still have an IPC in flight. Never dispatch its next
 * operation or announce its results once the shell has denied the watch. */
export async function runFeedBatch(
 allowed:()=>boolean,due:()=>Promise<string[]>,read:(id:string)=>Promise<{text:string}>,
 save:(id:string,text:string)=>Promise<void>,changed:()=>void,
):Promise<void>{
 if(!allowed())return;
 const ids=await due();
 let attempted=false;
 for(const id of ids){
  if(!allowed())return;
  try{
   await coordinateFeedRead(allowed,async()=>{
    attempted=true;
    const result=await read(id);
    if(!allowed())return;
    await save(id,result.text);
   });
  }catch(error){if(error instanceof FeedQueueBusy)break;/* another calendar can still be read if admitted */}
 }
 if(allowed()&&attempted)changed();
}

/** A denial invalidates existing batches even if recovery is observed before
 * React commits an effect cleanup. A local stop cannot be cleared by polling. */
export function createFeedGate(clock=observationNow){
 let denied=true,stopped=false,confirmed=false,epoch=0,deadline:number|undefined;
 const fresh=(until:number|undefined)=>{const now=clock();return until!==undefined&&Number.isFinite(until)&&Number.isFinite(now)&&now<until};
 const deny=()=>{if(!denied)epoch++;denied=true;deadline=undefined};
 // Timers can be delayed by sleep or a busy webview. Check at dispatch and
 // before replacing an expired observation, not only in the expiry callback.
 const expire=()=>{if(!denied&&!fresh(deadline))deny()};
 const observe=(blocked:boolean,until?:number)=>{
  expire();
  if(blocked||stopped||!fresh(until)){deny();return}
  denied=false;deadline=until;
 };
 // Controller-confirmed emergency is sticky for the shell lifetime, unlike
 // transient loss of admission. Poll cleanup/recreation cannot clear it.
 const observeStatus=(blocked:string|null,until?:number):string|null=>{
  if(blocked==='EMERGENCY_STOP_LATCHED'){confirmed=true;stopped=true}
  const effective=confirmed?'EMERGENCY_STOP_LATCHED':blocked;
  observe(effective!==null,until);
  return effective;
 };
 return {observe,observeStatus,stop(){stopped=true;deny()},admission(){expire();const admitted=!denied,current=epoch;return ()=>{expire();return admitted&&!denied&&epoch===current}}};
}
export type FeedGate=ReturnType<typeof createFeedGate>;

/** Manual add, refresh and Apple subscription reads share the shell's admission
 * epoch. A dispatched native call may finish; never start its follow-up save
 * after denial, even if a healthy observation has since arrived. */
export async function runFeedRead(
 allowed:()=>boolean,read:()=>Promise<{id:string,text:string}>,save:(id:string,text:string)=>Promise<void>,
):Promise<void>{
 await coordinateFeedRead(allowed,async()=>{
  const result=await read();
  if(!allowed())return;
  await save(result.id,result.text);
 });
}
