// The dialog authorizes one exact lookup result, not a subsequent lookup or retry.
export type DownloadLook={name:string;digest:string;state:'new'|'same'|'other';room:boolean;size:number;free:number|null;memory:number;fit:string;licence:string|null};
const spare=5*2**30; // Match the native model download reserve.
const bytes=(n:number)=>Number.isSafeInteger(n)&&n>0;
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
     !['new','same','other'].includes(result.state)||typeof result.room!=='boolean'||!bytes(result.size)||!bytes(result.memory)||
     (result.free!==null&&(!Number.isSafeInteger(result.free)||result.free<0))||
     !['unknown','good','tight','big'].includes(result.fit)||
     (result.licence!==null&&typeof result.licence!=='string'))return null;
    // Do not allow a successful capacity flag to override unknown or insufficient space.
    approved={...result,room:result.room&&result.free!==null&&result.free-result.size>spare};return {...approved};
   }finally{pending=false}
  },
  async submit(look:DownloadLook,allowed:()=>boolean,apply:(name:string,digest:string)=>Promise<unknown>):Promise<boolean>{
   if(pending||!allowed()||!approved||!approved.room||approved.state==='same'||
    look.name!==approved.name||look.digest!==approved.digest||look.state!==approved.state||look.room!==approved.room||
    look.size!==approved.size||look.free!==approved.free||look.memory!==approved.memory||
    look.fit!==approved.fit||look.licence!==approved.licence)return false;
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
