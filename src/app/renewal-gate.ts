/** One update confirmation/launch per desktop session, including while the
 * confirmation is open and after a successful launch while the app exits. */
export function renewalGate(){
 let generation=0,active=0,pending=false,launched=false,notify:((busy:boolean)=>void)|undefined;
 return {
  get busy(){return pending||launched},
  mount(listener:(busy:boolean)=>void){
   const at=++generation;active=at;notify=listener;listener(pending||launched);
   return ()=>{if(active===at){active=0;notify=undefined}};
  },
  async run(confirm:()=>Promise<boolean>,launch:()=>Promise<unknown>):Promise<boolean>{
   if(!active||pending||launched)return false;
   const at=active;pending=true;notify?.(true);
   try{
    if(!await confirm()||active!==at)return false;
    await launch();launched=true;return true;
   }finally{pending=false;notify?.(launched)}
  }
 };
}
