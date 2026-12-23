/** Serialize criterion edits and never close an editor that did not initiate the write. */
export function criteriaWriter(){
 let generation=0,active=0,pending=false,notify:((busy:boolean)=>void)|undefined;
 return {
  get busy(){return pending},
  mount(busy:(value:boolean)=>void){
   const at=++generation;active=at;notify=busy;busy(pending);
   return ()=>{if(active===at){active=0;notify=undefined}};
  },
  async run(write:()=>Promise<boolean>,saved:()=>void):Promise<boolean>{
   if(!active||pending)return false;
   const at=active;pending=true;notify?.(true);
   let ok=false;
   try{ok=await write();return ok}finally{
    pending=false;notify?.(false);
    if(ok&&active===at)saved();
   }
  }
 };
}
