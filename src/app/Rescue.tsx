import React,{useEffect,useState} from 'react';
import {call,errorCode} from './api';
import {date,explain,t} from './i18n';
import {Button,Icon} from './ui';
import {bytes} from './logic';
import {VaultLocked} from './Vault';

type State={code:string|null;backups:{name:string;size:number;modified_ms:number}[]};
type Choice={how:'repair'|'backup'|'empty';name:string};
/** Shown instead of the app when the saved data cannot be opened. */
export function Rescue({fatal,done}:{fatal:string;done:(text?:string)=>void}){
 const [state,setState]=useState<State|null>(null),[choice,setChoice]=useState<Choice>({how:'repair',name:''}),[busy,setBusy]=useState(false),[error,setError]=useState(''),[sure,setSure]=useState(false);
 const look=async()=>{setBusy(true);setError('');try{const s=await call<State>('rescue_state');if(s.code===null)done();else setState(s)}catch(e){setError(explain(errorCode(e)))}setBusy(false)};
 useEffect(()=>{void look()},[]);
 const run=async()=>{
  setBusy(true);setError('');
  try{const r=await call<{whole:boolean}>('rescue',choice);done(r.whole?t('Everything could be read.'):t('DAKZO opens again. Some data may be missing.'))}
  catch(e){setError(explain(errorCode(e)))}
  setBusy(false);setSure(false);
 };
 const pick=(how:Choice['how'],name:string,title:string,hint:string)=><label className="dz-rescue-row" key={how+name}><input type="radio" name="rescue" disabled={busy} checked={choice.how===how&&choice.name===name} onChange={()=>{setChoice({how,name});setSure(false);setError('')}}/><span><strong>{title}</strong><small>{hint}</small></span></label>;
 const damaged=state?.code==='ASSISTANT_STORE_DAMAGED';
 return <div className="dz-boot"><Icon name="alert" size={30}/><h1>{t('DAKZO could not open its saved data')}</h1><p>{state?.code?explain(state.code):fatal}</p>
  {state?.code==='VAULT_LOCKED'?<VaultLocked done={done}/>:damaged?<><p className="dz-muted">{t('Choose how to go on. The damaged file is kept in every case. Schedules are turned off and roadmaps paused. If you used a passcode and DAKZO opens without asking for it, set it again.')}</p>
   <div className="dz-rescue" role="radiogroup" aria-label={t('Ways to go on')}>
    {pick('repair','',t('Save what can still be read'),t('Best first try. Usually brings back everything or nearly everything.'))}
    {state.backups.map(b=>pick('backup',b.name,t('Go back to the backup of {time}',{time:date(b.modified_ms)}),t('{size}. Anything newer is not in it.',{size:bytes(b.size)})))}
    {pick('empty','',t('Start with empty data'),t('Chats, memory and settings start again. Your project folders are not touched.'))}
   </div>
   {error&&<p className="dz-warn" role="alert"><Icon name="alert"/>{error}</p>}
   {sure&&<p className="dz-warn"><Icon name="alert"/>{t('Really start empty? Select the button again to confirm.')}</p>}
   <Button kind={choice.how==='empty'?'danger':'primary'} disabled={busy} onClick={()=>{if(choice.how==='empty'&&!sure)setSure(true);else void run()}}>{busy?t('Working…'):t('Go on')}</Button></>
  :<>{error&&<p className="dz-warn" role="alert"><Icon name="alert"/>{error}</p>}<p className="dz-muted">{t('Nothing was deleted. Close other DAKZO windows, then try again.')}</p><Button kind="primary" disabled={busy} onClick={()=>void look()}>{t('Try again')}</Button></>}
 </div>;
}
