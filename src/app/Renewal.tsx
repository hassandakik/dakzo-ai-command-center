import React,{useEffect,useState} from 'react';
import {call} from './api';
import {bytes} from './logic';
import {explain,t} from './i18n';
import {Button,Failed,Icon,useAct,useApp,useLoad} from './ui';

import {renewalGate} from './renewal-gate';

const gate=renewalGate();
type Found={place:string;name:string;error?:string;version:string;notes:string;size:number;sha256:string;way:'newer'|'older'|'same'};
type State={version:string;signed:boolean;installed:boolean;here:boolean;found:Found[]};
/** New versions of DAKZO from a signed file, and the way back. */
export function Renewal(){
 const {confirm,toast}=useApp(),act=useAct(),state=useLoad(()=>call<State>('renewals'),[]),s=state.data,[busy,setBusy]=useState(gate.busy);
 useEffect(()=>gate.mount(setBusy),[]);
 const why=!s?'':!s.here?explain('UPDATE_ONLY_WINDOWS'):!s.installed?explain('UPDATE_NOT_INSTALLED'):'';
 const run=(f:Found)=>void act(async()=>{if(await gate.run(()=>confirm({title:f.way==='newer'?t('Update to version {version}?',{version:f.version}):t('Go back to version {version}?',{version:f.version}),body:f.way==='newer'?t('DAKZO makes a backup, closes, and opens again as the new version. Your data stays.'):t('DAKZO makes a backup, closes, and opens again as the older version. If that version cannot read today’s data, it shows its own last copy; the newer data stays in the backup.'),action:f.way==='newer'?t('Update'):t('Go back')}),()=>call('renew',{place:f.place,name:f.name,sha256:f.sha256,back:f.way==='older'})))toast(t('The installer is running. DAKZO closes now.'),'success')});
 return <section className="dz-settings dz-renewal"><h2>{t('Updates')}</h2>
  {state.error&&<Failed text={state.error} retry={state.reload}/>}
  {s&&<><p>{t('This is version {version}.',{version:s.version})}</p>
   {!s.signed?<p className="dz-muted">{t('This build has no update key, so it accepts no update files. Install a newer version with its own installer; your data stays.')}</p>:<>
    <p className="dz-muted">{t('Put an update file in your Downloads folder and look again. Only files signed with your update key are accepted, and DAKZO never downloads one by itself.')}</p>
    {!s.found.length&&<p>{t('No update files were found.')}</p>}
    {!!s.found.length&&<div className="dz-list">{s.found.map(f=><div className="dz-list-row" key={f.place+f.name}><Icon name={f.error?'alert':'download'}/><span><strong dir="ltr">{f.error?f.name:f.version}</strong><small>{f.error?explain(f.error):<>{bytes(f.size)} · {f.place==='kept'?t('Kept by DAKZO'):t('In Downloads')}{f.notes&&<> · <bdi>{f.notes}</bdi></>}</>}</small></span>{!f.error&&(f.way==='same'?<span className="dz-muted">{t('In use')}</span>:<Button disabled={busy||!!why} title={why||undefined} onClick={()=>run(f)}>{f.way==='newer'?t('Update'):t('Go back')}</Button>)}</div>)}</div>}
    {why&&!!s.found.length&&<p className="dz-muted">{why}</p>}
    <div className="dz-actions"><Button icon="search" disabled={busy} onClick={()=>void state.reload()}>{t('Look again')}</Button></div></>}</>}
 </section>;
}
