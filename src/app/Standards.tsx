import React,{useState} from 'react';
import {label,t} from './i18n';
import {useChat,work,type Tool} from './ProjectTools';
import {Button,Dialog,Failed,Field,Icon,useAct,useLoad} from './ui';

type Rule={kind:string;files:string;value:string};
type State={rules:Rule[];violations:{rule:string;path:string;line:number;note:string}[];cut:boolean};
const CHOICES:Record<string,string[]>={file_names:['kebab','snake','camel','pascal'],function_names:['snake','camel','pascal'],indent:['spaces','tabs']};
const KINDS=['file_names','function_names','forbidden','boundary','max_lines','max_width','indent','clean_ends'];
const NUMBERS:Record<string,[number,number,string]>={max_lines:[20,100000,'800'],max_width:[40,1000,'120']};

export function Standards({p}:Tool){
 const act=useAct(),chat=useChat(p),state=useLoad(()=>work<State>({do:'standards',project_id:p.id}),[p.id]);
 const [draft,setDraft]=useState<Rule|null>(null),[ideas,setIdeas]=useState<{rule:Rule;fits:number;of:number}[]|null>(null),s=state.data;
 if(!s)return state.error?<Failed text={state.error} retry={state.reload}/>:<p className="dz-muted">{t('Loading…')}</p>;
 const save=async(rules:Rule[])=>!!await act(async()=>{await work({do:'save_standards',project_id:p.id,rules});state.reload();return true});
 const name=(r:Rule)=>`${label(`std_${r.kind}`)}${r.value?`: ${r.value}`:''}`;
 return <><p className="dz-muted">{t('Naming, forbidden text, borders between folders, sizes and formatting. A chat cannot save or commit a file that newly breaks one of them.')}</p>
  {!s.rules.length&&<p>{t('No standards yet. Suggestions come from what this project already does.')}</p>}
  <div className="dz-list">{s.rules.map((r,i)=><div className="dz-list-row" key={i}><Icon name="check"/><span><strong dir="auto">{name(r)}</strong><small dir="ltr">{r.files}</small></span><Button kind="ghost" onClick={()=>void save(s.rules.filter((_,n)=>n!==i))}>{t('Remove')}</Button></div>)}</div>
  <div className="dz-row"><Button icon="plus" onClick={()=>setDraft({kind:'forbidden',files:'**',value:''})}>{t('Add a standard')}</Button><Button kind="ghost" onClick={()=>void act(async()=>setIdeas(await work({do:'suggest_standards',project_id:p.id})))}>{t('Suggest from this project')}</Button></div>
  {s.rules.length>0&&(s.violations.length?<><h4>{t('Open violations: {n}',{n:s.violations.length})}</h4><div className="dz-list">{s.violations.slice(0,50).map((v,i)=><div className="dz-list-row" key={i}><Icon name="alert"/><span><strong>{label(`std_${v.rule}`)}</strong><small dir="ltr">{v.path}{v.line?`:${v.line}`:''} · {v.note}</small></span></div>)}</div>
   <Button onClick={()=>chat(`${t('Correct these violations of the coding standards without changing what the program does:')}\n${s.violations.slice(0,30).map(v=>`- ${v.path}${v.line?`:${v.line}`:''} ${label(`std_${v.rule}`)}: ${v.note}`).join('\n')}`)}>{t('Correct with a chat')}</Button></>:<p className="dz-ok"><Icon name="check"/>{t('All standards are met.')}</p>)}
  {draft&&<Dialog title={t('Add a standard')} onClose={()=>setDraft(null)}><form onSubmit={e=>{e.preventDefault();void save([...s.rules,draft]).then(ok=>{if(ok)setDraft(null)})}}>
   <Field label={t('What must hold')}><select className="dz-input" name="kind" value={draft.kind} onChange={e=>setDraft({...draft,kind:e.target.value,value:CHOICES[e.target.value]?.[0]??NUMBERS[e.target.value]?.[2]??''})}>{KINDS.map(k=><option key={k} value={k}>{label(`std_${k}`)}</option>)}</select></Field>
   <Field label={t('For which files')} hint={t('One star stays inside a folder, two stars cross folders. Example: src/ui/**')}><input className="dz-input" name="files" dir="ltr" required value={draft.files} onChange={e=>setDraft({...draft,files:e.target.value})}/></Field>
   {draft.kind!=='clean_ends'&&<Field label={draft.kind==='boundary'?t('Files that must not be imported'):t('Value')}>{CHOICES[draft.kind]?<select className="dz-input" name="value" value={draft.value} onChange={e=>setDraft({...draft,value:e.target.value})}>{CHOICES[draft.kind].map(v=><option key={v}>{v}</option>)}</select>
    :NUMBERS[draft.kind]?<input className="dz-input" name="value" type="number" min={NUMBERS[draft.kind][0]} max={NUMBERS[draft.kind][1]} required value={draft.value} onChange={e=>setDraft({...draft,value:e.target.value})}/>
    :<input className="dz-input" name="value" dir="ltr" required minLength={2} value={draft.value} onChange={e=>setDraft({...draft,value:e.target.value})}/>}</Field>}
   <footer className="dz-actions"><Button onClick={()=>setDraft(null)}>{t('Cancel')}</Button><Button kind="primary" type="submit">{t('Save')}</Button></footer></form></Dialog>}
  {ideas&&<Dialog title={t('Suggest from this project')} onClose={()=>setIdeas(null)}>{ideas.length?<><p className="dz-muted">{t('Nearly all files already follow these. Nothing is added until you choose it.')}</p><div className="dz-list">{ideas.map((x,i)=><div className="dz-list-row" key={i}><span><strong dir="auto">{name(x.rule)}</strong><small><bdi dir="ltr">{x.rule.files}</bdi> · {t('{n} of {all} files',{n:x.fits,all:x.of})}</small></span><Button onClick={()=>void save([...s.rules,x.rule]).then(ok=>{if(ok)setIdeas(ideas.filter(y=>y!==x))})}>{t('Add')}</Button></div>)}</div></>:<p>{t('No clear habits were found in this project.')}</p>}</Dialog>}
 </>;
}
