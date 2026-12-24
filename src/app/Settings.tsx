import {Moving} from './Moving';
import {Pace,Resident} from './Resident';
import {Renewal} from './Renewal';
import {Benchmarks} from './Benchmarks';
import {VoiceSettings} from './Voice';
import {Downloads} from './Downloads';
import {Learning} from './Learning';
import {HomeChoice,PartsSettings,ShortcutEditor} from './Parts';
import {RouteQuality} from './RouteQuality';
import {LockSettings} from './Lock';
import React,{useState} from 'react';
import {call,type Health,type Mode,type Settings as Values} from './api';
import {LANGUAGES,explain,label,t} from './i18n';
import {MODES,modeHint} from './Composer';
import {Background,Backups,Prompts,Support} from './System';
import {VaultSettings} from './Vault';
import {UsageTable} from './Views';
import {Limits} from './Limits';
import {bytes} from './logic';
import {Button,Dialog,Field,Icon,Mark,Page,Switch,useApp,useLoad,useAct} from './ui';

export const ACCENTS=['jade','cobalt','ember','plum'];
const Choice=({name,value,options,change}:{name:string;value:string;options:[string,string][];change:(v:string)=>void})=><fieldset className="dz-choice"><legend>{name}</legend>{options.map(([v,text])=><label key={v}><input type="radio" name={name} checked={value===v} onChange={()=>change(v)}/><span>{text}</span></label>)}</fieldset>;
function Look({settings,set}:{settings:Values;set:(k:string,v:string)=>void}){
 return <><Choice name={t('Language')} value={settings.language||'en'} options={LANGUAGES} change={v=>set('language',v)}/><Choice name={t('Theme')} value={settings.theme||'system'} options={[['system',t('Same as Windows')],['light',t('Light')],['dark',t('Dark')]]} change={v=>set('theme',v)}/></>;
}
export function SettingsView(){
 const {settings,setSetting,go,toast}=useApp();
 const set=(k:string,v:string)=>void setSetting(k,v);
 const [instructions,setInstructions]=useState(settings.instructions??'');
 const health=useLoad(()=>call<Health>('health'),[]),[prompts,setPrompts]=useState(false);
 return <Page title={t('Settings')}>
  <section className="dz-settings"><h2>{t('Appearance')}</h2><Look settings={settings} set={set}/><Choice name={t('Accent colour')} value={settings.accent||'jade'} options={ACCENTS.map(a=>[a,label(a)])} change={v=>set('accent',v)}/><HomeChoice/></section>
  <PartsSettings/>
  <section className="dz-settings"><h2>{t('AI and models')}</h2>
   <Field label={t('Default mode')} hint={modeHint((settings.default_mode as Mode)||'auto')}><select className="dz-input" value={settings.default_mode||'auto'} onChange={e=>set('default_mode',e.target.value)}>{MODES.map(m=><option key={m} value={m}>{label(m)}</option>)}</select></Field>
   <Field label={t('Default model')} hint={health.data?.ollama?explain(health.data.ollama):t('Automatic picks an installed model for each request.')}><select className="dz-input" value={settings.default_model??''} onChange={e=>set('default_model',e.target.value)}><option value="">{t('Automatic model')}</option>{settings.default_model&&!health.data?.models.some(m=>m.name===settings.default_model)&&<option value={settings.default_model}>{settings.default_model}</option>}{health.data?.models.map(m=><option key={m.name} value={m.name}>{m.name} · {bytes(m.size)}</option>)}</select></Field>
   <Field label={t('Context size (tokens)')} hint={t('Larger values remember more of a chat but need more memory and are slower.')}><select className="dz-input" value={settings.context_tokens||'8192'} onChange={e=>set('context_tokens',e.target.value)}>{['4096','8192','16384','32768','65536'].map(n=><option key={n} value={n}>{Number(n).toLocaleString()}</option>)}</select></Field>
   <Field label={t('Tasks that can run at the same time')} hint={t('More tasks share the same processor and memory.')}><select className="dz-input" value={settings.max_parallel||'2'} onChange={e=>set('max_parallel',e.target.value)}><option value="0">{t('Automatic, by what this computer has left')}</option>{['1','2','3','4'].map(n=><option key={n}>{n}</option>)}</select></Field>
   <Resident/><Pace health={health.data} refresh={health.reload}/>
   <Limits/>
   <Field label={t('Instructions for every chat')}><textarea className="dz-input" rows={4} dir="auto" maxLength={2000} value={instructions} onChange={e=>setInstructions(e.target.value)}/></Field><div className="dz-actions"><Button kind="primary" disabled={instructions===(settings.instructions??'')} onClick={()=>void setSetting('instructions',instructions).then(()=>toast(t('Saved'),'success'),()=>{})}>{t('Save')}</Button><Button icon="bookmark" onClick={()=>setPrompts(true)}>{t('Saved prompts')}</Button></div>{prompts&&<Prompts close={()=>setPrompts(false)}/>}
   {settings.view!=='simple'&&<><Benchmarks/><Downloads/><RouteQuality/></>}
   <h3>{t('AI usage')}</h3><UsageTable/></section>
  <section className="dz-settings"><h2>{t('Behaviour')}</h2>
   <Switch label={t('Second review before larger commits')} hint={t('Another installed model looks at significant changes, two reviews at critical ones such as sign-in or payments. This takes extra time.')} on={settings.second_review!=='0'} change={on=>set('second_review',on?'1':'0')}/>
   <Switch label={t('Keep running in the tray when the window closes')} hint={t('Tasks and schedules continue. Quit from the tray icon.')} on={settings.close_to_tray==='1'} change={on=>set('close_to_tray',on?'1':'0')}/>
   <Switch label={t('Show pop-up messages for finished tasks and approvals')} on={settings.quiet!=='1'} change={on=>set('quiet',on?'0':'1')}/>
   <Switch label={t('Read answers aloud when they finish')} hint={t('Uses only voices installed on this computer.')} on={settings.spoken==='1'} change={on=>set('spoken',on?'1':'0')}/></section>
  <VoiceSettings/>
  <Background health={health.data} refresh={health.reload}/><Learning/><Backups/><Moving/><VaultSettings/><LockSettings/>
  <Renewal/>
  <section className="dz-settings"><h2>{t('Account')}</h2><p>{t('DAKZO has no online account. Chats, files, memory and settings stay on this computer.')}</p></section>
  <section className="dz-settings"><h2>{t('Keyboard shortcuts')}</h2><ShortcutEditor/></section>
  <section className="dz-settings"><h2>{t('Advanced')}</h2><Switch label={t('Show Engine room in the sidebar')} hint={t('The original control panel: isolated development, supervisor, recovery and diagnostics.')} on={settings.advanced==='1'} change={on=>set('advanced',on?'1':'0')}/><div className="dz-row"><Button icon="engine" onClick={()=>go({view:'engine'})}>{t('Open Engine room')}</Button><Button onClick={()=>set('onboarded','0')}>{t('Show the introduction again')}</Button><Support/><Button onClick={()=>go({view:'quality'})}>{t('Requirement status')}</Button></div><p className="dz-muted">DAKZO {health.data?.version??''} · {health.data?.platform??''}</p></section>
 </Page>;
}
/** The official pages of the programs DAKZO relies on. It installs neither by itself. */
const OLLAMA='https://ollama.com/download',GIT='https://git-scm.com/downloads';
export function Onboarding(){
 const {settings,setSetting,go,projects}=useApp(),act=useAct();
 const get=(url:string)=>void act(()=>call('open_link',{url}));
 const [step,setStep]=useState(0);
 const health=useLoad(()=>call<Health>('health'),[step]);
 const h=health.data,finish=()=>void setSetting('onboarded','1');
 const steps=[
  {title:t('Welcome to DAKZO'),body:<><p>{t('Your private AI workspace. Chat, plan, review and change projects on this computer.')}</p><Look settings={settings} set={(k,v)=>void setSetting(k,v)}/></>},
  {title:t('Connect your AI'),body:!h?<p role="status">{health.error||t('Checking…')}</p>:!h.ollama&&h.models.length?<p className="dz-ok"><Icon name="check"/>{t('Installed models: {n}',{n:h.models.length})}. {t('DAKZO picks one for each request.')}</p>:<><p className="dz-warn"><Icon name="alert"/>{explain(h.ollama??'NO_LOCAL_MODELS')}</p><ol className="dz-steps"><li>{t('Install Ollama from ollama.com and start it.')}</li><li>{t('In the Ollama app, choose a model that fits your computer and download it.')}</li><li>{t('Return here and select Check again.')}</li></ol><div className="dz-row"><Button icon="globe" title={OLLAMA} onClick={()=>get(OLLAMA)}>{t('Open the download page')}</Button><Button icon="retry" onClick={health.reload}>{t('Check again')}</Button></div></>},
  {title:t('Connect a project'),body:<><p>{t('Connect a folder so DAKZO can read, search, review and change its files with you.')}</p>{projects.length?<p className="dz-ok"><Icon name="check"/>{t('Connected projects: {n}',{n:projects.length})}</p>:<Button icon="folder" onClick={()=>{finish();go({view:'projects',id:'new'})}}>{t('Add a project')}</Button>}{h&&(h.git?<p className="dz-ok"><Icon name="check"/><bdi>{h.git}</bdi></p>:<><p className="dz-warn"><Icon name="alert"/>{t('Git was not found. Chats work without it, but changes cannot be committed, compared or taken back through Git.')}</p><div className="dz-row"><Button icon="globe" title={GIT} onClick={()=>get(GIT)}>{t('Open the download page')}</Button><Button icon="retry" onClick={health.reload}>{t('Check again')}</Button></div></>)}<p className="dz-muted">{t('You can skip this and add one later.')}</p></>},
  {title:t('You stay in control'),body:<ul className="dz-points"><li><Icon name="shield"/>{t('Every file edit, commit and push waits for your approval and shows the exact change.')}</li><li><Icon name="pulse"/>{t('The activity rail shows only operations that really happened.')}</li><li><Icon name="stop"/>{t('Cancel stops one task. Emergency stop blocks all AI work and stays on, even after a restart.')}</li></ul>},
 ];
 return <Dialog title={steps[step].title} onClose={finish}><div className="dz-onboard"><Mark size={40}/>{steps[step].body}</div><footer className="dz-actions"><span className="dz-muted dz-grow">{step+1} / {steps.length}</span>{step>0&&<Button onClick={()=>setStep(step-1)}>{t('Back')}</Button>}<Button kind="primary" onClick={()=>{if(step<steps.length-1)setStep(step+1);else{finish();go({view:'chat',id:null})}}}>{step===steps.length-1?t('Start chatting'):t('Next')}</Button></footer></Dialog>;
}
