import React,{useEffect,useRef,useState} from 'react';
import {explain,label,t} from './i18n';
import {bytes} from './logic';
import {modelDownloadConsent,restoreEarlierModel} from './model-download';
import {work} from './ProjectTools';
import {Button,Dialog,Failed,Icon,useAct,useApp,useLoad} from './ui';

type Offer={name:string;size:number;memory:number;fit:string;rate:number|null;code:boolean;general:boolean;search:boolean;tools:boolean;installed:boolean;room:boolean;suggested?:string};
type State={on:boolean;memory:number|null;free:number|null;measured:boolean;offers:Offer[];installed:number;back:string[];loading:{name:string;done:number;total:number;stopping:boolean}|null;last:{name:string;error:string|null}|null;error:string|null};
type Look={name:string;size:number;digest:string;licence:string|null;state:'new'|'same'|'other';free:number|null;room:boolean;memory:number;fit:string};
/** Models that fit this computer; one is loaded only after a yes to its exact version. */
export function Downloads(){
 const {version,status,go,confirm,toast}=useApp(),act=useAct(),state=useLoad(()=>work<State>({do:'model_offers'}),[version]),s=state.data,[look,setLook]=useState<Look|null>(null),[busy,setBusy]=useState(false),[all,setAll]=useState(false),active=!!s?.loading,again=state.reload;
 const consent=useRef(modelDownloadConsent<Look>()),mounted=useRef(false),running=useRef(false),allowed=useRef(false);
 const permitted=!!s?.on&&!status.blocked&&!active&&!state.error&&!s?.error;
 const ready=permitted&&!state.loading;
 const restoreReady=!status.blocked&&!active&&!state.loading&&!state.error&&!s?.error&&!look;
 const restoreAllowed=useRef(false);restoreAllowed.current=restoreReady;
 allowed.current=ready;
 const canDownload=()=>mounted.current&&allowed.current;
 const closeLook=()=>{consent.current.invalidate();setLook(null)};
 useEffect(()=>{mounted.current=true;return()=>{mounted.current=false;consent.current.invalidate()}},[]);
 useEffect(()=>{if(!permitted){consent.current.invalidate();setLook(null)}},[permitted]);
 useEffect(()=>{if(!active)return;const timer=setInterval(again,1500);return()=>clearInterval(timer)},[active]);// eslint-disable-line react-hooks/exhaustive-deps
 if(!s)return state.error?<Failed text={state.error} retry={state.reload}/>:<p className="dz-muted">{t('Loading…')}</p>;
 const run=async(f:()=>Promise<unknown>)=>{if(running.current||!mounted.current)return;running.current=true;setBusy(true);try{await act(f)}finally{running.current=false;if(mounted.current){setBusy(false);state.reload()}}};
 const inspect=(name:string)=>void run(async()=>{const next=await consent.current.inspect(canDownload,()=>work<Look>({do:'look_up_model',name}),name);if(mounted.current)setLook(next)});
 const download=(selected:Look)=>void run(async()=>{try{await consent.current.submit(selected,canDownload,(name,digest)=>work({do:'download_model',name,digest}))}finally{if(mounted.current)closeLook()}});
 const restore=(backup:string,name:string)=>void run(async()=>{
  const result=await restoreEarlierModel(backup,s,()=>confirm({title:t('Use the earlier version again?'),body:name,action:t('Go back')}),()=>work<State>({do:'model_offers'}),()=>mounted.current&&restoreAllowed.current,()=>work({do:'earlier_model',name}));
  if(result==='stale'&&mounted.current)toast(t('Try again'),'error');
 });
 const list=s.offers.filter(m=>all||m.suggested||m.installed),what=(m:Offer)=>[m.code&&t('Coding'),m.general&&t('General'),m.search&&t('Search by meaning')].filter(Boolean).join(', ');
 return <div className="dz-downloads"><h3>{t('Models for this computer')}</h3>
  <p className="dz-muted">{t('This computer has {memory} of memory and {free} free on the disk with DAKZO’s data. A model should leave room for your other programs.',{memory:s.memory?bytes(s.memory):'?',free:s.free!==null?bytes(s.free):'?'})} {s.measured?t('The speed is estimated from your measured models.'):t('Measure a model above, then the speed of others can be estimated.')}</p>
  {state.error&&<Failed text={state.error} retry={state.reload}/>}
  {s.error&&<p className="dz-warn"><Icon name="alert"/><span>{explain(s.error)}</span></p>}
  {s.loading&&<div role="status"><p>{t('Downloading {name}: {a} of {b}',{name:s.loading.name,a:bytes(s.loading.done),b:bytes(s.loading.total)})}</p><progress max={s.loading.total} value={s.loading.done} aria-label={s.loading.name}/><Button icon="stop" disabled={s.loading.stopping} onClick={()=>void run(()=>work({do:'stop_download'}))}>{t('Cancel')}</Button></div>}
  {!s.loading&&s.last&&<p className={s.last.error?'dz-warn':'dz-ok'}><Icon name={s.last.error?'alert':'check'}/><span><bdi>{s.last.name}</bdi>: {s.last.error?explain(s.last.error):t('Downloaded, and its fingerprint is the one you approved. Measure it above before you rely on it.')}</span></p>}
  {!s.on&&<div className="dz-row"><span className="dz-muted">{t('Looking up and downloading models is switched off.')}</span><Button onClick={()=>go({view:'security'})}>{t('Open the permissions')}</Button></div>}
  <div className="dz-list">{list.map(m=><div className="dz-list-row" key={m.name} data-model={m.name}><Icon name={m.installed?'check':'download'}/><span><strong dir="ltr">{m.name}</strong>{m.suggested&&<span className="dz-tag is-on">{t('Suggested: {what}',{what:label(`offer_${m.suggested}`)})}</span>}<small>{what(m)} · {t('{size} to download, about {memory} in memory',{size:bytes(m.size),memory:bytes(m.memory)})} · {label(`fit_${m.fit}`)}{m.rate!==null&&!m.search&&<> · {t('about {n} tokens a second',{n:m.rate})}</>}{!m.tools&&!m.search&&<> · {t('cannot use tools')}</>}{!m.room&&<> · {t('not enough free space')}</>}</small></span>
   <Button disabled={busy||!ready||!!look} title={!s.on?t('Looking up and downloading models is switched off.'):undefined} onClick={()=>inspect(m.name)}>{m.installed?t('Look for a new version'):t('Look at it')}</Button></div>)}</div>
  {!list.length&&<p className="dz-muted">{t('No model fits well, or the fitting ones are already here.')}</p>}<Button kind="ghost" onClick={()=>setAll(!all)}>{all?t('Show only suitable models'):t('Show all known models')}</Button>
  {s.back.map(b=>{const name=b.slice(0,-7);return <div className="dz-list-row" key={b}><Icon name="retry"/><span>{t('The earlier version of {name} is kept.',{name})}</span><Button disabled={busy||!restoreReady} onClick={()=>restore(b,name)}>{t('Go back')}</Button></div>})}
  {look&&<Dialog title={t('Download {name}?',{name:look.name})} onClose={closeLook}><dl className="dz-facts"><dt>{t('Size')}</dt><dd>{bytes(look.size)}</dd><dt>{t('Free space')}</dt><dd>{look.free!==null?bytes(look.free):'?'}</dd><dt>{t('Memory while working')}</dt><dd>{bytes(look.memory)} · {label(`fit_${look.fit}`)}</dd><dt>{t('Fingerprint')}</dt><dd dir="ltr"><code>{look.digest}</code></dd></dl>
   {look.licence?<details><summary>{t('Licence')}: <bdi>{look.licence.split('\n').map(l=>l.trim()).filter(Boolean).slice(0,2).join(' · ').slice(0,120)}</bdi></summary><pre dir="ltr" className="dz-letter" tabIndex={0}>{look.licence}</pre></details>:<p className="dz-warn"><Icon name="alert"/><span>{t('No licence text was found. Look it up before you use it for work.')}</span></p>}
   <p className="dz-muted">{look.state==='same'?t('Exactly this version is already installed.'):look.state==='other'?t('Another version is installed. It is kept, so you can go back.'):t('Ollama downloads it from its own registry. It costs nothing, but uses your internet connection.')}</p>{!look.room&&<p className="dz-warn"><Icon name="alert"/><span>{explain('MODEL_NO_ROOM')}</span></p>}
   <footer className="dz-actions"><Button onClick={closeLook}>{t('Cancel')}</Button><Button kind="primary" icon="download" disabled={busy||!ready||look.state==='same'||!look.room} onClick={()=>download(look)}>{t('Download this version')}</Button></footer></Dialog>}
 </div>;
}
