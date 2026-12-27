/** A cancelled watch may still have an IPC in flight. Never dispatch its next
 * operation or announce its results once the shell has denied the watch. */
export async function runFeedBatch(
 allowed:()=>boolean,due:()=>Promise<string[]>,read:(id:string)=>Promise<{text:string}>,
 save:(id:string,text:string)=>Promise<void>,changed:()=>void,
):Promise<void>{
 if(!allowed())return;
 const ids=await due();
 for(const id of ids){
  if(!allowed())return;
  try{
   const result=await read(id);
   if(!allowed())return;
   await save(id,result.text);
  }catch{/* another calendar can still be read if admitted */}
 }
 if(allowed()&&ids.length)changed();
}

/** A denial invalidates existing batches even if recovery is observed before
 * React commits an effect cleanup. A local stop cannot be cleared by polling. */
export function createFeedGate(){
 let denied=true,stopped=false,epoch=0;
 const observe=(blocked:boolean)=>{const next=blocked||stopped;if(next&&!denied)epoch++;denied=next};
 return {observe,stop(){stopped=true;observe(true)},admission(){const admitted=!denied,current=epoch;return ()=>admitted&&!denied&&epoch===current}};
}
export type FeedGate=ReturnType<typeof createFeedGate>;

/** Manual add, refresh and Apple subscription reads share the shell's admission
 * epoch. A dispatched native call may finish; never start its follow-up save
 * after denial, even if a healthy observation has since arrived. */
export async function runFeedRead(
 allowed:()=>boolean,read:()=>Promise<{id:string,text:string}>,save:(id:string,text:string)=>Promise<void>,
):Promise<void>{
 if(!allowed())return;
 const result=await read();
 if(!allowed())return;
 await save(result.id,result.text);
}
