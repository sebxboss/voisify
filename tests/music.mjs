// Everything that has to do with sound, against a player with bad habits (see soloist.mjs). node tests/music.mjs [name…]
import assert from 'node:assert/strict'; import { start, wait } from './bench.mjs';
const until = async (f, what, ms = 8000) => { for (const t = Date.now(); Date.now() - t < ms; await wait(40)) { const v = f(); if (v) return v; } assert.fail('timed out: ' + what); };
const cmd = (t, c) => t.cmds().filter(l => l[0] === 'cmd' && l[1] === c).map(l => l[2]), count = (t, k) => t.cmds().filter(l => l[0] === k).length, last = t => t.now().at(-1);
const names = (t, from) => t.now(from).map(l => l.name).filter((n, i, a) => n !== a[i - 1]); // what the title said, one after the other
const ok = t => { assert.equal(t.code(), null, t.err()); assert.ok(!/panick/.test(t.err()), t.err()); assert.ok(!t.cmds().some(l => l[1] === 'nobody reads the log')); };
const pick = async t => { await t.key('ctrl+k'); await t.type('violet'); await wait(900); const at = Date.now(); await t.key('Return'); return at; };
const sounds = (t, name) => until(() => { const l = last(t); return l.playing && !l.waiting && (!name || l.name === name) && l; }, `${name ?? 'something'} plays`);
const heard = t => t.cmds().filter(l => l[0] === 'song').map(l => l[1]); // what the player really played, as numbers
const LIST = [0, 1, 2, 4, 5, 6, 7, 8, 9], open = async t => { await t.click(625, 35); await wait(600); await t.click(140, 260); await wait(1300); }, row = async (t, n, k = 1) => t.click(k === 1 ? 80 : 400, 463 + 58 * n, k);
/** Goes on for `n` songs, by the button or by letting them end, and returns what was played since `from`. */
const goOn = async (t, n, from, how = 'key') => { for (let i = 0; i < n; i++) { const c = heard(t).length; if (how === 'key') await t.key('ctrl+Right'); else t.make('near'); await until(() => heard(t).length > c, 'the next song', 9000); await until(() => last(t).playing && !last(t).waiting, 'its sound'); await wait(700); } return heard(t).slice(from); };
const tests = {
  async order() { // the account had shuffle on; a song in a list still means: from here on, as listed
    const t = await start({ mixed: true }); await wait(1800); await open(t); await row(t, 1); await until(() => heard(t).length, 'plays'); await wait(900); assert.deepEqual(await goOn(t, 3, 0), LIST.slice(1, 5), 'a playlist from its second song on');
    let n = heard(t).length; await t.click(356, 327); await until(() => heard(t).length > n, 'Play'); await wait(900); assert.deepEqual(await goOn(t, 2, n, 'end'), LIST.slice(0, 3), 'Play starts at the top'); ok(t); await t.stop();
  },
  async mixed() { // Shuffle is for the list it was pressed on, not for everything after it
    const t = await start(); await wait(1800); await open(t); t.shot('order-list'); let n = heard(t).length; await t.click(470, 327); await until(() => heard(t).length > n, 'Shuffle'); await wait(900); const s = await goOn(t, 2, n); assert.notDeepEqual(s, LIST.slice(0, 3), 'shuffled: ' + s);
    n = heard(t).length; await row(t, 0); await until(() => heard(t).length > n, 'plays'); await wait(900); assert.deepEqual(await goOn(t, 2, n), LIST.slice(0, 3), 'in order again');
    await t.click(470, 327); await row(t, 1); await until(() => heard(t).at(-1) === 1, 'the newest click wins'); await wait(1500); n = heard(t).length - 1; assert.deepEqual(await goOn(t, 2, n), LIST.slice(1, 4), 'a shuffle that never got to play leaves nothing behind'); ok(t); await t.stop();
  },
  async alone() { // Spotify's servers refuse to start anything: VOISIFY hands over the songs itself
    const t = await start({ mixed: true, state: { fail: { 'PUT me/player/play': () => ({ status: 429, error: 'QUOTA_EXCEEDED' }) } } }); await wait(1800); await open(t); await row(t, 1); await until(() => heard(t).length, 'plays'); await wait(900); await t.key('q'); await wait(500); t.shot('order-alone');
    assert.deepEqual(await goOn(t, 2, 0, 'end'), LIST.slice(1, 4), 'songs that end'); assert.deepEqual(await goOn(t, 2, 0), LIST.slice(1, 6), 'and songs that are skipped');
    t.make('near'); await until(() => cmd(t, 'add_to_queue').length === 3, 'the next one is lined up'); await t.key('ctrl+Right'); await wait(1500); assert.deepEqual(await goOn(t, 1, 0, 'end'), LIST.slice(1, 8), 'skipped at the very end of a song');
    const n = cmd(t, 'add_to_queue').length, h = heard(t).length; t.make('near'); await until(() => cmd(t, 'add_to_queue').length > n, 'one more lined up'); await row(t, 0); await until(() => heard(t).length > h, 'another start'); await wait(900); t.shot('order-leftover'); const at = Date.now(), l = await goOn(t, 1, h, 'end'); await wait(1500);
    assert.deepEqual(heard(t).slice(h), [0, 9, 1], 'the one that was lined up is passed over'); assert.ok(t.now(at).filter(l => l.name === 'Static Bloom').length < 3); assert.deepEqual(await goOn(t, 1, h, 'end'), [0, 9, 1, 2]); ok(t); await t.stop();
  },
  async astray() { // Spotify starts the list somewhere else than asked
    const t = await start({ state: { astray: 6 } }); await wait(1800); await open(t); await row(t, 1); await until(() => heard(t).at(-1) === 1, 'the song that was clicked'); await wait(900); const n = heard(t).length - 1; assert.deepEqual(await goOn(t, 3, n), LIST.slice(1, 5)); assert.equal(t.sent('me/player/play').length, 1); ok(t); await t.stop();
  },
  async long() { // Spotify takes 100 songs at once; a sorted list goes on after them
    const t = await start(); await wait(1800); await open(t); await t.click(1167, 401); await wait(2500); await t.click(356, 327); await until(() => heard(t).length, 'plays'); await wait(900); const ms = i => 151000 + (i * 7919) % 160000, all = [...Array(120).keys()].filter(i => i !== 3).sort((a, b) => ms(a) - ms(b) || a - b);
    assert.equal(t.sent('me/player/play').at(-1)[3].uris.length, 100); for (let i = 0; i < 97; i++) await t.key('ctrl+Right'); await until(() => heard(t).at(-1) === all[97] && last(t).playing && !last(t).waiting, 'song 98'); await wait(900); const n = heard(t).length;
    assert.deepEqual(await goOn(t, 4, n, 'end'), all.slice(98, 102)); assert.deepEqual(await goOn(t, 2, n), all.slice(98, 104)); ok(t); await t.stop();
  },
  async next() { // "Up next" says what comes, and a click on it goes there: in a playlist and in songs handed over one by one
    for (const alone of [false, true]) {
      const t = await start(alone ? { state: { fail: { 'PUT me/player/play': (_, b) => b?.context_uri && !b.offset?.uri ? { status: 429, error: 'QUOTA_EXCEEDED' } : null } } } : {}); await wait(1800); await open(t); await row(t, 1); await until(() => heard(t).length, 'plays'); await wait(900); await t.key('q'); await wait(700); t.shot('order-next' + +alone);
      let n = heard(t).length; await t.click(1050, 186 + 56 * 4); await until(() => heard(t).length > n, 'jumps'); await wait(900); assert.deepEqual(await goOn(t, 2, n), LIST.slice(6, 9), 'from the fifth on' + alone);
      n = heard(t).length; await t.click(400, 521, 3); await wait(400); t.shot('order-by-hand' + +alone); await t.click(460, 268); await wait(900); t.shot('order-by-hand-next' + +alone); assert.deepEqual(await goOn(t, 2, n, 'end'), [1, 10], 'the one put in between, then on with the list'); ok(t); await t.stop();
    }
  },
  async liked() { // Liked Songs go on past what is on the screen, also when Spotify does not take them as a list
    const t = await start(); await wait(1800); await t.click(732, 35); await wait(1500); t.shot('order-liked'); const top = 400; await t.click(80, top + 58 * 2); await until(() => heard(t).length, 'plays'); await wait(900); assert.deepEqual(await goOn(t, 2, 0), [2, 3, 4]); assert.match(t.sent('me/player/play').at(-1)[3].context_uri ?? '', /^spotify:user:.+:collection$/, 'the whole of it, not only the songs loaded so far'); ok(t); await t.stop();
    const u = await start({ state: { fail: { 'PUT me/player/play': (_, b) => b?.context_uri?.endsWith('collection') ? { status: 400, error: 'Unsupported context uri' } : null } } }); await wait(1800); await u.click(732, 35); await wait(1500); await u.click(80, top + 58 * 2); await until(() => heard(u).length, 'plays'); await wait(900); assert.deepEqual(await goOn(u, 2, 0), [2, 3, 4]); ok(u); await u.stop();
  },
  async after() { // songs without a list of Spotify's: nothing of the list before may come back
    const t = await start(); await wait(1800); await open(t); await row(t, 4); await until(() => heard(t).length, 'plays'); await wait(900); const c = heard(t).length; await pick(t); await until(() => heard(t).length > c, 'a song that was searched for'); await wait(1200); const first = heard(t).at(-1), sent = t.sent('me/player/play').at(-1)[3].uris.map(u => +u.match(/t(\d+)$/)[1]); assert.equal(first, sent[0]);
    const n = heard(t).length; t.make('die'); await until(() => heard(t).length > n, 'goes on after the player broke down', 15000); await wait(900); const b = t.sent('me/player/play').at(-1)[3]; assert.equal(b.context_uri, undefined, 'not in the playlist from before'); assert.deepEqual(b.uris.map(u => +u.match(/t(\d+)$/)[1]), sent, 'all of its songs, not only the next few'); assert.deepEqual(await goOn(t, 2, n), sent.slice(0, 3)); ok(t); await t.stop();
  },
  async menu() { // Play in a song's menu is the same as a click on it
    const t = await start(); await wait(1800); await open(t); await row(t, 1, 3); await wait(400); t.shot('order-menu'); await t.click(460, 229); await until(() => heard(t).length, 'plays'); await wait(900); assert.deepEqual(await goOn(t, 2, 0), LIST.slice(1, 4)); ok(t); await t.stop();
  },
  async clicks() {
    const t = await start(); await until(() => last(t).name === 'Cold Start', 'last song of the account'); await wait(400); assert.equal(last(t).playing, false, 'no music without a click');
    let at = Date.now(); await t.key('space'); await sounds(t, 'Cold Start'); assert.ok(t.now(at).every(l => l.playing), 'the button does not flicker');
    at = Date.now(); await t.key('space'); await wait(500); assert.ok(t.now(at).slice(1).every(l => !l.playing)); await t.key('space'); await wait(500); assert.ok(last(t).playing);
    at = await pick(t); await sounds(t, 'Everything We Left on Read'); await wait(500); assert.deepEqual(names(t, at).slice(-1), ['Everything We Left on Read']); assert.ok(names(t, at).length <= 2, names(t, at).join(' > ')); assert.equal(t.sent('me/player/play').length, 1);
    at = Date.now(); for (let i = 0; i < 4; i++) t.key('ctrl+Right'); await sounds(t, 'Cold Start'); await wait(600); console.log('      skipping:', names(t, at).join(' > ')); assert.equal(new Set(names(t, at)).size, names(t, at).length, 'no song shows up twice'); assert.equal(cmd(t, 'skip_next').length, 4);
    at = Date.now(); for (let i = 0; i < 6; i++) await t.key('Up'); await wait(700); const v = t.now(at).map(l => l.volume); assert.deepEqual(v, [...v].sort((a, b) => a - b), 'volume only goes up: ' + v); assert.equal(cmd(t, 'set_volume').at(-1), 90); assert.equal(t.set().volume, 90);
    const l = last(t); await wait(1000); await t.key('ctrl+Left'); await wait(900); ok(t); await t.stop();
  },
  async deaf() { // both ways to start a song can fail without a word
    const t = await start(); await wait(2000); t.make('deaf-servers'); let at = await pick(t); await wait(2500); t.shot('starting'); assert.ok(last(t).waiting && last(t).ms < 100, 'the clock waits for the sound'); await sounds(t, 'Everything We Left on Read'); assert.ok(cmd(t, 'play').includes('spotify:track:t2'), 'second route');
    await t.key('ctrl+Right'); await sounds(t, 'Violet Hour'); // without Spotify's servers VOISIFY knows what comes next
    t.make('deaf'); await t.key('space'); await wait(600); await t.key('space'); await until(() => t.sent('me/player/play').length === 2, 'play means sound, so it is started anew', 5000); ok(t); await t.stop();
    const f = await start({ state: { fail: { 'PUT me/player/play': () => ({ status: 429, error: 'QUOTA_EXCEEDED' }) } } }); await wait(1800); f.make('deaf'); at = await pick(f); await until(() => f.now(at).some(l => l.said?.includes('answers again')), 'says why', 12000); assert.equal(last(f).playing, false); ok(f); await f.stop();
  },
  async slow() { // loading can take long; that is no reason to start over
    const t = await start(); await wait(2000); t.make('slow'); await pick(t); await wait(4000); t.shot('loading'); assert.ok(last(t).waiting && last(t).ms < 100); await until(() => !last(t).waiting && last(t).playing, 'plays in the end', 9000); assert.equal(t.sent('me/player/play').length, 1); assert.equal(t.sent('me/player/play')[0][2].device_id, 'd9'); assert.equal(cmd(t, 'play').length, 0); ok(t); await t.stop();
  },
  async breaks() {
    const t = await start({ beat: 700, limit: true }); await wait(1500); await pick(t); await sounds(t, 'Everything We Left on Read');
    await wait(2500); assert.equal(count(t, 'connected'), 1, 'quiet seconds are not a lost connection'); let at = Date.now(); t.make('drop'); await until(() => count(t, 'connected') === 2, 'connected again'); await wait(800); assert.equal(count(t, 'start'), 1, 'a lost connection does not stop the player'); assert.ok(t.now(at).every(l => l.playing && l.name === 'Everything We Left on Read'), 'and nobody notices');
    await wait(1500); at = Date.now(); const before = t.now().at(-1); const ms = before.ms + Date.now() - before.t; t.make('die'); await until(() => count(t, 'start') === 2, 'started again'); const l = await sounds(t, 'Everything We Left on Read'); console.log(`      silence after a crash: ${((l.t - at) / 1000).toFixed(1)} s`); assert.ok(l.ms > ms - 1200 && l.ms < ms + 1500, `goes on at ${l.ms}`); assert.ok(t.now(at).every(l => l.from === 'Here' && l.name === 'Everything We Left on Read'), 'the song stays on the screen');
    t.make('hang'); await until(() => count(t, 'connected') >= 4, 'notices silence', 9000); (await import('node:fs')).rmSync(t.dir + '/hang'); await wait(3000); assert.ok(last(t).playing); ok(t); await t.stop();
  },
  async restart() {
    const t = await start(); await wait(1800); await pick(t); await sounds(t, 'Everything We Left on Read'); await wait(2500); await t.key('space'); await wait(400); const last1 = JSON.parse((await import('node:fs')).readFileSync(t.data + '/last.json')); assert.equal(last1[0].first.name, 'Everything We Left on Read'); assert.ok(last1[1] > 2000); assert.ok(last1[0].songs.length > 3); ok(t); await t.stop();
    const u = await start({ paired: false, last: last1 }); await until(() => { try { return last(u).name === 'Everything We Left on Read'; } catch { return false; } }, 'the last song is there before anything is connected'); u.shot('last-song'); await u.key('space'); await wait(300); u.make('paired'); await u.stop();
    const w = await start({ last: last1, state: {} }); await until(() => count(w, 'connected'), 'connected'); await w.key('space'); const l = await sounds(w, 'Everything We Left on Read'); assert.ok(l.ms > 2000, `and goes on where it was: ${l.ms}`); ok(w); await w.stop();
  },
  async phone() {
    const t = await start({ state: { device: true, playing: true } }); await wait(2500); assert.equal(last(t).from, 'Remote'); assert.equal(cmd(t, 'activate').length, 0); t.api.playing = false; t.api.device = false;
    t.shot('remote'); await pick(t); await sounds(t, 'Everything We Left on Read'); assert.equal(last(t).from, 'Here'); t.make('phone'); await until(() => last(t).from === 'Remote' && last(t).name === 'Midnight Drive', 'shows what the phone plays'); t.api.playing = false; t.api.device = false; await wait(200); ok(t); await t.stop();
  },
};
const only = process.argv.slice(2);
for (const [n, f] of Object.entries(tests)) if (!only.length || only.includes(n)) try { await f(); console.log('ok   ', n); } catch (e) { process.exitCode = 1; console.log('FAIL ', n, e.stack.split('\n').slice(0, 9).join('\n')); }
process.exit();
