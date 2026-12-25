import React,{useState} from 'react';
import type {Project} from './api';
import {label,t} from './i18n';
import {Releases} from './Releases';
import {ask} from './Services';
import {Button,Dialog,Failed,Field,Icon,Menu,useAct,useApp,useLoad} from './ui';

export type Provider={id:string;can:string[];example:string};
export type Target={id:string;project_id:string;provider:string;resource:string;name:string;environment:'development'|'staging'|'production';branch:string;automatic:number};
type Status={state:string;revision:string|null;facts:Record<string,unknown>};
const ALL=['status','releases','logs','deploy','restore','settings','restart','snapshot'];
export const PROVIDER_NAMES:Record<string,string>={render:'Render',vercel:'Vercel',neon:'Neon',postgres:'PostgreSQL',docker:'Docker'};

function Connect({p,providers,close,done}:{p:Project;providers:Provider[];close:()=>void;done:()=>void}){
 const act=useAct(),[v,setV]=useState({provider:providers[0].id,resource:'',name:'',environment:'staging',branch:''}),from=providers.find(x=>x.id===v.provider)!;
 const set=(k:keyof typeof v)=>(e:React.ChangeEvent<HTMLInputElement|HTMLSelectElement>)=>setV({...v,[k]:e.target.value});
 return <Dialog title={t('Connect a hosting resource')} onClose={close}>
  <Field label={t('Provider')}><select className="dz-input" name="provider" value={v.provider} onChange={set('provider')}>{providers.map(x=><option key={x.id} value={x.id}>{PROVIDER_NAMES[x.id]??x.id}</option>)}</select></Field>
  <p className="dz-muted">{t('Can do: {names}',{names:from.can.map(c=>label(`can_${c}`)).join(', ')})}<br/>{t('Not available there: {names}',{names:ALL.filter(c=>!from.can.includes(c)).map(c=>label(`can_${c}`)).join(', ')||'—'})}</p>
  <Field label={t('Name')}><input className="dz-input" name="name" value={v.name} onChange={set('name')}/></Field>
  <Field label={t('Address at the provider')} hint={t('For example {text}',{text:from.example})}><input className="dz-input" name="resource" dir="ltr" value={v.resource} onChange={set('resource')}/></Field>
  <Field label={t('Used for')} hint={t('This cannot be changed later, so production can never be treated as staging.')}><select className="dz-input" name="environment" value={v.environment} onChange={set('environment')}>{['development','staging','production'].map(x=><option key={x} value={x}>{label(`env_${x}`)}</option>)}</select></Field>
  <Field label={t('Branch it follows (optional)')} hint={t('One name, or for example {text} for all branches below it.',{text:'dakzo/*'})}><input className="dz-input" name="branch" dir="ltr" value={v.branch} onChange={set('branch')}/></Field>
  <footer className="dz-actions"><Button onClick={close}>{t('Cancel')}</Button><Button kind="primary" disabled={!v.name.trim()||!v.resource.trim()} onClick={()=>void act(async()=>{await ask({do:'connect',project_id:p.id,...v});done();close()})}>{t('Connect')}</Button></footer>
 </Dialog>;
}
function TargetCard({x,can,turn,changed}:{x:Target;can:string[];turn:number;changed:()=>void}){
 const {confirm,toast}=useApp(),act=useAct(),[logs,setLogs]=useState<string[]|null>(null);
 const status=useLoad(()=>ask<Status>({do:'inspect',id:x.id,what:'status',release:''}),[x.id,turn]);
 const read=(release:string)=>void act(async()=>setLogs(await ask<string[]>({do:'inspect',id:x.id,what:'logs',release})));
 const s=status.data;
 return <article className="dz-target"><div className="dz-list-row"><Icon name="globe"/><span><strong><bdi>{x.name}</bdi></strong><small>{PROVIDER_NAMES[x.provider]??x.provider} · <bdi dir="ltr">{x.resource}</bdi>{x.branch&&<> · <bdi dir="ltr">{x.branch}</bdi></>}</small></span><small className={`dz-env is-${x.environment}`}>{label(`env_${x.environment}`)}</small>{s&&<small>{label(`state_${s.state}`)}</small>}
   <Menu label={t('Options')} items={[...(can.includes('logs')?[{label:t('Show logs'),icon:'terminal' as const,run:()=>read('')}]:[]),...(['restart','snapshot'].filter(c=>can.includes(c)).map(c=>({label:c==='restart'?t('Restart'):t('Copy the database'),icon:'retry' as const,run:()=>void act(async()=>{const r=await ask<{action_id:string|null}>({do:'change',id:x.id,what:c});if(!r.action_id)toast(t('Done'),'success');changed()})}))),{label:t('Replace the keys'),icon:'retry' as const,run:()=>void act(async()=>{await ask({do:'renew_keys',id:x.id});toast(t('Keys replaced. The old ones no longer work.'),'success');changed()})},{label:t('Disconnect'),icon:'x',danger:true,run:()=>void confirm({title:t('Disconnect this resource?'),body:t('DAKZO forgets it and its release history. The resource itself stays as it is.'),action:t('Disconnect')}).then(ok=>{if(ok)void act(async()=>{await ask({do:'disconnect',id:x.id});changed()})})}]}/></div>
  {status.error&&<Failed text={status.error} retry={status.reload}/>}
  {can.includes('deploy')&&<Releases x={x} turn={turn} changed={changed} logs={read} direct={s?.facts.auto_deploy==='yes'}/>}
  {logs&&<Dialog wide title={t('Logs')} onClose={()=>setLogs(null)}><pre className="dz-text-preview" dir="ltr">{logs.join('\n')||t('No log lines')}</pre></Dialog>}
 </article>;
}
export function Hosting({p,turn,changed}:{p:Project;turn:number;changed:()=>void}){
 const [adding,setAdding]=useState(false),state=useLoad(()=>ask<{providers:Provider[];targets:Target[]}>({do:'targets',project_id:p.id}),[p.id,turn]),s=state.data;
 return <section className="dz-hosting"><h2>{t('Practice hosting (simulated)')}</h2><p className="dz-muted">{t('Each place has its own two keys. DAKZO and the chat look with one that cannot change anything; the other is used only while a change you allowed is carried out.')}</p>
  {state.error&&<Failed text={state.error} retry={state.reload}/>}
  {s?.targets.map(x=><TargetCard key={x.id} x={x} can={s.providers.find(a=>a.id===x.provider)?.can??[]} turn={turn} changed={changed}/>)}
  {s&&<Button icon="plus" onClick={()=>setAdding(true)}>{t('Connect a hosting resource')}</Button>}
  {adding&&s&&<Connect p={p} providers={s.providers} close={()=>setAdding(false)} done={changed}/>}
 </section>;
}
