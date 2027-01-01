// The dialog authorizes one exact lookup result, not a subsequent lookup or retry.
export type DownloadLook={name:string;digest:string;state:'new'|'same'|'other';room:boolean};
export function modelDownloadConsent<T extends DownloadLook>(){
 let generation=0,pending=false,approved:T|null=null;
 const invalidate=()=>{generation++;approved=null};
 return {
  invalidate,
  async inspect(allowed:()=>boolean,lookup:()=>Promise<T>,expectedName:string):Promise<T|null>{
   if(pending||!allowed())return null;
   invalidate();const ticket=generation;pending=true;
   try{
    const result=await lookup();
    if(ticket!==generation||!allowed()||!result||result.name!==expectedName||
     typeof result.digest!=='string'||result.digest.length!==64||!/^[0-9a-f]{64}$/.test(result.digest)||
     !['new','same','other'].includes(result.state)||typeof result.room!=='boolean')return null;
    approved={...result};return {...result};
   }finally{pending=false}
  },
  async submit(look:DownloadLook,allowed:()=>boolean,apply:(name:string,digest:string)=>Promise<unknown>):Promise<boolean>{
   if(pending||!allowed()||!approved||!approved.room||approved.state==='same'||
    look.name!==approved.name||look.digest!==approved.digest||look.state!==approved.state||look.room!==approved.room)return false;
   const {name,digest}=approved;invalidate();pending=true;
   try{await apply(name,digest);return true}finally{pending=false}
  }
 };
}

// A restore is a local operation: it does not require registry download access.
// The backup list exposes names, not fingerprints; native exact-version binding is separate.
type RestoreState={back:string[];loading:unknown;error:string|null};
export async function restoreEarlierModel(backup:string,shown:RestoreState,confirm:()=>Promise<boolean>,refresh:()=>Promise<RestoreState>,allowed:()=>boolean,apply:()=>Promise<unknown>):Promise<'cancelled'|'stale'|'restored'>{
 const available=(state:RestoreState)=>!state.loading&&!state.error&&state.back.filter(b=>b===backup).length===1;
 if(!allowed()||!available(shown))return 'stale';
 if(!await confirm())return 'cancelled';
 if(!allowed())return 'stale';
 const fresh=await refresh();
 if(!allowed()||!available(fresh))return 'stale';
 await apply();return 'restored';
}
