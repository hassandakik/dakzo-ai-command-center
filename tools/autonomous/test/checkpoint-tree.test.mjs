import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { AutonomousRunner } from '../src/runner.mjs';

const git = (cwd, ...args) => execFileSync('git', args, {cwd, encoding:'utf8'}).trim();
const task = {id:'candidate', title:'Candidate', description:'Synthetic fixture', dependencies:[], verification:[{kind:'node-test',files:['smoke.test.mjs']}]};
async function fixture(t) {
  const root = await fs.mkdtemp(path.join(os.tmpdir(),'dakzo-tree-runner-'));
  t.after(()=>fs.rm(root,{recursive:true,force:true}));
  git(root,'init','-q','-b','development/test');
  git(root,'config','user.name','Synthetic fixture'); git(root,'config','user.email','fixture@example.invalid');
  await fs.writeFile(path.join(root,'seed'),'base\n');
  await fs.writeFile(path.join(root,'smoke.test.mjs'),"import test from 'node:test';\nimport assert from 'node:assert/strict';\ntest('smoke',()=>assert.equal(2+2,4));\n");
  git(root,'add','.'); git(root,'commit','-qm','base');
  const base=git(root,'rev-parse','HEAD');
  const worker={plan:async()=>({tasks:[structuredClone(task)]}),execute:async(_task,context)=>{
    await fs.writeFile(path.join(context.workspaceRoot,'seed'),'candidate\n');
    return {code:0,stdout:'',stderr:'',usage:{totalTokens:0}};
  }};
  return {root,base,worker};
}
async function run(t, mutate) {
  const {root,base,worker}=await fixture(t);
  class FixtureRunner extends AutonomousRunner {
    async verify(task) {
      const evidence=await super.verify(task);
      if(mutate) await mutate(task.workspaceRoot);
      return evidence;
    }
  }
  const runner=new FixtureRunner({root,worker,limits:{maxRetries:0,runTimeoutMs:30000}});
  await runner.acquire();
  try { await runner.initialize('fixture'); await runner.execute(); }
  finally { await runner.release(); }
  return {root,base,state:runner.state};
}
test('actual runner commits the unchanged verified candidate',async(t)=>{
  const {root,base,state}=await run(t);
  assert.equal(state.tasks[0].status,'completed',state.tasks[0].lastError);
  assert.notEqual(git(root,'rev-parse','HEAD'),base);
  assert.equal(state.tasks[0].checkpoint.tree,git(root,'rev-parse','HEAD^{tree}'));
});
for(const name of ['seed','AGENTS.md']) {
  test(`actual runner rejects persistent post-verification change to ${name}`,async(t)=>{
    const {root,base,state}=await run(t,async(workspace)=>{await fs.writeFile(path.join(workspace,name),'late\n');});
    assert.equal(state.tasks[0].status,'blocked',state.tasks[0].lastError);
    assert.match(state.tasks[0].lastError,/tree.*changed/i);
    assert.equal(git(root,'rev-parse','HEAD'),base);
  });
}
for(const mode of ['matching','wrong','missing','conflicting trailer','repeated trailer','empty trailer','case alias','missing verification digest','malformed verification digest']) {
  test(`interrupted checkpoint recovery with ${mode} verified tree`,async(t)=>{
    const {root,base,worker}=await fixture(t);
    const runner=new AutonomousRunner({root,worker,limits:{maxRetries:0,runTimeoutMs:30000}});
    await runner.acquire();
    try {
      await runner.initialize('fixture');
      const saved=runner.state.tasks[0];
      saved.status='checkpointing'; saved.attempts=1; saved.beforeHead=base; saved.checkpointBase=base;
      saved.verificationDigest='a'.repeat(64);
      if(mode==='missing verification digest') delete saved.verificationDigest;
      if(mode==='malformed verification digest') saved.verificationDigest='not-a-digest';
      await fs.writeFile(path.join(root,'seed'),'candidate\n'); git(root,'add','seed');
      if(mode!=='wrong' && mode!=='missing') saved.verifiedTree=git(root,'write-tree');
      if(mode==='wrong') saved.verifiedTree=git(root,'rev-parse','HEAD^{tree}');
      await runner.persist();
      const extra = {
        'conflicting trailer': 'DAKZO-Task: other\n',
        'repeated trailer': 'DAKZO-Task: candidate\n',
        'empty trailer': 'DAKZO-Task:\n',
        'case alias': 'dakzo-task: other\n',
      }[mode] ?? '';
      const verification = mode==='missing verification digest' ? '' : `\nDAKZO-Verification: ${saved.verificationDigest}`;
      git(root,'commit','-qm','autonomous(candidate): Candidate','-m',`${extra}DAKZO-Run: ${runner.state.runId}\nDAKZO-Task: candidate\nDAKZO-Base: ${base}${verification}`);
    } finally {await runner.release(); clearTimeout(runner.deadlineTimer);}
    const resumed=new AutonomousRunner({root,worker});
    await resumed.acquire();
    try {
      if(mode==='matching') {
        await resumed.recover(); assert.equal(resumed.state.tasks[0].status,'completed');
      } else {
        await assert.rejects(resumed.recover(),/checkpoint.*tree|checkpoint metadata/i);
        assert.notEqual(resumed.state.tasks[0].status,'completed');
      }
    } finally {await resumed.release(); clearTimeout(resumed.deadlineTimer);}
  });
}

for (const drift of ['branch', 'head']) {
  test(`runner refuses ${drift} drift between planning and dispatch`, async(t)=>{
    const {root,base,worker}=await fixture(t);
    let calls=0;
    const execute=worker.execute;
    worker.execute=async(...args)=>{calls++; return execute(...args);};
    const runner=new AutonomousRunner({root,worker,limits:{maxRetries:0,runTimeoutMs:30000}});
    await runner.acquire();
    try {
      await runner.initialize('fixture');
      if(drift==='branch') git(root,'checkout','-b','main',base);
      else git(root,'commit','--allow-empty','-qm','concurrent owner change');
      const head=git(root,'rev-parse','HEAD');
      await runner.execute();
      assert.equal(calls,0,'worker must not launch from an unverified target');
      assert.equal(runner.state.tasks[0].status,'blocked');
      assert.match(runner.state.tasks[0].lastError,/branch|HEAD/i);
      assert.equal(git(root,'rev-parse','HEAD'),head);
      assert.equal(runner.state.budget.workerCallsUsed,1,'only planning used a call');
    } finally {await runner.release(); clearTimeout(runner.deadlineTimer);}
  });
}

test('runner refuses branch drift after verification and does not dispatch retry onto it', async(t)=>{
  const {root,base,worker}=await fixture(t);
  let calls=0;
  const execute=worker.execute;
  worker.execute=async(...args)=>{calls++; return execute(...args);};
  class FixtureRunner extends AutonomousRunner {
    async verify(task) {
      const evidence=await super.verify(task);
      git(root,'checkout','-b','release/locked',base);
      return evidence;
    }
  }
  const runner=new FixtureRunner({root,worker,limits:{maxRetries:1,runTimeoutMs:30000}});
  await runner.acquire();
  try {
    await runner.initialize('fixture'); await runner.execute();
    assert.equal(calls,1);
    assert.equal(runner.state.tasks[0].status,'blocked');
    assert.match(runner.state.tasks[0].lastError,/branch/i);
    assert.equal(git(root,'rev-parse','HEAD'),base);
    assert.equal(git(root,'rev-parse','development/test'),base);
  } finally {await runner.release(); clearTimeout(runner.deadlineTimer);}
});
