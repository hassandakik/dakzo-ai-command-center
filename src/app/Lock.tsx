import React,{useCallback,useEffect,useRef,useState} from 'react';
import {call,errorCode} from './api';
import {explain,t} from './i18n';
import {Button,Dialog,Field,Icon,Mark,useAct,useApp} from './ui';
import type {StopReport} from './stop';

export type LockState={enabled:boolean;locked:boolean;minutes:number;wait_ms:number;language:string;theme:string;accent:string};

/** Reads the backend's lock and turns it on after the chosen idle time. */
export function useLock(){
 const [lock,setLock]=useState<LockState|null>(null);
 const refresh=useCallback(async()=>{try{setLock(await call<LockState>('lock_state'))}catch{/* The store's own error is shown by the start screen. */}},[]);
 const lockNow=useCallback(async()=>{await call('lock');window.speechSynthesis?.cancel();setLock(l=>l&&{...l,locked:true})},[]);
 useEffect(()=>{void refresh()},[refresh]);
 const limit=lock?.enabled&&!lock.locked?lock.minutes*60_000:0;
 useEffect(()=>{
  if(!limit)return;
  let last=Date.now(),asked=false;
  // Also covers waking from sleep: the first movement must not count as presence.
  const check=()=>{if(Date.now()-last<limit)return false;if(!asked){asked=true;void lockNow().catch(()=>{asked=false})}return true};
  const used=()=>{if(!check())last=Date.now()};
  const events=['pointermove','pointerdown','keydown','wheel'];
  for(const e of events)window.addEventListener(e,used,{capture:true,passive:true});
  const timer=setInterval(check,5000);
  return()=>{for(const e of events)window.removeEventListener(e,used,{capture:true});clearInterval(timer)};
 },[limit,lockNow]);
 return {lock,refresh,lockNow};
}

export function LockScreen({state,done,stop,stopping,report}:{state:LockState;done:()=>void;stop:()=>void;stopping:boolean;report:StopReport|null}){
 const ref=useRef<HTMLDialogElement>(null),[secret,setSecret]=useState(''),[error,setError]=useState(''),[busy,setBusy]=useState(false),[until,setUntil]=useState(Date.now()+state.wait_ms),[now,setNow]=useState(Date.now());
 // A modal dialog also covers dialogs that were open when the lock came on.
 useEffect(()=>{const d=ref.current!;d.showModal();return()=>d.close()},[]);
 const wait=Math.max(0,Math.ceil((until-now)/1000));
 useEffect(()=>{if(!wait)return;const timer=setTimeout(()=>setNow(Date.now()),500);return()=>clearTimeout(timer)},[wait,now]);
 const submit=async(e:React.FormEvent)=>{
  e.preventDefault();if(busy||wait||!secret)return;setBusy(true);setError('');
  try{await call('unlock',{secret});setSecret('');done()}
  catch(x){setSecret('');setError(explain(errorCode(x)));try{const s=await call<LockState>('lock_state');setNow(Date.now());setUntil(Date.now()+s.wait_ms)}catch{/* The next try reports it. */}}
  finally{setBusy(false);ref.current?.querySelector('input')?.focus()}
 };
 return <dialog ref={ref} className="dz-lock" aria-label={t('DAKZO is locked')} onCancel={e=>e.preventDefault()} onClose={()=>{const d=ref.current;if(d?.isConnected&&!d.open)d.showModal()}}>
  <form onSubmit={e=>void submit(e)}><Mark size={44}/><h1>{t('DAKZO is locked')}</h1><p className="dz-muted">{t('Running and scheduled work continues.')}</p>
   <Field label={t('Passcode or recovery code')}><input className="dz-input" type="password" autoFocus autoComplete="off" maxLength={256} value={secret} onChange={e=>setSecret(e.target.value)}/></Field>
   {wait>0?<p className="dz-warn" role="alert"><Icon name="clock"/><span>{t('Too many wrong tries. Try again in {n} seconds.',{n:wait})}</span></p>:error&&<p className="dz-warn" role="alert"><Icon name="alert"/><span>{error}</span></p>}
   <Button kind="primary" type="submit" disabled={busy||wait>0||!secret}>{t('Unlock')}</Button></form>
  <footer>{report&&<p role="status">{report.confirmed?t('The controller confirmed the stop. All AI work is blocked.'):t('AI work is blocked in this window, but the controller did not confirm the stop. Use Emergency stop again.')}{report.saved==='no'&&<> {t('THE STOP WAS NOT SAVED. Do not close DAKZO.')}</>}</p>}
   <button type="button" className="dz-stop" disabled={stopping} onClick={stop}><Icon name="stop"/>{stopping?t('Stopping…'):t('Emergency stop')}</button></footer>
 </dialog>;
}

export function LockSettings(){
 const {lock,refreshLock,lockNow}=useApp(),act=useAct();
 const [form,setForm]=useState<'set'|'remove'|null>(null),[current,setCurrent]=useState(''),[next,setNext]=useState(''),[again,setAgain]=useState(''),[code,setCode]=useState(''),[error,setError]=useState('');
 const close=()=>{setForm(null);setCurrent('');setNext('');setAgain('');setError('')};
 const save=async(e:React.FormEvent)=>{
  e.preventDefault();if(form==='set'&&next!==again){setError(t('The two passcodes are different.'));return}
  try{const r=await call<{recovery:string}|null>('set_lock',{current,passcode:form==='set'?next:null});close();if(r)setCode(r.recovery);await refreshLock()}catch(x){setError(explain(errorCode(x)))}
 };
 const secret=(label:string,value:string,change:(v:string)=>void,hint?:string)=><Field label={label} hint={hint}><input className="dz-input" type="password" autoComplete="off" required maxLength={256} value={value} onChange={e=>change(e.target.value)}/></Field>;
 return <section className="dz-settings"><h2>{t('App lock')}</h2><p className="dz-muted">{t('Asks for a passcode when DAKZO starts, and after a pause. It protects this window, not the files on this computer: also lock Windows and use disk encryption.')}</p>
  {lock?.enabled&&<Field label={t('Lock when unused for')}><select className="dz-input" value={lock.minutes} onChange={e=>void act(async()=>{await call('lock_after',{minutes:Number(e.target.value)});await refreshLock()})}><option value={0}>{t('Only at start and by hand')}</option>{[1,5,15,30,60].map(n=><option key={n} value={n}>{t('{n} min',{n})}</option>)}</select></Field>}
  <div className="dz-row">{lock?.enabled?<><Button kind="primary" icon="shield" onClick={()=>void act(lockNow)}>{t('Lock now')}</Button><Button onClick={()=>setForm('set')}>{t('Change passcode')}</Button><Button onClick={()=>setForm('remove')}>{t('Turn off lock')}</Button></>:<Button icon="shield" disabled={!lock} onClick={()=>setForm('set')}>{t('Set a passcode')}</Button>}</div>
  {form&&<Dialog title={form==='remove'?t('Turn off lock'):lock?.enabled?t('Change passcode'):t('Set a passcode')} onClose={close}><form onSubmit={e=>void save(e)}>
   {lock?.enabled&&secret(t('Current passcode or recovery code'),current,setCurrent)}{form==='set'&&<>{secret(t('New passcode'),next,setNext,t('At least 6 characters.'))}{secret(t('Repeat the new passcode'),again,setAgain)}</>}
   {error&&<p className="dz-warn" role="alert"><Icon name="alert"/><span>{error}</span></p>}
   <footer className="dz-actions"><Button onClick={close}>{t('Cancel')}</Button><Button kind="primary" type="submit">{form==='remove'?t('Turn off lock'):t('Save')}</Button></footer></form></Dialog>}
  {code&&<Dialog title={t('Write down your recovery code')} onClose={()=>setCode('')}><p>{t('It opens DAKZO if you forget the passcode. It is shown only now, and an earlier code no longer works.')}</p><p className="dz-code-once"><bdi dir="ltr">{code}</bdi></p><p className="dz-muted">{t('Keep it outside this computer. DAKZO cannot recover it for you.')}</p><footer className="dz-actions"><Button kind="primary" onClick={()=>setCode('')}>{t('I have written it down')}</Button></footer></Dialog>}
 </section>;
}
