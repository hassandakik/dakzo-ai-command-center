import {listen} from '@tauri-apps/api/event';
import type {Delta} from './logic.ts';
export type Event={type:'changed';conversation_id:string}|({type:'delta'}&Delta)|{type:'activity';active:number}|{type:'attention'}|{type:'voice';command:string;error:string|null}|{type:'dictation';state:'ready'|'words'|'ended';text?:string;error?:string|null};
const handlers=new Set<(event:Event)=>void>();
let started:Promise<unknown>|null=null;
export function subscribe(handler:(event:Event)=>void):()=>void{
 started??=listen<Event>('assistant',e=>{for(const h of [...handlers])h(e.payload)});
 handlers.add(handler);
 return()=>{handlers.delete(handler)};
}
