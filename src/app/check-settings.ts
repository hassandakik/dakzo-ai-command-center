export type CheckSettings={every:number;online:boolean;max_lines:number};

// The native save operation replaces all three fields. Read the current settings
// before changing one field, and never dispatch a write for a closed view.
export function checkSettingsSession(read:()=>Promise<CheckSettings>,write:(settings:CheckSettings)=>Promise<unknown>){
 let closed=false,busy=false;
 return {
  async change(patch:Partial<CheckSettings>):Promise<boolean>{
   if(closed||busy)return false;
   busy=true;
   try{
    const current=await read();
    if(closed)return false;
    await write({every:current.every,online:current.online,max_lines:current.max_lines,...patch});
    return !closed;
   }catch(error){if(!closed)throw error;return false}
   finally{busy=false}
  },
  get busy(){return busy},
  get closed(){return closed},
  close(){closed=true},
 };
}
