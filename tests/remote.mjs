// The iPhone remote's PC side: a stand-in iPhone against the real program. node tests/remote.mjs [name…]
// `swift` runs the iPhone app's own connection code instead (needs SWIFT=folder of the built ios package).
import assert from 'node:assert/strict'; import { connect } from 'node:net'; import { spawn } from 'node:child_process'; import { createServer } from 'node:net'; import { mkdtempSync, rmSync } from 'node:fs'; import { tmpdir } from 'node:os'; import { randomBytes } from 'node:crypto'; import { start, wait } from './bench.mjs'; import { seal, mix, messages } from './seal.mjs';
const until = async (f, what, ms = 8000) => { for (const t = Date.now(); Date.now() - t < ms; await wait(30)) { const v = f(); if (v) return v; } assert.fail('timed out: ' + what); };
const cmd = (t, c) => t.cmds().filter(l => l[0] === 'cmd' && l[1] === c).map(l => l[2]), heard = t => t.cmds().filter(l => l[0] === 'song').map(l => l[1]);
const ok = t => { assert.equal(t.code(), null, t.err()); assert.ok(!/panick/.test(t.err()), t.err()); };
const SECRET = Buffer.alloc(32, 9), KEY = SECRET.toString('base64url');
/** What an iPhone does. `state`, `next`, `list` are what it would show. */
async function phone(t, secret = SECRET) {
  const s = connect(t.phone, '127.0.0.1'), p = { s, now: null, next: null, rows: [], list: null, said: [], closed: false, all: [], sent: [] }; let buf = Buffer.alloc(0), key, n = 0, m = 0;
  s.on('error', () => {}); s.on('close', () => { p.closed = true; });
  const a = randomBytes(16); s.write(Buffer.concat([Buffer.from('VOISIFY1'), a]));
  p.do = (what, more = {}) => { const b = seal(p.to, m++, JSON.stringify({ do: what, ...more })); p.sent.push(b); s.write(b); };
  s.on('data', d => { buf = Buffer.concat([buf, d]);
    if (!key) { if (buf.length < 16) return; const b = buf.subarray(0, 16); buf = buf.subarray(16); key = mix('to phone', secret, a, b); p.to = mix('to pc', secret, a, b); p.do('ping'); }
    buf = messages(key, buf, () => n++, v => { p.all.push(v); if (v.now) p.now = v.now; if (v.next) p.next = v.next; if (v.said) p.said.push(v.said); if (v.addresses) p.addresses = v.addresses; if (v.list) { p.rows = [...p.rows.slice(0, v.from), ...v.rows]; p.list = v; } }); });
  return p;
}
const on = (o = {}) => start({ ...o, settings: { phone: KEY, ...o.settings } }), LIST = [0, 1, 2, 4, 5, 6, 7, 8, 9], uri = n => `spotify:track:t${n}`;
const open = async (p, list, name = '') => { p.rows = []; p.list = null; p.do('open', { list, name }); await until(() => p.list?.list === list && !p.list.busy && p.list, list); };
/** Stands in for the pipe Discord's program listens on; `no`: what it refuses. */
async function profile(no) {
  const dir = mkdtempSync(tmpdir() + '/voisify-discord-'), got = []; process.env.XDG_RUNTIME_DIR = dir;
  const d = createServer(s => { let buf = Buffer.alloc(0); const say = v => { const x = Buffer.from(JSON.stringify(v)), h = Buffer.alloc(8); h.writeUInt32LE(1, 0); h.writeUInt32LE(x.length, 4); s.write(Buffer.concat([h, x])); };
    s.on('data', c => { buf = Buffer.concat([buf, c]); while (buf.length >= 8 && buf.length >= 8 + buf.readUInt32LE(4)) { const op = buf.readUInt32LE(0), len = buf.readUInt32LE(4), v = JSON.parse(buf.subarray(8, 8 + len)); buf = buf.subarray(8 + len); got.push([op, v]); say(op === 0 ? { cmd: 'DISPATCH', evt: 'READY' } : no && JSON.stringify(v).includes(no) ? { cmd: v.cmd, nonce: v.nonce, evt: 'ERROR', data: { code: 4000, message: 'child "url" fails' } } : { cmd: v.cmd, nonce: v.nonce }); } }); }).listen(dir + '/discord-ipc-0');
  return { got, end: () => { d.close(); rmSync(dir, { recursive: true, force: true }); } };
}
const tests = {
  async links() { // "Listen on VOISIFY": the link opens VOISIFY with that song, also when it was closed
    const { got, end } = await profile('voisify://'), t = await on({ settings: { discord: true, discord_id: '123456789012345678' } }), p = await phone(t); await until(() => p.now, 'news');
    let c = null; t.again('voisify://track/t5').on('exit', x => { c = x; }); await until(() => p.now.playing && p.now.uri === uri(5), 'the song of the link'); assert.equal(c, 0, 'only one VOISIFY'); t.shot('link');
    const labels = () => got.filter(g => g[0] === 1 && g[1].args.activity).map(g => g[1].args.activity.buttons.map(b => b.label).join()); await until(() => labels().length === 2, 'shown again'); assert.deepEqual(labels(), ['Listen on VOISIFY,Download VOISIFY', 'Download VOISIFY'], 'refused with its own link, so shown without');
    for (const bad of ['voisify://track/../me', 'voisify://track/', 'voisify://playlist/p0', 'voisify://track/t6?x=1', 'https://track/t6']) t.again(bad); await wait(1500); assert.equal(p.now.uri, uri(5), 'other links only show the window');
    t.again('voisify://track/t6/'); await until(() => p.now.uri === uri(6), 'the next link'); await until(() => labels().length === 3, 'next song'); assert.equal(labels()[2], 'Download VOISIFY', 'and does not ask again'); ok(t); await t.stop(); end();
    const u = await on({ args: ['voisify://track/t3'] }), q = await phone(u); await until(() => q.now?.playing && q.now.uri === uri(3), 'started by the link'); ok(u); await u.stop();
    const v = await on({ signedIn: false, args: ['voisify://track/t3'] }); await wait(1000); v.shot('link-login'); ok(v); await v.stop();
  },
  async discord() { // the song on the Discord profile, against a stand-in for the pipe Discord's program listens on
    const { got, end } = await profile();
    const t = await on({ settings: { discord: true, discord_id: '123456789012345678' } }); await wait(1800); const p = await phone(t); await until(() => p.now, 'news'); assert.equal(got.length, 0, 'nothing plays, so Discord is left alone');
    const last = () => got.at(-1)?.[1].args?.activity, shown = () => got.filter(g => g[0] === 1 && g[1].args.activity).map(g => g[1].args.activity);
    await open(p, 'spotify:playlist:p0'); p.do('play', { list: 'spotify:playlist:p0', n: 1, uri: uri(1) }); await until(() => p.now.playing && p.now.uri === uri(1), 'playing'); const a = await until(last, 'on the profile'); assert.deepEqual(got[0], [0, { v: 1, client_id: '123456789012345678' }]); assert.equal(a.type, 2); assert.equal(a.details, p.now.name); assert.ok(a.state.length > 1);
    assert.equal(a.assets.large_text, 'VOISIFY, made by SebX'); assert.ok(a.assets.large_image.startsWith('http')); assert.equal(a.status_display_type, 2);
    const get = 'https://github.com/sebxboss/voisify/releases/latest', song = 'https://open.spotify.com/track/t1'; assert.deepEqual(a.buttons, [{ label: 'Listen on VOISIFY', url: 'voisify://track/t1' }, { label: 'Download VOISIFY', url: get }]); assert.equal(a.details_url, song); assert.equal(a.assets.small_url, get); for (const [u, k] of [[a.state_url, 'artist'], [a.assets.large_url, 'album']]) assert.match(u, new RegExp(`^https://open\\.spotify\\.com/${k}/[A-Za-z0-9]+$`)); assert.ok(Math.abs(a.timestamps.end - a.timestamps.start - p.now.ms) < 2);
    await wait(1500); p.do('toggle'); await until(() => got.at(-1)[1].cmd === 'SET_ACTIVITY' && !last(), 'a pause takes it away');
    p.do('toggle'); await until(last, 'and play brings it back'); p.do('next'); await until(() => shown().at(-1).details !== a.details, 'the next song');
    t.shot('discord-home'); await t.click(1093, 35); await wait(400); await t.click(180, 387); await wait(1200); t.shot('discord-settings'); ok(t); await t.stop(); end();
  },
  async control() { // everything the player's buttons do
    const t = await on({ mixed: true }); await wait(1800); const p = await phone(t); await until(() => p.now && p.next && p.addresses, 'the first news'); assert.equal(p.now.trouble, ''); assert.equal(p.now.colors.length, 4);
    await open(p, 'playlists'); assert.equal(p.rows.length, 10); assert.equal(p.rows[0].kind, 'playlist'); await open(p, p.rows[0].uri); assert.equal(p.rows.length, 49, 'the first 50, one of them gone'); assert.equal(p.list.head.name, 'Ranked grind'); assert.ok(p.list.more);
    p.do('more'); await until(() => p.rows.length === 99, 'the next ones'); assert.ok(p.all.some(v => v.from === 49 && v.rows.length === 50), 'only the new ones were sent'); assert.equal(new Set(p.rows.map(r => r.uri)).size, 99);
    p.do('play', { list: 'spotify:playlist:p0', n: 1, uri: uri(1) }); await until(() => heard(t).length, 'plays'); await until(() => p.now.playing && !p.now.waiting && p.now.uri === uri(1), 'and says so'); await wait(900); assert.equal(p.now.shuffle, false, 'in order, though the account had shuffle on');
    assert.deepEqual(p.next.slice(0, 3).map(i => i.uri), [2, 4, 5].map(uri)); p.do('next'); await until(() => heard(t).at(-1) === 2, 'next'); await wait(700); p.do('jump', { n: 0, uri: uri(9) }); await wait(400); assert.equal(heard(t).at(-1), 2, 'a tap on a list that has moved on does nothing');
    await until(() => p.next[0]?.uri === uri(4), 'the new Up next'); p.do('jump', { n: 1, uri: uri(5) }); await until(() => heard(t).at(-1) === 5, 'jump'); await wait(700);
    p.do('toggle'); await until(() => !p.now.playing, 'pause'); assert.equal(cmd(t, 'pause').length, 1); p.do('toggle'); await until(() => p.now.playing, 'play');
    p.do('seek', { ms: 61000 }); await until(() => p.now.at >= 61000 && p.now.at < 64000, 'seek'); p.do('volume', { to: 33 }); await until(() => cmd(t, 'set_volume').at(-1) === 33 && p.now.volume === 33, 'volume'); assert.equal(p.now.most, 100);
    p.do('shuffle'); await until(() => p.now.shuffle, 'shuffle'); p.do('repeat'); await until(() => p.now.repeat === 1, 'repeat'); const liked = p.now.liked; assert.equal(typeof liked, 'boolean'); p.do('like', { uri: p.now.uri, on: !liked }); await until(() => p.now.liked === !liked, 'heart'); assert.equal(t.sent('me/library').length, 1);
    p.do('add', { uri: uri(40), name: 'Forty' }); await until(() => cmd(t, 'add_to_queue').includes(uri(40)), 'play next'); await until(() => p.said.includes('Forty plays next'), 'and says so');
    const n = p.all.length; await wait(2500); assert.ok(p.all.length - n < 3, `quiet while nothing happens: ${p.all.length - n}`);
    await t.click(1093, 35); await wait(400); await t.click(180, 519); await wait(1200); t.shot('remote-on'); ok(t); await t.stop();
  },
  async order() { // lists sorted on the PC, Liked Songs, search, artists
    const t = await on({ settings: { sorts: { 'spotify:playlist:p0': [1, false] } } }); await wait(1800); const p = await phone(t); await until(() => p.now, 'news'); await open(p, 'spotify:playlist:p0'); await until(() => p.rows.length === 119, 'all of a sorted list'); assert.equal(p.list.sorted, 'Title');
    const names = p.rows.map(r => r.name); assert.deepEqual(names, [...names].sort((a, b) => a.toLowerCase().localeCompare(b.toLowerCase(), 'en')), 'by title'); p.do('play', { list: 'spotify:playlist:p0', n: 3, uri: p.rows[3].uri }); await until(() => heard(t).length, 'plays'); await wait(700); p.do('next'); await until(() => heard(t).length > 1, 'next');
    assert.deepEqual(heard(t).slice(0, 2).map(uri), p.rows.slice(3, 5).map(r => r.uri), 'goes on as shown'); let h = heard(t).length;
    await wait(600); p.do('play', { list: 'spotify:playlist:p0' }); await until(() => heard(t).length > h, 'Play'); assert.equal(uri(heard(t).at(-1)), p.rows[0].uri, 'from the top as shown'); await wait(600); h = heard(t).length; p.do('play', { list: 'spotify:playlist:p1', mixed: true }); await until(() => heard(t).length > h && p.now.shuffle, 'Shuffle');
    await open(p, 'liked'); assert.ok(p.rows.length >= 49); h = heard(t).length; p.do('play', { list: 'liked', n: 2, uri: p.rows[2].uri }); await until(() => heard(t).length > h && uri(heard(t).at(-1)) === p.rows[2].uri, 'Liked Songs'); await until(() => !p.now.shuffle, 'in order again'); assert.match(t.sent('me/player/play').at(-1)[3].context_uri, /:collection$/);
    await open(p, 'search:violet'); const songs = p.rows.filter(r => r.kind === 'track'); assert.ok(songs.length > 5); for (const k of ['artist', 'album', 'playlist']) assert.ok(p.rows.some(r => r.kind === k), k); h = heard(t).length; const at = p.rows.indexOf(songs[2]); p.do('play', { list: 'search:violet', n: at, uri: songs[2].uri }); await until(() => heard(t).length > h, 'a song that was found'); await wait(700);
    assert.deepEqual(p.next.slice(0, 2).map(r => r.uri), songs.slice(3, 5).map(r => r.uri), 'and the other songs after it'); const a = p.rows.find(r => r.kind === 'artist'); await open(p, a.uri, a.name); assert.ok(p.rows.every(r => r.kind === 'track')); await open(p, songs.length && p.all.flatMap(v => v.rows ?? []).find(r => r.kind === 'album').uri); assert.ok(p.rows.length && p.list.head.cover, 'an album'); ok(t); await t.stop();
  },
  async strangers() { // nobody without the code gets in, and nothing that comes from outside takes the music down
    const t = await on(); await wait(1500); const bad = await phone(t, Buffer.alloc(32, 8)); await until(() => bad.closed, 'a wrong code'); assert.equal(bad.all.length, 0, 'learns nothing');
    const raw = b => new Promise(o => { const s = connect(t.phone, '127.0.0.1'); let got = 0; s.on('error', () => {}); s.on('data', d => got += d.length); s.on('close', () => o(got)); s.write(b); }); assert.equal(await raw('GET / HTTP/1.1\r\nHost: x\r\n\r\n'), 0, 'a browser gets no answer'); assert.equal(await raw(Buffer.concat([Buffer.from('VOISIFY1'), randomBytes(16), Buffer.from([255, 255, 255, 255])])), 16);
    const p = await phone(t); await until(() => p.now, 'the right code'); const before = cmd(t, 'play').length; const again = connect(t.phone, '127.0.0.1'); again.on('error', () => {}).resume(); let shut = false; again.on('close', () => { shut = true; }); again.write(Buffer.concat([Buffer.from('VOISIFY1'), randomBytes(16)])); await wait(200); again.write(p.sent[0]); await until(() => shut, 'a recorded message is worth nothing');
    for (const x of [['open', { list: 'spotify:playlist:../../me' }], ['open', { list: 5 }], ['play', { list: 'liked', n: 1e15, uri: 'x' }], ['play', { list: 'search:' }], ['seek', { ms: -5 }], ['seek', { ms: 1e300 }], ['volume', { to: 1e9 }], ['jump', { n: 99999, uri: '' }], ['like', {}], ['nonsense', {}]]) p.do(...x); await wait(500);
    p.do('volume', { to: 50 }); await until(() => p.now.volume === 50, 'still works'); assert.ok(cmd(t, 'play').length <= before + 1); const many = []; for (let i = 0; i < 12; i++) many.push(await phone(t)); await wait(600); assert.equal(many.filter(m => m.now).length, 7, 'eight at a time'); many.forEach(m => m.s.destroy()); await wait(300); const q = await phone(t); await until(() => q.now, 'room again');
    await t.click(1093, 35); await wait(400); await t.click(180, 519); await wait(700); await t.click(1066, 207); await until(() => p.closed && q.closed, 'switched off: all are out'); await until(() => t.set().phone === '', 'the code is gone'); const no = await phone(t); await until(() => no.closed, 'nobody listens'); await t.click(1066, 207); await until(() => t.set().phone.length === 43 && t.set().phone !== KEY, 'a new code'); const old = await phone(t); await until(() => old.closed, 'the old code is worth nothing'); assert.equal(old.now, null); const neu = await phone(t, Buffer.from(t.set().phone, 'base64url')); await until(() => neu.now, 'the new one works'); ok(t); await t.stop();
  },
  async away() { // off by default; the player not set up; Spotify answers nothing; VOISIFY closed to the tray
    const t = await start(); await wait(1500); const p = await phone(t); await until(() => p.closed, 'off by default'); assert.equal(p.now, null); ok(t); await t.stop();
    const s = await on({ paired: false }); await wait(1500); const q = await phone(s); await until(() => /setting up the player/.test(q.now?.trouble), 'what is missing'); ok(s); await s.stop();
    const f = await on({ state: { fail: { 'GET me/playlists': () => ({ status: 429, error: 'QUOTA_EXCEEDED' }), 'PUT me/player/play': () => ({ status: 429, error: 'QUOTA_EXCEEDED' }) } } }); await wait(1800); const r = await phone(f); await until(() => r.now, 'news'); r.do('open', { list: 'playlists' }); await until(() => r.list?.error, 'why there is nothing'); r.do('play', { list: 'spotify:playlist:p0' }); await until(() => heard(f).length, 'plays all the same'); await f.click(1244, 35); await until(() => !f.windows(), 'closed to the tray'); r.do('toggle'); await until(() => !r.now.playing, 'pause from the tray'); r.do('open', { list: 'liked' }); await until(() => r.rows.length, 'lists from the tray'); const quiet = r.all.length; await wait(3000); assert.ok(r.all.length - quiet < 3); ok(f); await f.stop();
  },
  async swift() { // the iPhone app's own code: ios/Check/main.swift
    if (!process.env.SWIFT) return console.log('      left out: SWIFT is not set'); const t = await on(); await wait(1800);
    const c = spawn(process.env.SWIFT, [`voisify://pair?k=${KEY}&p=${t.phone}&a=192.0.2.9,127.0.0.1`]); let out = ''; c.stdout.on('data', d => { out += d; }); c.stderr.on('data', d => { out += d; }); const end = new Promise(o => c.on('exit', o));
    await Promise.race([end, until(() => /restart/.test(out), 'the first half', 60000)]); assert.match(out, /restart/, out); assert.equal(heard(t)[0], 1); assert.equal(heard(t).at(-1), 4);
    t.proc.kill(); await wait(300); c.stdin.write('gone\n'); await wait(1500); const again = t.again(); c.stdin.write('back\n'); assert.equal(await end, 0, out); assert.match(out, /ok/); again.kill(); await t.stop();
  },
};
const only = process.argv.slice(2);
for (const [n, f] of Object.entries(tests)) if (!only.length || only.includes(n)) try { await f(); console.log('ok   ', n); } catch (e) { process.exitCode = 1; console.log('FAIL ', n, e.stack.split('\n').slice(0, 9).join('\n')); }
process.exit();
