import type {Settings} from './api';
/** Parts that can be switched off. The others are needed to stay in control. */
export const PARTS=['history','roadmaps','services','schedules','files','connections','memory','dashboard'] as const;
export type Part=typeof PARTS[number];
/** Not shown in the simple view. Hiding changes nothing else. */
const EXPERT=['roadmaps','services','schedules','files','connections','memory','engine'];
/** Every page DAKZO can start with. */
export const HOMES=['chat','dashboard','projects','tasks','history','roadmaps','services','schedules','files','connections','memory','notifications','security'] as const;
export const offParts=(s:Settings):string[]=>(s.modules_off??'').split(',').filter(Boolean);
export const isOff=(s:Settings,view:string)=>offParts(s).includes(view);
export const isHidden=(s:Settings,view:string)=>isOff(s,view)||s.view==='simple'&&EXPERT.includes(view);
/** The page the owner chose, or the chat: the owner asked for a chat-first app
 * that opens there, later than the requirement that named the dashboard. */
export const chosenHome=(s:Settings):typeof HOMES[number]=>HOMES.find(h=>h===s.home)??'chat';
/** The page to start with; a part that is off gives way to the chat. */
export const homeOf=(s:Settings):typeof HOMES[number]=>{const h=chosenHome(s);return isOff(s,h)?'chat':h};
export type Boards={active:string;list:Record<string,string>};
/** Saved dashboards by name; '' is the standard one. */
export function boardsOf(s:Settings):Boards{
 try{const v=JSON.parse(s.dashboards||'{}') as Partial<Boards>,list=v.list&&typeof v.list==='object'?v.list:{},active=typeof v.active==='string'&&v.active in list?v.active:'';return {active,list}}catch{return {active:'',list:{}}}
}
