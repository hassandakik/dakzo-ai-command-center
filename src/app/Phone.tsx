import React,{useState} from 'react';
import {date,explain,t} from './i18n';
import {work} from './ProjectTools';
import {Button,CopyButton,Failed,Field,Icon,Switch,useAct,useApp,useLoad} from './ui';

type State={on:boolean;channel:string|null;kinds:string[];names:boolean;sent_ms:number|null;error:string|null;morning:string|null};
/** Short messages to the phone, through ntfy.sh. Off until the owner switches it on. */
export function Phone(){
 const act=useAct(),{confirm,toast,status}=useApp(),state=useLoad(()=>work<State>({do:'phone'}),[]),[busy,setBusy]=useState(false),s=state.data;
 if(!s)return state.error?<Failed text={state.error} retry={state.reload}/>:null;
 const words={approval:t('DAKZO needs you.'),done:t('A task is finished.'),problem:t('Something went wrong.'),event:t('An event is about to begin.'),hello:t('Good morning from DAKZO.'),events:t('Events today: {n}'),finished:t('Tasks finished since yesterday: {n}'),waiting:t('Waiting for you: {n}'),calm:t('Nothing is waiting for you.')};
 const run=async(f:()=>Promise<unknown>)=>{setBusy(true);await act(f);setBusy(false);state.reload()};
 const set=(c:Partial<State>&{renew?:boolean})=>run(()=>work({do:'phone_set',on:c.on??s.on,kinds:c.kinds??s.kinds,names:c.names??s.names,words,renew:c.renew??false,morning:c.morning===undefined?s.morning:c.morning}));
 const kind=(k:string,name:string)=><label className="dz-check" key={k}><input type="checkbox" name={`phone-${k}`} disabled={busy} checked={s.kinds.includes(k)} onChange={()=>void set({kinds:s.kinds.includes(k)?s.kinds.filter(x=>x!==k):[...s.kinds,k]})}/> {name}</label>;
 return <section className="dz-connection dz-phone"><Icon name="bell" size={22}/><div><h2>{t('Messages to your phone')}<span className={`dz-tag is-${s.on?'on':'off'}`}>{s.on?t('On'):t('Off')}</span></h2>
  <p>{t('Your phone rings when a task finishes or needs you. The messages go through ntfy.sh, a free service without an account. You cannot answer or approve anything from the phone.')}</p>
  {!s.on?<><p className="dz-muted">{t('They leave this computer. By default they say only that something happened, without names or texts.')}</p><Button disabled={busy||!!status.blocked} onClick={()=>void set({on:true})}>{t('Switch on')}</Button></>:<>
   <ol className="dz-steps"><li>{t('Install the free app ntfy on your phone, from the App Store or Google Play.')}</li><li>{t('Tap + there and enter this name:')} <code dir="ltr" data-channel>{s.channel}</code> <CopyButton text={s.channel!}/></li><li>{t('Send a test message.')}</li></ol>
   <p className="dz-muted">{t('Whoever knows this name can read the messages. If somebody saw it, make a new one.')}</p>
   <fieldset><legend>{t('What it tells you')}</legend>{kind('approval',t('Something needs you'))}{kind('done',t('A task is finished'))}{kind('problem',t('Something went wrong'))}{kind('event',t('An event is about to begin'))}</fieldset>
   <Switch label={t('A message every morning')} hint={t('It says how many events today has, how many tasks finished and what waits for you. If the computer is off then, it comes up to six hours later.')} on={!!s.morning} change={on=>void set({morning:on?'07:30':null})}/>
   {s.morning&&<Field label={t('Time of the morning message')}><input className="dz-input" type="time" name="phone-morning" required disabled={busy} defaultValue={s.morning} key={s.morning} onBlur={e=>{const v=e.target.value;if(/^\d\d:\d\d$/.test(v)&&v!==s.morning)void set({morning:v})}}/></Field>}
   <Switch label={t('Also send the names of tasks and events')} on={s.names} change={on=>void set({names:on})}/>
   {s.error?<p className="dz-warn" role="alert"><Icon name="alert"/><span>{explain(s.error)}</span></p>:s.sent_ms&&<p className="dz-muted">{t('Last message: {time}',{time:date(s.sent_ms)})}</p>}
   <div className="dz-actions"><Button disabled={busy||!!status.blocked} onClick={()=>void run(async()=>{await work({do:'phone_test',text:t('This is a test. Messages from DAKZO arrive here.')});toast(t('The test message is sent.'),'success')})}>{t('Send a test message')}</Button><Button disabled={busy} onClick={()=>void confirm({title:t('Make a new name?'),body:t('The old one gets no more messages. Enter the new one on your phone.'),action:t('Make a new name')}).then(ok=>{if(ok)void set({renew:true})})}>{t('Make a new name')}</Button><Button disabled={busy} onClick={()=>void set({on:false})}>{t('Switch off')}</Button></div></>}
 </div></section>;
}
