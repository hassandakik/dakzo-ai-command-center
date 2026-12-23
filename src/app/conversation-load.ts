// Serialize the initial conversation read and later refreshes. Only the most
// recent pending refresh is needed; closed views must not receive late replies.
export function conversationLoader<T>(read:()=>Promise<T>,apply:(value:T,initial:boolean)=>void,fail:(error:unknown)=>void,wait:()=>Promise<void>=async()=>{}){
 let active:Promise<void>|undefined,again=false,closed=false,initial=true;
 async function drain(){
  try{
   do{
    again=false;
    try{
     await wait();
     if(closed)return;
     const value=await read();
     if(closed)return;
     apply(value,initial);
     initial=false;
    }catch(error){if(!closed)fail(error)}
   }while(!closed&&again);
  }finally{active=undefined}
 }
 return {
  load():Promise<void>{
   if(closed)return Promise.resolve();
   if(active){again=true;return active}
   active=Promise.resolve().then(drain);
   return active;
  },
  close(){closed=true;again=false},
 };
}
