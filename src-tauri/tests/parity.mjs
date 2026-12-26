import http from 'node:http';
import { readFile } from 'node:fs/promises';

const [, , workerPath, rust, mirror] = process.argv;
const ID = 'a'.repeat(32), OLD = 'b'.repeat(32), TOKEN = '2-290000-1234567-abcdefGHIJ';
let log = [], stale = true;

/* Stand-in for the services. The host is the first path segment. */
const spotifyPage = (entity) => `<html><script id="__NEXT_DATA__" type="application/json">${JSON.stringify({ props: { pageProps: { state: { data: { entity } } } } })}</script></html>`;
const upstream = http.createServer(async (req, res) => {
  let body = '';
  for await (const c of req) body += c;
  const url = new URL(req.url, 'http://x');
  const [, host, ...rest] = url.pathname.split('/');
  const path = '/' + rest.join('/');
  const keep = ['authorization', 'accept', 'referer', 'origin', 'range', 'content-type', 'user-agent', 'x-youtube-client-name', 'x-youtube-client-version'];
  log.push({ method: req.method, host, path, query: [...url.searchParams], headers: Object.fromEntries(keep.filter((k) => req.headers[k] && !(k === 'accept' && req.headers[k] === '*/*')).map((k) => [k, req.headers[k]])), body: body && JSON.parse(body) });
  const send = (status, type, data, headers = {}) => (res.writeHead(status, { 'content-type': type, ...headers }), res.end(data));
  if (host === 'soundcloud.com' && path === '/') return send(200, 'text/html', '<script crossorigin src="https://a-v2.sndcdn.com/assets/1-a.js"></script><script src="https://a-v2.sndcdn.com/assets/2-b.js"></script><script src="https://a-v2.sndcdn.com/assets/1-a.js"></script>');
  if (path === '/assets/2-b.js') return send(200, 'text/javascript', 'nothing');
  if (path === '/assets/1-a.js') return send(200, 'text/javascript', `x({client_id:"${stale ? OLD : ID}"})`);
  if (host === 'api-v2.soundcloud.com' && url.searchParams.get('client_id') === OLD) return (stale = false), send(401, 'application/json', '{}');
  if (path === '/tracks/404/related') return send(404, 'application/json', '{"code":404}');
  if (path === '/me/followings/5') return send(422, 'application/json', '{}');
  if (path === '/short') return send(302, 'text/plain', '', { location: 'https://on.soundcloud.com/short2' });
  if (path === '/short2') return send(302, 'text/plain', '', { location: 'https://soundcloud.com/artist/track-name?utm=1' });
  if (path === '/evil') return send(302, 'text/plain', '', { location: 'https://evil.example/' });
  if (host === 'open.spotify.com') {
    if (path.includes('/track/')) return send(200, 'text/html', spotifyPage({ name: 'Zażółć "x"', artists: [{ name: 'A' }, { name: 'B' }], duration: 1234, visualIdentity: { image: [{ url: 's' }, { url: 'l' }] } }));
    if (path.includes('/album/')) return send(200, 'text/html', '<html></html>');
    return send(200, 'text/html', spotifyPage({ title: 'List', coverArt: { sources: [{ url: 'c' }] }, trackList: [{ title: 'T', subtitle: 'S', duration: 5, uri: 'spotify:track:abc' }] }));
  }
  if (path === '/a.mp3') return send(206, 'audio/mpeg', 'BYTES', { 'content-range': 'bytes 0-4/9', 'accept-ranges': 'bytes', 'content-length': '5' });
  if (path === '/page.html') return send(200, 'text/html', '<b>');
  if (path === '/a.jpg') return send(200, 'image/jpeg', 'JPEG');
  if (host === 'big.example.com') return send(200, 'application/json', '"' + 'x'.repeat(2_100_000) + '"', { 'content-length': '2100002' });
  if (host === 'notjson.example.com') return send(200, 'text/html', '<html>');
  send(200, 'application/json', JSON.stringify({ host, path, text: 'zażółć' }));
}).listen(+mirror, '127.0.0.1');
await new Promise((r) => upstream.on('listening', r));

const realFetch = globalThis.fetch;
const source = await readFile(workerPath, 'utf8');
const worker = (await import('data:text/javascript;base64,' + Buffer.from(source).toString('base64'))).default;
globalThis.fetch = (input, init = {}) => {
  const u = new URL(input);
  return realFetch(`http://127.0.0.1:${mirror}/${u.host}${u.pathname}${u.search}`, init);
};

const id22 = 'A'.repeat(22), enc = encodeURIComponent, tok = { 'x-sc-token': TOKEN };
const cases = [
  ['GET', 'sc/search/tracks?q=' + enc('zażółć & x') + '&limit=20&client_id=mine&oauth_token=t'],
  ['GET', 'sc/me', tok], ['GET', 'sc/me', { 'x-sc-token': 'short' }],
  ['GET', 'sc/media/soundcloud:tracks:1/uuid-1/stream/hls?track_authorization=a.b'],
  ['GET', 'sc/tracks/404/related'], ['GET', 'sc/secret'], ['GET', 'sc/users/1/unknown'], ['POST', 'sc/me'],
  ['POST', 'sc-like/12', tok], ['DELETE', 'sc-like/12', tok], ['GET', 'sc-like/12', tok], ['POST', 'sc-like/12'], ['POST', 'sc-like/x', tok], ['POST', 'sc-follow/5', tok],
  ['GET', 'sc-expand?url=' + enc('https://on.soundcloud.com/short')], ['GET', 'sc-expand?url=' + enc('https://on.soundcloud.com/evil')], ['GET', 'sc-expand?url=' + enc('http://soundcloud.com/a')], ['GET', 'sc-expand'],
  ['POST', 'yt/search', {}, { query: 'zażółć', hl: 'pl', gl: 'PL' }], ['POST', 'yt/browse?ctoken=a%2Bb%3D&continuation=c&type=next&evil=1', {}, { hl: 'bad!', gl: 'x', browseId: 'B' }],
  ['POST', 'yt/music/get_search_suggestions', {}, { input: 'a' }], ['POST', 'yt/player', {}, {}], ['GET', 'yt/search'], ['POST', 'yt/next', {}, 'text'],
  ['GET', `spotify?type=track&id=${id22}`], ['GET', `spotify?type=playlist&id=${id22}`], ['GET', `spotify?type=album&id=${id22}`], ['GET', 'spotify?type=user&id=1'],
  ['GET', 'lyrics?s=' + enc('Tytuł') + '&a=B&d=100&zz=1'],
  ['GET', 'img?u=' + enc('https://i1.sndcdn.com/a.jpg')], ['GET', 'img?u=' + enc('https://evil.example/a.jpg')], ['GET', 'img?u=' + enc('https://i1.sndcdn.com/a.mp3')],
  ['GET', 'media?u=' + enc('https://cf-media.sndcdn.com/a.mp3?Policy=x~y_&Signature=z'), { range: 'bytes=0-4' }], ['GET', 'media?u=' + enc('https://cf-media.sndcdn.com/page.html')], ['GET', 'media?u=' + enc('https://i.ytimg.com/a.jpg')],
  ['GET', 'addon?u=' + enc('https://addon.example.com/manifest.json?a=1')], ['GET', 'addon?u=' + enc('https://192.168.0.1/x')], ['GET', 'addon?u=' + enc('https://nas.local/x')], ['GET', 'addon?u=' + enc('https://big.example.com/')], ['GET', 'addon?u=' + enc('https://notjson.example.com/')],
  ['GET', 'nothing'], ['GET', 'sc/me', { 'sec-fetch-site': 'cross-site' }],
];
const COMPARE = ['content-type', 'cache-control', 'content-range', 'accept-ranges', 'content-length'];
const view = (status, headers, body) => {
  try { body = JSON.parse(body); } catch {}
  // The worker sets lyrics caching and Spotify's short cache differently; a local program needs neither.
  return { status, headers: Object.fromEntries(COMPARE.filter((k) => headers.get(k) && !(k === 'content-length' && !headers.get('content-range'))).map((k) => [k, headers.get(k)])), body };
};
const raw = (method, path, headers, body) => new Promise((resolve, reject) => {
  const r = http.request({ host: '127.0.0.1', port: +rust, method, path, headers: { ...headers, ...(body ? { 'content-length': Buffer.byteLength(body) } : {}) } }, async (res) => {
    let out = '';
    for await (const c of res.setEncoding('utf8')) out += c;
    resolve(view(res.statusCode, new Headers(res.headers), out));
  });
  r.on('error', reject);
  r.end(body);
});
let bad = 0;
const runs = {};
for (const side of ['rust', 'js']) {
  stale = true;
  runs[side] = [];
  for (const [method, route, extra = {}, data] of cases) {
    log = [];
    const headers = { 'sec-fetch-site': 'same-origin', ...(data ? { 'content-type': 'application/json' } : {}), ...extra };
    const body = data && JSON.stringify(data);
    let answer;
    if (side === 'rust') answer = await raw(method, '/api/' + route, headers, body);
    else {
      const res = await worker.fetch(new Request('https://site.example/api/' + route, { method, headers, body }), {});
      answer = view(res.status, res.headers, await res.text());
    }
    runs[side].push({ answer, log });
  }
}
const strip = ({ answer, log }, route) => {
  const a = structuredClone(answer), l = structuredClone(log);
  if (/^(spotify|lyrics)/.test(route)) delete a.headers['cache-control'];
  for (const r of l) {
    delete r.headers['accept-language'];
    if (/MetroWave/.test(r.headers['user-agent'])) r.headers['user-agent'] = 'MetroWave';
    // Node sends its own default user agent where the worker sets none.
  }
  return JSON.stringify({ a, l }, null, 1);
};
cases.forEach(([method, route], i) => {
  const a = strip(runs.rust[i], route), b = strip(runs.js[i], route);
  if (a === b) return;
  bad++;
  console.log(`DIFFERENT ${method} ${route}\n rust ${a.slice(0, 900)}\n js   ${b.slice(0, 900)}`);
});
console.log(`${cases.length - bad}/${cases.length} requests match`);
// A page on another site, or another host name, must be refused.
for (const headers of [{ host: 'evil.example' }, { origin: 'https://evil.example' }, {}]) {
  const r = await raw('GET', '/api/sc/me', headers);
  if (r.status !== 403) (bad++, console.log('NOT REFUSED', headers, r.status));
}
process.exit(bad ? 1 : 0);
