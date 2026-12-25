// Installs, opens and removes DAKZO on a disposable Windows machine. Refuses to run anywhere else.
import assert from 'node:assert/strict';
import {execFileSync,spawn} from 'node:child_process';
import {existsSync,readdirSync} from 'node:fs';
import {join,resolve} from 'node:path';
assert.ok(process.platform==='win32'&&process.env.GITHUB_ACTIONS==='true','Only for the disposable GitHub machine');
const folder=resolve(process.argv[2]),setup=join(folder,readdirSync(folder).find(f=>f.endsWith('-setup.exe'))),target=join(process.env.LOCALAPPDATA,'DAKZO Autonomous');
const pause=ms=>new Promise(r=>setTimeout(r,ms));
assert.equal(existsSync(target),false,'DAKZO is already installed here');
execFileSync(setup,['/S'],{timeout:120_000});
console.log('installed',readdirSync(target).join(', '));
for(const f of ['dakzo-foundation.exe','uninstall.exe'])assert.ok(existsSync(join(target,f)),`${f} was not installed`);
const app=spawn(join(target,'dakzo-foundation.exe'),[],{stdio:'ignore'}),data=join(process.env.LOCALAPPDATA,'com.dakzo.autonomous'),from=Date.now();
// The first start on a new machine can be slow: Windows checks the new program first.
while(Date.now()-from<60_000&&app.exitCode===null&&!existsSync(join(data,'assistant','assistant.sqlite')))await pause(250);
console.log(`data after ${Date.now()-from} ms`);await pause(5000);
assert.equal(app.exitCode,null,'The installed app closed by itself');
assert.ok(existsSync(join(data,'assistant','assistant.sqlite')),'The installed app did not create its data');
// A second start must hand over to the running window and end.
const second=spawn(join(target,'dakzo-foundation.exe'),[],{stdio:'ignore'});for(let i=0;i<80&&second.exitCode===null;i++)await pause(250);
assert.notEqual(second.exitCode,null,'A second copy kept running');assert.equal(app.exitCode,null);
console.log('opened once; a second start handed over to it');
execFileSync('taskkill',['/PID',String(app.pid),'/T','/F'],{stdio:'ignore'});await pause(1500);
execFileSync(join(target,'uninstall.exe'),['/S'],{timeout:120_000});
for(let i=0;i<60&&existsSync(join(target,'dakzo-foundation.exe'));i++)await pause(500);
assert.equal(existsSync(join(target,'dakzo-foundation.exe')),false,'The program was not removed');
assert.ok(existsSync(join(data,'assistant','assistant.sqlite')),'Removing the program deleted the data');
console.log('removed; data kept');
