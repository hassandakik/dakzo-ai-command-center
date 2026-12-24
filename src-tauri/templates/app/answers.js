// Runs the actions of app.js. It knows nothing about the network, so tests
// can call it directly. Nothing in here has to change for a new action.
import {actions, name} from './app.js';
import {pages} from './options.js';
import {refuse} from './replies.js';

const titles = () => Object.keys(actions);
// What the page needs to build its forms.
export const shown = () => {
  const list = titles().map(title => ({title, fields: actions[title].fields ?? [], page: actions[title].page ?? pages[0] ?? '', opens: Boolean(actions[title].opens), role: actions[title].role ?? ''}));
  // A page an action names is there, even if options.js does not list it.
  return {name, pages: [...new Set([...pages, ...list.map(a => a.page)])].filter(Boolean), actions: list};
};
// Runs one action like the page does. What a refused action changed is dropped.
// `who` is the name of the person who is signed in.
export function act(title, input = {}, data = {}, who = '') {
  if (!Object.hasOwn(actions, title)) throw new Error(`There is no action "${title}". There are: ${titles().join(', ') || 'none yet'}`);
  const fields = {};
  for (const f of actions[title].fields ?? []) {
    const [key, kind] = f.split(':'), text = String(input[key] ?? '').trim();
    if (kind === 'number' && (!text || !Number.isFinite(Number(text)))) return refuse(`${key} has to be a number.`);
    if (kind === 'picture' && text && !/^\/pictures\/[\w.-]+$/.test(text)) return refuse(`${key} has to be a PNG, JPEG, GIF or WebP picture of at most 2 MB.`);
    fields[key] = kind === 'number' ? Number(text) : text;
  }
  const next = structuredClone(data), end = actions[title].run(fields, next, who);
  if (typeof end?.ok !== 'boolean') throw new Error(`The action "${title}" has to end with done(...) or refuse(...).`);
  if (end.ok) { for (const k of Object.keys(data)) delete data[k]; Object.assign(data, next); }
  return end;
}
