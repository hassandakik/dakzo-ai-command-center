import fs from 'node:fs/promises';
import path from 'node:path';
import { AutonomousRunner } from './runner.mjs';
import { CodexWorker } from './worker.mjs';
import { atomicJson, now, readJson } from './util.mjs';

function usage() {
  return `DAKZO autonomous engineering runner\n\nUsage:\n  node tools/autonomous/bin/dakzo-autonomous.mjs start --objective "..." [options]\n  node tools/autonomous/bin/dakzo-autonomous.mjs resume [options]\n  node tools/autonomous/bin/dakzo-autonomous.mjs status\n  node tools/autonomous/bin/dakzo-autonomous.mjs stop\n  node tools/autonomous/bin/dakzo-autonomous.mjs clear-stop\n\nOptions: --root PATH --state-dir PATH --codex PATH --model NAME --max-tasks N --max-retries N --max-worker-calls N --max-total-tokens N --max-output-bytes N --task-timeout-ms N --run-timeout-ms N`;
}

function parse(argv) {
  const result = { command: argv[0] || 'help' };
  for (let i = 1; i < argv.length; i++) {
    if (!argv[i].startsWith('--')) throw new Error(`unexpected argument: ${argv[i]}`);
    const key = argv[i].slice(2).replace(/-([a-z])/g, (_, c) => c.toUpperCase());
    if (i + 1 >= argv.length) throw new Error(`missing value for ${argv[i]}`);
    result[key] = argv[++i];
  }
  return result;
}

export async function main(argv) {
  const args = parse(argv);
  const root = path.resolve(args.root || process.cwd());
  const runDir = path.resolve(args.stateDir || path.join(root, '.autonomous'));
  if (args.command === 'help' || args.command === '--help') { console.log(usage()); return; }
  if (args.command === 'status') { console.log(JSON.stringify(await readJson(path.join(runDir, 'state.json'), { status: 'never-started' }), null, 2)); return; }
  if (args.command === 'stop') {
    await fs.mkdir(runDir, { recursive: true });
    await fs.writeFile(path.join(runDir, 'EMERGENCY_STOP'), `${new Date().toISOString()} requested by PID ${process.pid}\n`, { flag: 'wx' }).catch((e) => { if (e.code !== 'EEXIST') throw e; });
    console.log('Emergency stop latched.'); return;
  }
  if (args.command === 'clear-stop') {
    // Clearing an active runner's latch can hide a cancellation between polls.
    // Use the same cooperative lock transitions as start/resume.
    const guard = new AutonomousRunner({ root, runDir, worker: {} });
    await guard.acquire();
    try {
      let latched = true;
      try { await fs.lstat(guard.stopFile); }
      catch (error) { if (error.code === 'ENOENT') latched = false; else throw error; }
      if (latched) {
        const saved = await readJson(guard.stateFile, null);
        // A dead runner may never have observed the latch. Preserve its stop
        // before deleting the file, including any outstanding checkpoint intent.
        if (saved !== null) {
          if (saved.schema !== 1 || !Array.isArray(saved.tasks)) throw new Error('invalid saved run schema; refusing to clear stop');
          if (['planning', 'running', 'stopped'].includes(saved.status)) {
            saved.stopReason ||= 'emergency stop latched before explicit clear-stop';
            saved.updatedAt = now();
            await guard.assertLockOwnership();
            await atomicJson(guard.stateFile, saved);
          }
        }
        await fs.rm(guard.stopFile, { force: true });
      }
    }
    finally { await guard.release(); }
    console.log('Emergency stop cleared explicitly for a new run; saved cancellation is retained.'); return;
  }
  if (!['start', 'resume'].includes(args.command)) throw new Error(`unknown command: ${args.command}\n${usage()}`);
  if (process.env.DAKZO_AUTONOMOUS_ACTIVE) throw new Error(`recursive autonomous runner launch refused inside run ${process.env.DAKZO_AUTONOMOUS_ACTIVE}`);
  if (args.command === 'start' && !args.objective) throw new Error('--objective is required');
  const limits = {
    maxTasks: Number(args.maxTasks ?? 12), maxRetries: Number(args.maxRetries ?? 2),
    maxWorkerCalls: Number(args.maxWorkerCalls ?? 40), maxTotalTokens: Number(args.maxTotalTokens ?? 500_000),
    maxOutputBytes: Number(args.maxOutputBytes ?? 2_000_000), taskTimeoutMs: Number(args.taskTimeoutMs ?? 1_200_000),
    runTimeoutMs: Number(args.runTimeoutMs ?? 14_400_000)
  };
  for (const [key, value] of Object.entries(limits)) {
    const minimum = key === 'maxRetries' ? 0 : 1;
    if (!Number.isInteger(value) || value < minimum) throw new Error(`invalid ${key}`);
  }
  const worker = new CodexWorker({ root, command: args.codex, model: args.model, timeoutMs: limits.taskTimeoutMs, maxOutputBytes: limits.maxOutputBytes });
  const runner = new AutonomousRunner({
    root, runDir, worker, limits,
    onProgress: (progress) => console.error(`[dakzo] task=${progress.currentTask || '-'} elapsed=${Math.ceil(progress.elapsedMs / 1000)}s attempts=${progress.attempts} worker=${progress.workerStatus}`)
  });
  await runner.acquire();
  let stopWrite = Promise.resolve();
  const listeners = ['SIGINT', 'SIGTERM'].map((name) => {
    const fn = () => {
      runner.requestStop(`emergency stop requested by ${name}`);
      stopWrite = stopWrite.then(() => fs.writeFile(runner.stopFile, `${new Date().toISOString()} ${name}\n`, { flag: 'wx' })).catch((error) => {
        if (error.code !== 'EEXIST') console.error(`Could not persist emergency stop latch: ${error.message}`);
      });
    };
    process.once(name, fn); return [name, fn];
  });
  try {
    if (args.command === 'start') await runner.initialize(args.objective); else await runner.recover();
    const state = await runner.execute();
    console.log(`Run ${state.status}. Report: ${runner.reportFile}`);
    if (state.status !== 'completed') process.exitCode = 2;
  } finally {
    for (const [name, fn] of listeners) process.removeListener(name, fn);
    await stopWrite;
    await runner.release();
  }
}
