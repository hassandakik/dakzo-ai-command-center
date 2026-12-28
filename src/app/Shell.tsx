import React,{Suspense,lazy,useCallback,useEffect,useLayoutEffect,useMemo,useRef,useState,useSyncExternalStore} from 'react';
import {useFeedWatch} from './Feeds';
import {createFeedGate} from './feed-watch';
import {call,errorCode,type Notice,type Project,type Settings,type Status,type Summary} from './api';
import {Rescue} from './Rescue';
import {subscribe} from './bus';
import {Security} from './Security';
import {groupByDay,isActive} from './logic';
import {explain,setLanguage,t,title} from './i18n';
import {Chat} from './Chat';
import {ChatRow,Connections,Dashboard,Files,History,MemoryView,Notifications,Projects,Schedules,Tasks} from './Views';
import {Roadmaps} from './Roadmaps';
import {Services} from './Services';
import {Onboarding,SettingsView} from './Settings';
import {PartOff,Shortcuts} from './Parts';
import {homeOf,isHidden,isOff} from './modules';
import {actionFor,keysOf,shown,type Action} from './shortcuts';
import {HandsFree} from './Voice';
import {emergencyStop,type StopReport} from './stop';
import {LockScreen,useLock} from './Lock';
import {shellBlocked,shellStatusPoll} from './shell-status';
import {sessionStop} from '../session-stop';
import {AppContext,Button,Dialog,Icon,Mark,type AppState,type IconName,type Route} from './ui';

const Quality=lazy(()=>import('./Quality'));
const EngineRoom=lazy(()=>import('../main'));
type Toast={id:number;text:string;kind:'info'|'error'|'success';action?:{label:string;run:()=>void}};
type Question=Parameters<AppState['confirm']>[0]&{answer:(ok:boolean)=>void};
let toastId=0;

class Boundary extends React.Component<{children:React.ReactNode;reset:string},{failed:boolean}>{
 state={failed:false};
 static getDerivedStateFromError(){return {failed:true}}
 componentDidUpdate(before:{reset:string}){if(before.reset!==this.props.reset&&this.state.failed)this.setState({failed:false})}
 render(){return this.state.failed?<div className="dz-page"><div className="dz-failed" role="alert"><Icon name="alert"/><span>{t('This screen stopped working. Your data is safe.')}</span><Button onClick={()=>this.setState({failed:false})}>{t('Try again')}</Button></div></div>:this.props.children}
}
function Palette({close,commands}:{close:()=>void;commands:{name:string;icon:IconName;run:()=>void}[]}){
 const [query,setQuery]=useState(''),[found,setFound]=useState<{query:string;list:Summary[]}>({query:'',list:[]}),[at,setAt]=useState(0);
 const list=useRef<HTMLDivElement>(null);
 useEffect(()=>{let live=true;const timer=setTimeout(()=>void call<Summary[]>('conversations',{query}).then(r=>{if(live)setFound({query,list:r.slice(0,12)})},()=>{}),query?120:0);setAt(0);return()=>{live=false;clearTimeout(timer)}},[query]);
 const app=React.useContext(AppContext);
 // Results for an earlier query must not be opened by a quick Enter.
 // Chats named after the words come first, so the first result stays where it was when the others arrive.
 const named=(c:Summary)=>c.title.toLowerCase().includes(query.toLowerCase());
 const chats=[...found.list.filter(named),...(found.query===query?found.list.filter(c=>!named(c)):[])];
 const matches=[...commands.filter(c=>c.name.toLowerCase().includes(query.toLowerCase())),...chats.map(c=>({name:c.title,icon:'history' as IconName,run:()=>app.go({view:'chat',id:c.id})}))];
 useEffect(()=>{list.current?.children[at]?.scrollIntoView({block:'nearest'})},[at]);
 return <Dialog title={t('Search and commands')} onClose={close}><input className="dz-input" role="combobox" aria-expanded="true" aria-controls="dz-results" aria-activedescendant={matches[at]?`dz-r${at}`:undefined} value={query} onChange={e=>setQuery(e.target.value)} placeholder={t('Search chats or type a command')} aria-label={t('Search chats or type a command')} onKeyDown={e=>{
   if(e.key==='ArrowDown'||e.key==='ArrowUp'){e.preventDefault();if(matches.length)setAt((at+(e.key==='ArrowDown'?1:-1)+matches.length)%matches.length)}
   else if(e.key==='Enter'&&matches[at]){e.preventDefault();close();matches[at].run()}}}/>
  {/* Only a pointer that moves chooses; one that merely rests where the list appears must not change what Enter opens. */}
  <div id="dz-results" role="listbox" className="dz-results" ref={list}>{matches.map((m,i)=><button type="button" id={`dz-r${i}`} role="option" aria-selected={i===at} key={i} onMouseMove={e=>{if((e.movementX||e.movementY)&&i!==at)setAt(i)}} onClick={()=>{close();m.run()}}><Icon name={m.icon} size={16}/><bdi>{m.name}</bdi></button>)}{!matches.length&&<p className="dz-muted">{t('Nothing found')}</p>}</div></Dialog>;
}

export function Shell(){
 const [ready,setReady]=useState<{settings:Settings;conversations:Summary[];projects:Project[]}|null>(null),[fatal,setFatal]=useState('');
 const [observed,setObserved]=useState<Status>({blocked:'STATUS_UNAVAILABLE',active:[],unread:0}),[version,setVersion]=useState(0);
 const localStop=useSyncExternalStore(sessionStop.subscribe,sessionStop.getSnapshot);
 const status=useMemo(()=>({...observed,blocked:shellBlocked(observed.blocked,localStop)}),[observed,localStop]);
 const feedGate=useMemo(createFeedGate,[]);
 useLayoutEffect(()=>{
  const syncStop=()=>{if(sessionStop.getSnapshot()!==null)feedGate.stop()};
  const unsubscribe=sessionStop.subscribe(syncStop);syncStop();return unsubscribe;
 },[feedGate]);
 const pollStatus=useRef<()=>void>(()=>{}),firstBootstrap=useRef(true),stoppingNow=useRef(false),written=useRef(0),asked=useRef(0),newest=useRef(0);
 const [route,setRoute]=useState<Route>({view:'chat',id:null});
 const [toasts,setToasts]=useState<Toast[]>([]),[question,setQuestion]=useState<Question|null>(null);
 const [sidebar,setSidebar]=useState(()=>window.innerWidth>820),[palette,setPalette]=useState(false),[keys,setKeys]=useState(false);
 const shortcuts=useRef(keysOf(undefined));
 const [stopping,setStopping]=useState(false),[report,setReport]=useState<StopReport|null>(null);
 const current=useRef(route);current.current=route;
 const {lock,refresh:refreshLock,lockNow}=useLock(),locked=useRef(false);locked.current=!!lock?.locked;
 const settings:Settings=ready?.settings??(lock?{language:lock.language,theme:lock.theme,accent:lock.accent}:{}),quiet=useRef(false);quiet.current=settings.quiet==='1';
 const lang=setLanguage(settings.language||'');

 const toast=useCallback<AppState['toast']>((text,kind='info',action)=>{
  const id=++toastId;
  setToasts(list=>[...list.filter(x=>x.text!==text).slice(-2),{id,text,kind,action}]);
  setTimeout(()=>setToasts(list=>list.filter(x=>x.id!==id)),kind==='error'||action?9000:4500);
 },[]);
 const reload=useCallback(async()=>{
  pollStatus.current();
  const turn=++asked.current,before=written.current;
  try{
   const b=await call<{settings:Settings;conversations:Summary[];projects:Project[];unread:number;blocked:string|null}>('bootstrap');
   if(firstBootstrap.current){firstBootstrap.current=false;const home=homeOf(b.settings);if(home!=='chat')setRoute({view:home})}
   // An answer from before a change must not put the old setting back, nor an older answer replace a newer one.
   if(turn<newest.current)return;
   newest.current=turn;
   setReady(old=>old&&written.current!==before?{...b,settings:old.settings}:b);setFatal('');setVersion(v=>v+1);
  }catch(e){if(errorCode(e)==='APP_LOCKED')void refreshLock();else setFatal(explain(errorCode(e)))}
 },[refreshLock]);
 const go=useCallback((next:Route)=>{setRoute(next);if(window.innerWidth<=820)setSidebar(false)},[]);
 const confirm=useCallback<AppState['confirm']>(options=>new Promise(answer=>setQuestion({...options,answer})),[]);
 useEffect(()=>{void reload()},[reload]);
 // Status and notification reads have independent bounded queues; bootstrap cannot
 // overwrite the controller observation or clear a local stop request.
 useEffect(()=>{
  let queued=0;
  const controller=shellStatusPoll(
   ()=>call<Status>('status'),()=>call<Notice[]>('notifications'),
   (s,deadline)=>{if(s.blocked==='EMERGENCY_STOP_LATCHED')sessionStop.confirm();const blocked=feedGate.observeStatus(s.blocked,deadline);setObserved(old=>old.blocked===blocked&&old.unread===s.unread&&old.active.join()===s.active.join()&&old.waiting===s.waiting&&old.quiet===s.quiet?old:{...s,blocked})},
   ()=>{feedGate.observe(true);setObserved(s=>({...s,blocked:s.blocked??'STATUS_UNAVAILABLE'}))},
   ()=>quiet.current,
   n=>{
    const here=current.current;
    if(!locked.current&&here.view==='chat'&&here.id===n.conversation_id&&document.hasFocus())return;
    // Only the kind of event: Windows may show it on the lock screen.
    void call('notice',{text:title(n.title)}).catch(()=>{});
    if(!locked.current)toast(`${title(n.title)}: ${title(n.body)}`,n.severity==='error'?'error':'info',n.conversation_id?{label:t('Open'),run:()=>go({view:'chat',id:n.conversation_id})}:undefined);
   });
  const poll=()=>{void controller.poll()};
  pollStatus.current=poll;poll();
  const timer=window.setInterval(poll,2000);
  const off=subscribe(e=>{if(e.type==='changed'||e.type==='activity'){if(!queued)queued=window.setTimeout(()=>{queued=0;void reload()},400)}});
  return()=>{controller.close();feedGate.observe(true);pollStatus.current=()=>{};clearInterval(timer);clearTimeout(queued);off()};
 },[go,reload,toast]);
 const setSetting=useCallback(async(key:string,value:string)=>{
  try{await call('save_setting',{key,value});written.current++;setReady(r=>r&&{...r,settings:{...r.settings,[key]:value}})}
  catch(e){toast(explain(errorCode(e)),'error');throw e}
 },[]);
 useFeedWatch(!!status.blocked,feedGate);
 const dark=useDark(settings.theme||'system');
 useEffect(()=>{const r=document.documentElement;r.lang=lang;r.dir=lang==='ar'?'rtl':'ltr';r.dataset.theme=dark?'dark':'light';r.dataset.accent=settings.accent||'jade'},[lang,dark,settings.accent]);

 const stop=async()=>{
  if(stoppingNow.current)return;
  sessionStop.request();feedGate.stop();
  stoppingNow.current=true;setStopping(true);setReport(null);
  try{const result=await emergencyStop();if(result.confirmed)sessionStop.confirm();setReport(result)}
  catch{setReport({confirmed:false,saved:'unknown',development:'unknown'})}
  finally{stoppingNow.current=false;setStopping(false);void reload()}
 };
 useEffect(()=>{
  const keydown=(e:KeyboardEvent)=>{
   const run:Record<Action,()=>void>={new:()=>go({view:'chat',id:null}),search:()=>setPalette(p=>!p),sidebar:()=>setSidebar(s=>!s),settings:()=>go({view:'settings'}),keys:()=>setKeys(k=>!k),lock:()=>void lockNow().catch(x=>toast(explain(errorCode(x)))),tasks:()=>go({view:'tasks'}),projects:()=>go({view:'projects'}),dashboard:()=>go({view:'dashboard'})};
   if(locked.current)return;
   const action=actionFor(shortcuts.current,e);if(!action)return;
   e.preventDefault();if(document.querySelector('dialog[open]')&&!['search','keys','lock'].includes(action))return;run[action]();
  };
  window.addEventListener('keydown',keydown);return()=>window.removeEventListener('keydown',keydown);
 },[]);
 const keyNames=keysOf(settings.shortcuts);shortcuts.current=keyNames;
 const app=useMemo<AppState>(()=>({settings,setSetting,conversations:ready?.conversations??[],projects:ready?.projects??[],status,reload,go,toast,confirm,version,lock,refreshLock,lockNow,feedGate}),[ready,status,version,lock,feedGate]);

 const every:[Route['view'],IconName,string,number?][]=[['history','history',t('History')],['projects','folder',t('Projects')],['tasks','pulse',t('Active tasks'),status.active.length],['roadmaps','map',t('Roadmaps')],['services','globe',t('Online services')],['schedules','clock',t('Scheduled tasks')],['files','file',t('Files & artifacts')],['connections','plug',t('Connected applications')],['memory','brain',t('Memory')],['notifications','bell',t('Notifications'),status.unread],['security','shield',t('Security')],['dashboard','grid',t('Dashboard')]];
 const nav=every.filter(([v])=>!isHidden(settings,v)||v===route.view);
 if(settings.advanced==='1'&&!isHidden(settings,'engine')||route.view==='engine')nav.push(['engine','engine',t('Engine room')]);
 const commands=[{name:t('New chat'),icon:'plus' as IconName,run:()=>go({view:'chat',id:null})},{name:t('Add a project'),icon:'folder' as IconName,run:()=>go({view:'projects',id:'new'})},...nav.map(([view,icon,name])=>({name,icon,run:()=>go({view} as Route)})),{name:t('Settings'),icon:'gear' as IconName,run:()=>go({view:'settings'})},...(lock?.enabled?[{name:t('Lock now'),icon:'shield' as IconName,run:()=>void lockNow().catch(x=>toast(explain(errorCode(x)),'error'))}]:[]),{name:t('Keyboard shortcuts'),icon:'terminal' as IconName,run:()=>setKeys(true)}];
 const curtain=lock?.locked&&<LockScreen state={lock} stop={()=>void stop()} stopping={stopping} report={report} done={()=>{void refreshLock();void reload()}}/>;
 if(!ready&&curtain)return curtain;
 if(!ready)return fatal?<Rescue fatal={fatal} done={text=>{if(text)toast(text);void refreshLock();void reload()}}/>:<div className="dz-boot"><Mark size={44}/></div>;

 const pinned=ready.conversations.filter(c=>c.pinned),recent=ready.conversations.filter(c=>!c.pinned).slice(0,60);
 const openMenu=!sidebar&&<Button kind="ghost" icon="menu" label={t('Show sidebar')} onClick={()=>setSidebar(true)}/>;
 const chatId=route.view==='chat'?route.id:null;
 const view=()=>{if(isOff(settings,route.view))return <PartOff part={route.view}/>;switch(route.view){
  case 'chat':return <Chat key={JSON.stringify([route.id,route.project??null])} id={route.id} project={route.project} openMenu={openMenu}/>;
  case 'history':return <History/>;case 'projects':return <Projects id={route.id}/>;case 'tasks':return <Tasks/>;case 'roadmaps':return <Roadmaps/>;case 'services':return <Services/>;case 'schedules':return <Schedules/>;
  case 'files':return <Files id={route.id}/>;case 'connections':return <Connections/>;case 'memory':return <MemoryView/>;case 'notifications':return <Notifications/>;
  case 'settings':return <SettingsView/>;case 'dashboard':return <Dashboard/>;case 'security':return <Security/>;
  case 'quality':return <Suspense fallback={<p className="dz-page dz-muted">{t('Loading…')}</p>}><Quality/></Suspense>;
  case 'engine':return <Suspense fallback={<p className="dz-page dz-muted">{t('Loading…')}</p>}><div className="engine-room" dir="ltr" lang="en"><EngineRoom/></div></Suspense>;
 }};
 const running=recent.concat(pinned).some(c=>isActive(c.run_status))||status.active.length>0;
 return <AppContext.Provider value={app}>{curtain}<div hidden={!!curtain} className={sidebar?'dz-app':'dz-app is-wide'}>
  <a className="dz-skip" href="#dz-main" onClick={e=>{e.preventDefault();document.getElementById('dz-main')?.focus()}}>{t('Skip to content')}</a>
  {sidebar&&<><button type="button" className="dz-scrim" aria-label={t('Hide sidebar')} tabIndex={-1} onClick={()=>setSidebar(false)}/><nav className="dz-side" aria-label={t('Main navigation')}>
   <header><span className={running?'dz-brand is-live':'dz-brand'}><Mark/>DAKZO</span><Button kind="ghost" icon="menu" label={t('Hide sidebar')} onClick={()=>setSidebar(false)}/></header>
   <button type="button" className="dz-nav dz-new" onClick={()=>go({view:'chat',id:null})}><Icon name="plus"/>{t('New chat')}{keyNames.new&&<kbd dir="ltr">{shown(keyNames.new).replaceAll('+',' ')}</kbd>}</button>
   <button type="button" className="dz-nav" onClick={()=>setPalette(true)}><Icon name="search"/>{t('Search')}{keyNames.search&&<kbd dir="ltr">{shown(keyNames.search).replaceAll('+',' ')}</kbd>}</button>
   <div className="dz-side-scroll">
    {nav.map(([v,icon,name,count])=><button type="button" key={v} className={route.view===v?'dz-nav is-on':'dz-nav'} aria-current={route.view===v?'page':undefined} onClick={()=>go({view:v} as Route)}><Icon name={icon}/>{name}{!!count&&<b>{count}</b>}</button>)}
    {pinned.length>0&&<section><h2>{t('Pinned')}</h2>{pinned.map(c=><ChatRow key={c.id} c={c} active={c.id===chatId}/>)}</section>}
    {groupByDay(recent,new Date()).map(([period,items])=><section key={period}><h2>{t(period)}</h2>{items.map(c=><ChatRow key={c.id} c={c} active={c.id===chatId}/>)}</section>)}
   </div>
   <footer><button type="button" className={route.view==='settings'?'dz-nav is-on':'dz-nav'} onClick={()=>go({view:'settings'})}><Icon name="gear"/>{t('Settings')}</button>
    <button type="button" className="dz-stop" disabled={stopping} title={t('Stops all AI work now and keeps it blocked, even after a restart. To stop one task, use Cancel in its chat.')} onClick={()=>void stop()}><Icon name="stop"/>{stopping?t('Stopping…'):t('Emergency stop')}</button></footer>
  </nav></>}
  <main id="dz-main" tabIndex={-1}>
   {!curtain&&<HandsFree/>}
   {status.blocked&&<div className="dz-banner" role="alert"><Icon name="alert"/><span><strong>{t('AI work is blocked.')}</strong> {explain(status.blocked)}</span>{status.blocked!=='EMERGENCY_STOP_LATCHED'&&<Button onClick={()=>void reload()}>{t('Check again')}</Button>}<Button onClick={()=>go({view:'engine'})}>{t('Open Engine room')}</Button></div>}
   {fatal&&<div className="dz-banner" role="alert"><Icon name="alert"/><span>{fatal}</span><Button onClick={()=>void reload()}>{t('Try again')}</Button></div>}
   {route.view!=='chat'&&openMenu&&<div className="dz-open-menu">{openMenu}</div>}
   <Boundary reset={`${route.view}${route.id??''}`}>{view()}</Boundary>
  </main>
  <div className="dz-toasts" role="status" aria-live="polite">{toasts.map(x=><div key={x.id} className={`dz-toast is-${x.kind}`}><span>{x.text}</span>{x.action&&<Button onClick={()=>{x.action!.run();setToasts(l=>l.filter(y=>y.id!==x.id))}}>{x.action.label}</Button>}<Button kind="ghost" icon="x" label={t('Dismiss')} onClick={()=>setToasts(l=>l.filter(y=>y.id!==x.id))}/></div>)}</div>
  {!curtain&&palette&&<Palette close={()=>setPalette(false)} commands={commands}/>}
  {!curtain&&keys&&<Dialog title={t('Keyboard shortcuts')} onClose={()=>setKeys(false)}><Shortcuts/></Dialog>}
  {!curtain&&question&&<Dialog title={question.title} onClose={()=>{question.answer(false);setQuestion(null)}}><div>{question.body}</div><footer className="dz-actions"><Button data-focus onClick={()=>{question.answer(false);setQuestion(null)}}>{t('Cancel')}</Button><Button kind={question.danger?'danger':'primary'} onClick={()=>{question.answer(true);setQuestion(null)}}>{question.action}</Button></footer></Dialog>}
  {!curtain&&report&&<Dialog title={report.confirmed?t('Emergency stop is on'):t('Emergency stop is not confirmed')} onClose={()=>setReport(null)}><p>{report.confirmed?t('The controller acknowledged the stop. This does not prove that workers have exited.'):t('AI work is blocked in this window, but the controller did not confirm the stop. Use Emergency stop again.')}</p><p>{report.saved==='yes'?t('The stop receipt reports saved storage. Restart behavior has not been verified by this receipt.'):report.saved==='no'?t('THE STOP WAS NOT SAVED. Do not close DAKZO.'):t('It is not known whether the stop was saved. Do not close DAKZO.')}</p><p>{report.development==='acknowledged'?t('Development cancellation was acknowledged.'):t('Development cancellation is unconfirmed. Use Emergency stop again.')}</p><p className="dz-muted">{t('Turning AI work back on needs the protected recovery process. DAKZO never does this by itself.')}</p><footer className="dz-actions"><Button onClick={()=>{setReport(null);go({view:'engine'})}}>{t('Open Engine room')}</Button><Button kind="primary" onClick={()=>setReport(null)}>{t('Close')}</Button></footer></Dialog>}
  {!curtain&&settings.onboarded!=='1'&&!question&&<Onboarding/>}
 </div></AppContext.Provider>;
}
function useDark(theme:string):boolean{
 const [system,setSystem]=useState(()=>matchMedia('(prefers-color-scheme: dark)').matches);
 useEffect(()=>{const m=matchMedia('(prefers-color-scheme: dark)'),f=()=>setSystem(m.matches);m.addEventListener('change',f);return()=>m.removeEventListener('change',f)},[]);
 return theme==='dark'||theme!=='light'&&system;
}
