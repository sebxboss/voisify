// Everything that has to do with sound, against a player with bad habits (see soloist.mjs). node tests/music.mjs [name…]
import assert from 'node:assert/strict'; import { start, wait } from './bench.mjs';
const until = async (f, what, ms = 8000) => { for (const t = Date.now(); Date.now() - t < ms; await wait(40)) { const v = f(); if (v) return v; } assert.fail('timed out: ' + what); };
const cmd = (t, c) => t.cmds().filter(l => l[0] === 'cmd' && l[1] === c).map(l => l[2]), count = (t, k) => t.cmds().filter(l => l[0] === k).length, last = t => t.now().at(-1);
const names = (t, from) => t.now(from).map(l => l.name).filter((n, i, a) => n !== a[i - 1]); // what the title said, one after the other
const ok = t => { assert.equal(t.code(), null, t.err()); assert.ok(!/panick/.test(t.err()), t.err()); assert.ok(!t.cmds().some(l => l[1] === 'nobody reads the log')); };
const pick = async t => { await t.key('ctrl+k'); await t.type('violet'); await wait(900); const at = Date.now(); await t.key('Return'); return at; };
const sounds = (t, name) => until(() => { const l = last(t); return l.playing && !l.waiting && (!name || l.name === name) && l; }, `${name ?? 'something'} plays`);
const tests = {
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
