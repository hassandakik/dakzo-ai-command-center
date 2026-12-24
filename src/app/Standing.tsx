import React,{useState} from 'react';
import {date,label,t} from './i18n';
import {work,type Tool} from './ProjectTools';
import {Button,Dialog,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';

type Grant={id:string;project:string;state:'active'|'revoked'|'expired'|'used_up';data:{what:'edit'|'commit'|'package';paths:string[];branch:string;most_lines:number;uses:number;used:number;until_ms:number}};

/** Permissions given in advance; without a project, those of all projects. */
export function StandingList({project}:{project?:string}){
 const {version}=useApp(),act=useAct(),state=useLoad(()=>work<Grant[]>({do:'standing',project_id:project??null}),[project,version]);
 if(state.error)return <Failed text={state.error} retry={state.reload}/>;
 return <div className="dz-list">{state.data?.map(g=><div className="dz-list-row" key={g.id}><Icon name={g.state==='active'?'check':'clock'}/><span><strong>{!project&&<><bdi>{g.project}</bdi>: </>}{label(`standing_${g.data.what}`)} <bdi dir="ltr">{g.data.paths.join(', ')}</bdi></strong>
  <small>{g.data.what==='package'?t('used {used} of {uses}, until {time}',{used:g.data.used,uses:g.data.uses,time:date(g.data.until_ms)}):t('up to {lines} lines, used {used} of {uses}, until {time}',{lines:g.data.most_lines,used:g.data.used,uses:g.data.uses,time:date(g.data.until_ms)})}{g.data.branch&&<> · <bdi dir="ltr">{g.data.branch}</bdi></>}</small></span><small>{label(`standing_state_${g.state}`)}</small>
  {g.state==='active'&&<Button onClick={()=>void act(async()=>{await work({do:'revoke_standing',id:g.id});state.reload()})}>{t('Withdraw')}</Button>}</div>)}
  {state.data&&!state.data.length&&<p className="dz-muted">{t('No standing permissions. Every change asks you.')}</p>}</div>;
}
export function Standing({p}:Tool){
 const {status}=useApp(),act=useAct(),[open,setOpen]=useState(false),[what,setWhat]=useState('edit'),[paths,setPaths]=useState(''),[branch,setBranch]=useState(''),[lines,setLines]=useState(20),[uses,setUses]=useState(5),[days,setDays]=useState(1),[turn,setTurn]=useState(0);
 const pick=(name:string,text:string,value:number,all:number[],set:(n:number)=>void)=><Field label={text}><select className="dz-input" name={name} value={value} onChange={e=>set(Number(e.target.value))}>{all.map(n=><option key={n}>{n}</option>)}</select></Field>;
 return <><p className="dz-muted">{t('Allow small, repeated work in advance: certain files, few lines, a number of times, until a day. Pushing, sending, deploying, settings, scripts and sensitive files always ask. So does a chat that has read text from outside.')}</p>
  <StandingList key={turn} project={p.id}/><div className="dz-row"><Button icon="plus" disabled={!!status.blocked} onClick={()=>setOpen(true)}>{t('Allow something in advance')}</Button></div>
  {open&&<Dialog title={t('Allow something in advance')} onClose={()=>setOpen(false)}><form onSubmit={e=>{e.preventDefault();void act(async()=>{await work({do:'grant_standing',project_id:p.id,what,paths:paths.split('\n'),branch:what==='commit'?branch:'',most_lines:lines,uses,days});setOpen(false);setTurn(n=>n+1)})}}>
   <Field label={t('What')}><select className="dz-input" name="what" value={what} onChange={e=>setWhat(e.target.value)}><option value="edit">{label('standing_edit')}</option><option value="commit">{label('standing_commit')}</option><option value="package">{label('standing_package')}</option></select></Field>
   <Field label={what==='package'?t('Only these packages'):t('Only these files')} hint={what==='package'?t('Exact names, one per line. Rust: cargo:serde. Python: pip:flask.'):t('One per line: docs/ for a folder, src/*.md for files of one folder, or one file.')}><textarea className="dz-input" name="paths" dir="ltr" required rows={3} value={paths} onChange={e=>setPaths(e.target.value)}/></Field>
   {what==='commit'&&<Field label={t('Only on this branch')}><input className="dz-input" name="branch" dir="ltr" required value={branch} onChange={e=>setBranch(e.target.value)}/></Field>}
   <div className="dz-columns">{what!=='package'&&pick('lines',t('Lines at most, each time'),lines,[5,20,50,100],setLines)}{pick('uses',t('How often'),uses,[1,5,10,20],setUses)}{pick('days',t('For how many days'),days,[1,3,7,14],setDays)}</div>
   <footer className="dz-actions"><Button onClick={()=>setOpen(false)}>{t('Cancel')}</Button><Button kind="primary" type="submit" disabled={!paths.trim()}>{t('Allow')}</Button></footer></form></Dialog>}</>;
}
