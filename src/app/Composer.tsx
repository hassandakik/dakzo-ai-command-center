import {CLOUD,TRIAL,cloudName,type Accounts} from './CloudAsk';
import React,{useEffect,useImperativeHandle,useRef,useState,useSyncExternalStore} from 'react';
import {call,type Attachment,type Mode,type Model,type Run} from './api';
import {bytes,dictated} from './logic';
import {explain,label,language,t} from './i18n';
import {subscribe} from './bus';
import {work} from './ProjectTools';
import {Council} from './Council';
import {obey,spokenIn} from './Voice';
import {Prompts} from './System';
import {Button,Icon,Menu,useAct,useApp} from './ui';
import {createDraftStore,createAttachmentQueue,uploadAttachmentBatch} from './composer-state';

export const MODES:Mode[]=['auto','ask','plan','execute','review'];
export const modeHint=(m:Mode)=>({auto:t('Chooses the mode from your request'),ask:t('Answers questions; changes nothing'),plan:t('Writes a plan; changes nothing'),execute:t('Makes changes after your approval'),review:t('Checks work; changes nothing')})[m];
export type ComposerHandle={focus:()=>void;add:(files:FileList|File[])=>void;fill:(text:string)=>void;submit:()=>void;carry:(draftKey:string)=>boolean};
export const drafts=createDraftStore();
/** Loading a model takes most of the first wait, so it starts with the first letter. */
let warmed=0;
const warm=(model:string)=>{if(Date.now()-warmed<240_000)return;warmed=Date.now();call('warm',{model}).catch(()=>{/* the message itself reports what is wrong */})};

const encode=(file:File)=>new Promise<string>((resolve,reject)=>{const r=new FileReader();r.onload=()=>resolve(String(r.result).split(',')[1]??'');r.onerror=()=>reject(r.error);r.onabort=()=>reject(Error('Attachment read cancelled'));r.readAsDataURL(file)});

export const Composer=React.forwardRef<ComposerHandle,{draftKey:string;pending?:boolean;run:Run|null;mode:Mode;setMode:(m:Mode)=>void;model:string;setModel:(m:string)=>void;models:Model[]|null;modelError:string;cloud?:Accounts;canAct:boolean;send:(text:string,attachments:string[],pictures:string[])=>Promise<boolean>;instruct:(text:string,redirect:boolean)=>Promise<boolean|'over'>}>(function Composer(p,ref){
 const {status,toast,go,settings,confirm,reload}=useApp(),act=useAct();
 const {text}=useSyncExternalStore(drafts.subscribe,()=>drafts.get(p.draftKey));
 const [queue]=useState(()=>createAttachmentQueue<Attachment>());
 const {files,pending:uploading}=useSyncExternalStore(queue.subscribe,queue.get);
 const [busy,setBusy]=useState(false),[prompts,setPrompts]=useState(false),[council,setCouncil]=useState(false),submitting=useRef(false);
 const area=useRef<HTMLTextAreaElement>(null),picker=useRef<HTMLInputElement>(null);
 const listen=useRef(0);useEffect(()=>()=>clearTimeout(listen.current),[]);
 const change=(v:string)=>{if(v&&!p.run&&!status.blocked&&!p.model.startsWith(CLOUD))warm(p.model);drafts.write(p.draftKey,v);
  // A dictated command is complete when no more words follow for a moment.
  clearTimeout(listen.current);
  if(settings.perm_voice==='1')listen.current=window.setTimeout(()=>void spokenIn(v).then(s=>{if(!s||!area.current||drafts.get(p.draftKey).text!==v)return;drafts.write(p.draftKey,s.rest);window.setTimeout(()=>obey(s.command))}),900)};
 const [hearing,setHearing]=useState<''|'starting'|'on'>(''),heard=useRef(change);heard.current=change;
 const hush=()=>void work({do:'stop_listening'}).catch(()=>{/* it ends by itself after a minute */});
 // Only the composer that was clicked takes the words; leaving it closes the microphone.
 useEffect(()=>{if(!hearing)return;return subscribe(e=>{if(e.type!=='dictation')return;
  if(e.state==='ready')setHearing('on');else if(e.state==='words')heard.current(dictated(drafts.get(p.draftKey).text,e.text??''));
  else{setHearing('');if(e.error)toast(explain(e.error),'error')}})},[hearing,p.draftKey,toast]);
 const open=useRef(false);open.current=!!hearing;useEffect(()=>()=>{if(open.current)hush()},[]);
 const dictate=async()=>{
  area.current?.focus();
  if(!navigator.userAgent.includes('Windows')){toast(t('Use your system dictation. DAKZO does not record audio.'));return}
  if(hearing){hush();return}
  if(settings.perm_dictation!=='1'){if(!await confirm({title:t('Dictate into the message field?'),body:label('perm_dictation_why'),action:t('Allow')}))return;if(await act(async()=>{await work({do:'set_permission',key:'dictation',project_id:null,on:true});return true})!==true)return;void reload()}
  setHearing('starting');if(await act(async()=>{await work({do:'dictate',language:language()});return true})!==true)setHearing('');
 };
 // Chat gives each draft its own composer. Setting state here would redraw it and erase text typed at that moment.
 useEffect(()=>area.current?.focus(),[]);
 useEffect(()=>{const el=area.current;if(!el)return;el.style.height='auto';el.style.height=`${Math.min(el.scrollHeight,260)}px`},[text]);
 const add=async(list:FileList|File[])=>{
  if(!area.current)return;
  if(p.pending){toast(t('This chat is being changed. Attach the file again in a moment.'),'error');return}
  const chosen=queue.reserve(list);
  if(chosen.length<list.length)toast(t('You can attach up to 10 files to a message.'),'error');
  await uploadAttachmentBatch(chosen,()=>!!area.current,
   async file=>file.size>10*1024*1024?(toast(t('{name} is larger than 10 MB.',{name:file.name}),'error'),undefined):await act(()=>encode(file)),
   (file,data)=>act(()=>call<Attachment>('upload',{name:file.name||'pasted.png',data})),
   saved=>{if(saved.kind==='other'&&!/\.(pdf|docx|xlsx|pptx|zip)$/i.test(saved.name))toast(t('{name} is attached, but DAKZO cannot read this format. It reads text, images, PDF, Word, Excel, PowerPoint and ZIP files.',{name:saved.name}),'info')},
  );
 };
 useImperativeHandle(ref,()=>({focus:()=>area.current?.focus(),add:list=>void add(list),submit:()=>void submit(),fill:v=>{change(v);area.current?.focus()},
  // Text being sent belongs to its original draft and must not move.
  carry:to=>{if(submitting.current)return false;drafts.move(p.draftKey,to);return true}}));
 const blocked=status.blocked;
 const ready=!p.pending&&!busy&&!uploading&&!blocked&&(!!text.trim()||(!p.run&&files.length>0));
 const submit=async(redirect=false)=>{
  const submitted=drafts.get(p.draftKey),current=queue.get();
  if(p.pending||submitting.current||current.pending||blocked||(!submitted.text.trim()&&(p.run||!current.files.length)))return;
  submitting.current=true;setBusy(true);if(hearing)hush();
  try{
   const added=p.run?await p.instruct(submitted.text,redirect):'over';
   // The task ended just before: the text is an ordinary message then, with its files.
   const ok=added==='over'?await p.send(submitted.text,current.files.map(f=>f.id),current.files.filter(f=>f.kind==='image').map(f=>f.id)):added;
   if(ok){drafts.clearIfCurrent(p.draftKey,submitted);if(added==='over')queue.clear(current.files)}
  }finally{submitting.current=false;setBusy(false);area.current?.focus()}
 };
 const away=p.model.startsWith(CLOUD)?p.model.slice(CLOUD.length):'',linked=p.cloud?.online.services.filter(s=>s.connected)??[];
 const cloudItems=linked.length?linked.map(s=>({label:`${s.name} · ${s.models.find(m=>m.id===s.model)?.name??''} · ${t('cloud')}`,icon:'globe' as const,checked:away===s.id,run:()=>p.setModel(CLOUD+s.id)}))
  :[{label:t('Try a simulated cloud AI'),icon:'globe' as const,checked:away===TRIAL,run:()=>p.setModel(CLOUD+TRIAL)},{label:t('Connect a cloud AI'),icon:'plug' as const,run:()=>go({view:'connections'})}];
 return <div className="dz-composer">
  {files.length>0&&<div className="dz-chips">{files.map(f=><span key={f.id} className="dz-chip"><Icon name={f.kind==='image'?'image':'file'} size={15}/><bdi>{f.name}</bdi><small>{bytes(f.size)}</small><button type="button" aria-label={t('Remove {name}',{name:f.name})} onClick={()=>queue.remove(f.id)}><Icon name="x" size={13}/></button></span>)}</div>}
  {!!p.run&&files.length>0&&<p className="dz-hint">{t('Files go with your next message, once this answer is finished.')}</p>}
  <textarea ref={area} dir="auto" rows={1} value={text} aria-label={t('Message')} placeholder={blocked?t('Execution is blocked. You can still read your history.'):p.run?t('Add an instruction while DAKZO works…'):t('Message DAKZO')} onChange={e=>change(e.target.value)}
   onPaste={e=>{if(e.clipboardData.files.length){e.preventDefault();void add(e.clipboardData.files)}}}
   onKeyDown={e=>{if(e.key==='Enter'&&!e.shiftKey&&!e.nativeEvent.isComposing){e.preventDefault();void submit(e.ctrlKey&&!!p.run)}}}/>
  <div className="dz-composer-bar">
   <input ref={picker} type="file" multiple hidden onChange={e=>{if(e.target.files)void add(e.target.files);e.target.value=''}}/>
   <Button kind="ghost" icon="clip" label={t('Attach files')} disabled={p.pending} onClick={()=>picker.current?.click()}/>
   <Button kind="ghost" icon="bookmark" label={t('Saved prompts')} onClick={()=>setPrompts(true)}/>
   <Button kind="ghost" icon="mic" label={hearing?t('Stop dictating'):t('Voice input')} className={hearing?'is-listening':undefined} aria-pressed={!!hearing} onClick={()=>void dictate()}/>
   <Menu label={t('Mode')} text={label(p.mode)} items={MODES.map(m=>({label:`${label(m)} — ${modeHint(m)}`,checked:p.mode===m,run:()=>p.setMode(m)}))}/>
   <Menu label={t('AI model')} text={<bdi>{away?cloudName(p.cloud,away):p.model||t('Automatic model')}</bdi>} items={[{label:t('Automatic model'),checked:!p.model,run:()=>p.setModel('')},...(p.models??[]).map(m=>({label:`${m.name} · ${bytes(m.size)}`,checked:p.model===m.name,run:()=>p.setModel(m.name)})),null,...cloudItems,null,{label:t('Ask several models…'),icon:'spark' as const,run:()=>setCouncil(true)},{label:p.modelError||t('Manage AI models'),icon:p.modelError?'alert' as const:'gear' as const,run:()=>go({view:'connections'})}]}/>
   <span className="dz-grow"/>
   {hearing&&<span className="dz-muted" role="status">{hearing==='on'?t('Speak now. The microphone is on.'):t('Starting the speech recognition of Windows…')}</span>}
   {uploading>0&&<span className="dz-muted" role="status">{t('Attaching…')}</span>}
   {p.run&&<Button disabled={!ready} title={t('Stops the current answer and continues with this instruction (Ctrl+Enter)')} onClick={()=>void submit(true)}>{t('Redirect now')}</Button>}
   <Button kind="primary" className="dz-send" icon="send" disabled={!ready} label={p.run?t('Add instruction'):t('Send')} onClick={()=>void submit()}/>
  </div>
  {council&&<Council question={text} close={()=>setCouncil(false)} use={v=>change(text.trim()?`${text.trimEnd()}\n\n${v}`:v)}/>}
  {prompts&&<Prompts close={()=>setPrompts(false)} use={v=>change(text.trim()?`${text.trimEnd()}\n\n${v}`:v)}/>}
  {away&&<p className="dz-hint" data-away>{t('{name} gets a message only after you approved its exact text. It answers in words. It can suggest changes to files, which you approve one by one.',{name:cloudName(p.cloud,away)})}</p>}
  {!away&&p.mode==='execute'&&!p.canAct&&<p className="dz-hint">{t('Connect a project to this chat so DAKZO can change files.')}</p>}
 </div>;
});
