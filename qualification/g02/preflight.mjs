// Explicitly non-authorizing: input files cannot establish protected authority.
import { readBounded } from './inspect.mjs';
import { parseStrict, checkDecision, checkWitness } from './authority.mjs';

try {
  const [mode, ...paths] = process.argv.slice(2);
  const read = path => readBounded(path, 1024 * 1024);
  let result;
  if (mode === 'decision' && paths.length === 2) {
    result = checkDecision(read(paths[0]), parseStrict(read(paths[1])));
  } else if (mode === 'witness' && paths.length === 3) {
    result = checkWitness(read(paths[0]), read(paths[1]), parseStrict(read(paths[2])));
  } else throw Error('invalid arguments');
  process.stdout.write(JSON.stringify({ purpose: 'OFFLINE_REVIEW_ONLY', ...result }) + '\n');
} catch {
  // OpenSSL/parser/file errors can include input or local paths; never echo them.
  process.stderr.write('Offline preflight refused; no authority or execution granted.\n');
  process.exitCode = 1;
}
