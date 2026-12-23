import React,{useEffect,useRef,useState} from 'react';
import {subscribe} from './bus';
import {explain,language,t} from './i18n';
import {work} from './ProjectTools';
import {Button,Icon,useAct,useApp,useLoad} from './ui';
import type {Route} from './ui';

type State={allowed:boolean;listening:boolean;here:boolean;phrases:{id:string;en:string;fr:string;ar:string}[]};
/** A command at the start of the text or as its own last sentence, for dictation. */
const CALL=/(^|[.!?؟\n]\s*)((?:dakzo|dak zo|dakso|daxo|computer|ordinateur|داكزو|حاسوب)[\s,،:][^\n]{2,60})$/i;
export const obey=(command:string)=>window.dispatchEvent(new CustomEvent('dz-voice',{detail:command}));
/** Takes a dictated command out of a message; everything else stays as written. */
export async function spokenIn(text:string):Promise<{rest:string;command:string}|null>{
 const m=CALL.exec(text);if(!m)return null;
 const r=await work<{command:string|null}>({do:'understand',text:m[2]}).catch(()=>null);
 return r?.command&&r.command!=='unknown'?{rest:text.slice(0,m.index+m[1].length).trimEnd(),command:r.command}:null;
}
const VIEWS=['projects','tasks','roadmaps','history','files','notifications','security','dashboard','settings'];
/** Carries commands out, and shows as long as the microphone is on. */
export function HandsFree(){
 const {go,toast}=useApp(),[on,setOn]=useState<''|'starting'|'on'>('');
 const act=useRef((_:string)=>{});
 act.current=command=>{
  if(command==='quiet'){window.speechSynthesis?.cancel();return}
  if(command==='approval'){toast(t('Nothing is ever approved by voice. Use the button.'),'info');return}
  if(command!=='cancel'&&document.querySelector('dialog[open]')){toast(t('Close the open window first.'),'info');return}
  if(command==='chat')go({view:'chat',id:null});else if(VIEWS.includes(command))go({view:command} as Route);
  else if(!window.dispatchEvent(new CustomEvent('dz-voice-chat',{detail:command,cancelable:true})))return;
  else toast(t('Open a chat for this command.'),'info');
 };
 useEffect(()=>{
  const heard=(e:Event)=>act.current((e as CustomEvent<string>).detail);window.addEventListener('dz-voice',heard);
  const starting=(e:Event)=>setOn((e as CustomEvent<boolean>).detail?'starting':'');window.addEventListener('dz-listening',starting);
  const off=subscribe(e=>{if(e.type!=='voice')return;if(e.command==='ready')setOn('on');else if(e.command==='ended'){setOn('');if(e.error)toast(explain(e.error),'error')}else act.current(e.command)});
  void work<State>({do:'voice'}).then(s=>{if(s.listening)setOn('on')},()=>{});
  return()=>{window.removeEventListener('dz-voice',heard);window.removeEventListener('dz-listening',starting);off()};
 },[toast]);
 return on?<div className="dz-banner" role="status"><Icon name="mic"/><span>{on==='on'?t('The microphone is on for commands. Nothing is recorded or sent.'):t('Starting the speech recognition of Windows…')}</span><Button onClick={()=>void work({do:'stop_listening'}).catch(()=>{})}>{t('Stop listening')}</Button></div>:null;
}
export function VoiceSettings(){
 const {go,version}=useApp(),act=useAct(),state=useLoad(()=>work<State>({do:'voice'}),[version]),s=state.data,lang=language() as 'en'|'fr'|'ar';
 const bar=(on:boolean)=>window.dispatchEvent(new CustomEvent('dz-listening',{detail:on}));
 // The bar comes first: the answer of Windows may be faster than this request.
 const start=()=>act(async()=>{bar(true);try{await work({do:'listen',language:lang})}catch(e){bar(false);throw e}});
 return <section className="dz-settings" data-voice><h2>{t('Hands-free commands')}</h2><p className="dz-muted">{t('Say “DAKZO” and a phrase from the list. It also works when you dictate or type it in the message field. Nothing is ever approved by voice, and the microphone is off until you start it here.')}</p>
  {s&&(s.allowed?<div className="dz-actions"><Button icon="mic" disabled={!s.here} title={s.here?undefined:explain('VOICE_ONLY_WINDOWS')} onClick={()=>void start()}>{t('Start listening')}</Button>{!s.here&&<span className="dz-muted">{explain('VOICE_ONLY_WINDOWS')}</span>}</div>:<div className="dz-actions"><span className="dz-muted">{t('Switched off.')}</span><Button onClick={()=>go({view:'security'})}>{t('Allow it under Security')}</Button></div>)}
  {s&&<details><summary>{t('Phrases')}</summary><ul>{s.phrases.map(p=><li key={p.id}><bdi>DAKZO</bdi>, {p[lang]??p.en}</li>)}</ul></details>}</section>;
}
