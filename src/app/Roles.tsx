import React from 'react';
import {label,t} from './i18n';
import {work} from './ProjectTools';
import {Failed,useLoad} from './ui';

type State={me:string;people:number;roles:{name:string;rights:string[]}[]};
/** Who uses DAKZO: one owner. Other roles are prepared and not in use. */
export function Roles(){
 const state=useLoad(()=>work<State>({do:'roles'}),[]),s=state.data;
 return <section className="dz-roles"><h2>{t('People')}</h2>{state.error&&<Failed text={state.error} retry={state.reload}/>}
  {s&&<><p>{t('You are the {role}. DAKZO has one user, and nobody else can be added.',{role:label(`role_${s.me}`)})}</p>
   <details><summary>{t('Roles prepared for later, not in use')}</summary><ul>{s.roles.map(r=><li key={r.name}><strong>{label(`role_${r.name}`)}</strong>: {r.rights.map(x=>label(`right_${x}`)).join(', ')}{r.name!=='owner'&&<> · {t('only in projects given to them')}</>}</li>)}</ul></details></>}</section>;
}
