import React,{useState} from 'react';
import type {Json,Project} from './api';
import {date,explain,label,t} from './i18n';
import {ask} from './Services';
import {Button,Dialog,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';

type Base={id:string;engine:string;name:string;environment:string;applied:string[];history:{ms:number;what:string;name:string}[];error:string|null;tables:{name:string;rows:number;columns:string[]}[]};
type Plan={ok:boolean;report:string;error?:string|null};
const lines=(s:string)=>s.split('\n').map(l=>l.trim()).filter(Boolean);
/** The exact scripts an approval is bound to. */
export function MigrationDetail({d}:{d:Json}){
 const say=(k:string)=>typeof d[k]==='string'?d[k] as string:'',copy=d.how==='copy';
 return <><dl className="dz-facts"><div><dt>{t('Database')}</dt><dd dir="auto">{say('database')} · {label(`env_${say('environment')}`)}</dd></div><div><dt>{t('File')}</dt><dd dir="ltr">{say('file')}</dd></div></dl>
  {copy?<p className="dz-warn"><Icon name="alert"/><span>{t('The state from before this change comes back. Everything written since then is lost.')}</span></p>:<pre dir="ltr" className="dz-letter" tabIndex={0} aria-label={t('SQL that will run')}>{say('up')||say('down')}</pre>}
  {say('up')&&<details><summary>{t('The way back')}</summary><pre dir="ltr">{say('down')}</pre></details>}
  <details><summary>{say('up')?t('Result of the rehearsal'):t('Tables with rows, now and afterwards')}</summary><pre dir="ltr">{say('report')}</pre></details></>;
}
/** Simulated databases for trying migrations, each change with approval. */
export function Staging({p,turn,changed}:{p:Project;turn:number;changed:()=>void}){
 const {status,confirm}=useApp(),act=useAct(),all=useLoad(()=>ask<Base[]>({do:'databases',project_id:p.id}),[p.id,turn]),[adding,setAdding]=useState(false),[moving,setMoving]=useState<Base|null>(null),[busy,setBusy]=useState(false),[plan,setPlan]=useState<Plan|null>(null);
 const [form,setForm]=useState({name:'',environment:'staging',schema:'',sample:'',engine:'sqlite'}),server=useLoad(()=>ask<{version:number}|null>({do:'postgres'}),[]),version=server.data?.version,[way,setWay]=useState({up:'',down:''});
 const run=async(f:()=>Promise<unknown>)=>{setBusy(true);await act(f);setBusy(false);all.reload();changed()};
 return <section className="dz-staging"><h2>{t('Databases for migrations')}</h2><p className="dz-muted">{t('DAKZO builds them from your scripts: in memory with SQLite, or on a throwaway PostgreSQL server that exists only for the moment of a test. Your own databases are never contacted. A change for production must first have gone forward and back on staging.')}</p>
  {all.error&&<Failed text={all.error} retry={all.reload}/>}
  <div className="dz-list">{all.data?.map(b=><article className="dz-change" key={b.id}><div className="dz-list-row"><Icon name="archive"/><span><strong dir="auto">{b.name}</strong><small>{label(`env_${b.environment}`)} · {b.engine==='postgres'?'PostgreSQL':'SQLite'} · {b.error?explain(b.error):b.tables.map(x=>`${x.name} (${x.rows})`).join(', ')}</small>{b.applied.length>0&&<small>{t('Applied: {names}',{names:b.applied.join(', ')})}</small>}</span>
    <Button disabled={busy||!!status.blocked} onClick={()=>{setPlan(null);setMoving(b)}}>{t('Try a migration')}</Button><Button disabled={busy||!b.applied.length||!!status.blocked} title={b.applied.length?undefined:t('No migration has been applied yet.')} onClick={()=>void run(()=>ask({do:'plan_way_back',id:b.id,how:'script'}))}>{t('Go back by script')}</Button><Button disabled={busy||!b.applied.length||!!status.blocked} title={b.applied.length?undefined:t('No migration has been applied yet.')} onClick={()=>void run(()=>ask({do:'plan_way_back',id:b.id,how:'copy'}))}>{t('Restore the state before')}</Button>
    <Button kind="ghost" icon="trash" label={t('Remove {name}',{name:b.name})} disabled={busy} onClick={()=>void confirm({title:t('Remove this simulated database?'),body:b.name,action:t('Remove'),danger:true}).then(ok=>{if(ok)void run(()=>ask({do:'remove_database',id:b.id}))})}/></div>
    <details><summary>{t('History')}</summary><ol>{[...b.history].reverse().map((h,i)=><li key={i}>{date(h.ms)} · {label(`staging_${h.what}`)} · <bdi dir="ltr">{h.name}</bdi></li>)}</ol></details></article>)}</div>
  <Button icon="plus" onClick={()=>setAdding(true)}>{t('Add a simulated database')}</Button>
  {adding&&<Dialog title={t('Add a simulated database')} onClose={()=>setAdding(false)}><form onSubmit={e=>{e.preventDefault();void run(async()=>{await ask({do:'add_database',project_id:p.id,name:form.name,environment:form.environment,schema:lines(form.schema),sample:form.sample,engine:form.engine});setAdding(false)})}}>
   <Field label={t('Name')}><input className="dz-input" name="base-name" required maxLength={80} dir="auto" value={form.name} onChange={e=>setForm({...form,name:e.target.value})}/></Field>
   <Field label={t('Used for')}><select className="dz-input" name="base-env" value={form.environment} onChange={e=>setForm({...form,environment:e.target.value})}>{['staging','production'].map(v=><option key={v} value={v}>{label(`env_${v}`)}</option>)}</select></Field>
   <Field label={t('Kind of database')} hint={version?t('Each test starts a server of its own and takes some seconds.'):t('To test SQL for PostgreSQL, install PostgreSQL from postgresql.org. DAKZO uses only its programs, never your databases.')}><select className="dz-input" name="base-engine" value={form.engine} onChange={e=>setForm({...form,engine:e.target.value})}><option value="sqlite">{t('SQLite (in memory)')}</option><option value="postgres" disabled={!version}>{version?t('PostgreSQL {n} (throwaway server on this computer)',{n:version}):t('PostgreSQL (not installed on this computer)')}</option></select></Field>
   <Field label={t('SQL files with the current tables, one per line')}><textarea className="dz-input" name="base-schema" required rows={3} dir="ltr" value={form.schema} onChange={e=>setForm({...form,schema:e.target.value})}/></Field>
   <Field label={t('Invented rows as SQL (no real data)')}><textarea className="dz-input" name="base-sample" rows={4} dir="ltr" maxLength={50000} value={form.sample} onChange={e=>setForm({...form,sample:e.target.value})}/></Field>
   <footer className="dz-actions"><Button onClick={()=>setAdding(false)}>{t('Cancel')}</Button><Button kind="primary" type="submit" disabled={busy}>{t('Add')}</Button></footer></form></Dialog>}
  {moving&&<Dialog title={t('Try a migration on {name}',{name:moving.name})} onClose={()=>setMoving(null)}><form onSubmit={e=>{e.preventDefault();void run(async()=>{const r=await ask<Plan>({do:'plan_migration',id:moving.id,up:way.up,down:way.down});setPlan(r);if(r.ok)setMoving(null)})}}>
   <Field label={t('Migration file')}><input className="dz-input" name="up" required dir="ltr" value={way.up} onChange={e=>setWay({...way,up:e.target.value})}/></Field><Field label={t('File with the way back')} hint={t('Leave empty if both are in one file.')}><input className="dz-input" name="down" dir="ltr" value={way.down} onChange={e=>setWay({...way,down:e.target.value})}/></Field>
   {plan&&!plan.ok&&<><p className="dz-warn" role="alert"><Icon name="alert"/><span>{plan.error?explain(plan.error):t('The rehearsal on a copy found problems. Nothing was changed.')}</span></p><pre dir="ltr" className="dz-letter" tabIndex={0} aria-label={t('Result of the rehearsal')}>{plan.report}</pre></>}
   <footer className="dz-actions"><Button onClick={()=>setMoving(null)}>{t('Cancel')}</Button><Button kind="primary" type="submit" disabled={busy}>{busy?t('Working…'):t('Rehearse on a copy')}</Button></footer></form></Dialog>}
 </section>;
}
