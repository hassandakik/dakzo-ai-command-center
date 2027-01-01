import React,{useEffect,useRef,useState} from 'react';
import {approveBenchmarkChoice,benchmarkChoice,benchmarkMeasurementState} from './benchmark-choice';
import {date,explain,label,t} from './i18n';
import {bytes} from './logic';
import {work} from './ProjectTools';
import {Button,Failed,Icon,useAct,useApp,useLoad} from './ui';

const SKILLS=['code','reasoning','language','reading','tools','doing'];
type Model={name:string;size:number;fresh:boolean;measured_ms:number|null;code:number|null;general:number|null;error:string|null;result:{right:number;total:number;rate:number|null;tools:boolean;context:number;skills:Record<string,number>;tasks:{skill:string;right:boolean;answer:string;error:string|null}[]}|null};
type Role={role:'code'|'general';now:string|null;why:string;measured:boolean;better:{model:string;points:number;now:number;rate:number;rate_now:number}|null};
type State={running:{model:string;done:number;total:number;stopping:boolean}|null;models:Model[];roles:Role[];tasks:number;doing:number;error:string|null};
/** The same fixed tasks for every installed model; nothing changes without a yes. */
export function Benchmarks(){
 const {version,confirm,status,reload,toast}=useApp(),act=useAct(),state=useLoad(()=>work<State>({do:'benchmarks'}),[version]),[chosen,setChosen]=useState<string[]>([]),s=state.data,busy=!!s?.running,again=state.reload;
 const [choosing,setChoosing]=useState(false),choiceBusy=useRef(false),mounted=useRef(false),blocked=useRef(!!status.blocked);
 blocked.current=!!status.blocked;
 useEffect(()=>{mounted.current=true;return()=>{mounted.current=false}},[]);
 useEffect(()=>{if(!busy)return;const timer=setInterval(again,1500);return()=>clearInterval(timer)},[busy]);// eslint-disable-line react-hooks/exhaustive-deps
 if(!s)return state.error?<Failed text={state.error} retry={state.reload}/>:<p className="dz-muted">{t('Loading…')}</p>;
 const ready=!state.loading&&!state.error&&!s.error&&!busy;
 const run=(request:Record<string,unknown>)=>void act(async()=>{await work(request);state.reload();void reload()});
 const choose=async(role:string,model:string|null)=>{
  if(!ready||choiceBusy.current||!mounted.current)return;
  if(model&&blocked.current)return;
  choiceBusy.current=true;setChoosing(true);
  try{await act(async()=>{
   if(!model){await work({do:'choose_model',role,model});return}
   const result=await approveBenchmarkChoice(s,role,model,()=>confirm({title:t('Use {name} for this work?',{name:model}),body:t('New tasks of this kind use it from now on. You can go back at any time. A default model from the settings stays for the other kind of work.'),action:t('Use this model')}),()=>work<State>({do:'benchmarks'}),()=>mounted.current&&!blocked.current,()=>work({do:'choose_model',role,model}));
   if(result==='stale'&&mounted.current)toast(t('The model or the tasks changed. Measure it again.'),'error');
  })}finally{choiceBusy.current=false;if(mounted.current){setChoosing(false);state.reload();void reload()}}
 };
 return <div className="dz-bench"><h3>{t('Compare models')}</h3><p className="dz-muted">{t('Each model gets the same {n} small tasks, graded by plain comparison. It shows differences between your models, not how good they are in general. It takes minutes and uses this computer fully.',{n:s.tasks})}</p>
  <p className="dz-muted">{t('Where the protected area is ready, each model also writes {n} functions that fixed tests judge there. Without it that column stays empty.',{n:s.doing})}</p>
  {state.error&&<Failed text={state.error} retry={state.reload}/>}
  {s.error&&<p className="dz-warn">{explain(s.error)}</p>}
  {s.running?<div role="status"><p>{t('Measuring {name}: {a} of {b} tasks',{name:s.running.model,a:s.running.done,b:s.running.total})}</p><progress max={s.running.total} value={s.running.done} aria-label={t('Compare models')}/><Button icon="stop" disabled={s.running.stopping} onClick={()=>run({do:'stop_benchmark'})}>{s.running.stopping?t('Cancelling…'):t('Cancel')}</Button></div>
   :<div className="dz-row"><Button disabled={!ready||choosing||!chosen.length||!!status.blocked} title={chosen.length?undefined:t('Choose models in the list first')} onClick={()=>{run({do:'benchmark',models:chosen});setChosen([])}}>{t('Measure the chosen models')}</Button></div>}
  {s.models.length>0&&<div className="dz-table" tabIndex={0}><table><thead><tr>{['',t('Model'),t('Size'),t('Coding'),t('General'),...SKILLS.map(k=>label(`skill_${k}`)),t('Tokens a second'),t('Measured')].map((h,i)=><th scope="col" key={i}>{h}</th>)}</tr></thead><tbody>{s.models.map(m=>{const measurement=benchmarkMeasurementState(m);return <tr key={m.name}><td><input type="checkbox" aria-label={t('Choose {name}',{name:m.name})} checked={chosen.includes(m.name)} disabled={busy} onChange={()=>setChosen(chosen.includes(m.name)?chosen.filter(x=>x!==m.name):[...chosen,m.name])}/></td><td><bdi>{m.name}</bdi></td><td>{bytes(m.size)}</td>
    {(measurement==='measured'||measurement==='previous')&&m.result?<><td>{m.code}</td><td>{m.general}</td>{SKILLS.map(k=><td key={k}>{m.result!.skills[k]??'–'}</td>)}<td>{m.result.rate??'–'}</td><td>{date(m.measured_ms!)}{measurement==='previous'&&m.error&&<div className="dz-warn" role="status">{t('Not finished')}: {explain(m.error)}</div>}</td></>:<td colSpan={10}>{measurement==='failed'&&m.error?`${t('Not finished')}: ${explain(m.error)}`:measurement==='stale'?t('The model or the tasks changed. Measure it again.'):t('Not measured yet')}</td>}</tr>})}</tbody></table></div>}
  {s.roles.map(r=><div className="dz-list-row" key={r.role}><Icon name={r.better?'alert':'check'}/><span><strong>{r.role==='code'?t('Coding'):t('General')}: <bdi>{r.now??t('Automatic model')}</bdi></strong><small>{label(`model_${r.why}`)}{r.better?` · ${t('{name} did better here: {a} instead of {b} points, {c} instead of {d} tokens a second.',{name:r.better.model,a:r.better.points,b:r.better.now,c:r.better.rate,d:r.better.rate_now})}`:r.measured?` · ${t('No measured model is clearly better.')}`:` · ${t('Measure this model and others to get a recommendation.')}`}</small></span>
   {r.better&&<Button kind="primary" disabled={!ready||choosing||!!status.blocked||!benchmarkChoice(s,r.role,r.better!.model)} onClick={()=>void choose(r.role,r.better!.model)}>{t('Use this model')}</Button>}{r.why==='approved'&&<Button disabled={!ready||choosing} onClick={()=>void choose(r.role,null)}>{t('Back to automatic')}</Button>}</div>)}</div>;
}
