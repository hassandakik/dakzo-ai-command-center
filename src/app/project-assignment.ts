// An existing conversation's project is known only from native readback.
// One mutation at a time prevents project changes racing local send/retry.
export function createProjectAssignment(){
 let project:string|undefined,busy=false;
 const listeners=new Set<()=>void>();
 const notify=()=>{for(const listener of [...listeners])listener()};
 return {
  getBusy:()=>busy,
  subscribe(listener:()=>void){listeners.add(listener);return()=>{listeners.delete(listener)}},
  observe(value:unknown){
   // Only explicit null denotes a disconnected chat. Invalid IPC readback
   // must revoke earlier consent before the caller handles the failure.
   project=undefined;
   if(value===null){project='';return}
   if(typeof value!=='string'||!value||value.trim()!==value)throw Error('Unexpected project assignment');
   project=value;
  },
  invalidate(){project=undefined},
  matches(value:string){return project===value},
  async run<T>(work:()=>Promise<T>):Promise<T|undefined>{
   if(busy)return undefined;
   busy=true;notify();
   try{return await work()}finally{busy=false;notify()}
  },
 };
}
