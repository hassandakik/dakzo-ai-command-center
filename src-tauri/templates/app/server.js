// Serves the page and passes its requests on. The data is kept in one file.
import {readFileSync, renameSync, writeFileSync} from 'node:fs';
import {createServer} from 'node:http';
import {dirname, join} from 'node:path';
import {act, shown} from './answers.js';
import {signIn} from './options.js';
import {kept, taken} from './pictures.js';

const port = Number(process.env.PORT || 3000), host = process.env.HOST || '127.0.0.1', file = process.env.DATA_FILE || 'data.json';
const page = readFileSync(new URL('./page.html', import.meta.url));
const folder = join(dirname(file), 'pictures');
// `localhost` alone may add the first person without the code of the terminal.
const door = signIn ? (await import('./sign-in.js')).door(join(dirname(file), 'people.json'), ['127.0.0.1', 'localhost', '::1'].includes(host)) : null;
let data = {};
try { data = JSON.parse(readFileSync(file, 'utf8')); } catch (e) { if (e.code !== 'ENOENT') throw new Error(`${file} cannot be read. Nothing was changed.`, {cause: e}); }
// Written beside and then swapped, so a crash never leaves half a file.
const keep = next => { writeFileSync(`${file}.new`, JSON.stringify(next, null, 1)); renameSync(`${file}.new`, file); data = next; };
const send = (response, status, body, more = {}) => { response.writeHead(status, {...more, 'content-type': 'application/json', 'x-content-type-options': 'nosniff'}); response.end(JSON.stringify(body)); };

createServer(async (request, response) => {
  try {
    const path = new URL(request.url, 'http://localhost').pathname, way = `${request.method} ${path}`;
    if (way === 'GET /health') return send(response, 200, {ok: true});
    if (way === 'GET /') { response.writeHead(200, {'content-type': 'text/html; charset=utf-8', 'content-security-policy': "default-src 'self' 'unsafe-inline'; frame-ancestors 'none'"}); return response.end(page); }
    const key = /(?:^|; )key=([0-9a-f]{64})/.exec(request.headers.cookie ?? '')?.[1] ?? '', who = door ? door.who(key) : '';
    if (way === 'GET /actions') return door && !who ? send(response, 401, {name: shown().name, first: door.first(), code: door.needsCode()}) : send(response, 200, {...shown(), who, signIn});
    if (request.method === 'GET' && path.startsWith('/pictures/')) {
      const found = door && !who ? null : kept(folder, path);
      if (!found) return send(response, 404, {error: 'not found'});
      response.writeHead(200, {'content-type': found[1], 'x-content-type-options': 'nosniff', 'cache-control': 'private, max-age=86400'}); return response.end(found[0]);
    }
    const doors = door ? ['POST /start', 'POST /in', 'POST /out', 'POST /people'] : [];
    if (way !== 'POST /act' && !doors.includes(way)) return send(response, 404, {error: 'not found'});
    // Only this page can send JSON; a form on another website cannot.
    if (!request.headers['content-type']?.startsWith('application/json')) return send(response, 415, {error: 'JSON is needed'});
    let text = '';
    for await (const part of request) { text += part; if (text.length > (who || !door ? 6_000_000 : 10_000)) return send(response, 413, {error: 'too long'}); }
    const sent = JSON.parse(text), {action, input} = sent;
    if (doors.includes(way)) {
      const cookie = (value, age) => ({'set-cookie': `key=${value}; HttpOnly; SameSite=Strict; Path=/; Max-Age=${age}${request.headers['x-forwarded-proto'] === 'https' ? '; Secure' : ''}`});
      if (path === '/out') { door.out(key); return send(response, 200, {}, cookie('', 0)); }
      if (path === '/people') { if (!who) return send(response, 401, {error: 'Sign in first.'}); const made = door.add(sent.name, sent.password); return send(response, made.error ? 409 : 200, made); }
      const end = path === '/start' ? door.start(sent.name, sent.password, sent.code) : door.in(sent.name, sent.password);
      return end.error ? send(response, 409, end) : send(response, 200, {name: end.name}, cookie(end.key, 43_200));
    }
    if (door && !who) return send(response, 401, {error: 'Sign in first.'});
    const found = shown().actions.find(a => a.title === action);
    if (!found) return send(response, 404, {error: 'no such action'});
    const [ready, store] = taken(input ?? {}, found.fields), next = structuredClone(data), end = act(action, ready, next, who);
    if (end.ok) { store(folder); keep(next); }
    send(response, end.status, end.body);
  } catch (e) {
    console.error(e);
    send(response, e instanceof SyntaxError ? 400 : 500, {error: 'This did not work. The terminal shows why.'});
  }
}).listen(port, host, () => console.log(`Open http://localhost:${port}`));
