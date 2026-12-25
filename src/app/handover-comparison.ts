/** A comparison belongs to one exact answer revision, not the current textarea. */
export function handoverComparison<T>() {
 let revision=0,active:number|null=null,checked:{text:string;result:T}|null=null;
 return {
  edit(){revision++;checked=null},
  begin(text:string){
   if(active!==null||!text.trim())return null;
   checked=null;
   active=++revision;
   return {revision,text};
  },
  finish(ticket:{revision:number;text:string},result:T|undefined){
   if(active!==ticket.revision)return false;
   active=null;
   if(revision!==ticket.revision||result===undefined)return false;
   checked={text:ticket.text,result};return true;
  },
  current(text:string){return checked?.text===text?checked.result:null},
  reset(){revision++;active=null;checked=null},
 };
}
