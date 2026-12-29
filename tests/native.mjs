// node tests/native.mjs [name…]   needs Xvfb, xdotool, ImageMagick and Playwright (only to draw the invented covers once)
import assert from 'node:assert/strict'; import { writeFileSync, rmSync, existsSync, readFileSync } from 'node:fs'; import { start, wait } from './bench.mjs'; import { artist } from './fake-spotify.mjs';
const DOCK = { home: 436, discover: 530, library: 625, liked: 732, search: 840 };
const until = async (f, what, ms = 6000) => { for (const t = Date.now(); Date.now() - t < ms; await wait(60)) { const v = f(); if (v) return v; } assert.fail('timed out: ' + what); };
const cmd = (t, c) => t.cmds().filter(l => l[0] === 'cmd' && l[1] === c).map(l => l[2]);
const ok = t => { assert.equal(t.code(), null, t.err()); assert.ok(!/panick/.test(t.err()), t.err()); };
const tests = {
  async home() {
    const pins = [0, 1, 2].map(i => ({ id: `p${i}`, uri: `spotify:playlist:p${i}`, name: ['Ranked grind', 'Late night phonk', 'Focus mode'][i], owner: 'Aki', image: '' }));
    const t = await start({ settings: { pins } }); await wait(3000); t.shot('home'); assert.deepEqual(cmd(t, 'activate').length, 1, 'becomes the device on start'); assert.equal(cmd(t, 'play').length, 0, 'without starting music');
    await t.click(525, 372); await wait(300); assert.equal(cmd(t, 'play').length, 1);
    await t.click(590, 372); await t.click(460, 372); await t.click(418, 372); await t.click(632, 372); await wait(300); assert.equal(cmd(t, 'skip_next').length, 1); assert.equal(cmd(t, 'skip_prev').length, 1); assert.deepEqual(cmd(t, 'set_shuffle'), [true]); assert.deepEqual(cmd(t, 'set_repeat_context'), [true]);
    await wait(400); await t.click(656, 321); await wait(200); const s = cmd(t, 'seek').at(-1); assert.ok(s > 70000 && s < 130000, `seek ${s}`);
    await t.click(816, 372); await until(() => cmd(t, 'set_volume').at(-1) > 20 && cmd(t, 'set_volume').at(-1) < 32, 'volume');
    t.move(830, 372); await wait(100); await t.wheel(-1, 2); await until(() => cmd(t, 'set_volume').at(-1) > 30, 'wheel volume');
    await t.click(736, 372); await until(() => t.sent('me/library').length === 1, 'heart');
    t.move(640, 600); await t.wheel(1, 7); await wait(700); t.shot('home-2'); await t.wheel(1, 12); await wait(700); t.shot('home-3');
    await wait(500); const v = t.set().volume; assert.ok(v > 25 && v < 45, 'volume is remembered'); console.log('      home memory', t.mem(), 'MB'); ok(t); await t.stop();
  },
  async pages() {
    const t = await start(); await wait(1500);
    for (const p of ['discover', 'library', 'liked']) { await t.click(DOCK[p], 35); t.move(640, 780); await wait(1500); t.shot(p); }
    t.move(640, 500); await t.wheel(1, 70); await wait(1500); await t.wheel(1, 60); await wait(1200); assert.deepEqual(t.sent('me/tracks').map(l => +l[2].offset), [0, 50, 100]);
    await t.wheel(-1, 160); await wait(800); t.move(300, 230); await wait(200); await t.click(80, 399); const play = await until(() => t.sent('me/player/play').at(-1), 'song starts'); assert.equal(play[2].device_id, 'd9'); assert.match(play[3].context_uri, /^spotify:user:.+:collection$/); assert.equal(play[3].offset.position, 0);
    await wait(500); t.shot('playing');
    await t.click(DOCK.library, 35); await wait(600); await t.click(140, 260); await wait(1200); t.shot('playlist'); await t.click(80, 521); await wait(700); assert.equal(t.sent('me/player/play').at(-1)[3].context_uri, 'spotify:playlist:p0');
    await t.click(70, 97); await wait(500); await t.click(385, 131); await wait(900); t.shot('library-artists'); await t.click(140, 260); await wait(1500); t.shot('artist'); t.move(640, 500); await t.wheel(1, 8); await wait(700); await t.click(140, 420); await wait(1000); t.shot('album'); ok(t); await t.stop();
  },
  async search() {
    const t = await start(); await wait(1200); await t.click(DOCK.search, 35); await t.type('violet'); await wait(1500); t.shot('search'); assert.equal(t.sent('search').at(-1)[2].q, 'violet');
    await t.key('ctrl+k'); await t.type('gam'); await wait(900); t.shot('palette'); await t.key('Escape'); await wait(200);
    await t.key('ctrl+k'); await t.type('settings'); await wait(500); await t.key('Return'); await wait(500); t.shot('settings'); t.move(640, 500); await t.wheel(1, 14); await wait(700); t.shot('settings-2'); await t.wheel(1, 30); await wait(700); t.shot('settings-3'); ok(t); await t.stop();
  },
  async customize() {
    const t = await start({ settings: { tone: 'Custom', custom: [255, 122, 61], corners: 0, back: 'Haze', cover: 80, mini_on_home: true, time_left: true, rows: [['Most Played', true], ['Jump Back In', false], ['Recently Played', true]] } }); await wait(2500); t.shot('custom');
    await t.key('ctrl+k'); await t.type('settings'); await t.key('Return'); await wait(500); await t.click(655, 236); await wait(900); t.shot('custom-settings'); const s = t.set(); assert.equal(s.tone, 'Purple'); assert.equal(s.rows.length, 8); assert.equal(s.rows[0][0], 'Most Played'); ok(t); await t.stop();
  },
  async sort() { // the songs of a list by title, artist, album, date and length; the music follows
    const all = [...Array(120).keys()].filter(i => i !== 3), uris = l => l.slice(0, 100).map(i => `spotify:track:t${i}`), last = t => t.sent('me/player/play').at(-1)[3];
    const t = await start(); await wait(1500); await t.click(DOCK.library, 35); await wait(600); await t.click(140, 260); await wait(1200); t.shot('sort-off');
    const n = t.sent('playlists/p0/items').length; assert.equal(n, 1, 'an unsorted list is fetched as far as it is seen');
    await t.click(1167, 401); await until(() => t.sent('playlists/p0/items').length === 3, 'the whole list is fetched'); await wait(600); t.shot('sort-length');
    await t.click(356, 327); await until(() => last(t)?.uris, 'starts'); const ms = i => 151000 + (i * 7919) % 160000; assert.deepEqual(last(t).uris, uris([...all].sort((a, b) => ms(a) - ms(b) || a - b))); assert.equal(last(t).context_uri, undefined);
    await t.click(1101, 401); await wait(500); t.shot('sort-added'); await t.click(80, 521); await wait(600); const day = i => i * 37 % 120, added = [...all].sort((a, b) => day(b) - day(a)); assert.deepEqual(last(t).uris, uris(added.slice(1)), 'from the second row on');
    await t.click(792, 401); await wait(1500); assert.deepEqual(Object.values(t.set().sorts), [[4, false]]); await t.click(80, 463); await wait(500); assert.deepEqual(last(t).uris, uris([...added].reverse()));
    await t.click(858, 401); await wait(1500); assert.deepEqual(t.set().sorts, {}); await t.click(80, 521); await wait(500); assert.equal(last(t).context_uri, 'spotify:playlist:p0'); assert.equal(last(t).offset.position, 1); ok(t); await t.stop();
    const s = await start({ size: [900, 640], settings: { side: 2, sorts: { liked: [1, false] } } }); await wait(1800); await s.click(514, 35); await wait(1800); s.shot('sort-slim'); ok(s); await s.stop();
  },
  async edit() { // a playlist of one's own: move, add, take out; changes made elsewhere arrive by themselves
    const AGREE = t => writeFileSync(t.dir + '/browser', `#!/bin/bash\nexport no_proxy=127.0.0.1\nst=$(sed -n 's/.*[?&]state=\\([^&]*\\).*/\\1/p' <<<"$1")\nsleep 0.5\ncurl -s "http://127.0.0.1:43127/callback?code=AQ123&state=$st" > /dev/null\n`, { mode: 0o755 });
    const t = await start({ beat: 1000 }), songs = (n = 0) => t.api.kept(n).songs, sent = m => t.api.log.filter(l => l[0] === m && l[1] === 'playlists/p0/items'); await wait(1500);
    await t.click(DOCK.library, 35); await wait(600); await t.click(140, 260); await wait(1200); t.shot('edit');
    await t.drag(400, 463, 400, 590, () => t.shot('edit-drag')); await until(() => sent('PUT').length === 1, 'the song moves'); assert.deepEqual(sent('PUT')[0][3], { range_start: 0, insert_before: 4, range_length: 1, snapshot_id: 'v1' }); assert.deepEqual(songs().slice(0, 6), [1, 2, null, 0, 4, 5]);
    await wait(300); t.shot('edit-moved'); await t.drag(400, 579, 400, 440); await t.drag(400, 695, 400, 520); await until(() => sent('PUT').length === 3, 'one after the other'); await wait(400); assert.deepEqual(songs().slice(0, 7), [0, 5, 1, 2, null, 4, 6]); assert.equal(t.api.stale, undefined, 'each counts from the one before');
    await t.click(80, 521); await until(() => t.sent('me/player/play').at(-1)?.[3].offset?.position === 1, 'plays from the new place');
    // more songs, several in a row
    await t.click(658, 327); await wait(700); t.shot('edit-find'); await t.type('violet'); await wait(1500); t.shot('edit-found'); const n = songs().length; await t.click(640, 200); await until(() => songs().length === n, 'one that is in the list is not added twice');
    t.api.kept(0).songs = songs().filter(i => i !== 4 && i !== 5); t.api.kept(0).v++; const seen = sent('GET').length; await until(() => sent('GET').length > seen, 'a change made in Spotify is noticed', 9000); await wait(900); t.shot('edit-elsewhere');
    await t.click(640, 305); await until(() => songs().at(-1) === 4, 'added at the end'); await t.click(640, 357); await until(() => songs().at(-1) === 5, 'and another'); await wait(300); t.shot('edit-added'); await t.key('Escape'); await wait(300);
    await t.click(400, 463, 3); await wait(300); t.shot('edit-menu'); await t.click(500, 285); await until(() => sent('DELETE').length === 1, 'taken out'); assert.ok(!songs().includes(0)); await wait(500);
    // into a list from anywhere
    await t.click(DOCK.liked, 35); await wait(900); await t.click(400, 457, 3); await wait(300); await t.click(500, 590); await wait(600); t.shot('edit-into'); await t.type('late'); await wait(300); await t.key('Return'); await until(() => songs(1).at(-1) === 1, 'in the other list'); ok(t); await t.stop();
    // a sign-in from before: Spotify is asked once, then the wish is carried out
    const o = await start({ state: { scope: 'user-library-read playlist-read-private' } }); AGREE(o); await wait(1500); await o.click(DOCK.library, 35); await wait(600); await o.click(140, 260); await wait(1200); await o.drag(400, 463, 400, 590);
    await until(() => o.api.kept(0).v === 2, 'allowed and moved'); assert.deepEqual(o.api.kept(0).songs.slice(0, 5), [1, 2, null, 0, 4]); assert.match(o.opened(), /playlist-modify-private/); await wait(500); o.shot('edit-allowed'); assert.equal(o.set().signed_in, true); ok(o); await o.stop();
    const f = await start({ state: { fail: { 'PUT playlists/p0/items': () => ({ status: 502, error: 'x' }) } } }); await wait(1500); await f.click(DOCK.library, 35); await wait(600); await f.click(140, 260); await wait(1200); f.shot('edit-before'); await f.drag(400, 463, 400, 590); await wait(1500); f.shot('edit-failed'); ok(f); await f.stop();
  },
  async credits() { // the last line of Settings leads to Discord
    const t = await start({ settings: { side: 1 } }); await wait(2500); await t.key('ctrl+k'); await t.type('settings'); await t.key('Return'); await wait(700); t.move(768, 492); for (let i = 0; i < 5; i++) await t.wheel(1, 10); await wait(900);
    await t.click(566, 676); await until(() => t.has('opened') && readFileSync(t.dir + '/opened', 'utf8').includes('https://discord.gg/qf75pp4BBE'), 'the link opens'); ok(t); await t.stop();
  },
  async extras() { // what is new in 2.1: Up next, right click, mixes, mini window, big screen
    const now = t => t.now().at(-1), t = await start(); await wait(2000); await t.key('space'); await wait(700);
    await t.click(1030, 380); await until(() => now(t).name === 'Gravity Assist' && now(t).playing && !now(t).waiting, 'a song in Up next is a click away'); await wait(300);
    await t.key('q'); await wait(400); t.shot('queue'); await t.key('q'); await wait(300);
    await t.click(732, 35); await wait(900); await t.click(400, 457, 3); await wait(250); t.shot('menu'); await t.click(500, 514); await until(() => cmd(t, 'add_to_queue')[0] === 'spotify:track:t1', 'Play next'); await t.key('ctrl+Right'); await until(() => now(t).name === 'Glass', 'and it does');
    await t.click(436, 35); await wait(400); t.move(640, 600); await t.wheel(1, 6); await wait(700); t.shot('mixes'); await t.click(180, 110); await until(() => t.sent('me/player/play').at(-1)?.[3].uris?.length > 10, 'a mix starts');
    await t.key('ctrl+m'); await wait(900); t.shot('mini-window'); await t.click(987, 713); await wait(300); assert.equal(now(t).playing, false, 'buttons work in the mini window'); await t.key('ctrl+m'); await wait(700); await t.key('F11'); await wait(700); t.shot('big'); await t.key('Escape'); await wait(400);
    await t.click(1093, 35); await wait(500); await t.click(230, 328); await wait(400); await t.click(947, 450); await wait(300); t.shot('sleep'); assert.deepEqual(t.set().size, [1280, 820], 'the mini window does not change the size of the real one'); ok(t); await t.stop();
  },
  async quota() { // Spotify answers only so many questions, per kind; the rest has to go on
    const reqs = t => t.api.log.filter(l => l[0] !== 'TOKEN' && !l[1].startsWith('/img')), t = await start(); await wait(3000); const first = reqs(t).length; console.log('      start:', first, 'requests:', reqs(t).map(l => l[1]).join(', ')); assert.ok(first <= 9);
    await wait(5000); assert.equal(reqs(t).length, first, 'idling asks nothing'); await t.click(DOCK.library, 35); await wait(900); await t.click(140, 260); await wait(1200); let n = reqs(t).length; await t.click(70, 97); await wait(500); await t.click(140, 260); await wait(900); await t.click(436, 35); await wait(600); assert.equal(reqs(t).length, n, 'what was seen is remembered');
    const no = () => ({ status: 429, error: 'QUOTA_EXCEEDED', headers: { 'retry-after': '7200' } }); t.api.fail = { 'GET playlists/p0/items': no, 'GET playlists/p1/items': no, 'GET playlists/p1': no };
    await t.click(DOCK.library, 35); await wait(500); await t.click(140, 260); await wait(700); await t.click(1196, 326); await wait(900); t.shot('quota-old'); // asked for again, refused, still there
    await t.click(70, 97); await wait(400); await t.click(340, 260); await wait(900); t.shot('quota-new'); await t.click(355, 326); await until(() => t.now().at(-1).playing && !t.now().at(-1).waiting, 'plays without an answer'); await wait(900); t.shot('quota-playing');
    n = reqs(t).length; await t.click(70, 97); await wait(300); await t.click(DOCK.liked, 35); await wait(900); assert.ok(reqs(t).slice(n).some(l => l[1] === 'me/tracks'), 'other kinds of questions are still answered'); assert.equal(reqs(t).filter(l => l[1] === 'playlists/p1/items').length <= 1, true, 'and a refusal is not asked about again'); ok(t); await t.stop();
  },
  async refused() { // the first start with a key that may not ask anything: no row of excuses, everything on the screen plays
    const no = () => ({ status: 429, error: 'QUOTA_EXCEEDED', headers: { 'retry-after': '7200' } }), t = await start({ size: [1506, 1030], state: { fail: { all: no } } }); await wait(3500); t.shot('refused'); t.move(700, 700); await t.wheel(1, 9); await wait(1500); t.shot('refused-2'); await t.wheel(1, 12); await wait(1200); t.shot('refused-3'); await t.wheel(-1, 30); await wait(700);
    const quiet = () => assert.ok(!t.now().some(l => /quota|questions/.test(l.said || '')), 'no excuses'), plays = why => until(() => t.now().at(-1).playing && !t.now().at(-1).waiting, why); let k = cmd(t, 'play').length; await t.click(150, 830); await until(() => cmd(t, 'play').length > k, 'a click on a cover plays it'); assert.match(cmd(t, 'play').at(-1), /^spotify:playlist:37i9/); await plays('with sound'); quiet();
    for (const [n, p] of [['library', DOCK.library + 113], ['liked', DOCK.liked + 113], ['discover', DOCK.discover + 113]]) { await t.click(p, 35); await wait(1500); t.shot('refused-' + n); } quiet(); const asked = t.api.log.filter(l => l[0] === 'GET').length; await wait(4000); assert.ok(t.api.log.filter(l => l[0] === 'GET').length - asked <= 1, 'and does not go on asking'); ok(t); await t.stop();
    const f = await start({ size: [1506, 1030], state: { fail: { all: no }, noPreviews: true } }); await wait(3500); f.shot('refused-bare'); await f.key('ctrl+k'); await f.type('heavy'); await wait(400); f.shot('refused-palette'); ok(f); await f.stop();
  },
  async found() { // searching with a used-up quota: other ways to the same songs, and they play
    const no = () => ({ status: 429, error: 'QUOTA_EXCEEDED', headers: { 'retry-after': '7200' } }), t = await start(); await wait(2500); t.api.fail = { 'GET search': no, 'PUT me/player/play': no };
    await t.click(DOCK.search, 35); await t.type('mara kessler'); await wait(2500); t.shot('found'); assert.equal(t.api.log.filter(l => l[0] === 'TITLES').length, 1); assert.equal(t.api.log.find(l => l[0] === 'TITLES')[3], 'VOISIFY'); assert.equal(t.sent('search').length, 1, 'Spotify is asked once');
    await t.click(80, 256); await until(() => cmd(t, 'play').includes('spotify:track:t8'), 'the first one plays'); await until(() => t.now().at(-1).playing && !t.now().at(-1).waiting, 'with sound'); await t.key('ctrl+Right'); await until(() => cmd(t, 'play').at(-1) === 'spotify:track:t9', 'and the next one after it');
    await t.key('ctrl+k'); await wait(200); await t.type('ranked'); await wait(2200); t.shot('found-known'); await t.key('Escape'); await wait(200); await t.click(DOCK.library, 35); await wait(300); await t.click(DOCK.search, 35); await wait(300); await t.click(300, 132, 1); await t.key('ctrl+a'); await t.type('https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=1'); await wait(2200); t.shot('found-link');
    await t.key('ctrl+a'); await t.type('qqzzx'); await wait(2200); t.shot('found-nothing'); await t.click(DOCK.discover, 35); await wait(500); await t.click(110, 200); await wait(2500); t.shot('found-mood'); assert.equal(t.sent('search').length <= 3, true, JSON.stringify(t.sent('search').map(l => l[2].q))); ok(t); await t.stop();
  },
  async mute() { // the other search does not answer: say so, never "nothing found", and get there in the end
    const no = () => ({ status: 429, error: 'QUOTA_EXCEEDED', headers: { 'retry-after': '7200' } }), t = await start({ state: { mute: true } }); await wait(2000); t.api.fail = { 'GET search': no };
    await t.click(DOCK.search, 35); await t.type('mara kessler'); await wait(3500); t.shot('mute'); const asked = () => t.api.log.filter(l => l[0] === 'MUTE').length, n = asked(); assert.ok(n >= 3 && n <= 9, `asked ${n} times`); await wait(3000); assert.equal(asked(), n, 'and then it waits');
    t.api.mute = false; await until(() => t.api.log.some(l => l[0] === 'WAYS'), 'tries again by itself', 15000); await wait(900); t.shot('mute-over'); await t.click(80, 256); await until(() => t.sent('me/player/play').at(-1)?.[3]?.uris?.[0] === 'spotify:track:t8' || cmd(t, 'play').includes('spotify:track:t8'), 'and it plays'); ok(t); await t.stop();
  },
  async words() { // lyrics: lit line by line, a click jumps, and every other case says what it is
    const t = await start({ state: { words: 'timed' } }); await wait(1800); await t.key('space'); await wait(500); assert.equal(t.api.log.filter(l => l[0] === 'LYRICS').length, 0, 'nothing is asked before somebody wants to read'); await t.key('t'); await wait(1500); t.shot('words');
    const l = t.api.log.filter(l => l[0] === 'LYRICS'); assert.equal(l.length, 1); assert.deepEqual(Object.keys(l[0][2]).sort(), ['album_name', 'artist_name', 'duration', 'track_name']); assert.ok(!/@|gmail/.test(l[0][3]), l[0][3]);
    await t.click(700, 480); const s = await until(() => cmd(t, 'seek').at(-1), 'a line is a place in the song'); assert.ok((s - 8000) % 4500 === 0, `${s}`); await wait(900); t.shot('words-2'); t.move(700, 400); await t.wheel(1, 6); await wait(600); t.shot('words-3'); await t.key('F11'); await wait(500); await t.key('t'); await wait(900); t.shot('words-big'); await t.key('Escape'); await wait(300);
    for (const k of ['words', 'plain', 'none', 'missing', 'down']) { t.api.words = k; await t.key('ctrl+Right'); await wait(1300); t.shot('words-' + k); } ok(t); await t.stop();
  },
  async devices() { // the music can move to a phone or TV, and back
    const t = await start(); await wait(1800); await t.key('space'); await wait(500); await t.key('d'); await wait(900); t.shot('devices'); assert.equal(t.sent('me/player/devices').length, 1);
    await t.click(1060, 692); await until(() => t.sent('me/player').some(l => l[0] === 'PUT'), 'moves'); const p = t.sent('me/player').filter(l => l[0] === 'PUT').at(-1)[3]; assert.equal(p.play, true); assert.ok(['d1', 'd2', 'd3'].includes(p.device_ids[0]), JSON.stringify(p)); await wait(1500); t.shot('devices-2'); ok(t); await t.stop();
  },
  async gaming() { // Gaming Mode shows what it does, and leaves the CPU alone
    const t = await start(); await wait(2500); await t.key('space'); await wait(600); const before = +t.mem(); await t.click(1016, 35); await wait(2300); t.shot('gaming'); const after = +t.mem(), f = t.frames(); await wait(4000); const n = t.frames() - f; console.log(`      ${before} -> ${after} MB, ${n} pictures in 4 s`);
    await t.click(1093, 35); await wait(700); t.shot('gaming-settings'); await t.click(436, 35); await wait(300); await t.click(1016, 35); await wait(700); t.shot('gaming-off'); ok(t); await t.stop();
  },
  async foryou() { // songs from artists close to the ones you play, and something for those who never played anything
    for (const [name, state] of [['foryou', { fail: { 'GET me/top/artists': () => ({ items: [7, 4].map(artist) }), 'GET me/player/recently-played': () => ({ items: [] }), 'GET me/top/tracks': () => ({ items: [] }) } }], ['foryou-new', { fail: Object.fromEntries(['GET me/top/artists', 'GET me/top/tracks', 'GET me/player/recently-played'].map(k => [k, () => ({ items: [] })]).concat([['GET me/following', () => ({ artists: { items: [] } })]])) }]]) {
      const t = await start({ state, settings: { rows: [['Jump Back In', false], ['Mixes for You', false], ['Recommended for You', true]] } }); await wait(2600); t.move(640, 700); await t.wheel(1, 3); await wait(900); t.shot(name); console.log('     ', name, t.sent('search').map(l => l[2].q).join(' | '));
      const n = t.sent('me/player/play').length; await t.click(140, 210); await until(() => t.sent('me/player/play').length > n, 'a card plays'); if (name !== 'foryou') assert.ok(t.sent('me/player/play').at(-1)[3].uris.length > 1, 'and the others follow'); ok(t); await t.stop(); }
  },
  async flight() { // the small player opens up into the window, and the window into the whole screen
    const t = await start(); await wait(2200); await t.key('space'); await wait(500); await t.key('ctrl+m'); await wait(1300); t.shot('small');
    const film = async (key, name, at) => { const go = Date.now(); t.key(key); for (const [n, ms] of at.entries()) { await wait(Math.max(0, go + ms - Date.now())); t.shot(`${name}-${n}`); } };
    const f = t.frames(); await film('ctrl+m', 'open', [140, 260, 420, 1100]); console.log('      pictures while opening:', t.frames() - f); await t.key('ctrl+m'); await wait(900); t.shot('small-2'); await t.key('ctrl+m'); await wait(900); await film('F11', 'whole', [140, 260, 900]); await t.key('Escape'); await wait(800); assert.deepEqual(t.set().size, [1280, 820]); ok(t); await t.stop();
  },
  async login() {
    const t = await start({ signedIn: false, key: false, paired: false }); await wait(700); t.shot('login'); assert.equal(t.cmds().length, 0);
    writeFileSync(t.dir + '/browser', `#!/bin/bash\nexport no_proxy=127.0.0.1\nst=$(sed -n 's/.*[?&]state=\\([^&]*\\).*/\\1/p' <<<"$1")\nsleep 0.5\ncurl -s -o /dev/null "http://127.0.0.1:43127/callback?code=evil&state=guess"\ncurl -s "http://127.0.0.1:43127/callback?code=AQ123&state=$st" > ${t.dir}/answer\n`, { mode: 0o755 });
    await t.click(800, 514); await t.type('nope'); await t.click(620, 593); await wait(300); t.shot('login-error'); await t.click(800, 514); await t.key('ctrl+a'); await t.type('b'.repeat(32)); await t.key('Return');
    await until(() => t.api.log.some(l => l[0] === 'TOKEN'), 'token'); const u = new URL(t.opened().trim()), tok = t.api.log.find(l => l[0] === 'TOKEN')[1]; const { createHash } = await import('node:crypto');
    assert.equal(createHash('sha256').update(tok.code_verifier).digest('base64url'), u.searchParams.get('code_challenge')); assert.equal(tok.code, 'AQ123'); assert.equal(tok.redirect_uri, u.searchParams.get('redirect_uri')); assert.ok(u.searchParams.get('scope').includes('user-library-read'));
    await wait(2000); assert.equal(t.set().signed_in, true); t.shot('no-key'); await t.click(600, 376); await wait(700); t.shot('setup');   // Home says one step is left
    ok(t); await t.stop();
  },
  async setup() {
    const t = await start({ key: false, paired: false }); await wait(1500); await t.click(600, 376); await wait(600); t.shot('setup'); await t.click(740, 382); await t.type('solo-key-1'); await t.key('Return'); await until(() => t.cmds().some(l => l[0] === 'key'), 'key saved'); assert.deepEqual(t.cmds().find(l => l[0] === 'key'), ['key', 'solo-key-1', false], 'the key never shows on a command line');
    await until(() => t.cmds().some(l => l[0] === 'start'), 'player starts'); await wait(500); t.shot('setup-pair'); writeFileSync(t.dir + '/no-key', ''); writeFileSync(t.dir + '/die', ''); await until(() => !existsSync(t.data + '/soloist/key-saved'), 'a lost key is asked for again');  rmSync(t.dir + '/no-key'); await wait(400); t.shot('setup-again'); await t.click(740, 382); await t.type('solo-key-2'); await t.key('Return'); await until(() => t.cmds().filter(l => l[0] === 'key').length === 2, 'second key'); await wait(700); writeFileSync(t.dir + '/paired', ''); await until(() => cmd(t, 'activate').length, 'paired'); await wait(700); t.shot('setup-done'); ok(t); await t.stop();
  },
  async trouble() {
    const t = await start({ state: { fail: { 'PUT me/player/play': () => ({ status: 429, error: 'QUOTA_EXCEEDED' }) } } }); await wait(1800); await t.click(DOCK.liked, 35); await wait(900); t.move(300, 230); await t.click(80, 399);
    await until(() => cmd(t, 'play').includes('spotify:track:t0'), 'plays even without quota'); assert.equal(cmd(t, 'add_to_queue').length, 0, 'nothing is left behind in the queue'); await wait(500); await t.key('ctrl+Right'); await until(() => cmd(t, 'play').at(-1) === 'spotify:track:t1', 'next song'); await wait(600); await t.click(436, 35); await wait(500); await t.click(836, 321); await until(() => cmd(t, 'add_to_queue')[0] === 'spotify:track:t2', 'and the one after it is handed over shortly before the end');
    writeFileSync(t.dir + '/die', ''); await until(() => t.cmds().some(l => l[0] === 'died'), 'player dies');  await until(() => t.cmds().filter(l => l[0] === 'start').length >= 2, 'and is started again'); ok(t); await t.stop();
    const f = await start({ paired: false }); writeFileSync(f.dir + '/fresh', ''); writeFileSync(f.dir + '/paired', ''); await wait(2500); f.shot('fresh'); await f.click(620, 376); await until(() => f.sent('me/player/play').length, 'with nothing to go on with, the last songs start'); assert.ok(f.sent('me/player/play')[0][3].uris.length > 3); ok(f); await f.stop();
    const x = await start({ state: { tokenFail: 'invalid_grant' } }); await until(() => x.set().signed_in === false, 'an ended sign-in leads back to the login'); await wait(900); x.shot('ended'); assert.ok(!existsSync(x.data + '/dev-token')); ok(x); await x.stop();
    const m = await start({ state: { device: true, playing: true } }); await wait(2500); m.shot('elsewhere'); assert.equal(cmd(m, 'activate').length, 0, 'does not take the music from the phone'); await m.click(640, 183); await wait(300); assert.ok(m.cmds().length); ok(m); await m.stop();
  },
  async window() {
    const t = await start(); await wait(2000); await t.click(525, 372); await wait(300); const open = t.mem(); t.shot('before'); await t.click(1251, 35); await wait(6500); assert.equal(t.windows(), 0); ok(t); const shut = t.mem();
    const n = cmd(t, 'pause').length; assert.equal(n, 0, 'music goes on'); const c = t.cpu(); await wait(2000); const idle = (t.cpu() - c) / 20; t.again(); await until(() => t.windows() === 1, 'second start shows the window'); await wait(800); t.shot('reopened'); for (const c of ['330x100+460+190', '500x46+390+12', '340x340+60+130']) assert.ok(t.pixels('before', c).equals(t.pixels('reopened', c)), 'looks the same after the tray: ' + c);
    console.log(`      open ${open} MB, in the tray ${shut} MB, ${idle}% processor`); assert.ok(idle < 1.5); const f = t.frames(), c2 = t.cpu(); await wait(3000); console.log(`      playing: ${((t.frames() - f) / 3).toFixed(1)} pictures a second, ${((t.cpu() - c2) / 30).toFixed(1)}% of one core`); ok(t); await t.stop();
    const q = await start({ settings: { close_to_tray: false } }); await wait(1200); await q.click(1251, 35); await wait(500); assert.equal(q.code(), 0, 'closing ends it'); await q.stop();
  },
  async side() { // the column on the left; every other scenario runs without it
    const size = [1506, 1030], t = await start({ size, settings: { side: 1 } }); await wait(3500); const asked = t.api.log.filter(l => l[0] === 'GET' && !l[1].startsWith('/img')).map(l => l[1]); console.log('      start:', asked.length, 'requests:', asked.join(', ')); assert.equal(asked.filter(p => p === 'me/following').length, 1, 'one question more than without the column'); assert.equal(asked.filter(p => p === 'me/playlists').length, 1, 'the column and Home share one answer'); assert.ok(!asked.includes('me/albums'), 'albums only when somebody scrolls near them'); t.shot('side');
    await t.click(48, 330); await until(() => t.sent('playlists/p2').length, 'a cover opens its list'); await wait(900); t.shot('side-list'); assert.equal(cmd(t, 'play').length, 0, 'opening is not playing');
    t.move(48, 700); await t.wheel(1, 40); await until(() => t.sent('me/albums').length, 'then the albums'); await wait(900); t.shot('side-end'); await t.wheel(-1, 60); await wait(700);
    await t.click(48, 107); await until(() => t.set().side === 2, 'folds out, and stays so'); await wait(500); t.shot('side-names');
    await t.click(48, 330); await until(() => t.now().at(-1).playing && !t.now().at(-1).waiting, 'the cover plays now'); assert.equal(cmd(t, 'play').at(-1), 'spotify:playlist:p2'); await wait(700); t.shot('side-plays'); await t.click(48, 330); await until(() => !t.now().at(-1).playing, 'and pauses');
    await t.click(160, 160); await wait(700); assert.ok(t.sent('me/tracks').length, 'Liked Songs'); t.shot('side-liked'); await t.click(160, 218, 3); await wait(400); t.shot('side-menu'); await t.key('Escape'); t.move(700, 600); await wait(300);
    await t.click(160, 107); await until(() => t.set().side === 1, 'and in again'); ok(t); await t.stop();
    const no = () => ({ status: 429, error: 'QUOTA_EXCEEDED', headers: { 'retry-after': '7200' } }), r = await start({ size, settings: { side: 2 }, state: { fail: { all: no } } }); await wait(4000); r.shot('side-refused'); const n = cmd(r, 'play').length; await r.click(48, 260); await until(() => cmd(r, 'play').length > n, 'without an answer from Spotify there is still something to play'); ok(r); await r.stop();
  },
  async sidepages() { // every page beside the column, wide and narrow
    for (const [name, size, side] of [['wide', [1506, 1030], 2], ['slim', [900, 640], 2]]) {
      const t = await start({ size, settings: { side } }), at = (x, y) => t.click(x, y); await wait(2500); await t.key('space'); await wait(800);
      for (const [n, x] of name === 'wide' ? [['discover', 643], ['library', 738], ['liked', 845], ['search', 953]] : [['discover', 400], ['library', 440], ['liked', 490], ['search', 520]]) { await at(x, 35); await wait(1100); t.shot(`side-${name}-${n}`); }
      await at(name === 'wide' ? 1319 : 713, 35); await wait(800); t.shot(`side-${name}-settings`); await t.key('t'); await wait(900); t.shot(`side-${name}-words`); await t.key('q'); await wait(900); t.shot(`side-${name}-queue`); await t.key('q'); await t.key('e'); await wait(700); t.shot(`side-${name}-eq`); ok(t); await t.stop();
    }
  },
  async sizes() { for (const s of [[900, 600], [1040, 700], [1920, 1080], [2560, 1440]]) { const t = await start({ size: s }); await wait(2500); t.shot(`size-${s[0]}`); ok(t); await t.stop(); } },
};
const only = process.argv.slice(2);
for (const [n, f] of Object.entries(tests)) if (!only.length || only.includes(n)) try { await f(); console.log('ok   ', n); } catch (e) { process.exitCode = 1; console.log('FAIL ', n, e.stack.split('\n').slice(0, 9).join('\n')); }
process.exit();
