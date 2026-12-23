import React,{useState} from 'react';
import {call,type Backup,type Health,type Prompt} from './api';
import {bytes} from './logic';
import {date,t} from './i18n';
import {Button,Dialog,Failed,Field,Icon,Menu,Switch,useAct,useApp,useLoad} from './ui';

export function Prompts({close,use}:{close:()=>void;use?:(text:string)=>void}){
 const {toast}=useApp(),act=useAct(),all=useLoad(()=>call<Prompt[]>('prompts'),[]),[draft,setDraft]=useState<{id:string|null;name:string;content:string}|null>(null);
 if(draft)return <Dialog key="edit" title={draft.id?t('Edit prompt'):t('New prompt')} onClose={()=>setDraft(null)}><form onSubmit={e=>{e.preventDefault();void act(async()=>{await call('save_prompt',{...draft});setDraft(null);all.reload();toast(t('Saved'),'success')})}}><Field label={t('Name')}><input className="dz-input" required maxLength={100} dir="auto" value={draft.name} onChange={e=>setDraft({...draft,name:e.target.value})}/></Field><Field label={t('Text')}><textarea className="dz-input" required rows={6} dir="auto" value={draft.content} onChange={e=>setDraft({...draft,content:e.target.value})}/></Field><footer className="dz-actions"><Button onClick={()=>setDraft(null)}>{t('Cancel')}</Button><Button kind="primary" type="submit">{t('Save')}</Button></footer></form></Dialog>;
 return <Dialog key="list" title={t('Saved prompts')} onClose={close}>{all.error&&<Failed text={all.error} retry={all.reload}/>}{all.data?.length===0&&<p className="dz-muted">{t('Save text you use often and insert it into any chat.')}</p>}
  <div className="dz-list">{all.data?.map(p=><div className="dz-list-row" key={p.id}><span><strong dir="auto">{p.name}</strong><small dir="auto">{p.content.slice(0,120)}</small></span>{use&&<Button onClick={()=>{use(p.content);close()}}>{t('Insert')}</Button>}<Menu label={t('Options')} items={[{label:t('Edit'),icon:'edit',run:()=>setDraft(p)},{label:t('Delete'),icon:'trash',danger:true,run:()=>void act(async()=>{await call('delete_prompt',{id:p.id});all.reload()})}]}/></div>)}</div>
  <footer className="dz-actions"><Button kind="primary" icon="plus" onClick={()=>setDraft({id:null,name:'',content:''})}>{t('New prompt')}</Button></footer></Dialog>;
}
export function Backups(){
 const {settings,setSetting,confirm,toast,reload}=useApp(),act=useAct(),all=useLoad(()=>call<Backup[]>('backups'),[]),[busy,setBusy]=useState(false);
 const work=async(run:()=>Promise<void>)=>{setBusy(true);await act(run);setBusy(false);all.reload()};
 const restore=(b:Backup)=>void confirm({title:t('Replace your data with this backup?'),body:t('Chats, files, memory and settings return to {time}. Your current data is backed up first. Schedules are turned off and roadmaps paused. The emergency stop is not changed.',{time:date(b.modified_ms)}),action:t('Restore'),danger:true}).then(ok=>{if(ok)void work(async()=>{await call('restore_backup',{place:b.place,name:b.name});await reload();toast(t('Backup restored'),'success')})});
 return <section className="dz-settings"><h2>{t('Backups')}</h2><p className="dz-muted">{t('A backup holds your chats, files, memory and settings, not your project folders. It is not encrypted, so keep copies somewhere private.')}</p>
  <Switch label={t('Back up automatically every day')} hint={t('The seven newest automatic backups are kept.')} on={settings.auto_backup!=='0'} change={on=>void setSetting('auto_backup',on?'1':'0')}/>
  <div className="dz-row"><Button icon="archive" disabled={busy} onClick={()=>void work(async()=>{await call('create_backup');toast(t('Backup created and checked'),'success')})}>{busy?t('Working…'):t('Back up now')}</Button></div>
  {all.error&&<Failed text={all.error} retry={all.reload}/>}
  <div className="dz-list">{all.data?.map(b=><div className="dz-list-row" key={b.place+b.name}><Icon name="archive"/><span><strong>{date(b.modified_ms)}</strong><small>{bytes(b.size)} · {b.place==='downloads'?t('In Downloads'):b.name.includes('-auto')?t('Automatic'):b.name.includes('before-restore')?t('Made before a restore'):t('Made by you')}</small></span><Menu label={t('Options')} items={[{label:t('Restore'),icon:'history',disabled:busy,run:()=>restore(b)},...(b.place==='dakzo'?[{label:t('Copy to Downloads'),icon:'download' as const,run:()=>void work(async()=>{const r=await call<{path:string}>('export_backup',{name:b.name});toast(t('Saved to {path}',{path:r.path}),'success')})},null,{label:t('Delete'),icon:'trash' as const,danger:true,run:()=>void confirm({title:t('Delete this backup?'),body:date(b.modified_ms),action:t('Delete'),danger:true}).then(ok=>{if(ok)void work(async()=>{await call('delete_backup',{name:b.name})})})}]:[])]}/></div>)}</div>
 </section>;
}
export function Background({health,refresh}:{health:Health|null;refresh:()=>void}){
 const {settings,setSetting}=useApp(),act=useAct(),m=health?.machine,on=!!settings.quiet_from&&!!settings.quiet_to;
 return <section className="dz-settings"><h2>{t('Startup and background work')}</h2>
  <Switch label={t('Daily summary')} hint={t('One notification a day with finished work and blockers. Counted from your records, without AI.')} on={!!settings.daily_summary} change={v=>void setSetting('daily_summary',v?'18:00':'')}/>
  {settings.daily_summary&&<Field label={t('Time')}><input className="dz-input" type="time" required value={settings.daily_summary} onChange={e=>{if(e.target.value)void setSetting('daily_summary',e.target.value)}}/></Field>}
  {health&&(health.autostart===null?<p className="dz-muted">{t('Start with Windows is available in the installed Windows version of DAKZO.')}</p>:<Switch label={t('Start with Windows')} hint={t('Opens in the tray when you sign in, so schedules can run.')} on={health.autostart} change={v=>void act(async()=>{await call('autostart',{on:v});if(v)await setSetting('close_to_tray','1');refresh()})}/>)}
  <Field label={t('Hold background work below this battery level')} hint={t('Applies to schedules and roadmap steps while unplugged. Chats you start always run.')}><select className="dz-input" value={settings.battery_floor||'30'} onChange={e=>void setSetting('battery_floor',e.target.value)}><option value="0">{t('Never hold')}</option>{['15','30','50','80'].map(v=><option key={v} value={v}>{v}%</option>)}</select></Field>
  {m&&<p className="dz-muted">{m.battery===null?t('No battery reported'):m.plugged?t('Battery {n}%, plugged in',{n:m.battery}):t('Battery {n}%, not plugged in',{n:m.battery})}{m.memory_free!==null&&m.memory_total!==null&&<> · {t('{free} of {all} memory free',{free:bytes(m.memory_free),all:bytes(m.memory_total)})}</>}</p>}
  <Switch label={t('Quiet hours')} hint={t('No pop-ups or taskbar signals. Notifications are still saved.')} on={on} change={v=>{void setSetting('quiet_from',v?'22:00':'');void setSetting('quiet_to',v?'07:00':'')}}/>
  {on&&<div className="dz-columns"><Field label={t('From')}><input className="dz-input" type="time" required value={settings.quiet_from} onChange={e=>{if(e.target.value)void setSetting('quiet_from',e.target.value)}}/></Field><Field label={t('Until')}><input className="dz-input" type="time" required value={settings.quiet_to} onChange={e=>{if(e.target.value)void setSetting('quiet_to',e.target.value)}}/></Field></div>}
 </section>;
}
export function Support(){
 const {toast}=useApp(),act=useAct();
 return <Button icon="download" title={t('Versions, settings, counts and error codes. No chats, memory, file names or paths.')} onClick={()=>void act(async()=>{const r=await call<{path:string}>('support_report');toast(t('Saved to {path}',{path:r.path}),'success')})}>{t('Save support report')}</Button>;
}
