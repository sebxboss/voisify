// node tests/ui.test.mjs [name…]   Runs every scenario side by side; screenshots land in tests/shots.
import { createServer } from 'node:http';
import { readFile, mkdir } from 'node:fs/promises';
import { createRequire } from 'node:module';
import assert from 'node:assert/strict';
import { fake, cover, track } from './fake-spotify.mjs';
const { chromium } = createRequire(import.meta.url)('playwright');

const root = new URL('../', import.meta.url).pathname, shots = root + 'tests/shots/';
await mkdir(shots, { recursive: true });
const csp = JSON.parse(await readFile(root + 'src-tauri/tauri.conf.json')).app.security.csp;
const types = { html: 'text/html', js: 'text/javascript', css: 'text/css', svg: 'image/svg+xml', webp: 'image/webp', woff2: 'font/woff2' };
const server = createServer(async (q, r) => {
  const p = q.url === '/' ? 'index.html' : q.url.split('?')[0].slice(1);
  try { const b = await readFile(root + 'ui/' + p); r.writeHead(200, { 'content-type': types[p.split('.').pop()], 'content-security-policy': csp }); r.end(b); }
  catch { r.writeHead(404); r.end(); }
}).listen(0, '127.0.0.1');
await new Promise(ok => server.once('listening', ok));
const base = `http://tauri.localhost:${server.address().port}/`;
const browser = await chromium.launch({ args: ['--js-flags=--expose-gc', '--host-resolver-rules=MAP tauri.localhost 127.0.0.1'] });
const mock = await readFile(root + 'tests/mock.js', 'utf8');

// Stands in for Spotify's Web Playback SDK: same methods and events, no sound. window.__sdk drives it.
const SDK = `window.Spotify = { Player: class {
  constructor(o) { Object.assign(this, { o, on: {}, sent: [], state: null }); top.__sdk = this; this.n = top.__starts = (top.__starts || 0) + 1;
    for (const m of ['togglePlay', 'nextTrack', 'previousTrack', 'seek', 'setVolume', 'disconnect']) this[m] = async (...a) => { this.sent.push([m, ...a]); }; }
  getCurrentState() { return top.__dead ? new Promise(() => {}) : Promise.resolve(this.state); }
  addListener(n, f) { this.on[n] = f; return true; }
  async connect() { const how = [].concat(top.__opt.sdk || 'ready'), event = how[Math.min(this.n, how.length) - 1];
    this.o.getOAuthToken(t => { this.token = t; if (event !== 'silent') setTimeout(() => this.on[event]({ device_id: 'here-' + this.n, message: top.__opt.message || 'x' }), 30); }); return true; }
} }; window.onSpotifyWebPlaybackSDKReady();`;
const sdkState = (i, more = {}) => { const { uri, id, type, name, album: a, artists } = track(i); return { paused: false, position: 1000, duration: 180000, shuffle: false, repeat_mode: 0, disallows: {}, context: { uri: null },
  track_window: { current_track: { uri, id, type, name, album: { uri: a.uri, name: a.name, images: a.images }, artists: artists.map(x => ({ uri: x.uri, name: x.name })) }, previous_tracks: [], next_tracks: [] }, ...more }; };

async function open({ saved = { mode: 'spotify', clientId: 'a'.repeat(32) }, opt = {}, state = {}, size = [1280, 820], scale = 1 } = {}) {
  const s = { log: [], ...state }, answer = fake(s);
  const ctx = await browser.newContext({ viewport: { width: size[0], height: size[1] }, deviceScaleFactor: scale });
  const page = await ctx.newPage(), problems = []; page.setDefaultTimeout(6000);
  page.on('console', m => m.type() === 'error' && problems.push(m.text())); page.on('pageerror', e => problems.push(String(e.stack)));
  await page.addInitScript(`if(!sessionStorage.seeded){sessionStorage.seeded=1;${saved ? `localStorage.voisify=${JSON.stringify(JSON.stringify(saved))}` : ''}};window.__opt=${JSON.stringify(opt)};${mock}`);
  await page.route('https://i.scdn.co/**', r => r.fulfill({ contentType: 'image/svg+xml', body: cover(+r.request().url().match(/(\d+)-/)[1]) }));
  await page.route('https://sdk.scdn.co/**', r => opt.sdk === 'offline' ? r.abort() : r.fulfill({ contentType: 'text/javascript', body: SDK }));
  await page.route('https://accounts.spotify.com/**', r => { const b = new URLSearchParams(r.request().postData()); s.log.push(['TOKEN', Object.fromEntries(b)]);
    return s.tokenFail ? r.fulfill({ status: 400, json: { error: s.tokenFail }, headers: { 'access-control-allow-origin': '*' } }) : r.fulfill({ json: { access_token: 'tok', expires_in: 3600, refresh_token: 'refresh-2' }, headers: { 'access-control-allow-origin': '*' } }); });
  await page.route('https://api.spotify.com/v1/**', r => {
    const q = r.request(), u = new URL(q.url()), cors = { 'access-control-allow-origin': '*', 'access-control-allow-headers': '*', 'access-control-allow-methods': '*' };
    if (q.method() === 'OPTIONS') return r.fulfill({ status: 204, headers: cors });
    const a = answer(q.method(), u.pathname.slice(4), u.searchParams, q.postDataJSON());
    if (a?.text) return r.fulfill({ status: a.status, headers: cors, body: a.text });
    if (a?.status) return r.fulfill({ status: a.status, headers: { ...cors, ...a.headers }, json: { error: { status: a.status, message: a.error, reason: a.reason ?? a.error } } });
    return a == null ? r.fulfill({ status: 204, headers: cors }) : r.fulfill({ headers: cors, json: a });
  });
  await page.goto(base); await page.waitForSelector('#boot', { state: 'detached' });
  return { page, s, problems, calls: () => page.evaluate(() => window.__calls), shot: n => page.screenshot({ path: `${shots}${n}.png` }), clean: () => assert.deepEqual(problems, []), done: () => ctx.close() };
}
const settle = (p, ms = 450) => p.waitForTimeout(ms);

const tests = {
  async home() {
    const t = await open({ scale: 2, saved: { mode: 'spotify', clientId: 'a'.repeat(32), pins: [0, 1, 2].map(i => ({ type: 'playlist', id: `p${i}`, uri: `spotify:playlist:p${i}`, name: ['Ranked grind', 'Late night phonk', 'Focus mode'][i], owner: { display_name: 'Aki' }, images: [{ url: `https://i.scdn.co/image/${200 + i}-300`, width: 300 }] })) } }), { page } = t;
    await page.waitForSelector('.ranks .mini'); await settle(page, 2200); assert.equal(await page.evaluate(() => getComputedStyle(document.querySelector('#dock [data-page=discover]')).color), 'rgb(189, 182, 204)'); await t.shot('home');
    assert.equal(await page.textContent('.hero h1'), 'Midnight Drive');
    assert.deepEqual(await page.$$eval('.shelf h2', e => e.map(x => x.textContent)), ['Jump Back In', 'Recently Played', 'Your Favorite Artists', 'Pinned Playlists', 'Most Played', 'Made For You']);
    await page.evaluate(() => { document.querySelector('#page').scrollTop = 560; }); await settle(page, 600); await t.shot('home-shelves');
    assert.ok(await page.$('.puck.on'));
    await page.evaluate(() => { document.querySelector('#page').scrollTop = 1500; }); await settle(page, 600); await t.shot('home-shelves-2');
    await page.click('.ranks .mini button'); await settle(page);
    assert.equal(t.s.log.find(l => l[1] === 'me/player/play')[3].uris.length, 12);
    t.clean(); await t.done();
  },
  async player() {
    const t = await open(), { page } = t; await settle(page, 700);
    const sent = p => t.s.log.filter(l => l[1] === p).at(-1);
    await page.click('.hero .play'); await settle(page, 200); assert.ok(sent('me/player/pause'));
    assert.equal(await page.getAttribute('.hero .play', 'aria-label'), 'Play');
    await page.click('.hero .heart'); await settle(page, 200); assert.deepEqual(sent('me/library')[2], { uris: 'spotify:track:t0' });
    assert.equal(await page.getAttribute('.hero .heart', 'aria-pressed'), 'true');
    await page.click('.hero [aria-label="Repeat"]'); await settle(page, 150); assert.equal(sent('me/player/repeat')[2].state, 'context');
    await page.click('.hero [aria-label="Next"]'); await settle(page, 1200); assert.equal(await page.textContent('.hero h1'), 'Glass');
    const b = await page.locator('.hero .timeline').boundingBox(); await page.mouse.click(b.x + b.width / 2, b.y + b.height / 2); await settle(page, 200);
    const ms = +sent('me/player/seek')[2].position_ms, dur = 151000 + 7919; assert.ok(Math.abs(ms - dur / 2) < dur * .02, `seek ${ms}`);
    await page.locator('.hero .volume').fill('30'); await settle(page, 350); assert.equal(sent('me/player/volume')[2].volume_percent, '30');
    t.clean(); await t.done();
  },
  async here() {                     // VOISIFY is the player, by itself
    const t = await open({ state: { device: false } }), { page } = t; await settle(page, 900);
    const last = p => t.s.log.filter(l => l[1] === p).at(-1), sdk = () => page.evaluate(() => __sdk.sent), told = async () => (await t.calls()).filter(c => c[0] === 'player_here').at(-1)?.[1];
    const state = (...a) => page.evaluate(s => { __sdk.state = s; __sdk.on.player_state_changed(s); }, sdkState(...a));
    assert.equal(await page.evaluate(() => __sdk.token), 'tok'); await t.shot('here-idle');
    assert.deepEqual(last('me/player')[3], { device_ids: ['here-1'], play: false }, 'becomes the device on start, without starting music');
    await page.click('.hero .info > .button'); await settle(page, 200);
    assert.deepEqual(last('me/player')[3], { device_ids: ['here-1'], play: true }, 'continues in this window');
    await page.locator('.mini button').nth(2).click(); await settle(page, 200);
    assert.equal(last('me/player/play')[2].device_id, 'here-1', 'songs play in this window'); assert.ok(last('me/player/play')[3].uris.length > 10, 'and go on after the first');
    await state(3); await settle(page, 300); await page.evaluate(() => { document.querySelector('#page').scrollTop = 0; }); await settle(page, 400); await t.shot('here');
    assert.equal(await page.textContent('.hero h1'), 'Violet Hour'); assert.equal(await page.$$eval('#backdrop canvas', c => c.length), 1, 'the artwork is the background'); assert.ok(await page.isVisible('.hero .heart')); assert.ok(await page.isHidden('.hero .other'));
    assert.deepEqual(await told(), { title: 'Violet Hour · Static Orchard', playing: true });
    await page.click('.hero .play'); await page.click('.hero [aria-label="Next"]'); await page.click('.hero [aria-label="Previous"]'); await page.locator('.hero .volume').fill('30');
    await page.evaluate(() => __emit('control', 'next')); await settle(page, 400);
    assert.deepEqual(await sdk(), [['togglePlay'], ['nextTrack'], ['previousTrack'], ['setVolume', .3], ['nextTrack']]);
    assert.equal(JSON.parse(await page.evaluate(() => localStorage.voisify)).volume, 30);
    const b = await page.locator('.hero .timeline').boundingBox(); await page.mouse.click(b.x + b.width / 2, b.y + b.height / 2); await settle(page, 100);
    const at = (await sdk()).at(-1); assert.equal(at[0], 'seek'); assert.ok(Math.abs(at[1] - 90000) < 3000, at[1]);
    await page.click('.hero [aria-label="Shuffle"]'); await settle(page, 150); assert.deepEqual(last('me/player/shuffle')[2], { state: 'true', device_id: 'here-1' });
    const polls = t.s.log.filter(l => l[0] === 'GET' && l[1] === 'me/player').length; await settle(page, 3000); assert.equal(t.s.log.filter(l => l[0] === 'GET' && l[1] === 'me/player').length, polls, 'no polling while playing here');
    await state(4, { paused: true, position: 5000 }); await settle(page, 100); assert.equal((await told()).playing, false); assert.equal(await page.getAttribute('.hero .play', 'aria-label'), 'Play');
    // the phone takes over: shown, controllable, and one click brings the music back
    t.s.device = true; await page.evaluate(() => { __sdk.state = null; __sdk.on.player_state_changed(null); }); await settle(page, 1200);
    assert.match(await page.textContent('.hero .other'), /Playing on DESKTOP/); assert.equal((await told()).title, null); await t.shot('elsewhere');
    await page.click('text=Play it here'); await settle(page, 200); assert.deepEqual(last('me/player')[3], { device_ids: ['here-1'], play: true });
    assert.ok(!(await t.calls()).some(c => c[0] === 'open_link'), 'nothing is ever opened outside VOISIFY');
    await page.click('#settings'); await settle(page, 200); await t.shot('settings-player'); await page.click('text=Disconnect'); await settle(page, 200); assert.deepEqual((await sdk()).at(-1), ['disconnect']);
    t.clean(); await t.done();
  },
  async trouble() {                  // whatever goes wrong with the player, VOISIFY sorts it out or says what to do, inside VOISIFY
    const x = async (opt, state, fn) => { const t = await open({ opt, state: { device: false, ...state } }); t.starts = () => t.page.evaluate(() => window.__starts); t.plays = () => t.s.log.filter(l => l[1] === 'me/player/play').map(l => l[2].device_id);
      t.says = async () => (await t.page.textContent('.hero .who')) + ' ' + (await t.page.textContent('#toast')); await fn(t, t.page); assert.ok(!(await t.calls()).some(c => c[0] === 'open_link')); await t.done(); };
    await Promise.all([
      x({ sdk: ['silent', 'ready'] }, {}, async (t, p) => {                       // a start that hangs; the click made meanwhile still plays, on the new player
        await settle(p, 300); await p.locator('.mini button').first().click(); await settle(p, 300); assert.match(await t.says(), /Getting the player ready/); assert.deepEqual(t.plays(), []);
        await settle(p, 23500); assert.equal(await t.starts(), 2); assert.deepEqual(t.plays(), ['here-2']); assert.equal(await p.$$eval('iframe', f => f.length), 1); }),
      x({}, { late: 3 }, async (t, p) => {                                       // Spotify's servers do not know the new player yet
        await settle(p, 100); await p.locator('.mini button').first().click(); await settle(p, 4500); assert.equal(new Set(t.plays()).size, 1); assert.ok(t.plays().length >= 2); assert.doesNotMatch(await t.says(), /not accepted/); }),
      x({}, { late: 1e9 }, async (t, p) => {                                     // never: replaced once, then a plain message
        await settle(p, 300); await p.locator('.mini button').first().click(); await settle(p, 14000); assert.equal(await t.starts(), 2); assert.match(await t.says(), /has not accepted/); }),
      x({ sdk: 'account_error' }, {}, async (t, p) => { await settle(p, 500); assert.match(await t.says(), /Premium/); await p.locator('.mini button').first().click(); await settle(p, 200); assert.deepEqual(t.plays(), []); assert.match(await p.textContent('#toast'), /Premium/); }),
      x({ sdk: 'authentication_error', message: 'Invalid token scopes.' }, {}, async (t, p) => { await settle(p, 500); assert.match(await t.says(), /Sign in once more/); await p.click('text=Sign in again'); assert.ok(await p.$('.login')); }),
      x({ sdk: ['authentication_error', 'ready'], message: 'Authentication failed' }, {}, async (t, p) => { await settle(p, 900); assert.equal(await t.starts(), 2); assert.match(await t.says(), /Pick something/); assert.equal(t.s.log.filter(l => l[0] === 'TOKEN').length, 2, 'with a new token'); }),
      x({ sdk: 'initialization_error' }, {}, async (t, p) => { await settle(p, 8500); assert.equal(await t.starts(), 3); assert.match(await t.says(), /WebView2/); assert.ok(await p.isVisible('text=Check again')); }),
      x({ sdk: 'offline' }, {}, async (t, p) => { await settle(p, 700); assert.match(await t.says(), /internet connection.*Trying again by itself/); }),
      x({}, {}, async (t, p) => {                                                // the player dies in the middle of a song: a new one goes on with it
        await settle(p, 600); await p.evaluate(s => { __sdk.state = s; __sdk.on.player_state_changed(s); }, sdkState(3)); await p.evaluate(() => { window.__dead = true; }); await p.click('.hero [aria-label="Next"]'); await settle(p, 7000); await p.evaluate(() => { window.__dead = false; }); await settle(p, 2500);
        assert.equal(await t.starts(), 2); assert.deepEqual(t.s.log.filter(l => l[0] === 'PUT' && l[1] === 'me/player').at(-1)[3], { device_ids: ['here-2'], play: true }); }),
      x({ pending: 'toggle' }, {}, async (t, p) => { await settle(p, 700); assert.deepEqual(t.s.log.filter(l => l[0] === 'PUT').at(-1)[3], { device_ids: ['here-1'], play: true }, 'Play in the tray while the window was unloaded'); }),
    ]);
    const old = await open({ saved: { mode: 'local' } }); assert.ok(await old.page.$('.gated .login'), 'the old mode without an account leads to the sign-in'); assert.equal(await old.page.$('text=Use without an account'), null); await old.done();
  },
  async pages() {
    const t = await open(), { page } = t;
    for (const id of ['discover', 'library', 'liked']) { await page.click(`#dock [data-page=${id}]`); await settle(page, 700); await t.shot(id);
      assert.deepEqual(await page.$$eval('#dock button', b => b.filter(x => getComputedStyle(x).color === 'rgb(245, 243, 255)').map(x => x.dataset.page)), [id]); }
    assert.equal(await page.$$eval('.row', r => r.length) >= 49, true);
    await page.evaluate(() => { const p = document.querySelector('#page'); p.scrollTop = p.scrollHeight; }); await settle(page, 700);
    await page.evaluate(() => { const p = document.querySelector('#page'); p.scrollTop = p.scrollHeight; }); await settle(page, 700);
    assert.equal(await page.$$eval('.row', r => r.length), 129, 'one of 130 was removed by Spotify');
    assert.deepEqual(t.s.log.filter(l => l[1] === 'me/tracks').map(l => +l[2].offset), [0, 50, 100]);
    await page.locator('.row').nth(4).dblclick(); await settle(page, 200);
    assert.deepEqual(t.s.log.find(l => l[1] === 'me/player/play')[3].uris.slice(0, 2), ['spotify:track:t4', 'spotify:track:t5']);
    await page.click('#dock [data-page=library]'); await settle(page, 400); await page.click('.card .face'); await settle(page, 700); await t.shot('playlist');
    assert.equal(await page.locator('.row').count() >= 49, true);
    await page.click('.row:nth-child(4) .num'); await settle(page, 200);
    assert.deepEqual(t.s.log.filter(l => l[1] === 'me/player/play').at(-1)[3], { context_uri: 'spotify:playlist:p0', offset: { position: 4 } });
    await page.click('.mast .pin'); await page.click('.back'); assert.equal(await page.textContent('.title'), 'Library');
    await page.click('.tabs button:nth-child(3)'); await settle(page, 400); await page.click('.portrait button'); await settle(page, 700); await t.shot('artist');
    await page.click('.card .face'); await settle(page, 600); await t.shot('album'); assert.equal(await page.locator('.row').count(), 9);
    assert.equal(JSON.parse(await page.evaluate(() => localStorage.voisify)).pins.length, 1);
    t.clean(); await t.done();
  },
  async search() {
    const t = await open(), { page } = t;
    await page.click('#dock [data-page=search]'); await page.keyboard.type('violet'); await settle(page, 900); await t.shot('search');
    assert.equal(await page.locator('.row').count(), 10);
    await page.keyboard.press('Control+k'); await page.keyboard.type('gam'); await settle(page, 700); await t.shot('palette');
    await page.fill('#palette input', 'settings'); await settle(page, 30); await page.keyboard.press('Enter');
    assert.equal(await page.textContent('.title'), 'Settings');
    await page.keyboard.press('Control+k'); await page.keyboard.press('Escape'); assert.equal(await page.evaluate(() => document.querySelector('#palette').open), false);
    t.clean(); await t.done();
  },
  async settings() {
    const t = await open(), { page } = t; const anims = () => page.evaluate(() => document.getAnimations().filter(a => a.playState === 'running' && a.effect.getTiming().iterations === Infinity).length);
    await page.click('#settings'); await settle(page, 600); await t.shot('settings');
    assert.equal(await anims(), 0, 'nothing moves by itself');
    await page.click('#gaming'); await settle(page, 100); assert.deepEqual((await t.calls()).filter(c => c[0] === 'set_gaming').at(-1)[1], { on: true }); await page.click('#gaming');
    const range = n => page.locator('.settings input[type=range]').nth(n), kept = async () => JSON.parse(await page.evaluate(() => localStorage.voisify)).backdrop;
    await range(0).fill('90'); await range(1).fill('10'); await settle(page, 200); await t.shot('settings-blur'); assert.deepEqual(await kept(), { blur: 90, purple: 10, brightness: 36 });
    await page.click('text=Reset background'); await settle(page, 100); assert.deepEqual(await kept(), { blur: 25, purple: 72, brightness: 36 });
    const same = () => page.evaluate(() => { const r = document.querySelector('#backdrop canvas').getBoundingClientRect(); return [r.x, r.y, r.width, r.height]; }), still = await same();
    await page.click('#dock [data-page=library]'); await settle(page, 60); assert.deepEqual(await same(), still);  assert.equal(await page.evaluate(() => document.getAnimations().filter(a => a.effect.target.closest('#page,#puck,#backdrop') && !a.effect.target.matches('.ghost') && !a.effect.target.matches('.icon,button,button *')).length), 0, 'no effects between pages'); assert.equal(await page.evaluate(() => document.querySelector('#backdrop').getAnimations({ subtree: true }).length), 0, 'the background stays put between pages'); await page.click('#settings');
    await page.evaluate(() => __emit('fullscreen', true)); await settle(page, 80); assert.ok(await page.$('body.gaming'));
    await page.evaluate(() => __emit('fullscreen', false)); await settle(page, 80); assert.equal(await page.$('body.gaming'), null);
    await page.locator('.settings .switch').nth(1).click(); assert.deepEqual((await t.calls()).filter(c => c[0] === 'set_close_to_tray').at(-1)[1], { on: false });
    await page.click('text=Disconnect'); await settle(page, 200); assert.ok(await page.$('.login')); assert.ok((await t.calls()).some(c => c[0] === 'secret_clear'));
    t.clean(); await t.done();
  },
  async login() {
    const t = await open({ saved: null, opt: { signedOut: true } }), { page } = t; await settle(page, 900); await t.shot('login'); assert.equal(await page.textContent('.version'), 'VOISIFY 0.0.0-test');
    await page.fill('#client-id', 'nope'); await page.click('.login [type=submit]'); assert.match(await page.textContent('.error'), /32 letters/);
    await page.fill('#client-id', 'b'.repeat(32)); await page.click('.login [type=submit]'); await page.waitForSelector('.hero');
    const u = new URL((await t.calls()).find(c => c[0] === 'login')[1].url), tok = t.s.log.find(l => l[0] === 'TOKEN')[1];
    assert.equal(u.searchParams.get('redirect_uri'), 'http://127.0.0.1:43127/callback'); assert.equal(u.searchParams.get('code_challenge_method'), 'S256');
    const { createHash } = await import('node:crypto');
    assert.equal(createHash('sha256').update(tok.code_verifier).digest('base64url'), u.searchParams.get('code_challenge')); assert.ok(tok.code_verifier.length >= 43 && tok.code_verifier.length <= 128);
    assert.equal(tok.code, 'the-code'); assert.deepEqual((await t.calls()).find(c => c[0] === 'secret_set')[1], { value: 'refresh-2' });
    t.clean(); await t.done();
  },
  async refused() {                  // sign-ins that go wrong must say why and must not look signed in after a restart
    const start = async (state, click = true) => { const t = await open({ saved: null, opt: { signedOut: true }, state }); await t.page.fill('#client-id', 'b'.repeat(32));
      if (click) await t.page.click('.login [type=submit]'); await settle(t.page, 400); return t; };
    const not = await start({ fail: { 'GET me': () => ({ status: 403, text: 'Check settings on https://developer.spotify.com/dashboard, the user may not be registered.' }) } });
    assert.match(await not.page.textContent('.error'), /User Management/); assert.ok(await not.page.isHidden('.waiting'));
    assert.ok((await not.calls()).some(c => c[0] === 'secret_clear')); await not.shot('login-refused');
    await not.page.reload(); await not.page.waitForSelector('#boot', { state: 'detached' }); assert.ok(await not.page.$('.gated .login')); await not.done();
    const bad = await start({ tokenFail: 'invalid_client' }); assert.match(await bad.page.textContent('.error'), /does not know this Client ID/); await bad.done();
    const wait = await start({}, false), { page } = wait;
    assert.ok(await page.evaluate(() => isSecureContext && !!crypto.subtle && !!navigator.clipboard), 'the app’s own address counts as secure');
    await page.evaluate(() => { const was = __TAURI__.core.invoke; __TAURI__.core.invoke = (c, a) => c === 'login' ? new Promise((ok, no) => { window.__fail = no; }) : was(c, a); document.activeElement.blur(); });
    await page.keyboard.press('Space'); await page.keyboard.press('Alt+ArrowLeft'); await settle(page, 100);
    assert.ok(await page.$('.login')); assert.ok(!(await wait.calls()).some(c => c[0] === 'open_link'), 'keys do nothing before sign-in');
    await page.click('.login [type=submit]'); await settle(page, 200); assert.ok(await page.isVisible('.waiting')); await wait.shot('login-waiting');
    await page.evaluate(() => window.__fail('You cancelled the Spotify sign-in.')); await settle(page, 100); assert.match(await page.textContent('.error'), /cancelled/); assert.ok(await page.isHidden('.waiting'));
    await page.click('text=Log in to Spotify'); assert.deepEqual((await wait.calls()).at(-1), ['open_link', { url: 'https://accounts.spotify.com/login' }]);
    wait.clean(); await wait.done();
  },
  async memory() {                   // discarded pages are cleaned up a few seconds after browsing, not kept
    const t = await open(), { page } = t; await page.waitForSelector('.ranks .mini'); const cdp = await page.context().newCDPSession(page); await cdp.send('Performance.enable');
    for (const id of ['library', 'home', 'liked', 'home', 'liked', 'home']) { await page.click(`#dock [data-page=${id}]`); await settle(page, 400); }
    const nodes = async () => (await cdp.send('Performance.getMetrics')).metrics.find(m => m.name === 'Nodes').value; const before = await nodes(); await settle(page, 7000);
    const after = await nodes(); assert.ok(after < before * .7, `${before} -> ${after}`); t.clean(); await t.done();
  },
  async errors() {
    let n = 0, q = 0, r = 0;
    const t = await open({ state: { device: false, fail: {
      'GET me/top/artists': () => (q++, { status: 429, error: 'QUOTA_EXCEEDED' }),
      'GET me/playlists': () => r++ ? { items: [] } : { status: 429, error: 'slow', reason: '' },
      'GET me/top/tracks': s => n++ ? { items: [] } : { status: 401, error: 'expired' },
      'GET playlists/p1/items': () => ({ status: 403, error: 'Forbidden' }) } } }), { page } = t; await settle(page, 3000);
    assert.match(await page.textContent('#page'), /used up its quota/); assert.equal(q, 1, 'a spent quota is not retried'); assert.equal(r, 2, 'a rate limit is'); assert.equal(n, 2, '401 refreshes and retries once');
    await page.hover('.card'); await page.locator('.card .go').first().click(); await settle(page, 500);
    assert.deepEqual(t.s.log.filter(l => l[1] === 'me/player/play').map(l => l[2].device_id), ['here-1']);
    await page.evaluate(() => import('/js/app.js').then(m => m.go('playlist', 'p1'))); await settle(page, 500);
    assert.match(await page.textContent('#page'), /Play still works/);
    await t.done();
    const x = await open({ state: { tokenFail: 'invalid_grant' } }); await settle(x.page, 400); assert.match(await x.page.textContent('.login .error'), /sign-in has ended/, 'an ended sign-in says why'); await x.done();
  },
  async sizes() {
    for (const [w, ht] of [[900, 600], [1040, 700], [1920, 1080], [2560, 1300]]) {
      const t = await open({ size: [w, ht] }), { page } = t; await settle(page, 1500); await t.shot(`size-${w}`);
      const bad = await page.evaluate(() => { const r = s => document.querySelector(s).getBoundingClientRect(), d = r('#dock'), l = r('#brand'), t = r('.tools'), i = r('.hero .info'), c = r('.hero .cover');
        return { dock: l.right > d.left || d.right > t.left, wide: document.querySelector('#page').scrollWidth > innerWidth, info: i.right > innerWidth, over: c.right > i.left + 4 }; });
      assert.deepEqual(bad, { dock: false, wide: false, info: false, over: false }, `${w}x${ht}`); t.clean(); await t.done();
    }
  },
};
const only = process.argv.slice(2), run = Object.entries(tests).filter(([n]) => !only.length || only.includes(n));
const res = await Promise.all(run.map(async ([n, f]) => { try { await f(); return `ok    ${n}`; } catch (e) { process.exitCode = 1; return `FAIL  ${n}\n${e.stack.split('\n').slice(0, 9).join('\n')}`; } }));
console.log(res.join('\n')); await browser.close(); server.close();
