// Makes the owner's update key, and signs an installer as an update file.
//   node tools/update/sign.mjs key <new-private-key-file>
//   node tools/update/sign.mjs sign <private-key-file> <setup.exe> <version> [text about the changes]
// The private key stays on the owner's computer, outside this folder and outside any backup others can read.
// The printed public key is given to the build as DAKZO_UPDATE_KEY.
import {createHash,createPrivateKey,createPublicKey,generateKeyPairSync,sign} from 'node:crypto';
import {readFileSync,writeFileSync} from 'node:fs';
import {dirname,join,relative,isAbsolute,resolve} from 'node:path';
import {fileURLToPath} from 'node:url';

const [what,file,setup,version,...notes]=process.argv.slice(2),here=resolve(dirname(fileURLToPath(import.meta.url)),'../..');
const bare=key=>createPublicKey(key).export({type:'spki',format:'der'}).subarray(-32).toString('base64');
const inside=p=>{const r=relative(here,resolve(p));return !r.startsWith('..')&&!isAbsolute(r)};
if(what==='key'&&file){
 if(inside(file))throw Error('Choose a place outside the source code, so the private key is never uploaded.');
 const {privateKey}=generateKeyPairSync('ed25519');
 writeFileSync(file,privateKey.export({type:'pkcs8',format:'pem'}),{mode:0o600,flag:'wx'});
 console.log(`Public key: ${bare(privateKey)}`);
}else if(what==='sign'&&file&&setup&&/^\d+\.\d+\.\d+$/.test(version??'')){
 const key=createPrivateKey(readFileSync(file)),body=readFileSync(setup);
 // The layout of the data this version writes, read from the source it was built from.
 const layout=Math.max(...[...readFileSync(join(here,'src-tauri/src/assistant/store.rs'),'utf8').matchAll(/PRAGMA user_version=(\d+);/g)].map(m=>Number(m[1])));
 if(!(layout>0))throw Error('The data layout was not found in the source.');
 const head=Buffer.from(JSON.stringify({dakzo:'update',version,layout,size:body.length,sha256:createHash('sha256').update(body).digest('hex'),notes:notes.join(' ')}));
 const out=join(dirname(resolve(setup)),`DAKZO-${version}.dakzo-update`);
 writeFileSync(out,Buffer.concat([head,Buffer.from(`\n${sign(null,head,key).toString('base64')}\n`),body]),{flag:'wx'});
 console.log(`${out}\nSigned with public key: ${bare(key)}`);
}else{console.error('Use: sign.mjs key <file>   or   sign.mjs sign <key-file> <setup.exe> <version> [text]');process.exit(2)}
