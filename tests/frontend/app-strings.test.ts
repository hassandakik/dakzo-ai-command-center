import assert from 'node:assert/strict';
import test from 'node:test';
import {readFileSync,readdirSync} from 'node:fs';
import {ERRORS,LABELS,STRINGS,TITLES} from '../../src/app/strings.ts';
import {explain,setLanguage,t,title} from '../../src/app/i18n.ts';
import {WORK_ERRORS,WORK_LABELS} from '../../src/app/strings-work.ts';
import {SERVICE_ERRORS,SERVICE_LABELS} from '../../src/app/strings-services.ts';

const app=new URL('../../src/app/',import.meta.url),rust=new URL('../../src-tauri/src/assistant/',import.meta.url);
const source=readdirSync(app).filter(f=>f.endsWith('.tsx')).map(f=>readFileSync(new URL(f,app),'utf8')).join('\n');
const engine=readdirSync(rust).filter(f=>f!=='tests.rs').map(f=>readFileSync(new URL(f,rust),'utf8').split('#[cfg(test)]\nmod tests {')[0]).join('\n');

test('every interface text has Arabic and French',()=>{
 const known=new Set(STRINGS.map(s=>s[0]));
 for(const [,key] of source.matchAll(/\bt\('((?:[^'\\]|\\.)*)'/g))assert.ok(known.has(key.replaceAll("\\'","'")),`missing: ${key}`);
 for(const row of [...STRINGS,...TITLES]){
  assert.equal(row.length,3,row[0]);assert.ok(row.every(v=>v.trim()),row[0]);
  const names=(v:string)=>[...v.matchAll(/\{\w+\}|\*/g)].map(m=>m[0]).sort().join();
  assert.equal(names(row[1]),names(row[0]),`Arabic values: ${row[0]}`);assert.equal(names(row[2]),names(row[0]),`French values: ${row[0]}`);
 }
 for(const [k,v] of [...Object.entries(LABELS),...Object.entries(ERRORS)])assert.ok(v.length===3&&v.every(Boolean),k);
});
test('no text is left in the interface without translation',()=>{
 const literal=[...source.matchAll(/>([A-Z][a-z]+(?: [a-z]+)+)[^<{]*</g)].map(m=>m[1]);
 assert.deepEqual(literal,[]);
});
test('every error code the assistant can return is explained',()=>{
 const internal=new Set(['CARGO_PKG_VERSION','CARGO_MANIFEST_DIR','CASCADIA_HOSTING_WINDOW_CLASS','MERGE_HEAD','GIT_COMMITTER_IDENT','ROLLED_BACK','DATABASE_URL','NODE_ENV','AUTH_USER_MODEL','NODE_OPTIONS','LOG_LEVEL','OLLAMA_MODELS','DAKZO_UPDATE_KEY',
  // Between DAKZO and its document reader; the owner sees WORKER_STOPPED, WORKER_FAILED or DOCUMENT_UNREADABLE.
  'WORKER_GONE','WORKER_PROTOCOL','WORKER_VERSION','WORKER_NOT_TRUSTED','WORKER_PRIVATE','WORKER_TOO_SLOW','WORKER_BUSY','WORKER_UNKNOWN_JOB']);
 const codes=new Set([...engine.matchAll(/"([A-Z][A-Z0-9]*(?:_[A-Z0-9]+)+)"/g)].map(m=>m[1]));
 assert.ok(codes.size>50);
 for(const code of codes)if(!internal.has(code))assert.ok(ERRORS[code],`unexplained: ${code}`);
});
test('recorded activity titles are translated and keep their values',()=>{
 setLanguage('fr');
 assert.equal(title('Reading src/a.ts'),'Lecture de src/a.ts');
 assert.equal(title('Commit 2 file(s) to dakzo/ab'),'Commit de 2 fichier(s) dans dakzo/ab');
 assert.equal(title('Something new'),'Something new');
 assert.match(title('Daily: NO_LOCAL_MODELS'),/^Daily: Aucun modèle/);
 setLanguage('ar');assert.equal(t('Move {name} up',{name:'س'}),'نقل س إلى الأعلى');
 setLanguage('en');assert.equal(explain('exit status 1'),'exit status 1');
});

test('no part of the app replaces a label or error text of another part',()=>{
 for(const [all,...parts] of [[LABELS,WORK_LABELS,SERVICE_LABELS],[ERRORS,WORK_ERRORS,SERVICE_ERRORS]])for(const part of parts)for(const key of Object.keys(part))assert.equal(all[key],part[key],key);
});
