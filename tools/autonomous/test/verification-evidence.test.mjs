import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import crypto from 'node:crypto';
import { runVerification } from '../src/verification.mjs';

const hash = (value) => crypto.createHash('sha256').update(JSON.stringify(value)).digest('hex');
function fixture(t) {
  const cwd = fs.mkdtempSync(path.join(os.tmpdir(), 'dakzo-verification-evidence-'));
  t.after(() => fs.rmSync(cwd, { recursive: true, force: true }));
  const write = (file, name) => fs.writeFileSync(path.join(cwd, file), `import test from 'node:test';\ntest(${JSON.stringify(name)}, () => {});\n`);
  const run = (file) => runVerification([{kind: 'node-test', files: [file]}], {cwd, timeoutMs: 10000});
  return { write, run };
}

test('checkpoint verification digest distinguishes selected tests with identical pass counts', async t => {
  const { write, run } = fixture(t);
  write('first.mjs', 'first assertion');
  write('second.mjs', 'second assertion');
  const first = await run('first.mjs');
  const second = await run('second.mjs');
  assert.deepEqual(first.results, second.results);
  assert.notEqual(first.digest, second.digest);
  assert.notEqual(first.digest, hash(first.results));
});

test('checkpoint verification digest distinguishes changed evidence for the same selection', async t => {
  const { write, run } = fixture(t);
  write('selected.mjs', 'original assertion');
  const first = await run('selected.mjs');
  write('selected.mjs', 'replacement assertion');
  const second = await run('selected.mjs');
  assert.deepEqual(first.results, second.results);
  assert.notEqual(first.digest, second.digest);
  assert.match(second.digest, /^[a-f0-9]{64}$/);
});
