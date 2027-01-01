// The dialog authorizes one exact lookup result, not a subsequent lookup or retry.
export type DownloadLook={name:string;digest:string;state:'new'|'same'|'other';room:boolean};
export function modelDownloadConsent<T extends DownloadLook>(){
 let generation=0,pending=false,approved:T|null=null;
 const invalidate=()=>{generation++;approved=null};
 return {
  invalidate,
  async inspect(allowed:()=>boolean,lookup:()=>Promise<T>):Promise<T|null>{
   if(pending||!allowed())return null;
   invalidate();const ticket=generation;pending=true;
   try{
    const result=await lookup();
    if(ticket!==generation||!allowed())return null;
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
