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
