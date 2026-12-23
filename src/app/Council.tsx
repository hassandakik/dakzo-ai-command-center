import React,{useState} from 'react';
import {date,explain,label,t} from './i18n';
import {bytes} from './logic';
import {work} from './ProjectTools';
import {Markdown} from './Rich';
import {Button,Dialog,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';

type Answer={model:string;text?:string;error?:string;ms?:number};
type Question={id:string;name:string;state:'running'|'done'|'failed'|'stopped';created_ms:number;data:{question:string;models:string[];now?:string|null;answers:Answer[];numbers?:string[];best?:string;error?:string;compared?:{by:string;agree?:string[];differ?:string[];joint?:string;part?:boolean;error?:string}}};
type State={models:{name:string;size:number}[];questions:Question[]};

function Result({q,run,use}:{q:Question;run:(r:Record<string,unknown>)=>Promise<boolean>;use:(text:string)=>void}){
 const d=q.data,c=d.compared,letter=(i:number)=>String.fromCharCode(65+d.answers.filter(a=>a.text).indexOf(d.answers[i]));
 return <>{q.state==='running'&&<p role="status" className="dz-ok"><Icon name="retry"/><span>{d.numbers?t('{model} compares the answers…',{model:d.now??''}):t('{model} is answering ({n} of {m})…',{model:d.now??'',n:d.answers.length+1,m:d.models.length})}</span></p>}
  {d.error&&<p className="dz-warn"><Icon name="alert"/><span>{explain(d.error)}</span></p>}
  {c&&(c.error?<p className="dz-warn"><Icon name="alert"/><span>{t('The answers were not compared')}: {explain(c.error)}</span></p>:<section className="dz-target"><h3>{t('Comparison by {model}',{model:c.by})}</h3>
   {!!c.agree?.length&&<><strong>{t('They agree')}</strong><ul>{c.agree.map((x,i)=><li key={i} dir="auto">{x}</li>)}</ul></>}<strong>{t('They differ')}</strong>{c.differ?.length?<ul>{c.differ.map((x,i)=><li key={i} dir="auto">{x}</li>)}</ul>:<p>{t('The model named no difference.')}</p>}
   {!!d.numbers?.length&&<p className="dz-warn"><Icon name="alert"/><span>{t('Numbers that are not in every answer: {list}',{list:d.numbers.join(' · ')})}</span></p>}
   {c.part&&<p className="dz-muted">{t('Long answers were shortened for the comparison.')}</p>}{c.joint&&<><strong>{t('Joint answer')}</strong><Markdown text={c.joint}/></>}<p className="dz-muted">{t('This is the opinion of one model. Agreement is no proof.')}</p>
   <div className="dz-actions"><Button icon="edit" onClick={()=>use(`${d.question}\n\n${t('Several local models answered. Their joint answer, not checked:')}\n${c.joint??''}`)}>{t('Continue with it in the chat')}</Button></div></section>)}
  {d.answers.map((a,i)=><details key={a.model} open={!c}><summary><Icon name={a.text?'spark':'alert'} size={15}/> {a.text&&<strong>{letter(i)} · </strong>}<bdi>{a.model}</bdi>{a.ms!==undefined&&<small> · {t('{n} seconds',{n:Math.max(1,Math.round(a.ms/1000))})}</small>}{d.best===a.model&&<span className="dz-tag is-on">{t('Best for you')}</span>}</summary>{a.text?<><Markdown text={a.text}/>{d.best!==a.model&&q.state==='done'&&<Button onClick={()=>void run({do:'best_answer',id:q.id,model:a.model})}>{t('This one is best')}</Button>}</>:<p>{explain(a.error??'')}</p>}</details>)}
 </>;
}
/** One question to several models on this computer, one after the other. */
export function Council({question,close,use}:{question:string;close:()=>void;use:(text:string)=>void}){
 const {version,status}=useApp(),act=useAct(),state=useLoad(()=>work<State>({do:'councils'}),[version]),s=state.data;
 const [text,setText]=useState(question),[chosen,setChosen]=useState<string[]|null>(null),[shown,setShown]=useState<string|null>(null),[busy,setBusy]=useState(false);
 const models=chosen??s?.models.slice(0,2).map(m=>m.name)??[],active=s?.questions.find(q=>q.state==='running'),open=s?.questions.find(q=>q.id===(shown??active?.id));
 const run=async(r:Record<string,unknown>)=>{setBusy(true);const ok=await act(async()=>{const a=await work<{id?:string}|null>(r);if(a?.id)setShown(a.id);return true});setBusy(false);state.reload();return !!ok};
 return <Dialog title={t('Ask several models')} onClose={close} wide>{!s?state.error?<Failed text={state.error} retry={state.reload}/>:<p className="dz-muted">{t('Loading…')}</p>:open?<><h3 dir="auto">{open.data.question}</h3><Result q={open} run={run} use={v=>{use(v);close()}}/>
   <footer className="dz-actions">{open.state==='running'&&<Button onClick={()=>void run({do:'stop_council',id:open.id})}>{t('Stop')}</Button>}<Button onClick={()=>setShown('')}>{t('Another question')}</Button></footer></>
  :<><p className="dz-muted">{t('Each model answers alone and sees only this question, not the chat or your files. Then the largest one compares. Everything stays on this computer. Each model takes as long as a normal answer.')}</p>
   {s.models.length<2?<p className="dz-warn"><Icon name="alert"/><span>{t('This needs two installed models that can answer. There is {n}.',{n:s.models.length})}</span></p>:<form onSubmit={e=>{e.preventDefault();void run({do:'ask_council',question:text,models})}}>
    <Field label={t('Question')}><textarea className="dz-input" name="council-question" required rows={4} maxLength={8000} dir="auto" value={text} onChange={e=>setText(e.target.value)}/></Field>
    <fieldset className="dz-checks"><legend>{t('Models (2 to 4)')}</legend>{s.models.map(m=><label key={m.name}><input type="checkbox" name="council-model" checked={models.includes(m.name)} onChange={e=>setChosen(e.target.checked?[...models,m.name]:models.filter(x=>x!==m.name))}/> <bdi>{m.name}</bdi> <small>{bytes(m.size)}</small></label>)}</fieldset>
    <div className="dz-actions"><Button kind="primary" type="submit" disabled={busy||!!active||!!status.blocked||!text.trim()||models.length<2||models.length>4}>{t('Ask them')}</Button></div></form>}
   {!!s.questions.length&&<><h3>{t('Earlier questions')}</h3><div className="dz-list">{s.questions.map(q=><div className="dz-list-row" key={q.id}><Icon name={q.state==='done'?'check':q.state==='running'?'retry':'alert'}/><span><strong dir="auto">{q.name}</strong><small>{date(q.created_ms)} · {label(`council_${q.state}`)} · <bdi>{q.data.models.join(', ')}</bdi></small></span><Button onClick={()=>setShown(q.id)}>{t('Show')}</Button><Button kind="ghost" icon="trash" label={t('Delete')} disabled={busy||q.state==='running'} onClick={()=>void run({do:'forget_council',id:q.id})}/></div>)}</div></>}</>}
 </Dialog>;
}
