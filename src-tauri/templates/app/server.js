// Serves the page and passes its requests on. The data is kept in one file.
import {readFileSync, renameSync, writeFileSync} from 'node:fs';
import {createServer} from 'node:http';
import {act, shown} from './answers.js';

const port = Number(process.env.PORT || 3000), host = process.env.HOST || '127.0.0.1', file = process.env.DATA_FILE || 'data.json';
const page = readFileSync(new URL('./page.html', import.meta.url));
let data = {};
try { data = JSON.parse(readFileSync(file, 'utf8')); } catch (e) { if (e.code !== 'ENOENT') throw new Error(`${file} cannot be read. Nothing was changed.`, {cause: e}); }
// Written beside and then swapped, so a crash never leaves half a file.
const keep = next => { writeFileSync(`${file}.new`, JSON.stringify(next, null, 1)); renameSync(`${file}.new`, file); data = next; };
const send = (response, status, body) => { response.writeHead(status, {'content-type': 'application/json', 'x-content-type-options': 'nosniff'}); response.end(JSON.stringify(body)); };

createServer(async (request, response) => {
  try {
    const path = new URL(request.url, 'http://localhost').pathname, way = `${request.method} ${path}`;
    if (way === 'GET /health') return send(response, 200, {ok: true});
    if (way === 'GET /actions') return send(response, 200, shown());
    if (way === 'GET /') { response.writeHead(200, {'content-type': 'text/html; charset=utf-8', 'content-security-policy': "default-src 'self' 'unsafe-inline'; frame-ancestors 'none'"}); return response.end(page); }
    if (way !== 'POST /act') return send(response, 404, {error: 'not found'});
    // Only this page can send JSON; a form on another website cannot.
    if (!request.headers['content-type']?.startsWith('application/json')) return send(response, 415, {error: 'JSON is needed'});
    let text = '';
    for await (const part of request) { text += part; if (text.length > 100_000) return send(response, 413, {error: 'too long'}); }
    const {action, input} = JSON.parse(text);
    if (!shown().actions.some(a => a.title === action)) return send(response, 404, {error: 'no such action'});
    const next = structuredClone(data), end = act(action, input ?? {}, next);
    if (end.ok) keep(next);
    send(response, end.status, end.body);
  } catch (e) {
    console.error(e);
    send(response, e instanceof SyntaxError ? 400 : 500, {error: 'This did not work. The terminal shows why.'});
  }
}).listen(port, host, () => console.log(`Open http://localhost:${port}`));
