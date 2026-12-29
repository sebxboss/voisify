#!/usr/bin/env node
// Stands in for Spotify's Soloist: same command line and socket messages, no sound, and all the bad habits the real one may have:
// it confirms late and in odd order, sends empty reports between songs, buffers, writes unreadable log lines and dies without a reader.
import { createServer } from 'node:net'; import { createHash } from 'node:crypto'; import { writeFileSync, appendFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeSync } from 'node:fs'; import { track } from './fake-spotify.mjs';
const a = process.argv.slice(2), opt = n => a[a.indexOf(n) + 1], data = opt('--data-dir'), T = process.env.VOISIFY_TEST_DIR, log = (...x) => appendFileSync(T + '/soloist.log', JSON.stringify(x) + '\n');
const times = (...x) => appendFileSync(T + '/times.log', Date.now() % 100000 + ' ' + x.join(' ') + '\n');
const flag = n => existsSync(`${T}/${n}`), once = n => { if (!flag(n)) return false; rmSync(`${T}/${n}`); return true; };
mkdirSync(data, { recursive: true });
if (a[0] === 'setup-api-key') { const k = readFileSync(0, 'utf8').trim(); log('key', k, a.includes(k)); writeFileSync(data + '/credentials', ''); process.exit(0); }
log('start', a);
const speak = b => { try { writeSync(1, b); } catch (e) { log('died', 'nobody reads the log'); process.exit(141); } };
speak('2026-12-26 21:30:22.100: soloist 9.9.9 (fake)\n2026-12-26 21:30:22.106: ready, device_name=VOISIFY device_id=d9\n');
if (flag('expired')) process.exit(10);
if (flag('no-key')) { console.error('Error: API key setup is incomplete. Run soloist setup-api-key with the same --data-dir, or supply --api-key.'); process.exit(1); }
const s = { status: 'idle', n: null, pos: 0, at: Date.now(), volume: +opt('--initial-volume'), active: false, shuffle: flag('mixed'), repeat: 'off', queue: [], context: '', list: [], i: 0 }, socks = new Set();
let ready = false; setTimeout(() => { ready = true; all(auth()); }, 500); // a stored session takes a moment to come back
const ent = (uri, type, name, more = {}) => ({ uri, entity_type: type, decorations: { identity: { name }, ...more } });
const item = n => { const t = track(n); return ent(t.uri, 'track', t.name, { visual_identity: { cover: t.album.images.map(i => ({ url: i.url.replace('https://i.scdn.co', process.env.VOISIFY_TEST_SERVER + '/img'), size: { 640: 'large', 300: 'default', 64: 'small' }[i.width] })) }, parent: { entity: ent(t.album.uri, 'album', t.album.name) }, creators: t.artists.map(x => ({ entity: ent(x.uri, 'artist', x.name) })), playback: { duration_ms: t.duration_ms } }); };
const moving = () => s.status === 'playing', pos = () => ({ position_ms: s.pos, timestamp_ms: s.at, speed: moving() ? 1 : 0 }); // the anchor may be old: that is how the real one reports
const now = () => moving() ? s.pos + Date.now() - s.at : s.pos;
const paired = () => ready && flag('paired');
const state = (more = {}) => ({ type: 'playback_state', status: s.status, is_active: s.active, volume: s.volume, audio_quality: { tier: 'lossless', source_bit_depth: 24 }, item: s.n == null ? {} : item(s.n), context: s.context ? ent(s.context, 'playlist', 'Ranked grind') : {}, position: pos(), options: { shuffle: s.shuffle, repeat: s.repeat }, ...more });
// the songs of what plays now; shuffled, every seventh comes next; after the last one Spotify goes on with songs of its own
const ahead = k => s.shuffle && s.list.length > 1 ? (s.i + 7 * k) % s.list.length : s.i + k, song = i => s.list[i] ?? 300 + i;
const play = (list, i, at, fixed) => { s.list = list; s.i = 0; s.i = s.shuffle && !fixed ? ahead(1) : i; begin(song(s.i), at); };
const queue = () => ({ type: 'queue_changed', previous: s.i > 0 ? [{ source: 'context', item: item(song(s.i - 1)) }] : [], upcoming: s.n == null ? [] : [...s.queue.map(n => ({ source: 'queue', item: item(n) })), ...[1, 2, 3, 4, 5, 6, 7, 8].map(k => ({ source: s.list[ahead(k)] == null ? 'autoplay' : 'context', item: item(song(ahead(k))) }))] });
const frame = (o, k = 1) => { const b = Buffer.from(typeof o === 'string' ? o : JSON.stringify(o)), h = b.length < 126 ? Buffer.from([128 | k, b.length]) : b.length < 65536 ? Buffer.from([128 | k, 126, b.length >> 8, b.length & 255]) : Buffer.from([128 | k, 127, 0, 0, 0, 0, b.length >>> 24, b.length >> 16 & 255, b.length >> 8 & 255, b.length & 255]); return Buffer.concat([h, b]); };
const all = o => { times('>', o.type, o.status ?? '', o.position ? [Math.round(o.position.position_ms), o.position.timestamp_ms % 100000, o.position.speed] : '', o.item?.uri?.slice(-3) ?? ''); if (!flag('hang')) socks.forEach(c => c.write(frame(o))); };
const auth = () => ({ type: 'auth_state', logged_in: paired(), is_active: s.active, device_name: opt('--device-name') });
const anchor = p => { s.pos = p; s.at = Date.now(); };
let turn = 0;
function begin(n, at = 0, queued) { // a new song, the way the real player tells about it: piece by piece
  const mine = ++turn, was = s.active, slow = flag('slow') ? 8500 : 120; s.active = true;
  all(state({ status: 'playing', is_active: was })); // still the old song, still the old device
  all({ type: 'playback_state', status: 'buffering', is_active: was, item: {}, position: { position_ms: 0, timestamp_ms: Date.now(), speed: 0 }, options: { shuffle: s.shuffle, repeat: s.repeat } });
  s.n = n; s.status = 'buffering'; anchor(at); log('song', n);
  speak(Buffer.from([0x50, 0x6c, 0x61, 0x79, 0x20, 0x22, 0xe3, 0xff, 0xfe, 0x22, 0x0a])); // Play "\xe3\xff\xfe"
  setTimeout(() => { if (mine === turn) { all({ type: 'track_changed', item: { uri: track(n).uri, entity_type: 'track', decorations: {} } }); all(state({ is_active: was })); } }, 40);
  setTimeout(() => { if (mine !== turn) return; all(state({ is_active: was })); s.status = 'playing'; anchor(at); all({ type: 'playback_changed', status: 'playing' }); all({ type: 'position_sync', position: pos() }); if (!was) setTimeout(() => all({ type: 'device_changed', is_active: true, device_name: opt('--device-name') }), 60); else all(state()); all(queue()); }, slow);
}
const next = () => { const q = s.queue.shift(); if (q == null) s.i = ahead(1); begin(q ?? song(s.i)); };
function run(m, c) {
  if (flag('hang')) return;
  times('<', m.command, m.uri ?? m.position_ms ?? '');
  if (m.command !== 'get_auth_state') log('cmd', m.command, m.uri ?? m.volume ?? m.position_ms ?? m.enabled ?? null);
  const say = o => c.write(frame(o)), done = () => say({ type: 'command_result', command: m.command });
  if (m.command === 'get_auth_state') return say(auth()); if (!paired()) return say({ type: 'error', message: 'command requires authentication' });
  switch (m.command) {
    case 'get_state': return say(state()); case 'get_queue': return say(queue());
    case 'activate': done(); if (!s.active) setTimeout(() => { if (s.active) return; if (s.n == null && !flag('fresh')) { s.n = 6; s.list = Array.from({ length: 50 }, (_, i) => 6 + i); s.i = 0; s.status = 'paused'; anchor(30000); } s.active = true; all({ type: 'device_changed', is_active: true, device_name: opt('--device-name') }); }, 150); return;
    case 'play': done(); if (once('deaf')) return; if (m.uri) { const t = m.uri.match(/track:t(\d+)/); s.context = m.uri; if (t) return play([+t[1]], 0, 0, true); fetch(process.env.VOISIFY_TEST_SERVER + '/behind/' + encodeURIComponent(m.uri)).then(r => r.json()).then(l => play(l, 0, 0)); return; } if (s.n == null) return say({ type: 'error', message: 'nothing to play' }); anchor(now()); s.status = 'playing'; s.active = true; break;
    case 'pause': done(); all(state()); anchor(now()); s.status = 'paused'; return setTimeout(() => { all({ type: 'playback_changed', status: 'paused' }); all({ type: 'position_sync', position: pos() }); all(state()); }, 60);
    case 'skip_next': done(); return next(); case 'skip_prev': done(); if (now() <= 3000 && s.i > 0) s.i--; return begin(song(s.i));
    case 'seek': done(); all(state()); anchor(m.position_ms); return setTimeout(() => all({ type: 'position_sync', position: pos() }), 80);
    case 'set_volume': done(); s.volume = m.volume; return all({ type: 'volume_changed', volume: s.volume });
    case 'set_shuffle': s.shuffle = m.enabled; break; case 'set_repeat_track': s.repeat = m.enabled ? 'track' : 'off'; break; case 'set_repeat_context': s.repeat = m.enabled ? 'context' : s.repeat === 'track' ? 'track' : 'off'; break;
    case 'add_to_queue': done(); s.queue.push(+m.uri.match(/t(\d+)$/)[1]); return all(queue());
    default: return say({ type: 'error', message: 'unknown command' });
  }
  done(); all({ type: 'options_changed', options: { shuffle: s.shuffle, repeat: s.repeat } }); all(state());
}
const srv = createServer(c => {
  let b = Buffer.alloc(0), up = false; c.on('error', () => {}); c.on('close', () => socks.delete(c));
  c.on('data', d => { b = Buffer.concat([b, d]);
    if (!up) { const i = b.indexOf('\r\n\r\n'); if (i < 0) return; log('connected'); const k = b.toString('latin1').match(/Sec-WebSocket-Key: (.*)\r/)[1]; b = b.subarray(i + 4); up = true; c.write('HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ' + createHash('sha1').update(k + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11').digest('base64') + '\r\n\r\n'); socks.add(c); if (flag('hang')) return; c.write(frame(auth())); if (paired()) c.write(frame(state())); c.write(frame('hi', 9)); }
    while (b.length >= 6) { let n = b[1] & 127, o = 2; if (n === 126) { n = b.readUInt16BE(2); o = 4; } if (b.length < o + 4 + n) return; const k = b.subarray(o, o + 4), p = Buffer.from(b.subarray(o + 4, o + 4 + n).map((x, i) => x ^ k[i % 4])), op = b[0] & 15; b = b.subarray(o + 4 + n); if (op === 1) run(JSON.parse(p), c); if (op === 10) log('pong', String(p)); if (op === 8) c.end(); } });
}).listen(0, '127.0.0.1', () => writeFileSync(data + '/ws.port', String(srv.address().port)));
const parent = process.ppid; // ends with the VOISIFY that started it
let was = false; setInterval(() => {
  if (process.ppid !== parent) process.exit();
  if (paired() !== was) { was = paired(); all(auth()); }
  if (once('die')) { log('died', 'told to'); process.exit(3); }
  if (once('drop')) { log('dropped'); socks.forEach(c => c.destroy()); }
  for (const [f, left] of [['near', 2200], ['soon', 8500]]) if (once(f)) { anchor(track(s.n).duration_ms - left); all({ type: 'position_sync', position: pos() }); } // the song is almost over
  if (once('phone')) { s.active = false; s.status = 'paused'; anchor(now()); all({ type: 'device_changed', is_active: false, device_name: 'x' }); }
  if (moving() && now() >= track(s.n).duration_ms) next();
}, 50);
// the test takes the role of Spotify's servers: a play request there reaches the player here
setInterval(() => { try { const f = T + '/api-play', x = readFileSync(f, 'utf8'); if (x) { writeFileSync(f, ''); if (once('deaf-servers')) return; const [list, i, at, ctx, fixed] = JSON.parse(x); s.context = ctx || ''; play(list, i, at, fixed); } } catch {} }, 50);
