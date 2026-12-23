import React,{useState} from 'react';
import {call,type Json,type Project} from './api';
import {drafts} from './Composer';
import {draftScope} from './composer-state';
import {t} from './i18n';
import {Accounts} from './Accounts';
import {BrowserTests} from './BrowserTests';
import {Checks} from './Checks';
import {Classes} from './Classes';
import {Cleanup} from './Cleanup';
import {Cloud} from './Cloud';
import {Docs} from './Docs';
import {Features} from './Features';
import {Findings} from './Findings';
import {Pull} from './Pull';
import {Merge} from './Merge';
import {Profile} from './Profile';
import {Proposals} from './Proposals';
import {Structure} from './Structure';
import {Standing} from './Standing';
import {Standards} from './Standards';
import {Updates} from './Updates';
import {useApp} from './ui';
import {Improve,type Improvements} from './Improve';
import {Workspaces} from './Workspaces';
import {useLoad} from './ui';
import './work.css';

export const work=<T=null,>(request:Json)=>call<T>('work',{request});
/** Puts a request into a new chat of the project; the owner reads and sends it. */
export function useChat(p:Project){
 const {go}=useApp();
 return (text:string)=>{const key=draftScope(null,p.id),before=drafts.get(key).text.trimEnd();drafts.write(key,before?`${before}\n\n${text}`:text);go({view:'chat',id:null,project:p.id})};
}
/** The same for a chat of this project that already exists. */
export function useChatIn(p:Project){
 const {go}=useApp();
 return (id:string,text='')=>{if(text)drafts.write(draftScope(id,p.id),text);go({view:'chat',id})};
}
export type Tool={p:Project};
/** Only the chosen tool is loaded, so opening a project stays quick. */
export function ProjectTools({p}:Tool){
 const own=useLoad(()=>work<Improvements>({do:'improvements',project_id:p.id}),[p.id]);
 const tools:[string,string,(props:Tool)=>React.JSX.Element][]=[
  ['profile',t('Profile'),Profile],
  ['features',t('Build a feature'),Features],
  ['findings',t('Findings'),Findings],
  ['standards',t('Standards'),Standards],
  ['docs',t('Documents'),Docs],
  ['classes',t('Data classes'),Classes],['standing',t('Standing permissions'),Standing],
  ['updates',t('Updates'),Updates],
  ['workspaces',t('Workspaces'),Workspaces],
  ['merge',t('Merge'),Merge],
  ['pull',t('Pull request'),Pull],
  ['accounts',t('Git accounts'),Accounts],
  ['cleanup',t('Unused code'),Cleanup],
  ['structure',t('Tests and structure'),Structure],
  ['ci',t('Checks (practice)'),Checks],
  ['browser',t('Browser tests'),BrowserTests],
  ['cloud',t('Cloud AI (simulated)'),Cloud],
  ...own.data?.own?[['improve',t('Improve DAKZO'),Improve] as [string,string,(props:Tool)=>React.JSX.Element]]:[],
 ];
 const [open,setOpen]=useState('profile'),Shown=(tools.find(x=>x[0]===open)??tools[0])[2];
 return <section className="dz-tools"><h2>{t('Project tools')}</h2>
  <Proposals p={p}/>
  <nav className="dz-tabs" aria-label={t('Project tools')}>{tools.map(([id,name])=><button type="button" key={id} data-tool={id} aria-current={id===open?'true':undefined} onClick={()=>setOpen(id)}>{name}</button>)}</nav>
  <div className="dz-tool" data-open={open}><Shown key={open} p={p}/></div>
 </section>;
}
