import React,{memo,useCallback,useEffect,useLayoutEffect,useRef,useState,useSyncExternalStore} from 'react';
import {call,errorCode,type Attachment,type Conversation,type Message,type Mode,type Model,type Run} from './api';
import {subscribe} from './bus';
import {conversationLoader} from './conversation-load';
import {applyDelta,isActive,mergeConversation,runFor,speakable,speechLanguage} from './logic';
import {clock,date,explain,language,t} from './i18n';
import {Composer,drafts,type ComposerHandle} from './Composer';
import {Handover} from './Handover';
import {Report} from './Report';
import {ScopeDialog} from './Scope';
import {Similar,type Choice,type Near} from './Similar';
import {CriteriaDialog,type Criterion} from './Criteria';
import {work} from './ProjectTools';
import {draftScope} from './composer-state';
import {createProjectAssignment} from './project-assignment';
import {Markdown} from './Rich';
import {Timeline} from './Activity';
import {CLOUD,ChatCloud,useAccounts,type ChatAsk} from './CloudAsk';
import {offersCloud,type Advice} from './cloud-offer';
import {Button,CopyButton,Dialog,Failed,Icon,Mark,Menu,useAct,useApp} from './ui';

function speak(text:string,done:()=>void):boolean{
 const say=speakable(text),lang=speechLanguage(say,language());
 // Only voices that run on this computer: the text must not leave it.
 const voice=speechSynthesis.getVoices().find(v=>v.localService&&v.lang.toLowerCase().startsWith(lang));
 if(!voice||!say)return false;
 speechSynthesis.cancel();
 const u=new SpeechSynthesisUtterance(say);u.voice=voice;u.lang=voice.lang;u.onend=u.onerror=done;
 speechSynthesis.speak(u);
 return true;
}
const canSpeak=()=>'speechSynthesis' in window;
function AttachmentView({a}:{a:Attachment}){
 const [data,setData]=useState<Attachment|null>(null),[open,setOpen]=useState(false),act=useAct();
 useEffect(()=>{if(a.kind==='image')void call<Attachment>('attachment',{id:a.id}).then(setData,()=>{})},[a.id]);
 return <><button type="button" className={data?.data_url?'dz-thumb':'dz-chip'} disabled={a.kind==='other'} title={a.kind==='other'?t('This format cannot be previewed'):a.name} onClick={()=>void act(async()=>{setData(await call<Attachment>('attachment',{id:a.id}));setOpen(true)})}>{data?.data_url?<img src={data.data_url} alt={a.name}/>:<><Icon name={a.kind==='image'?'image':'file'} size={15}/><bdi>{a.name}</bdi></>}</button>
 {open&&data&&<Dialog wide title={a.name} onClose={()=>setOpen(false)}>{data.data_url?<img className="dz-preview" src={data.data_url} alt={a.name}/>:<pre className="dz-text-preview" dir="auto">{data.text}</pre>}</Dialog>}</>;
}
type Actions={edit:(m:Message,text:string)=>Promise<boolean>;retry:(m:Message,run?:Run)=>void;resume:(run:Run)=>void;branch:(m:Message)=>void;select:(id:string)=>void;rate:(run:Run,value:number)=>void;cloud:(m:Message)=>void;clouds:boolean;busy:boolean};
const Turn=memo(function Turn({m,run,actions}:{m:Message;run?:Run;actions:Actions}){
 const [editing,setEditing]=useState<string|null>(null),[speaking,setSpeaking]=useState(false);
 const {toast}=useApp();
 useEffect(()=>()=>{if(speaking)speechSynthesis.cancel()},[speaking]);
 const at=m.siblings.indexOf(m.id);
 const switcher=m.siblings.length>1&&<span className="dz-switcher"><Button kind="ghost" icon="chevron" className="dz-back" label={t('Previous version')} disabled={at<=0||actions.busy} onClick={()=>actions.select(m.siblings[at-1])}/>{at+1}/{m.siblings.length}<Button kind="ghost" icon="chevron" label={t('Next version')} disabled={at>=m.siblings.length-1||actions.busy} onClick={()=>actions.select(m.siblings[at+1])}/></span>;
 if(m.role==='user')return <article className="dz-turn is-user" aria-label={t('You')}>
  {m.attachments.length>0&&<div className="dz-chips">{m.attachments.map(a=><AttachmentView key={a.id} a={a}/>)}</div>}
  {editing===null?m.content&&<div className="dz-bubble" dir="auto">{m.content}</div>:<form className="dz-edit" onSubmit={e=>{e.preventDefault();void actions.edit(m,editing).then(ok=>{if(ok)setEditing(null)})}}><textarea autoFocus dir="auto" rows={Math.min(12,editing.split('\n').length+1)} value={editing} aria-label={t('Edit message')} onChange={e=>setEditing(e.target.value)} onKeyDown={e=>{if(e.key==='Escape')setEditing(null)}}/><div className="dz-row"><small>{t('Your earlier version and its answer are kept.')}</small><Button onClick={()=>setEditing(null)}>{t('Cancel')}</Button><Button kind="primary" type="submit" disabled={!editing.trim()||actions.busy}>{t('Send')}</Button></div></form>}
  {m.steering.map((s,i)=><div key={i} className="dz-bubble is-steer" dir="auto"><small>{t('Added while working')}</small>{s}</div>)}
  <footer>{switcher}<time>{clock(m.created_ms)}</time><CopyButton text={m.content}/><Button kind="ghost" icon="edit" label={actions.busy?t('Wait for the current task or cancel it'):t('Edit message')} disabled={actions.busy} onClick={()=>setEditing(m.content)}/></footer>
 </article>;
 const live=m.status==='streaming';
 return <article className="dz-turn is-assistant" aria-label="DAKZO" aria-busy={live}>
  <div className="dz-avatar"><Mark size={20}/></div>
  <div className="dz-answer">
   {run&&<Timeline run={run} spoken={!!m.content}/>}
   {m.content&&<Markdown text={m.content}/>}
   {live&&m.content&&<i className="dz-cursor" aria-hidden="true"/>}
   {m.error&&!live&&<div className={m.status==='stopped'?'dz-stopped':'dz-failed'} role={m.status==='failed'?'alert':undefined}><Icon name={m.status==='stopped'?'stop':'alert'}/><span>{explain(m.error)}</span>{run&&!run.cloud&&<Button icon="play" disabled={actions.busy} title={t('Goes on from the recorded steps instead of starting again')} onClick={()=>actions.resume(run)}>{t('Continue')}</Button>}{run?.cloud&&<Button icon="globe" disabled={actions.busy} onClick={()=>actions.cloud(m)}>{t('Ask again')}</Button>}</div>}
   {!live&&actions.clouds&&offersCloud(m,run)&&<div className="dz-cloud-offer"><Icon name="globe"/><span>{t('The AI on this computer did not manage this well. A cloud AI may do better. It can only answer in words.')}</span><Button disabled={actions.busy} onClick={()=>actions.cloud(m)}>{t('Ask a cloud AI instead')}</Button></div>}
   {!live&&<footer>{switcher}<CopyButton text={m.content}/>
    <Button kind="ghost" icon="retry" label={t('Regenerate')} disabled={actions.busy} onClick={()=>actions.retry(m,run)}/>
    <Button kind="ghost" icon="branch" label={t('Continue in a new chat from here')} onClick={()=>actions.branch(m)}/>
    {canSpeak()&&<Button kind="ghost" icon={speaking?'stop':'speaker'} label={speaking?t('Stop reading'):t('Read aloud')} onClick={()=>{if(speaking){speechSynthesis.cancel();setSpeaking(false)}else if(speak(m.content,()=>setSpeaking(false)))setSpeaking(true);else toast(t('No voice for this language is installed on this computer. Add one in Windows Settings › Time & language › Speech.'),'error')}}/>}
    {run&&<><Button kind="ghost" icon="up" aria-pressed={run.feedback===1} label={t('Good answer')} onClick={()=>actions.rate(run,run.feedback===1?0:1)}/><Button kind="ghost" icon="down" aria-pressed={run.feedback===-1} label={t('Poor answer')} onClick={()=>actions.rate(run,run.feedback===-1?0:-1)}/></>}
    <time>{clock(m.created_ms)}</time></footer>}
  </div>
 </article>;
});

export function Chat({id,project,openMenu}:{id:string|null;project?:string|null;openMenu:React.ReactNode}){
 const {settings,projects,status,reload,go,toast,confirm,lock}=useApp(),act=useAct();
 const [chat,setChat]=useState<Conversation|null>(null),[error,setError]=useState(''),[models,setModels]=useState<Model[]|null>(null),[modelError,setModelError]=useState('');
 const [mode,setMode]=useState<Mode>((settings.default_mode as Mode)||'auto'),[model,setModel]=useState(settings.default_model??''),[newProjectId,setNewProjectId]=useState<string>(project??'');
 const [assignment]=useState(createProjectAssignment);
 const mutationBusy=useSyncExternalStore(assignment.subscribe,assignment.getBusy);
 const projectId=id?chat?.project_id??'':newProjectId;
 const [near,setNear]=useState<{near:Near;text:string;answer:(c:Choice)=>void}|null>(null),[drop,setDrop]=useState(false),[away,setAway]=useState(false),[renaming,setRenaming]=useState<string|null>(null),[handing,setHanding]=useState(false),[cloudAsk,setCloudAsk]=useState<ChatAsk|null>(null),[scoping,setScoping]=useState(false),[reporting,setReporting]=useState(false),[points,setPoints]=useState(false),[wanted,setWanted]=useState<Criterion[]>([]),[summingId,setSummingId]=useState<string|null>(null),summing=!!id&&summingId===id;
 const accounts=useAccounts();
 const composer=useRef<ComposerHandle>(null),scroller=useRef<HTMLDivElement>(null),stick=useRef(true),latest=useRef<Conversation|null>(null),spoken=useRef('');
 latest.current=chat;

 // A keyed Chat owns its native read queue and may never apply replies after leaving.
 const fetching=useRef<ReturnType<typeof conversationLoader<Conversation>>|null>(null);
 const active=useRef(false),selectionVersion=useRef(0);
 useLayoutEffect(()=>{active.current=true;return()=>{active.current=false;fetching.current?.close()}},[]);
 const load=useCallback(()=>fetching.current?.load()??Promise.resolve(),[]);
 // Reads are refused while DAKZO is locked, so the chat is read again afterwards.
 const wasLocked=useRef(false);
 useEffect(()=>{if(wasLocked.current&&!lock?.locked)void load();wasLocked.current=!!lock?.locked},[lock?.locked,load]);
 useEffect(()=>{
  assignment.invalidate();setChat(null);setError('');stick.current=true;setRenaming(null);
  if(!id){setMode((settings.default_mode as Mode)||'auto');setModel(settings.default_model??'');setNewProjectId(project??'');return}
  let gapTimer=0,last=-Infinity;
  const f=conversationLoader(
   ()=>call<Conversation>('conversation',{id}),
   (next,initial)=>{
    if(next.id!==id)throw Error('Unexpected conversation');
    assignment.observe(next.project_id);setChat(old=>mergeConversation(old,next));setError('');
    if(initial){const last=next.runs.at(-1)?.cloud;setMode(next.mode);setModel(last?CLOUD+last.to:next.model)}
   },
   e=>{assignment.invalidate();setError(explain(errorCode(e)))},
   async()=>{const wait=120-(performance.now()-last);if(wait>0)await new Promise(r=>setTimeout(r,wait));last=performance.now()},
  );
  fetching.current=f;
  const off=subscribe(e=>{
   if(!('conversation_id' in e)||e.conversation_id!==id)return;
   if(e.type==='changed'){void load();return}
   setChat(old=>{
    if(!old)return old;
    const next=applyDelta(old,e);
    if(next.gap&&!gapTimer)gapTimer=window.setTimeout(()=>{gapTimer=0;void load()},60);
    return next.conversation;
   });
  });
  void f.load();
  return()=>{f.close();if(fetching.current===f)fetching.current=null;off();clearTimeout(gapTimer)};
 },[id,project,load]);
 const readModels=useCallback(()=>{void call<{models:Model[];ollama:string|null}>('health').then(h=>{setModels(h.models);setModelError(h.ollama?explain(h.ollama):h.models.length?'':explain('NO_LOCAL_MODELS'))},()=>{})},[]);
 useEffect(readModels,[id]);

 const run=chat?.runs.find(r=>isActive(r.status))??null;
 useLayoutEffect(()=>{const el=scroller.current;if(el&&stick.current)el.scrollTop=el.scrollHeight},[chat]);
 useEffect(()=>{
  // Optional spoken replies: only for an answer that finished while open.
  const last=chat?.messages[chat.messages.length-1];
  if(!last||last.role!=='assistant')return;
  if(last.status==='streaming'){spoken.current=last.id;return}
  if(spoken.current===last.id){spoken.current='';if(settings.spoken==='1'&&last.status==='done'&&canSpeak())speak(last.content,()=>{})}
 },[chat]);

 useEffect(()=>{const fill=(e:Event)=>{composer.current?.fill((e as CustomEvent<string>).detail);composer.current?.focus()};window.addEventListener('dz-fill',fill);return()=>window.removeEventListener('dz-fill',fill)},[]);
 const send=useCallback(async(text:string,attachments:string[],editOf:string|null=null,pictures:string[]=[])=>await assignment.run(async()=>{
  const selection=selectionVersion.current;
  const matches=id?assignment.capture(projectId):()=>selectionVersion.current===selection;
  const current=()=>active.current&&matches();
  if(!current())return false;
  stick.current=true;
  // A cloud AI gets nothing before its exact text was shown and approved.
  const away=model.startsWith(CLOUD),dialog=(more:Partial<ChatAsk>)=>new Promise<boolean|'here'>(done=>setCloudAsk({text,attachments,pictures,editOf,again:null,history:!!id&&(!editOf||latest.current?.messages[0]?.id!==editOf)&&!!latest.current?.messages.length,...more,done:sent=>{setCloudAsk(null);done(sent)}}));
  if(away)return await dialog({first:model.slice(CLOUD.length),change:mode==='execute'})===true;
  // With the automatic model, hard work is offered to a connected cloud AI. Nothing leaves before the owner approved it.
  if(!model&&accounts.data?.on&&accounts.data.connected&&accounts.data.advice!==false&&text.trim()){
   const advice=await work<Advice|{go:false}>({do:'cloud_advice',conversation_id:id,project_id:id?null:projectId||null,mode,text,pictures:pictures.length}).catch(()=>null);
   if(!current())return false;
   if(advice?.go){const answer=await dialog({advice:advice as Advice});if(answer!=='here')return answer;if(!current())return false}
  }
  const start=(again:boolean)=>current()?call<{conversation_id:string}>('send',{conversation_id:id,project_id:id?null:projectId||null,text,mode,model,attachments,edit_of:editOf,again,criteria:id?[]:wanted}):undefined;
  const sent=await act(async()=>{
   // Only a new chat can double a task; looking for one never keeps a message from being sent.
   const like=id||editOf||attachments.length||wanted.length?null:await work<Near|null>({do:'similar',project_id:projectId||null,text}).catch(()=>null);
   if(!current())return undefined;
   if(like){
    const choice=await new Promise<Choice>(done=>setNear({near:like,text,answer:done}));setNear(null);
    if(!choice||!current())return undefined;
    if(choice==='own')return await start(true);
    if(like.running)try{await call('instruct',{run_id:like.run_id,text,redirect:false});toast(t('Added to the running task'),'success');return{conversation_id:like.conversation_id}}catch(error){if(errorCode(error)!=='TASK_NOT_RUNNING')throw error}
    if(!current())return undefined;
    return await call<{conversation_id:string}>('send',{conversation_id:like.conversation_id,project_id:null,text,mode,model,attachments,edit_of:null,again:true,criteria:[]});
   }
   try{return await start(false)}catch(error){
    if(errorCode(error)!=='SAME_TASK_RUNNING')throw error;
    if(!await confirm({title:t('This task is already running'),body:t('Another chat is working on the same request. You find it under Active tasks.'),action:t('Start it again')})||!current())return undefined;
    return await start(true);
   }
  });
  if(!sent)return false;
  void reload();
  if(!active.current||(!id&&selectionVersion.current!==selection))return true;
  if(sent.conversation_id!==id)go({view:'chat',id:sent.conversation_id});else await load();
  return true;
 })??false,[id,projectId,mode,model,load,assignment,confirm,wanted,accounts.data?.on,accounts.data?.connected,accounts.data?.advice]);
 const instruct=async(text:string,redirect:boolean)=>{
  const target=run;if(!target)return false;
  return await act(async()=>{try{await call('instruct',{run_id:target.id,text,redirect})}catch(error){if(errorCode(error)==='TASK_NOT_RUNNING')return'over' as const;throw error}toast(redirect?t('Redirected'):t('Instruction added. It applies at the next step.'),'success');return true})??false;
 };
 const busy=!!run||!!status.blocked||mutationBusy||!!error;
 const actions=useRef<Actions>(null as unknown as Actions);
 const stable=React.useMemo<Actions>(()=>({busy,
  edit:(m,text)=>actions.current.edit(m,text),retry:(m,r)=>actions.current.retry(m,r),resume:r=>actions.current.resume(r),branch:m=>actions.current.branch(m),select:i=>actions.current.select(i),rate:(r,v)=>actions.current.rate(r,v),cloud:m=>actions.current.cloud(m),clouds:!!accounts.data?.on}),[busy,accounts.data?.on]);
 const askCloud=(m:Message)=>setCloudAsk({text:'',attachments:[],pictures:chat?.messages.find(x=>x.id===m.parent_id)?.attachments?.filter(a=>a.kind==='image').map(a=>a.id)??[],editOf:null,again:m.id,history:(chat?.messages.findIndex(x=>x.id===m.id)??0)>1,first:model.startsWith(CLOUD)?model.slice(CLOUD.length):undefined,done:()=>setCloudAsk(null)});
 actions.current={busy,clouds:!!accounts.data?.on,cloud:askCloud,
  edit:(m,text)=>send(text,[],m.id),
  retry:m=>model.startsWith(CLOUD)?askCloud(m):void assignment.run(async()=>{if(!active.current||!assignment.matches(projectId))return;stick.current=true;await act(async()=>{await call('retry',{message_id:m.id,mode,model});await load();void reload()})}),
  resume:r=>void assignment.run(async()=>{if(!active.current||!assignment.matches(projectId))return;stick.current=true;await act(async()=>{await call('continue_run',{run_id:r.id});await load();void reload()})}),
  branch:m=>void assignment.run(async()=>{if(!active.current||!assignment.matches(projectId))return;await act(async()=>{const r=await call<{conversation_id:string}>('fork_conversation',{id,message_id:m.id});await reload();if(active.current)go({view:'chat',id:r.conversation_id});toast(t('Created a separate chat from this point'),'success')})}),
  select:message=>void act(async()=>{await call('select_branch',{conversation_id:id,message_id:message});await load()}),
  rate:(r,value)=>void act(async()=>{await call('feedback',{run_id:r.id,value});await load()}),
 };
 const command=useRef((_:string)=>{});
 command.current=c=>{
  if(c==='write')composer.current?.focus();else if(c==='send')composer.current?.submit();
  else if(c==='cancel'){if(run)void act(()=>call('control',{run_id:run.id,action:'cancel'}));else toast(t('No task is running in this chat.'),'info')}
  else if(c==='read'){const last=chat?.messages.filter(m=>m.role==='assistant').at(-1);if(!last)toast(t('There is no answer to read yet.'),'info');else if(!canSpeak()||!speak(last.content,()=>{}))toast(t('No voice for this language is installed on this computer. Add one in Windows Settings › Time & language › Speech.'),'info')}
 };
 // preventDefault tells the sender that a chat was there for the command.
 useEffect(()=>{const f=(e:Event)=>{e.preventDefault();command.current((e as CustomEvent<string>).detail)};window.addEventListener('dz-voice-chat',f);return()=>window.removeEventListener('dz-voice-chat',f)},[]);
 const update=(change:object)=>act(async()=>{await call('update_conversation',{id,...change});await Promise.all([load(),reload()])});
 const connected=projects.find(p=>p.id===projectId);
 // Choosing the first project for a new chat keeps the same composer, with its text, files and running uploads.
 // Every other change opens a separate composer, so drafts of different projects never mix.
 const [composerKey,setComposerKey]=useState(0);
 const chooseProject=(p:string)=>{
  if(p===projectId||!active.current)return;
  if(id){
   if(run||!assignment.matches(projectId))return;
   // Never switch drafts or permit another mutation before native readback.
   // Even a rejected request may have committed before its reply failed.
   void assignment.run(async()=>{
    assignment.invalidate();
    try{await act(()=>call('update_conversation',{id,project_id:p}))}
    finally{assignment.invalidate();await load();void reload()}
   });
   return;
  }
  selectionVersion.current++;
  if(projectId||!composer.current?.carry(draftScope(null,p)))setComposerKey(k=>k+1);
  setNewProjectId(p);
 };
 const suggestions:[string,string,Mode][]=[[t('Explain a project'),t('Give me a clear overview of this project: what it does, how it is organised, and where to start.'),'ask'],[t('Plan a change'),t('Plan the next improvement for this project. List the steps, the files involved and how to check the result.'),'plan'],[t('Review my changes'),t('Review my uncommitted changes. Point out bugs, risks and missing tests.'),'review'],[t('Write something'),t('Help me write a short, clear message about '),'ask']];
 const scope=draftScope(id,projectId);
 const composerNode=<Composer key={id?scope:composerKey} ref={composer} pending={!!id&&(mutationBusy||!!error)} draftKey={scope} run={run} mode={mode} setMode={setMode} model={model} setModel={setModel} models={models} modelError={modelError} cloud={accounts.data??undefined} canAct={!!projectId} send={(text,attachments,pictures)=>send(text,attachments,null,pictures)} instruct={instruct}/>;
 const projectPending=!!run||!!id&&(!chat||!!error||mutationBusy);
 const projectMenu=<Menu label={t('Project')} text={<><Icon name="folder" size={15}/><bdi>{connected?.name??t('No project')}</bdi></>} items={[{label:t('No project'),checked:!projectId,disabled:projectPending,run:()=>chooseProject('')},...projects.map(p=>({label:p.name,checked:p.id===projectId,disabled:projectPending,run:()=>chooseProject(p.id)})),null,{label:t('Add a project'),icon:'plus' as const,run:()=>go({view:'projects',id:'new'})}]}/>;
 return <div className={drop?'dz-chat is-drop':'dz-chat'}
  onDragOver={e=>{if(e.dataTransfer.types.includes('Files')){e.preventDefault();setDrop(!run)}}} onDragLeave={e=>{if(!e.currentTarget.contains(e.relatedTarget as Node))setDrop(false)}}
  onDrop={e=>{e.preventDefault();setDrop(false);composer.current?.add(e.dataTransfer.files)}}>
  <header className="dz-chat-head">{openMenu}
   {id&&chat?renaming!==null?<form onSubmit={e=>{e.preventDefault();void update({title:renaming}).then(()=>setRenaming(null))}}><input autoFocus className="dz-input" value={renaming} maxLength={200} aria-label={t('Chat title')} onChange={e=>setRenaming(e.target.value)} onBlur={()=>setRenaming(null)} onKeyDown={e=>{if(e.key==='Escape')setRenaming(null)}}/></form>:<h1 dir="auto" title={t('Double-click to rename')} onDoubleClick={()=>setRenaming(chat.title)}>{chat.title}</h1>:<span className="dz-grow"/>}
   {projectMenu}
   {id&&chat&&<Menu label={t('Chat options')} items={[
    {label:t('Rename'),icon:'edit',run:()=>setRenaming(chat.title)},
    {label:chat.pinned?t('Unpin'):t('Pin'),icon:'pin',run:()=>void update({pinned:!chat.pinned})},
    {label:t('Save chat as Markdown'),icon:'download',run:()=>void act(async()=>{const a=await call<{id:string}>('export_conversation',{id});const r=await call<{path:string}>('export_artifact',{id:a.id});toast(t('Saved to {path}',{path:r.path}),'success')})},
    {label:chat.summary?t('Summarise again'):t('Summarise'),icon:'file' as const,disabled:!!run||!!status.blocked||!chat.messages.length||summing,run:()=>{setSummingId(id);stick.current=false;scroller.current?.scrollTo({top:0});void act(async()=>{await call('summarise',{id});if(active.current)await load()}).finally(()=>setSummingId(null))}},
    {label:t('When is this task done?'),icon:'check' as const,disabled:!!run,run:()=>setPoints(true)},
    {label:t('What may this task change?'),icon:'folder' as const,disabled:!chat.project_id,run:()=>setScoping(true)},
    {label:t('Report of this task'),icon:'file' as const,run:()=>setReporting(true)},
    {label:t('Hand over to another AI'),icon:'up' as const,run:()=>setHanding(true)},
    {label:chat.archived?t('Restore from archive'):t('Archive'),icon:'archive',run:()=>void update({archived:!chat.archived})},null,
    {label:t('Delete chat'),icon:'trash',danger:true,disabled:!!run,run:()=>void confirm({title:t('Delete this chat?'),body:t('Its messages, activity and attachments are removed from this computer. Saved files stay in Files.'),action:t('Delete chat'),danger:true}).then(ok=>{if(ok&&active.current)void act(async()=>{await call('delete_conversation',{id});await reload();if(active.current)go({view:'chat',id:null})})})},
   ]}/>}
  </header>
  {cloudAsk&&accounts.data&&<ChatCloud key={cloudAsk.again??cloudAsk.text} id={id} project={projectId} q={cloudAsk} accounts={accounts.data} sent={async c=>{stick.current=true;void reload();if(!active.current)return;if(c!==id)go({view:'chat',id:c});else await load()}}/>}
  {near&&<Similar {...near}/>}
  {scoping&&id&&<ScopeDialog chat={id} close={()=>setScoping(false)}/>}
  {points&&<CriteriaDialog now={id?chat?.criteria??[]:wanted} close={()=>setPoints(false)} save={async all=>id?!!await act(async()=>{await work({do:'save_criteria',conversation_id:id,criteria:all});await load();return true}):(setWanted(all),true)}/>}
  {reporting&&id&&<Report key={id} id={id} close={()=>setReporting(false)}/>}
  {handing&&id&&<Handover key={JSON.stringify([id,projectId])} id={id} close={()=>setHanding(false)} use={answer=>{setHanding(false);const key=draftScope(id,projectId),old=drafts.get(key).text.trimEnd();composer.current?.fill(`${old&&`${old}\n\n`}${t('Another AI worked on this. Check its claims against the files, then continue:')}\n\n${answer}`)}}/>}
  {!id?<div className="dz-welcome"><Mark size={44}/><h1>{t('What should we work on?')}</h1>{composerNode}<Button kind="ghost" icon="check" onClick={()=>setPoints(true)}>{wanted.length?t('Done when {n} point(s) are shown',{n:wanted.length}):t('Say when this task is done')}</Button><div className="dz-suggestions">{suggestions.map(([name,text,m])=><button type="button" key={name} onClick={()=>{setMode(m);composer.current?.fill(text)}}>{name}</button>)}</div><p className="dz-muted">{t('Runs on this computer with your own AI models. Check important answers.')}</p></div>
  :<><div className="dz-scroll" ref={scroller} onScroll={e=>{const el=e.currentTarget;stick.current=el.scrollHeight-el.scrollTop-el.clientHeight<60;setAway(!stick.current)}}>
   <div className="dz-thread" role="log" aria-label={t('Conversation')}>
    {error?<Failed text={error} retry={()=>void load()}/>:!chat?<p className="dz-muted" role="status">{t('Loading…')}</p>:<>{chat.imported&&<p className="dz-muted">{t('Imported from {source} on {time}',{source:chat.imported.source,time:date(chat.imported.created_ms)})}{chat.imported.redacted&&<> · {t('Secrets were hidden')}</>}</p>}{(summing||chat.summary)&&<div className="dz-summary" role="status">{summing?<p>{t('Writing a summary…')}</p>:<><small>{t('Summary')}{!chat.summary!.current&&<> · {t('older than the newest messages')}</>}</small><p dir="auto">{chat.summary!.text}</p></>}</div>}{chat.messages.map(m=><Turn key={m.id} m={m} run={m.role==='assistant'?runFor(chat,m):undefined} actions={stable}/>)}</>}
   </div></div>
   <div className="dz-dock">{away&&<Button className="dz-jump" icon="chevron" label={t('Jump to the latest message')} onClick={()=>{stick.current=true;scroller.current?.scrollTo({top:scroller.current.scrollHeight,behavior:'smooth'})}}/>}{chat&&composerNode}</div></>}
  {drop&&<div className="dz-drop" aria-hidden="true"><Icon name="clip" size={30}/>{t('Drop files to attach them')}</div>}
 </div>;
}
