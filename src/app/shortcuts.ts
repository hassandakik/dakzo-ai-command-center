/** Shortcuts the owner can change. All of them use Ctrl. */
export const ACTIONS=[['new','n','New chat'],['search','k','Search and commands'],['sidebar','b','Show or hide the sidebar'],['settings',',','Settings'],['keys','/','Keyboard shortcuts'],['lock','l','Lock DAKZO, if a passcode is set'],['tasks','','Active tasks'],['projects','','Projects'],['dashboard','','Dashboard']] as const;
export type Action=typeof ACTIONS[number][0];
export type Keys=Record<Action,string>;
/** The keys in force; anything unreadable falls back to the usual keys. */
export function keysOf(saved:string|undefined):Keys{
 let own:Record<string,unknown>={};
 try{const v:unknown=JSON.parse(saved||'{}');if(v&&typeof v==='object'&&!Array.isArray(v))own=v as Record<string,unknown>}catch{/* the usual keys */}
 return Object.fromEntries(ACTIONS.map(([id,usual])=>[id,typeof own[id]==='string'?own[id]:usual])) as Keys;
}
type Press={key:string;ctrlKey:boolean;metaKey:boolean;altKey:boolean;shiftKey:boolean};
/** `n` or `shift+n`; empty when it is not a combination with Ctrl. */
export function combination(e:Press):string{
 if(!(e.ctrlKey||e.metaKey)||e.altKey||[...e.key].length!==1||!e.key.trim())return '';
 return (e.shiftKey?'shift+':'')+e.key.toLowerCase();
}
/** Keys every text field needs, and zooming. */
export const reserved=(keys:string)=>/^[acvxyz+\-0]$/.test(keys);
export const actionFor=(keys:Keys,e:Press):Action|undefined=>{const k=combination(e);return k?ACTIONS.find(([id])=>keys[id]===k)?.[0]:undefined};
export const shown=(keys:string)=>keys?`Ctrl+${keys.startsWith('shift+')?'Shift+':''}${keys.replace(/^shift\+/,'').toUpperCase()}`:'';
/** Undefined when the keys can be used, or the reason and who uses them. */
export function refused(keys:Keys,action:Action,wanted:string):{why:'reserved'}|{why:'taken';by:Action}|undefined{
 if(reserved(wanted))return {why:'reserved'};
 const by=ACTIONS.find(([id])=>id!==action&&keys[id]===wanted)?.[0];
 return by?{why:'taken',by}:undefined;
}
