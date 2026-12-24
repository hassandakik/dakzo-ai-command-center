// Who may use the application: names, passwords and signed-in browsers.
// Passwords are never stored, only what scrypt makes of them. The people are
// kept in one file beside the data; signed-in browsers only in memory.
import {randomBytes, scryptSync, timingSafeEqual} from 'node:crypto';
import {readFileSync, renameSync, writeFileSync} from 'node:fs';

const HOURS = 12, TRIES = 5, WAIT = 60_000;
const hash = (password, salt) => scryptSync(password, salt, 32).toString('hex');
const clean = name => String(name ?? '').trim();

export function door(file, open) {
  let people = {};
  try { people = JSON.parse(readFileSync(file, 'utf8')); } catch (e) { if (e.code !== 'ENOENT') throw new Error(`${file} cannot be read. Nothing was changed.`, {cause: e}); }
  const signed = new Map(), failed = new Map();
  // The first person is added on the page. From a network this needs the code
  // that only the terminal shows, so that no stranger can be first.
  const code = open || Object.keys(people).length ? '' : randomBytes(6).toString('hex');
  if (code) console.log(`Code for the first person: ${code}`);
  const enter = name => { const key = randomBytes(32).toString('hex'); signed.set(key, {name, until: Date.now() + HOURS * 3_600_000}); return {key, name}; };
  const add = (name, password) => {
    if (!/^[^\p{C}]{2,40}$/u.test(name)) return {error: 'A name has 2 to 40 letters.'};
    if (String(password ?? '').length < 8) return {error: 'A password has at least 8 characters.'};
    if (Object.keys(people).some(p => p.toLowerCase() === name.toLowerCase())) return {error: 'This name is taken.'};
    const salt = randomBytes(16).toString('hex');
    people = {...people, [name]: {salt, hash: hash(String(password), salt)}};
    writeFileSync(`${file}.new`, JSON.stringify(people, null, 1), {mode: 0o600}); renameSync(`${file}.new`, file);
    return {name};
  };
  return {
    first: () => !Object.keys(people).length,
    needsCode: () => Boolean(code) && !Object.keys(people).length,
    who(key) { const s = signed.get(key); if (s && s.until > Date.now()) return s.name; signed.delete(key); return ''; },
    start(name, password, given) {
      if (Object.keys(people).length) return {error: 'There is a first person already. Sign in.'};
      if (code && given !== code) return {error: 'The code from the terminal is needed.'};
      const made = add(clean(name), password);
      return made.error ? made : enter(made.name);
    },
    add: (name, password) => add(clean(name), password),
    in(name, password) {
      name = clean(name).toLowerCase();
      const f = failed.get(name) ?? {n: 0, at: 0};
      if (f.n >= TRIES && Date.now() - f.at < WAIT) return {error: 'Too many tries. Wait one minute.'};
      const found = Object.keys(people).find(p => p.toLowerCase() === name), p = people[found] ?? {salt: '00', hash: '00'.repeat(32)};
      // Unknown names take as long as known ones and get the same answer.
      const same = timingSafeEqual(Buffer.from(hash(String(password ?? ''), p.salt), 'hex'), Buffer.from(p.hash, 'hex'));
      if (!found || !same) { if (failed.size > 1000) failed.clear(); failed.set(name, {n: f.n >= TRIES ? 1 : f.n + 1, at: Date.now()}); return {error: 'Name or password is wrong.'}; }
      failed.delete(name);
      return enter(found);
    },
    out: key => signed.delete(key),
  };
}
