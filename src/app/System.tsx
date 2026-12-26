import React,{useEffect,useState} from 'react';
import {Night} from './Resident';
import {call,type Backup,type Health,type Prompt} from './api';
import {bytes} from './logic';
import {Outside} from './Outside';
import {Storage} from './Space';
import {date,t} from './i18n';
import {Better} from './Better';
import {Processes} from './Processes';
import {Button,Dialog,Failed,Field,Icon,Menu,Switch,useAct,useApp,useLoad} from './ui';

export function Prompts({close,use}:{close:()=>void;use?:(text:string)=>void}){
 const {toast}=useApp(),act=useAct(),all=useLoad(()=>call<Prompt[]>('prompts'),[]),[draft,setDraft]=useState<{id:string|null;name:string;content:string}|null>(null),[old,setOld]=useState<{id:string;all:{name:string;content:string;updated_ms:number}[]}|null>(null),[learn,setLearn]=useState<Prompt|null>(null);
 if(learn)return <Better id={learn.id} name={learn.name} close={()=>{setLearn(null);all.reload()}}/>;
 if(old&&!draft)return <Dialog key="old" title={t('Earlier versions')} onClose={()=>setOld(null)}>{old.all.length===0&&<p className="dz-muted">{t('This prompt has not been changed yet.')}</p>}<div className="dz-list">{old.all.map((v,i)=><div className="dz-list-row" key={i}><span><strong dir="auto">{v.name}</strong><small>{date(v.updated_ms)}</small><small dir="auto">{v.content.slice(0,200)}</small></span><Button onClick={()=>{setDraft({id:old.id,name:v.name,content:v.content});setOld(null)}}>{t('Use this version')}</Button></div>)}</div></Dialog>;
 if(draft)return <Dialog key="edit" title={draft.id?t('Edit prompt'):t('New prompt')} onClose={()=>setDraft(null)}><form onSubmit={e=>{e.preventDefault();void act(async()=>{await call('save_prompt',{...draft});setDraft(null);all.reload();toast(t('Saved'),'success')})}}><Field label={t('Name')}><input className="dz-input" required maxLength={100} dir="auto" value={draft.name} onChange={e=>setDraft({...draft,name:e.target.value})}/></Field><Field label={t('Text')}><textarea className="dz-input" required rows={6} dir="auto" value={draft.content} onChange={e=>setDraft({...draft,content:e.target.value})}/></Field><footer className="dz-actions"><Button onClick={()=>setDraft(null)}>{t('Cancel')}</Button><Button kind="primary" type="submit">{t('Save')}</Button></footer></form></Dialog>;
 return <Dialog key="list" title={t('Saved prompts')} onClose={close}>{all.error&&<Failed text={all.error} retry={all.reload}/>}{all.data?.length===0&&<p className="dz-muted">{t('Save text you use often and insert it into any chat.')}</p>}
  <div className="dz-list">{all.data?.map(p=><div className="dz-list-row" key={p.id}><span><strong dir="auto">{p.name}</strong><small dir="auto">{p.content.slice(0,120)}</small></span>{use&&<Button onClick={()=>{use(p.content);close()}}>{t('Insert')}</Button>}<Menu label={t('Options')} items={[{label:t('Edit'),icon:'edit',run:()=>setDraft(p)},{label:t('Improve from results'),icon:'spark',run:()=>setLearn(p)},{label:t('Earlier versions'),icon:'history',run:()=>void act(async()=>setOld({id:p.id,all:await call('prompt_versions',{id:p.id})}))},{label:t('Delete'),icon:'trash',danger:true,run:()=>void act(async()=>{await call('delete_prompt',{id:p.id});all.reload()})}]}/></div>)}</div>
  <footer className="dz-actions"><Button kind="primary" icon="plus" onClick={()=>setDraft({id:null,name:'',content:''})}>{t('New prompt')}</Button></footer></Dialog>;
}
/** Asks for a password where one is needed, and what a restore should bring back. */
function BackupDialog({b,what,close,done}:{b:Backup;what:'restore'|'export';close:()=>void;done:(text:string)=>void}){
 const {reload}=useApp(),act=useAct(),vault=useLoad(()=>call<{on:boolean}>('vault_state'),[]),[locked,setLocked]=useState(true),[password,setPassword]=useState(''),[again,setAgain]=useState(''),[gone,setGone]=useState(false),[busy,setBusy]=useState(false);
 const out=what==='export',different=out&&locked&&!!again&&again!==password;
 const run=async()=>{setBusy(true);await act(async()=>{if(out){const r=await call<{path:string}>('export_backup',{name:b.name,password:locked?password:null});done(t('Saved to {path}',{path:r.path}))}else{await call('restore_backup',{place:b.place,name:b.name,password,delete_again:gone});await reload();done(t('Backup restored'))}});setBusy(false)};
 const field=(label:string,value:string,change:(v:string)=>void,hint?:string)=><Field label={label} hint={hint}><input className={`dz-input ${label===t('Password again')?'dz-again':'dz-password'}`} type="password" autoComplete="off" required minLength={out?10:1} maxLength={256} value={value} onChange={e=>change(e.target.value)}/></Field>;
 return <Dialog title={out?t('Copy to Downloads'):t('Replace your data with this backup?')} onClose={close}><form onSubmit={e=>{e.preventDefault();if(!different)void run()}}>
  {out?<><label className="dz-check"><input type="checkbox" checked={locked} disabled={vault.data?.on} onChange={e=>setLocked(e.target.checked)}/>{t('Protect the copy with a password')}</label>
   {locked?<>{field(t('Password'),password,setPassword,t('At least 10 characters. DAKZO does not store it. Without it, nobody can open the copy, not even you.'))}{field(t('Password again'),again,setAgain)}{different&&<p className="dz-warn"><Icon name="alert"/>{t('The two passwords differ.')}</p>}</>:<p className="dz-warn"><Icon name="alert"/>{t('Anyone who gets this file can read your chats and memory.')}</p>}</>
  :<><p>{t('Chats, files, memory and settings return to {time}. Your current data is backed up first. Schedules are turned off and roadmaps paused. The emergency stop is not changed.',{time:date(b.modified_ms)})}</p>{b.sealed&&field(t('Password'),password,setPassword)}
   <label className="dz-check"><input type="checkbox" checked={gone} onChange={e=>setGone(e.target.checked)}/>{t('Do not bring back chats and memories I deleted since then')}</label></>}
  <footer className="dz-actions"><Button onClick={close}>{t('Cancel')}</Button><Button kind={out?'primary':'danger'} type="submit" disabled={busy||different}>{busy?t('Working…'):out?t('Copy'):t('Restore')}</Button></footer></form></Dialog>;
}
function Meaning(){
 const {settings,setSetting}=useApp(),found=useLoad(()=>call<{on:boolean;model:string|null;pieces:number;reading:boolean;projects:{name:string;done:number;all:number;cut:boolean}[]}>('meaning'),[settings.meaning]),s=found.data;
 useEffect(()=>{if(!s?.reading)return;const timer=setTimeout(found.reload,1000);return()=>clearTimeout(timer)},[s]);
 return <><Switch label={t('Find by meaning')} hint={t('Chats, memories and files of recent projects are read by a small model on this computer. Turning it off deletes what was kept for it.')} on={settings.meaning!=='0'} change={v=>void setSetting('meaning',v?'1':'0')}/>
  {s?.on&&<p className="dz-muted dz-meaning">{s.model?t('{model} is used. {n} parts are ready.',{model:s.model,n:s.pieces})+(s.reading?` ${t('Reading…')}`:''):t('No embedding model is installed in Ollama, so only words are searched. A small one such as nomic-embed-text is enough.')}</p>}
  {s?.on&&s.projects.length>0&&<ul className="dz-muted">{s.projects.map((p,i)=><li key={i}><bdi>{p.name}</bdi>: {t('{done} of {all} files read',{done:p.done,all:p.all})}{p.cut&&<> · {t('too large to read completely')}</>}</li>)}</ul>}</>;
}
function FileRetention(){
 const {settings,setSetting,confirm}=useApp(),act=useAct();
 const choose=(v:string)=>void act(async()=>{
  if(v!=='0'){const c=await call<{versions:number;undo:number}>('old_files',{days:Number(v)});if(!await confirm({title:t('Delete old copies automatically?'),body:t('Now {versions} earlier versions of saved files and {undo} copies for undo are older than {days} days. The newest version of every file, the records of what was changed, and your project files stay. Changes that old can then no longer be undone here.',{days:v,versions:c.versions,undo:c.undo}),action:t('Delete old copies'),danger:true}))return}
  await setSetting('file_days',v)});
 return <Field label={t('Delete old copies after')} hint={t('Earlier versions of saved files, and copies for undo.')}><select className="dz-input dz-file-days" value={settings.file_days||'0'} onChange={e=>choose(e.target.value)}><option value="0">{t('Never')}</option>{['30','90','180','365'].map(d=><option key={d} value={d}>{t('{n} days',{n:d})}</option>)}</select></Field>;
}
function Retention(){
 const {settings,setSetting,confirm}=useApp(),act=useAct(),days=settings.chat_days||'0';
 const choose=(v:string)=>void act(async()=>{
  if(v!=='0'){const {count}=await call<{count:number}>('old_chats',{days:Number(v)});if(!await confirm({title:t('Delete old chats automatically?'),body:t('Chats unused for {days} days are deleted with their attachments, now {count} of them. Saved files, memories, pinned chats and chats of unfinished roadmaps stay.',{days:v,count}),action:t('Delete old chats'),danger:true}))return}
  await setSetting('chat_days',v)});
 return <Field label={t('Delete unused chats after')} hint={t('Pinned chats always stay.')}><select className="dz-input dz-chat-days" value={days} onChange={e=>choose(e.target.value)}><option value="0">{t('Never')}</option>{['30','90','180','365'].map(d=><option key={d} value={d}>{t('{n} days',{n:d})}</option>)}</select></Field>;
}
export function Backups(){
 const {settings,setSetting,confirm,toast}=useApp(),act=useAct(),all=useLoad(()=>call<Backup[]>('backups'),[]),[busy,setBusy]=useState(false);
 const work=async(run:()=>Promise<void>)=>{setBusy(true);await act(run);setBusy(false);all.reload()};
 const [asked,setAsked]=useState<{b:Backup;what:'restore'|'export'}|null>(null);
 return <section className="dz-settings"><h2>{t('Backups')}</h2><p className="dz-muted">{t('A backup holds your chats, files, memory and settings, not your project folders. Copies for another place can have a password.')}</p>
  <Switch label={t('Back up automatically every day')} hint={t('The seven newest automatic backups are kept.')} on={settings.auto_backup!=='0'} change={on=>void setSetting('auto_backup',on?'1':'0')}/>
  <div className="dz-row"><Button icon="archive" disabled={busy} onClick={()=>void work(async()=>{await call('create_backup');toast(t('Backup created and checked'),'success')})}>{busy?t('Working…'):t('Back up now')}</Button></div>
  {all.error&&<Failed text={all.error} retry={all.reload}/>}
  <div className="dz-list">{all.data?.map(b=><div className="dz-list-row" key={b.place+b.name}><Icon name="archive"/><span><strong>{date(b.modified_ms)}</strong><small>{bytes(b.size)}{b.sealed&&<> · {t('Protected by a password')}</>} · {b.place==='outside'?t('In the second place'):b.place==='downloads'?t('In Downloads'):b.name.includes('-auto')?t('Automatic'):b.name.includes('before-restore')?t('Made before a restore'):b.name.includes('before-encryption')?t('Made before encryption'):t('Made by you')}</small></span><Menu label={t('Options')} items={[{label:t('Restore'),icon:'history',disabled:busy,run:()=>setAsked({b,what:'restore'})},...(b.place==='dakzo'?[{label:t('Copy to Downloads'),icon:'download' as const,run:()=>setAsked({b,what:'export'})},null,{label:t('Delete'),icon:'trash' as const,danger:true,run:()=>void confirm({title:t('Delete this backup?'),body:date(b.modified_ms),action:t('Delete'),danger:true}).then(ok=>{if(ok)void work(async()=>{await call('delete_backup',{name:b.name})})})}]:[])]}/></div>)}</div>
  <Outside changed={all.reload} seen={all.data}/>
  <Storage/>
  <Retention/><FileRetention/>
  <Meaning/>
  {asked&&<BackupDialog {...asked} close={()=>setAsked(null)} done={text=>{setAsked(null);all.reload();toast(text,'success')}}/>}
 </section>;
}
export function Background({health,refresh}:{health:Health|null;refresh:()=>void}){
 const {settings,setSetting}=useApp(),act=useAct(),m=health?.machine,on=!!settings.quiet_from&&!!settings.quiet_to,profile=settings.power_profile??'';
 return <section className="dz-settings"><h2>{t('Startup and background work')}</h2>
  <Switch label={t('Summarise chats by itself')} hint={t('A local model writes a short summary of longer chats half an hour after their last message, while nothing else runs. History shows and searches it.')} on={settings.auto_summary==='1'} change={v=>void setSetting('auto_summary',v?'1':'0')}/>
  <Switch label={t('Daily summary')} hint={t('One notification a day with finished work and blockers. Counted from your records, without AI.')} on={!!settings.daily_summary} change={v=>void setSetting('daily_summary',v?'18:00':'')}/>
  {settings.daily_summary&&<Field label={t('Time')}><input className="dz-input" type="time" required value={settings.daily_summary} onChange={e=>{if(e.target.value)void setSetting('daily_summary',e.target.value)}}/></Field>}
  {health&&(health.autostart===null?<p className="dz-muted">{t('Start with Windows is available in the installed Windows version of DAKZO.')}</p>:<Switch label={t('Start with Windows')} hint={t('Opens in the tray when you sign in, so schedules can run.')} on={health.autostart} change={v=>void act(async()=>{await call('autostart',{on:v});if(v)await setSetting('close_to_tray','1');refresh()})}/>)}
  <Switch label={t('Continue interrupted tasks after a restart')} hint={t('If DAKZO was closed or crashed during a task, it goes on once by itself from the recorded steps. Changes still wait for your approval. After an emergency stop nothing goes on by itself.')} on={settings.go_on==='1'} change={v=>void setSetting('go_on',v?'1':'0')}/>
  <Switch label={t('Start DAKZO again after a crash')} hint={t('A small separate process waits beside DAKZO and starts it again if it ends unexpectedly, at most three times in a row. Not after you quit it, and never after an emergency stop.')} on={settings.guardian==='1'} change={v=>void setSetting('guardian',v?'1':'0')}/>
  <Switch label={t('Do scheduled work while DAKZO is closed')} hint={t('After you quit, a small separate process waits. When a schedule is due or a started roadmap can go on, it opens DAKZO without a window in the tray, and DAKZO closes again after the work. Not after an emergency stop, and not after this computer was restarted unless DAKZO starts with Windows.')} on={settings.work_closed==='1'} change={v=>void setSetting('work_closed',v?'1':'0')}/>
  <Field label={t('Power profile')} hint={profile==='unattended'?t('While plugged in, DAKZO keeps this computer from falling asleep as long as a task is running or a schedule is due within 12 hours. The screen may turn off. Closing the lid can still put it to sleep.'):profile==='saver'?t('Schedules, roadmap steps and automatic checks wait until you plug in.'):t('This computer sleeps as usual. Work that was due meanwhile follows your schedule settings.')}><select className="dz-input" value={profile} onChange={e=>void setSetting('power_profile',e.target.value)}><option value="">{t('Normal sleep')}</option><option value="unattended">{t('Keep working while plugged in')}</option><option value="saver">{t('Protect the battery')}</option></select></Field>
  {profile==='unattended'&&health&&<p className="dz-muted">{health.awake===null?t('Keeping the computer awake works only on Windows.'):health.awake?t('DAKZO is keeping this computer awake now.'):t('Nothing needs this computer to stay awake right now.')} {t('No Windows power setting is changed.')}</p>}
  <Night health={health} refresh={refresh}/>
  <Switch label={t('Step aside while you use the computer heavily')} hint={t('New background work waits while a full-screen app is open or other programs keep the processor busy.')} on={settings.step_aside!=='0'} change={v=>void setSetting('step_aside',v?'1':'0')}/>
  <Switch label={t('Load the AI model when I start typing')} hint={t('The first answer comes sooner. Nothing you type is sent for this. Not while the battery is low or another program needs the computer.')} on={settings.warm!=='0'} change={v=>void setSetting('warm',v?'1':'0')}/>
  <Field label={t('Pause when the computer gets this hot')} hint={t('Background work waits, and running tasks pause between steps for up to 10 minutes, until it is 10 degrees cooler.')}><select className="dz-input" value={settings.heat_limit||'90'} onChange={e=>void setSetting('heat_limit',e.target.value)}><option value="0">{t('Never pause')}</option>{['70','80','85','90','95'].map(v=><option key={v} value={v}>{v} °C</option>)}</select></Field>
  {health&&settings.heat_limit!=='0'&&<p className="dz-muted">{health.temperature?t(health.temperature.source==='graphics'?'Graphics card: {n} °C':'Computer: {n} °C',{n:health.temperature.celsius}):t('No temperature available now. DAKZO reads system sensors, and NVIDIA cards while a task runs. Many computers report neither.')}</p>}
  {profile!=='saver'&&<Field label={t('Hold background work below this battery level')} hint={t('Applies to schedules and roadmap steps while unplugged. Chats you start always run.')}><select className="dz-input" value={settings.battery_floor||'30'} onChange={e=>void setSetting('battery_floor',e.target.value)}><option value="0">{t('Never hold')}</option>{['15','30','50','80'].map(v=><option key={v} value={v}>{v}%</option>)}</select></Field>}
  {m&&<p className="dz-muted">{m.battery===null?t('No battery reported'):m.plugged?t('Battery {n}%, plugged in',{n:m.battery}):t('Battery {n}%, not plugged in',{n:m.battery})}{m.memory_free!==null&&m.memory_total!==null&&<> · {t('{free} of {all} memory free',{free:bytes(m.memory_free),all:bytes(m.memory_total)})}</>}{m.processor!==null&&<> · {t('Processor {n}% busy',{n:m.processor})}</>}{m.disk_free!==null&&<> · {t('{n} free on this disk',{n:bytes(m.disk_free)})}</>}</p>}
  <Processes/>
  <Switch label={t('Quiet hours')} hint={t('No pop-ups or taskbar signals. Notifications are still saved.')} on={on} change={v=>{void setSetting('quiet_from',v?'22:00':'');void setSetting('quiet_to',v?'07:00':'')}}/>
  {on&&<div className="dz-columns"><Field label={t('From')}><input className="dz-input" type="time" required value={settings.quiet_from} onChange={e=>{if(e.target.value)void setSetting('quiet_from',e.target.value)}}/></Field><Field label={t('Until')}><input className="dz-input" type="time" required value={settings.quiet_to} onChange={e=>{if(e.target.value)void setSetting('quiet_to',e.target.value)}}/></Field></div>}
 </section>;
}
export function Support(){
 const {toast}=useApp(),act=useAct();
 return <Button icon="download" title={t('Versions, settings, counts and error codes. No chats, memory, file names or paths.')} onClick={()=>void act(async()=>{const r=await call<{path:string}>('support_report');toast(t('Saved to {path}',{path:r.path}),'success')})}>{t('Save support report')}</Button>;
}
