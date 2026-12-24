// Who may use the application: names, passwords and signed-in browsers.
// Passwords are never stored, only what scrypt makes of them. The people are
// kept in one file beside the data; signed-in browsers only in memory.
// Managers look after the others. A forgotten password is replaced with a code
// that a manager, or `--reset NAME` in the terminal, gives out once.
import {randomBytes, scryptSync, timingSafeEqual} from 'node:crypto';
import {readFileSync, renameSync, writeFileSync} from 'node:fs';

const HOURS = 12, TRIES = 5, WAIT = 60_000, CODE_HOURS = 24;
const hash = (password, salt) => scryptSync(password, salt, 32).toString('hex');
const clean = name => String(name ?? '').trim();

export function door(file, open) {
  let people = {};
  try { people = JSON.parse(readFileSync(file, 'utf8')); } catch (e) { if (e.code !== 'ENOENT') throw new Error(`${file} cannot be read. Nothing was changed.`, {cause: e}); }
  // In a file from before there were roles, the first person is the manager.
  if (!Object.values(people).some(p => p.role === 'manager')) for (const p of Object.values(people).slice(0, 1)) p.role = 'manager';
  const signed = new Map(), failed = new Map();
  const save = next => { writeFileSync(`${file}.new`, JSON.stringify(next, null, 1), {mode: 0o600}); renameSync(`${file}.new`, file); people = next; };
  const find = name => Object.keys(people).find(p => p.toLowerCase() === clean(name).toLowerCase());
  const manager = name => people[name]?.role === 'manager';
  const leave = name => { for (const [key, s] of signed) if (s.name === name) signed.delete(key); };
  const short = password => String(password ?? '').length < 8 ? {error: 'A password has at least 8 characters.'} : null;
  const secret = password => { const salt = randomBytes(16).toString('hex'); return {salt, hash: hash(String(password), salt)}; };
  // Unknown names take as long as known ones and get the same answer.
  const same = (text, kept) => timingSafeEqual(Buffer.from(hash(String(text ?? ''), kept?.salt ?? '00'), 'hex'), Buffer.from(kept?.hash ?? '00'.repeat(32), 'hex'));
  const tries = name => { const f = failed.get(name) ?? {n: 0, at: 0}; return f.n >= TRIES && Date.now() - f.at < WAIT ? {error: 'Too many tries. Wait one minute.'} : null; };
  const wrong = (name, error) => { const f = failed.get(name) ?? {n: 0}; if (failed.size > 1000) failed.clear(); failed.set(name, {n: f.n >= TRIES ? 1 : f.n + 1, at: Date.now()}); return {error}; };
  // The first person is added on the page. From a network this needs the code
  // that only the terminal shows, so that no stranger can be first.
  const code = open || Object.keys(people).length ? '' : randomBytes(6).toString('hex');
  if (code) console.log(`Code for the first person: ${code}`);
  const enter = name => { const key = randomBytes(32).toString('hex'); signed.set(key, {name, until: Date.now() + HOURS * 3_600_000}); return {key, name}; };
  const add = (name, password, role) => {
    if (!/^[^\p{C}]{2,40}$/u.test(name)) return {error: 'A name has 2 to 40 letters.'};
    if (short(password)) return short(password);
    if (find(name)) return {error: 'This name is taken.'};
    save({...people, [name]: {role: role === 'manager' ? 'manager' : 'member', ...secret(password)}});
    return {name};
  };
  const reset = name => {
    const found = find(name);
    if (!found) return {error: 'There is nobody with this name.'};
    const code = randomBytes(8).toString('hex');
    save({...people, [found]: {...people[found], reset: {...secret(code), until: Date.now() + CODE_HOURS * 3_600_000}}});
    return {name: found, code};
  };
  return {
    manager, reset,
    people: () => Object.entries(people).map(([name, p]) => ({name, role: p.role})),
    // Only for managers; the server asks that before.
    change(name, role) {
      const found = find(name);
      if (!found) return {error: 'There is nobody with this name.'};
      if (manager(found) && role !== 'manager' && Object.values(people).filter(p => p.role === 'manager').length === 1) return {error: 'One manager has to stay. Make somebody else a manager first.'};
      if (role === 'removed') { const {[found]: _, ...rest} = people; save(rest); leave(found); }
      else if (['manager', 'member'].includes(role)) save({...people, [found]: {...people[found], role}});
      else return {error: 'There is no such role.'};
      return {name: found};
    },
    // The new password, with the code that was given out or with the old one.
    renew(name, {code, old, password}) {
      const found = find(name), own = clean(name).toLowerCase();
      if (tries(own)) return tries(own);
      if (short(password)) return short(password);
      const kept = people[found]?.reset, good = old === undefined ? same(code, kept) && kept.until > Date.now() : same(old, people[found]);
      if (!found || !good) return wrong(own, old === undefined ? 'This name and code do not go together, or the code is too old.' : 'The old password is wrong.');
      const {reset: _, ...rest} = people[found];
      save({...people, [found]: {...rest, ...secret(password)}});
      leave(found); failed.delete(own);
      return enter(found);
    },
    first: () => !Object.keys(people).length,
    needsCode: () => Boolean(code) && !Object.keys(people).length,
    who(key) { const s = signed.get(key); if (s && s.until > Date.now()) return s.name; signed.delete(key); return ''; },
    start(name, password, given) {
      if (Object.keys(people).length) return {error: 'There is a first person already. Sign in.'};
      if (code && given !== code) return {error: 'The code from the terminal is needed.'};
      const made = add(clean(name), password, 'manager');
      return made.error ? made : enter(made.name);
    },
    add: (name, password, role) => add(clean(name), password, role),
    in(name, password) {
      const found = find(name), own = clean(name).toLowerCase();
      if (tries(own)) return tries(own);
      if (!same(password, people[found]) || !found) return wrong(own, 'Name or password is wrong.');
      failed.delete(own);
      return enter(found);
    },
    out: key => signed.delete(key),
  };
}
