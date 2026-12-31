/** A dialogue must use only the latest selected spreadsheet, never an older upload. */
export function builderAttachment<T>() {
 let generation=0,state:Readonly<{file:T|null;pending:boolean;failed:boolean}>={file:null,pending:false,failed:false};
 const listeners=new Set<()=>void>();
 const update=(next:typeof state)=>{state=next;for(const notify of [...listeners])notify()};
 return {
  get:()=>state,
  subscribe:(notify:()=>void)=>{listeners.add(notify);return()=>{listeners.delete(notify)}},
  clear:()=>{generation++;update({file:null,pending:false,failed:false})},
  async select<F,D>(file:F,live:()=>boolean,read:(file:F)=>Promise<D|undefined>,upload:(file:F,data:D)=>Promise<T|undefined>){
   const at=++generation,current=()=>at===generation&&live();
   update({file:null,pending:true,failed:false});
   let saved:T|undefined;
   try{
    const data=await read(file);
    if(data!==undefined&&current())saved=await upload(file,data);
   }finally{if(current())update({file:saved??null,pending:false,failed:saved===undefined})}
  },
 };
}

/** Native start_build gives an attachment precedence over pasted text. Require
 * an explicit choice rather than silently dropping the owner's pasted data. */
export function builderTableInput(table:string,state:Readonly<{file:{id:string}|null;pending:boolean;failed:boolean}>):{kind:'pending'|'failed'|'conflict'}|{kind:'ready';table:string;attachment:string|null}{
 if(state.pending)return {kind:'pending'};
 if(state.failed)return {kind:'failed'};
 if(state.file){
  if(table.trim())return {kind:'conflict'};
  return {kind:'ready',table:'',attachment:state.file.id};
 }
 return {kind:'ready',table,attachment:null};
}

/** One builder mutation per application window, including dialogue remounts.
 * A revision notifies every mounted reader after the active request settles. */
export function builderActions(){
 let state:Readonly<{busy:boolean;revision:number}>={busy:false,revision:0};
 const listeners=new Set<()=>void>();
 const update=(next:typeof state)=>{state=next;for(const notify of [...listeners])notify()};
 return {
  get:()=>state,
  subscribe:(notify:()=>void)=>{listeners.add(notify);return()=>{listeners.delete(notify)}},
  async run(action:()=>Promise<boolean>,expectedRevision=state.revision):Promise<boolean>{
   if(state.busy||expectedRevision!==state.revision)return false;
   update({busy:true,revision:state.revision});
   try{return await action()}finally{update({busy:false,revision:state.revision+1})}
  },
 };
}

/** useLoad retains old data during refresh; never authorize a mutation from it. */
export function builderSnapshotReady(snapshot:{revision:number;version:number}|null,revision:number,version:number,loading:boolean,error:string):boolean{
 return !loading&&!error&&snapshot?.revision===revision&&snapshot.version===version;
}
