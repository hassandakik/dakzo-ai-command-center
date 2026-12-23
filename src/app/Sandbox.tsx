import React,{useEffect,useState} from 'react';
import {explain,t} from './i18n';
import {work} from './ProjectTools';
import {Button,Failed,Icon,useAct,useApp,useLoad} from './ui';

export type Stack={name:string;folder:string;build:string;test:string;run:string};
type Result={ran:boolean;missing?:boolean;reason?:string;passed?:boolean;exit_code?:number;commands?:string[][];image?:string;output?:string};
type State={connected:boolean;job:{running?:number;what?:string;error?:string;result?:Result}|null};
/** The technologies of a project. Their commands run in the verified sandbox or not at all. */
export function Stacks({project,stacks}:{project:string;stacks:Stack[]}){
 const act=useAct(),{confirm}=useApp(),state=useLoad(()=>work<State>({do:'sandbox_state',project_id:project}),[project]),job=state.data?.job,running=!!job?.running,[asked,setAsked]=useState(false);
 useEffect(()=>{if(!running)return;const timer=setInterval(state.reload,1000);return()=>clearInterval(timer)},[running]);
 const start=(x:Stack,test:boolean)=>void act(async()=>{
  if(!await confirm({title:test?t('Run the tests in the sandbox?'):t('Build in the sandbox?'),body:`${test?x.test:x.build}\n\n${t('This runs code of the project. It gets a copy, no network and none of your files or keys. If the verified sandbox is not there, nothing is run.')}`,action:t('Run')}))return;
  setAsked(true);await work({do:'sandbox_run',project_id:project,folder:x.folder,name:x.name,test});state.reload()});
 const r=job?.result;
 return <><div className="dz-list">{stacks.map((x,i)=><div className="dz-list-row" key={i}><Icon name="file"/><span><strong>{x.name}</strong><small dir="ltr">{[x.folder||'.',x.build,x.test,x.run].filter(Boolean).join(' · ')}</small></span>
   {x.build&&<Button kind="ghost" disabled={running} title={running?t('Wait until the other run has ended.'):undefined} onClick={()=>start(x,false)}>{t('Build in the sandbox')}</Button>}{x.test&&<Button kind="ghost" disabled={running} title={running?t('Wait until the other run has ended.'):undefined} onClick={()=>start(x,true)}>{t('Test in the sandbox')}</Button>}</div>)}</div>
  {state.error&&<Failed text={state.error} retry={state.reload}/>}
  {job&&(running||asked||r)&&<div className="dz-sandbox" role="status">{running?<p>{t('Running in the sandbox…')} <bdi dir="ltr">{job.what}</bdi> <Button onClick={()=>void act(()=>work({do:'sandbox_stop'}))}>{t('Stop')}</Button></p>
   :job.error?<p className="dz-warn"><Icon name="alert"/><span><bdi dir="ltr">{job.what}</bdi>: {explain(job.error)}</span></p>
   :r&&!r.ran?<p className="dz-warn"><Icon name="alert"/><span><bdi dir="ltr">{job.what}</bdi>: {r.missing?t('Nothing was run. The verified isolated sandbox is not ready on this computer.'):t('Nothing was run. The sandbox refused this project or was stopped.')} <code dir="ltr">{r.reason}</code></span></p>
   :r&&<><p className={r.passed?'dz-ok':'dz-warn'}><Icon name={r.passed?'check':'alert'}/><span><bdi dir="ltr">{job.what}</bdi>: {r.passed?t('Finished without an error in the sandbox.'):t('Failed in the sandbox with code {n}.',{n:r.exit_code??0})}</span></p><details><summary>{t('Output')}</summary><p className="dz-muted" dir="ltr">{r.image} · {r.commands?.map(c=>c.join(' ')).join(' ; ')}</p><pre dir="ltr">{r.output}</pre></details></>}</div>}</>;
}
