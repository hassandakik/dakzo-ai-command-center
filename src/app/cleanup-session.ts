export type CleanupFinding={path:string;line:number;name:string;state:'confirmed'|'looked_up'|'exported'|'framework'|'ran'|'unclear';lines:number};
export type CleanupScan={report:string;findings:CleanupFinding[]};
export const cleanupKey=(f:CleanupFinding)=>`${f.path}:${f.name}`;

export function cleanupConfirmed(findings:readonly CleanupFinding[]):CleanupFinding[]{
 const counts=new Map<string,number>();
 for(const f of findings){const key=cleanupKey(f);counts.set(key,(counts.get(key)??0)+1)}
 return findings.filter(f=>f.state==='confirmed'&&counts.get(cleanupKey(f))===1);
}

// Only a successful, still-current scan may supply a removal selection. The
// backend rechecks the code and requires a separate proposal approval.
export function cleanupSession(){
 let active=false,busy=false,revision=0,current:CleanupScan|null=null;
 const invalidate=()=>{revision++;current=null};
 return {
  mount(){active=true;invalidate();return ()=>{active=false;invalidate()}},
  invalidate,
  get busy(){return busy},
  async scan(report:string,read:()=>Promise<CleanupFinding[]|undefined>):Promise<CleanupScan|null>{
   if(!active||busy)return null;
   busy=true;invalidate();const at=revision;
   try{
    const findings=await read();
    if(!active||at!==revision||!findings)return null;
    return current={report,findings};
   }finally{busy=false}
  },
  async prepare(scan:CleanupScan|null,chosen:readonly string[],write:(report:string,chosen:string[])=>Promise<unknown>):Promise<boolean>{
   if(!active||busy||!scan||scan!==current||!chosen.length)return false;
   const confirmed=new Set(cleanupConfirmed(scan.findings).map(cleanupKey));
   if(new Set(chosen).size!==chosen.length||chosen.some(key=>!confirmed.has(key)))return false;
   busy=true;invalidate();const at=revision;
   try{return !!await write(scan.report,[...chosen])&&active&&at===revision}
   finally{busy=false}
  },
 };
}
