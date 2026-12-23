import React,{useState} from 'react';
import {t} from './i18n';
import {work,type Tool} from './ProjectTools';
import {Button,Dialog,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';

type State={known:boolean;items:number;version:string;commits:number;change:{added:string[];removed:string[];changed:[string,string][]};decisions:{path:string;title:string|null}[]};
const EMPTY={title:'',context:'',decision:'',consequences:''};

export function Docs({p}:Tool){
 const {version:changes,toast}=useApp(),act=useAct(),state=useLoad(()=>work<State>({do:'docs',project_id:p.id}),[p.id,changes]),s=state.data;
 const [version,setVersion]=useState(''),[busy,setBusy]=useState(false),[record,setRecord]=useState<typeof EMPTY|null>(null);
 if(!s)return state.error?<Failed text={state.error} retry={state.reload}/>:<p className="dz-muted">{t('Loading…')}</p>;
 const run=async(request:Record<string,unknown>)=>{setBusy(true);const ok=await act(async()=>{await work({project_id:p.id,...request});return true});setBusy(false);state.reload();if(ok)toast(t('The change waits for your approval above.'),'success');return !!ok};
 const c=s.change,open=c.added.length+c.removed.length+c.changed.length>0;
 return <><p className="dz-muted">{t('The interface reference is read from the code. From the difference to the last version come the changelog and the release notes. Your own text in these files stays.')}</p>
  {!s.known?<p>{t('Nothing is written down yet. {n} functions, values and addresses are open to others.',{n:s.items})}</p>:open?<><p className="dz-warned"><Icon name="alert"/> {t('The reference no longer fits the code.')}</p>
   <ul className="dz-contract" dir="ltr">{c.removed.map(x=><li key={x}><del>{x}</del></li>)}{c.changed.map(([a,b])=><li key={a}><del>{a}</del> → <ins>{b}</ins></li>)}{c.added.map(x=><li key={x}><ins>{x}</ins></li>)}</ul></>:<p className="dz-ok"><Icon name="check"/><span>{t('The reference fits the code.')}</span></p>}
  <form className="dz-row" onSubmit={e=>{e.preventDefault();void run({do:'write_docs',version:version||s.version})}}><input className="dz-input" name="version" dir="ltr" aria-label={t('Version')} placeholder={s.version||'1.0.0'} value={version} onChange={e=>setVersion(e.target.value)}/><Button type="submit" disabled={busy||!(version||s.version)}>{t('Write reference, changelog and release notes')}</Button></form>
  <p className="dz-muted">{t('A map of the architecture, the confirmed rules and the requirements with their tests are written for the same version. Every link is checked first.')}</p>
  <p className="dz-muted">{t('{n} commits since the last changelog are listed as well.',{n:s.commits})}</p>
  <h4>{t('Decision records')}</h4>{s.decisions.map(d=><div className="dz-list-row" key={d.path}><Icon name="file"/><span><strong dir="auto">{d.title}</strong><small dir="ltr">{d.path}</small></span></div>)}{!s.decisions.length&&<p className="dz-muted">{t('No decision is recorded yet.')}</p>}
  <Button onClick={()=>setRecord(EMPTY)}>{t('Record a decision')}</Button>
  {record&&<Dialog title={t('Record a decision')} onClose={()=>setRecord(null)}><form onSubmit={e=>{e.preventDefault();void run({do:'write_decision',...record}).then(ok=>{if(ok)setRecord(null)})}}>
   <Field label={t('Title')}><input className="dz-input" name="title" required maxLength={120} value={record.title} onChange={e=>setRecord({...record,title:e.target.value})}/></Field>
   {([['context',t('What was the situation?')],['decision',t('What was decided?')],['consequences',t('What follows from it?')]] as const).map(([k,name])=><Field label={name} key={k}><textarea className="dz-input" name={k} rows={3} required minLength={10} value={record[k]} onChange={e=>setRecord({...record,[k]:e.target.value})}/></Field>)}
   <footer className="dz-actions"><Button onClick={()=>setRecord(null)}>{t('Cancel')}</Button><Button kind="primary" type="submit" disabled={busy}>{t('Prepare the file')}</Button></footer></form></Dialog>}
 </>;
}
