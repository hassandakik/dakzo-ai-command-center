import React,{useRef,useState,useSyncExternalStore} from 'react';
import {builderAttachment,builderTableInput,builderActions,builderSnapshotReady} from './builder-attachment';
import {call} from './api';
import {explain,t} from './i18n';
import {Extras} from './NewApp';
import {work} from './ProjectTools';
import {Button,Dialog,Failed,Field,Icon,useAct,useApp,useLoad} from './ui';

type Design={name:string;rules:string[];requirements:string[];architecture:string;path:string[];assumed?:string[];pages?:string[];sign_in?:boolean};
type Data={idea:string;table:{columns:string[];rows:number}|null;questions:{question:string|null;options:string[];answer:string}[];design?:Design;error?:string|null;project_id?:string;goal_id?:string};
type Result={done:boolean;error?:string;why:string|null;uncommitted:boolean;failed:number;requirements:{id:string;text:string;passed:boolean;tests:number}[];path:{text:string;walked:boolean;note?:string|null;old:boolean}[];test:string;start:string};
type Build={id:string;state:'asking'|'questions'|'designing'|'design'|'made';working:boolean;data:Data;result:Result|null};
type Plan={folder:string;files:{path:string;text:string}[];seal:string};
const lines=(s:string)=>s.split('\n').map(l=>l.trim()).filter(Boolean);
const read=(f:File)=>new Promise<string>((ok,no)=>{const r=new FileReader();r.onload=()=>ok(String(r.result).split(',')[1]??'');r.onerror=r.onabort=()=>no({code:'ATTACHMENT_REJECTED'});r.readAsDataURL(f)});

const mutations=builderActions();

/** From the first question to the tested result, one stage at a time. */
export function Builder({close}:{close:()=>void}){
 const {version,confirm}=useApp(),act=useAct(),{busy:mutating,revision}=useSyncExternalStore(mutations.subscribe,mutations.get),all=useLoad(async()=>({revision,version,builds:await work<Build[]>({do:'builds'})}),[version,revision]),[chosen,setChosen]=useState<string|null>(null);
 const ready=builderSnapshotReady(all.data,revision,version,all.loading,all.error),busy=mutating||!ready;
 const run=(f:()=>Promise<unknown>)=>ready?mutations.run(async()=>!!await act(async()=>{await f();return true}),revision):Promise.resolve(false);
 const one=all.data?.builds.find(b=>b.id===chosen);
 return <Dialog wide title={t('Build an application by dialogue')} onClose={close}>{all.error&&<Failed text={all.error} retry={all.reload}/>}
  {!one?<><Start busy={busy} begin={r=>run(async()=>setChosen((await work<{id:string}>({do:'start_build',...r})).id))}/>
   {!!all.data?.builds.length&&<><h3>{t('Open dialogues')}</h3><div className="dz-list">{all.data.builds.map(b=><div className="dz-list-row" key={b.id}><Icon name={b.result?.done?'check':'edit'}/><span><strong dir="auto">{b.data.design?.name||b.data.idea.slice(0,80)}</strong><small>{b.result?.done?t('Built and tested'):b.state==='made'?t('Being built'):t('In dialogue')}</small></span><Button disabled={busy} onClick={()=>setChosen(b.id)}>{t('Open')}</Button><Button kind="ghost" icon="trash" label={t('Forget this dialogue')} disabled={busy||b.working} onClick={()=>void confirm({title:t('Forget this dialogue?'),body:t('An application that was made stays with its files.'),action:t('Forget')}).then(ok=>{if(ok)void run(()=>work({do:'forget_build',id:b.id}))})}/></div>)}</div></>}</>
  :<><div className="dz-actions"><Button disabled={busy} onClick={()=>{setChosen(null);all.reload()}}>{t('All dialogues')}</Button></div><Stage key={one.id+one.state} b={one} busy={busy||one.working} run={run} again={all.reload} close={close}/></>}</Dialog>;
}
function Start({busy,begin}:{busy:boolean;begin:(r:{idea:string;table:string;attachment:string|null})=>void}){
 const act=useAct(),[idea,setIdea]=useState(''),[table,setTable]=useState(''),[selection]=useState(()=>builderAttachment<{id:string;name:string}>()),picker=useRef<HTMLInputElement>(null);
 const {file,pending,failed}=useSyncExternalStore(selection.subscribe,selection.get);
 const input=builderTableInput(table,{file,pending,failed});
 const clear=()=>{selection.clear();if(picker.current)picker.current.value=''};
 const pick=(f?:File)=>{if(!f){clear();return}void selection.select(f,()=>!!picker.current,x=>act(()=>read(x)),(x,data)=>act(()=>call<{id:string;name:string}>('upload',{name:x.name,data})))};
 return <form onSubmit={e=>{e.preventDefault();const current=builderTableInput(table,selection.get());if(busy||current.kind!=='ready')return;begin({idea,table:current.table,attachment:current.attachment})}}><p className="dz-muted">{t('Say what you need. A model on this computer asks what is unclear, then you correct its design, see every file before it is created, and follow the building step by step.')}</p>
  <Field label={t('What should the application do, and for whom?')}><textarea className="dz-input" name="build-idea" rows={4} required minLength={10} maxLength={6000} dir="auto" value={idea} onChange={e=>setIdea(e.target.value)}/></Field>
  <Field label={t('A table from your work (optional)')} hint={t('Paste it, or choose an .xlsx or .csv file. Only the column names and three rows are used.')}><textarea className="dz-input" name="build-table" rows={3} dir="auto" value={table} onChange={e=>setTable(e.target.value)}/></Field>
  <label className="dz-field"><span>{t('Or a file')}</span><input ref={picker} className="dz-input" type="file" accept=".xlsx,.csv,.txt" disabled={busy} onChange={e=>pick(e.target.files?.[0])}/></label>{pending&&<p role="status" className="dz-muted">{t('Attaching…')}</p>}{failed&&<p role="alert" className="dz-warn">{explain('ATTACHMENT_REJECTED')}</p>}{file&&<p className="dz-ok"><Icon name="file"/><bdi>{file.name}</bdi></p>}{(file||pending||failed)&&<Button disabled={busy} onClick={clear}>{file?t('Remove {name}',{name:file.name}):t('Cancel')}</Button>}
  {input.kind==='conflict'&&<p role="alert" className="dz-warn">{t('Only one of them is sent to the AI.')} {t('Paste it, or choose an .xlsx or .csv file. Only the column names and three rows are used.')}</p>}
  <div className="dz-actions"><Button kind="primary" type="submit" disabled={busy||input.kind!=='ready'}>{t('Begin the dialogue')}</Button></div></form>;
}
function Stage({b,busy,run,again,close}:{b:Build;busy:boolean;run:(f:()=>Promise<unknown>)=>Promise<boolean>;again:()=>void;close:()=>void}){
 const d=b.data;
 return <><p dir="auto"><strong>{t('Your wish')}</strong>: {d.idea}</p>{d.table&&<p className="dz-muted">{t('Table with {n} rows: {names}',{n:d.table.rows,names:d.table.columns.join(', ')})}</p>}
  {b.working&&<p role="status" className="dz-ok"><Icon name="retry"/><span>{b.state==='asking'?t('The model is thinking about what to ask. This can take minutes on a slow computer.'):t('The model is drafting the design. This can take minutes on a slow computer.')}</span></p>}
  {!b.working&&d.error&&<div className="dz-warn" role="alert"><Icon name="alert"/><span>{explain(d.error)}</span><Button onClick={()=>void run(()=>work({do:'retry_build',id:b.id}))}>{t('Try again')}</Button></div>}
  {b.state==='questions'&&<Questions b={b} busy={busy} run={run}/>}{b.state==='design'&&d.design&&<Sketch b={b} g={d.design} busy={busy} run={run}/>}{b.state==='made'&&<Built b={b} busy={busy} run={run} again={again} close={close}/>}</>;
}
function Questions({b,busy,run}:{b:Build;busy:boolean;run:(f:()=>Promise<unknown>)=>Promise<boolean>}){
 const [answers,setAnswers]=useState(b.data.questions.map(q=>q.answer)),set=(n:number,v:string)=>setAnswers(a=>a.map((x,i)=>i===n?v:x));
 return <form className="dz-build-questions" onSubmit={e=>{e.preventDefault();void run(()=>work({do:'answer_build',id:b.id,answers}))}}>{b.data.questions.map((q,n)=><fieldset key={n}><legend dir="auto">{q.question??t('Is there anything the application must never allow?')}</legend>
   {!!q.options.length&&<div className="dz-actions">{q.options.map(o=><Button key={o} aria-pressed={answers[n]===o} onClick={()=>set(n,o)}>{o}</Button>)}</div>}<input className="dz-input" name={`answer-${n}`} dir="auto" maxLength={2000} aria-label={t('Your answer')} placeholder={t('Your answer, or leave it to the model')} value={answers[n]} onChange={e=>set(n,e.target.value)}/></fieldset>)}
  <div className="dz-actions"><Button kind="primary" type="submit" disabled={busy}>{t('Draft the design')}</Button></div></form>;
}
function Sketch({b,g,busy,run}:{b:Build;g:Design;busy:boolean;run:(f:()=>Promise<unknown>)=>Promise<boolean>}){
 const [f,setF]=useState({name:g.name,rules:g.rules.join('\n'),requirements:g.requirements.join('\n'),architecture:g.architecture,path:g.path.join('\n')}),[kind,setKind]=useState('node'),[into,setInto]=useState(''),[plan,setPlan]=useState<Plan|null>(null),[pages,setPages]=useState(g.pages?.join('\n')??''),[signIn,setSignIn]=useState(!!g.sign_in);
 const area=(k:keyof typeof f,label:string,rows:number)=><Field label={label}><textarea className="dz-input" name={`design-${k}`} rows={rows} dir="auto" value={f[k]} onChange={e=>setF({...f,[k]:e.target.value})}/></Field>;
 if(plan)return <><h3>{t('These files are created in')} <bdi dir="ltr">{plan.folder}</bdi></h3>{plan.files.map(x=><details className="dz-change" key={x.path}><summary><strong dir="ltr">{x.path}</strong></summary><pre dir="ltr">{x.text}</pre></details>)}<p className="dz-muted">{t('Then a roadmap with two steps per requirement is prepared, first its check, then its code. It starts only when you start it, and every change still asks you.')}</p>
  <div className="dz-actions"><Button disabled={busy} onClick={()=>setPlan(null)}>{t('Back')}</Button><Button kind="primary" disabled={busy} onClick={()=>void run(()=>work({do:'make_build',id:b.id,approved:plan.seal}))}>{t('Approve and create')}</Button></div></>;
 return <form onSubmit={e=>{e.preventDefault();void run(async()=>setPlan(await work<Plan>({do:'plan_build',id:b.id,kind,into,design:{name:f.name,architecture:f.architecture,rules:lines(f.rules),requirements:lines(f.requirements),path:lines(f.path),pages:lines(pages),sign_in:signIn}})))}}><h3>{t('The design')}</h3>
  {!!g.assumed?.length&&<div className="dz-warn"><Icon name="alert"/><span>{t('Nobody said this, the model decided it:')}<ul>{g.assumed.map((a,n)=><li key={n} dir="auto">{a}</li>)}</ul></span></div>}
  <Field label={t('Name')}><input className="dz-input" name="design-name" required maxLength={60} value={f.name} onChange={e=>setF({...f,name:e.target.value})}/></Field>
  {area('rules',t('Rules that always hold, one per line'),4)}{area('requirements',t('Requirements, one per line'),6)}{area('architecture',t('Architecture'),3)}{area('path',t('What a user does, one step per line'),4)}
  <Extras pages={pages} setPages={setPages} signIn={signIn} setSignIn={setSignIn}/>
  <div className="dz-columns"><Field label={t('Technology')}><select className="dz-input" name="design-kind" value={kind} onChange={e=>setKind(e.target.value)}><option value="node">Node.js</option><option value="python">Python</option></select></Field><Field label={t('Create the new folder in')}><input className="dz-input" name="design-into" dir="ltr" required value={into} onChange={e=>setInto(e.target.value)}/></Field></div>
  <div className="dz-actions"><Button disabled={busy} onClick={()=>void run(()=>work({do:'answer_build',id:b.id,answers:b.data.questions.map(q=>q.answer)}))}>{t('Draft it again')}</Button><Button kind="primary" type="submit" disabled={busy}>{t('Show the files')}</Button></div></form>;
}
function Built({b,busy,run,again,close}:{b:Build;busy:boolean;run:(f:()=>Promise<unknown>)=>Promise<boolean>;again:()=>void;close:()=>void}){
 const {go,reload}=useApp(),r=b.result,[notes,setNotes]=useState<Record<number,string>>({});
 if(!r||r.error)return <Failed text={explain(r?.error??'NOT_FOUND')}/>;
 return <div className="dz-built"><p className={r.done?'dz-ok':'dz-warn'}><Icon name={r.done?'check':'alert'}/><span>{r.done?t('Built: every requirement has a passed test, and you walked the whole path on this commit.'):r.why?explain(r.why):r.uncommitted?t('There are changes that are not committed yet.'):t('Not finished: something below has no proof yet.')}</span></p>
  <div className="dz-actions"><Button icon="retry" onClick={again}>{t('Check the proof again')}</Button><Button onClick={()=>{close();go({view:'roadmaps'})}}>{t('Open the roadmap')}</Button><Button onClick={()=>{close();void reload().then(()=>go({view:'projects',id:b.data.project_id}))}}>{t('Open the project')}</Button></div>
  <h3>{t('Requirements')}</h3><p className="dz-muted">{t('Run the tests yourself in the project folder:')} <code dir="ltr">{r.test}</code></p><ul>{r.requirements.map(x=><li key={x.id}><Icon name={x.passed?'check':'alert'}/> <bdi>{x.id}</bdi> <span dir="auto">{x.text}</span> · {x.passed?t('Test passed'):x.tests?t('Test failed'):t('No test result yet')}</li>)}</ul>
  <h3>{t('Path of a user')}</h3><p className="dz-muted">{t('Start the application yourself and do each step. After a change of the code it has to be walked again.')} <code dir="ltr">{r.start}</code></p>
  {r.path.map((x,n)=><div className="dz-list-row" key={n}><Icon name={x.walked?'check':'file'}/><span><strong dir="auto">{x.text}</strong>{x.note&&<small dir="auto">{x.note}{x.old&&<> · {t('before the last change')}</>}</small>}{!x.walked&&<input className="dz-input" name={`walk-${n}`} dir="auto" maxLength={1000} aria-label={t('What happened?')} placeholder={t('What happened?')} value={notes[n]??''} onChange={e=>setNotes({...notes,[n]:e.target.value})}/>}</span>{!x.walked&&<Button disabled={busy||(notes[n]??'').trim().length<3} onClick={()=>void run(()=>work({do:'walk_build',id:b.id,step:n,note:notes[n]}))}>{t('It works')}</Button>}</div>)}</div>;
}
