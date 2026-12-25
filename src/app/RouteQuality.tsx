import React from 'react';
import {label,t} from './i18n';
import {work} from './ProjectTools';
import {Failed,Icon,useApp,useLoad} from './ui';

type State={examples:{mode:[number,number];model:[number,number];wrong:{text:string;got:string|null;want:string|null}[];leaving:[number,number];leaked:number;now:number};outcomes:{mode:string;runs:number;completed:number;failed:number;good:number;poor:number;tokens:number;verified:number}[];cloud:{connected:boolean;tasks:number;tokens:number}};
/** Labelled examples against the rules in force, and what came of real tasks. */
export function RouteQuality(){
 const {version}=useApp(),state=useLoad(()=>work<State>({do:'route_quality'}),[version]),s=state.data;
 if(!s)return state.error?<Failed text={state.error} retry={state.reload}/>:<p className="dz-muted">{t('Loading…')}</p>;
 const of=(x:[number,number])=>t('{n} of {all}',{n:x[0],all:x[1]}),e=s.examples,fine=!e.leaked&&!e.now;
 return <div className="dz-routes"><h3>{t('How well requests are directed')}</h3><p className="dz-muted">{t('Fixed examples, written by the developer of the rules, checked against the rules in force now. They show mistakes, not general quality.')}</p>
  <dl className="dz-facts"><div><dt>{t('Right mode')}</dt><dd>{of(e.mode)}</dd></div><div><dt>{t('Right model')}</dt><dd>{of(e.model)}</dd></div><div><dt>{t('Right decision whether something may leave')}</dt><dd>{of(e.leaving)}</dd></div><div><dt>{t('Tasks sent to a cloud model')}</dt><dd>{s.cloud.connected?s.cloud.tasks:t('0, none is connected')}</dd></div></dl>
  <p className={fine?'dz-ok':'dz-warn'}><Icon name={fine?'check':'alert'}/><span>{fine?t('No private example would leave this computer.'):t('Private examples would leave this computer. Report this mistake.')}</span></p>
  {e.wrong.length>0&&<ul>{e.wrong.map(w=><li key={w.text} dir="auto">{w.text}: {w.got??'–'} ≠ {w.want??'–'}</li>)}</ul>}
  <h4>{t('What came of your tasks')}</h4>{s.outcomes.length?<div className="dz-table" tabIndex={0}><table><thead><tr>{[t('Mode'),t('Tasks'),t('Completed'),t('Failed'),t('Proven by a commit or test'),t('Good answer'),t('Poor answer'),t('Tokens'),t('Tokens for each proven task')].map(h=><th scope="col" key={h}>{h}</th>)}</tr></thead><tbody>{s.outcomes.map(o=><tr key={o.mode}><td>{label(o.mode)}</td><td>{o.runs}</td><td>{o.completed}</td><td>{o.failed}</td><td>{o.verified}</td><td>{o.good}</td><td>{o.poor}</td><td>{o.tokens.toLocaleString()}</td><td>{o.verified?Math.round(o.tokens/o.verified).toLocaleString():'–'}</td></tr>)}</tbody></table></div>:<p className="dz-muted">{t('No finished task yet')}</p>}</div>;
}
