import test from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

test('offline preflight CLI fails closed on malformed input without echoing private content', () => {
  const directory = mkdtempSync(join(tmpdir(), 'dakzo-authority-review-'));
  try {
    const path = join(directory, 'envelope.json'); writeFileSync(path, '{"private":"DO-NOT-PRINT"}');
    const cli = fileURLToPath(new URL('./preflight.mjs', import.meta.url));
    const result = spawnSync(process.execPath, [cli, 'decision', path, path], { encoding: 'utf8', timeout: 10000 });
    assert.ifError(result.error); assert.equal(result.status, 1); assert.equal(result.stdout, '');
    assert.equal(result.stderr, 'Offline preflight refused; no authority or execution granted.\n');
  } finally { rmSync(directory, { recursive: true }); }
});
