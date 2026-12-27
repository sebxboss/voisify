// VOISIFY with Spotify's REAL player script (downloaded from sdk.scdn.co) against a tiny fake of Spotify's servers.
// Found the bug that a second start on the same page answers with a device that does not exist.
//   node tests/real-player.mjs [ok|refused-first|late-device|slow-first]
import { createServer } from 'node:http'; import { readFile } from 'node:fs/promises'; import { createRequire } from 'node:module';
const { chromium } = createRequire(import.meta.url)('playwright');
const scenario = process.argv[2] || 'ok', root = new URL('../', import.meta.url).pathname, ui = root + 'ui';
const csp = JSON.parse(await readFile(root + 'src-tauri/tauri.conf.json')).app.security.csp;
const types = { html: 'text/html', js: 'text/javascript', css: 'text/css', svg: 'image/svg+xml', webp: 'image/webp', woff2: 'font/woff2' };
const srv = createServer(async (q, r) => { const p = q.url === '/' ? 'index.html' : q.url.slice(1); try { const b = await readFile(ui + '/' + p); r.writeHead(200, { 'content-type': types[p.split('.').pop()], 'content-security-policy': csp }); r.end(b); } catch { r.writeHead(404); r.end(); } }).listen(0, '127.0.0.1');
await new Promise(o => srv.once('listening', o));
const b = await chromium.launch({ args: ['--host-resolver-rules=MAP tauri.localhost 127.0.0.1', '--autoplay-policy=no-user-gesture-required'] });
const page = await (await b.newContext()).newPage(); const t0 = Date.now(), log = (...a) => console.log(((Date.now() - t0) / 1000).toFixed(1) + 's', ...a);
page.on('pageerror', e => log('PAGEERROR', e.message.slice(0, 200)));
// This browser has no Widevine: pretend, so start-up can go on past it. Nothing is ever decrypted here.
await page.addInitScript(() => { navigator.requestMediaKeySystemAccess = async (k, c) => { if (k !== 'com.widevine.alpha') throw new DOMException('no', 'NotSupportedError'); return { keySystem: k, getConfiguration: () => c[0], createMediaKeys: async () => ({ setServerCertificate: async () => true, createSession: () => new EventTarget() }) }; }; HTMLMediaElement.prototype.setMediaKeys = async () => {}; });
await page.addInitScript(`localStorage.voisify='{"mode":"spotify","clientId":"${'a'.repeat(32)}"}';${await readFile(root + 'tests/mock.js', 'utf8')}`);
const cors = { 'access-control-allow-origin': '*', 'access-control-allow-headers': '*', 'access-control-allow-methods': '*', 'access-control-expose-headers': '*' };
const cache = {}, sdk = async n => cache[n] ??= Buffer.from(await (await fetch(`https://sdk.scdn.co/${n.startsWith('index') ? 'embedded/' : ''}${n}`)).arrayBuffer());
await page.route('https://sdk.scdn.co/**', async r => { const n = r.request().url().split('/').pop(); r.fulfill({ contentType: types[n.split('.').pop()], headers: cors, body: await sdk(n) }); });
let registers = 0, plays = 0, sockets = 0, played = 0; const devices = new Set();
await page.route('https://apresolve.spotify.com/**', r => r.fulfill({ headers: cors, json: { 'dealer-g2': ['dealer.g2.spotify.com:443'], dealer: ['dealer.spotify.com:443'], spclient: ['spclient.wg.spotify.com:443'] } }));
await page.route('https://accounts.spotify.com/**', r => r.fulfill({ headers: cors, json: { access_token: 'tok', expires_in: 3600 } }));
await page.routeWebSocket(/dealer/, ws => { sockets++; const id = 'conn' + sockets; if (scenario === 'slow-first' && sockets === 1) { log('socket 1: silent (slow network)'); return; }
  log('socket', sockets, 'open'); ws.send(JSON.stringify({ headers: { 'Content-Type': 'application/json', 'Spotify-Connection-Id': id }, method: 'PUT', type: 'message', uri: 'hm://pusher/v1/connections/' + id })); ws.onMessage(m => { if (/ping/.test(m)) ws.send('{"type":"pong"}'); }); });
await page.route(/https:\/\/(api|spclient|[a-z0-9-]*spclient)[^/]*spotify\.com\/.*/, async r => {
  const q = r.request(), u = new URL(q.url()), p = u.pathname.replace(/^\/v1\//, ''), m = q.method(), ok = (json, status = 200) => r.fulfill({ status, headers: cors, ...(json == null ? {} : { json }) });
  if (m === 'OPTIONS') return ok(null, 204);
  if (/track-playback\/v1\/devices/.test(p)) { if (m === 'POST') { registers++; const d = q.postDataJSON().device; if (scenario === 'refused-first' && registers === 1) { log('register 1: 500'); return ok({}, 500); } devices.add(d.device_id); log('REGISTERED device', d.device_id.slice(0, 8), 'as', d.name); return ok({ initial_seq_num: 1, endsong: null }); } log(m, p.slice(0, 60)); return ok({}, 200); }
  if (/melody\/v1\/product_state/.test(p)) return ok({ ads: '0', catalogue: 'premium', product: 'premium' });
  if (/melody|check_scope|gabo|logging/.test(p)) return ok({});
  if (p === 'me/player/play' || (p === 'me/player' && m === 'PUT')) { const id = u.searchParams.get('device_id') || q.postDataJSON()?.device_ids?.[0]; plays++; const known = devices.has(id) && !(scenario === 'late-device' && plays < 8); log(m, p, 'device', id?.slice(0, 8) || '(none)', known ? '-> 204' : '-> 404'); if (known && p.endsWith('play')) played++; return known ? ok(null, 204) : ok({ error: { status: 404, message: 'Device not found', reason: 'DEVICE_NOT_FOUND' } }, 404); }
  if (p === 'me/player/devices') return ok({ devices: [] });
  if (p === 'me/player') return ok(null, 204);
  if (p === 'me') return ok({ id: 'me', display_name: 'Aki', images: [] });
  if (/recently-played/.test(p)) return ok({ items: [{ played_at: new Date().toISOString(), track: { uri: 'spotify:track:t1', id: 't1', type: 'track', name: 'Glass', artists: [{ id: 'a', name: 'X' }], album: { id: 'al', uri: 'spotify:album:al', type: 'album', name: 'Y', images: [], artists: [] } } }] });
  return ok({ items: [] });
});
await page.goto(`http://tauri.localhost:${srv.address().port}/`); await page.waitForSelector('.mini button');
const said = []; await page.exposeFunction('__said', t => { said.push(t); log('VOISIFY says:', t); }); await page.evaluate(() => new MutationObserver(() => __said(document.querySelector('#toast').textContent)).observe(document.querySelector('#toast'), { childList: true, characterData: true, subtree: true }));
const click = async n => { log('--- click a song', n); await page.locator('.mini button').first().click(); };
const wait = s => page.waitForTimeout(s * 1000);
for (const s of (scenario === 'slow-first' ? [2, 30] : [2, 6])) { await wait(s); await click(''); }
await wait(6);
const opened = (await page.evaluate(() => window.__calls)).filter(c => c[0] === 'open_link'), good = said.every(s => !/Spotify app|Open it/.test(s)) && !opened.length && played >= 2;
log(good ? 'ok   ' : 'FAIL ', scenario, 'songs started here:', played); process.exitCode = good ? 0 : 1;
await b.close(); srv.close();
