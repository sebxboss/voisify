// One picture of "now playing" from two sources:
//   here    VOISIFY itself is the player (here.js)
//   remote  another device of this account, a phone or a console: shown and controlled through Spotify's API
import { invoke, listen } from './native.js';
import { api, signedIn, idOf, onSignedOut, ApiError } from './spotify.js';
import { NAME, here, onHere, startHere, restartHere, stopHere, device, tell, note } from './here.js';
import { store, save } from './store.js';
import { pick, toast } from './ui.js';

const BLANK = {
  source: null, title: '', artists: [], album: '', albumId: null, uri: null, art: null,
  playing: false, pos: 0, dur: 0, at: 0, shuffle: null, repeat: null, volume: null, device: null, liked: null, canSeek: false,
};
export const now = { ...BLANK };
export const position = () => Math.min(now.dur || Infinity, now.playing ? now.pos + Date.now() - now.at : now.pos);

const subs = new Set(), wait = ms => new Promise(ok => setTimeout(ok, ms));
export function onPlayer(fn) { subs.add(fn); fn(now); return () => subs.delete(fn); }
export const emit = () => subs.forEach(fn => fn(now));

function takeItem(item) {
  const changed = item.uri !== now.uri;
  Object.assign(now, {
    title: item.name, artists: item.artists || [{ name: item.show?.name || '' }], album: item.album?.name || item.show?.name || '',
    albumId: item.album?.id || null, uri: item.uri, dur: item.duration_ms, art: pick(item.album?.images || item.images, 460),
  });
  if (changed) { now.liked = null; if (item.type === 'track' && !item.is_local) checkLiked(item.uri); }
}
async function checkLiked(uri) {
  const r = await api('me/library/contains', { query: { uris: uri } }).catch(() => null);
  if (r && now.uri === uri) { now.liked = !!r[0]; emit(); }
}

// ---------- here ----------
let told = '';
function tellWindows() {                                       // for the tray, closing the window and Gaming Mode
  const mine = now.source === 'here', state = { title: mine ? `${now.title} · ${now.artists.map(a => a.name).join(', ')}` : null, playing: mine && now.playing };
  if (told !== (told = JSON.stringify(state))) invoke('player_here', state);
}
function fromHere(s) {
  const t = s?.track_window?.current_track;
  if (!t) {                                                    // stopped, or another device took over
    if (now.source !== 'here') return;
    lost = now.playing && here.status !== 'ready';             // the player broke mid-song: the next one goes on
    Object.assign(now, BLANK); emit(); tellWindows(); soon();
    return;
  }
  clearTimeout(timer);
  takeItem({
    ...t, duration_ms: s.duration, artists: t.artists?.map(a => ({ name: a.name, id: idOf(a.uri) })),
    album: { ...t.album, id: t.album?.uri?.startsWith('spotify:album:') && idOf(t.album.uri) },
  });
  Object.assign(now, {
    source: 'here', device: null, playing: !s.paused, pos: s.position, at: Date.now(), canSeek: !s.disallows?.seeking,
    shuffle: s.shuffle, repeat: ['off', 'context', 'track'][s.repeat_mode] || 'off', volume: store.volume,
  });
  emit(); tellWindows();
}
const hand = (id, play) => api('me/player', { method: 'PUT', body: { device_ids: [id], play } });

// Like Spotify's own apps: on start this window becomes the device, with the last song loaded, unless music plays elsewhere.
let claimed = null, clicks = 0, starting = false, lost = false;
async function claim(id) {
  if (claimed === id) return;                                  // the same player, back after a hiccup
  claimed = id;
  await looked;
  if (starting || now.source === 'here' || (now.source === 'remote' && now.playing)) return;
  for (let i = 0; i < 4 && here.id === id && !starting; i++) {
    try { await hand(id, lost); lost = false; return; }
    catch (e) { note(`claim: ${e.status} ${e.message}`); if (e.status !== 404) return; await wait(600 * (i + 1)); }
  }
}
onHere(fromHere, () => { emit(); if (here.status === 'ready') claim(here.id); });
onSignedOut(() => { stopHere(); Object.assign(now, BLANK); emit(); });

// ---------- remote ----------
let timer = null, looked = Promise.resolve();
const refresh = () => (looked = look());
async function look() {
  clearTimeout(timer);
  if (now.source === 'here' || !signedIn() || document.hidden) return;
  try {
    const p = await api('me/player', { query: { additional_types: 'track,episode' } });
    if (now.source === 'here') return;
    if (p?.item && p.device?.name !== NAME) {                  // Spotify keeps listing our own previous player for a while

      takeItem(p.item);
      Object.assign(now, {
        source: 'remote', device: p.device?.name || 'another device', playing: p.is_playing, pos: p.progress_ms || 0, at: Date.now(), canSeek: true,
        volume: p.device?.supports_volume === false ? null : p.device?.volume_percent ?? null, shuffle: p.shuffle_state, repeat: p.repeat_state,
      });
    } else Object.assign(now, BLANK);
    emit();
  } catch (e) {                                                // keep the last picture; wait longer when Spotify says so
    clearTimeout(timer);
    timer = setTimeout(refresh, e.reason === 'QUOTA_EXCEEDED' ? 15 * 60000 : e.status === 429 ? 60000 : 15000);
    return;
  }
  clearTimeout(timer);
  const left = now.playing ? now.dur - position() + 600 : Infinity;
  timer = setTimeout(refresh, Math.min(left > 1000 ? left : 5000, store.gaming ? 60000 : now.playing ? 10000 : 30000));
}
const soon = () => { clearTimeout(timer); timer = setTimeout(refresh, 700); };
document.addEventListener('visibilitychange', () => { if (!document.hidden) refresh(); });

// ---------- commands ----------
function explain(e) {
  if (e.reason === 'PREMIUM_REQUIRED') return 'Spotify only lets Premium accounts do this from another app.';
  if (e.status === 404) return now.source === 'remote' ? `${now.device} no longer answers.` : 'Spotify has not accepted VOISIFY’s player yet. Try again in a moment.';
  if (e.status === 403) return 'Spotify does not allow that right now.';
  return e.message;
}
async function remote(path, opts) {
  const mine = now.source === 'here' && { device_id: here.id };
  try { await api(`me/player/${path}`, { ...opts, query: { ...opts.query, ...mine } }); } catch (e) { toast(explain(e)); }
  if (!mine) soon();
}

export function toggle() {
  if (!now.source) return resume();
  Object.assign(now, { pos: position(), at: Date.now(), playing: !now.playing }); emit();
  now.source === 'here' ? tell('togglePlay') : remote(now.playing ? 'play' : 'pause', { method: 'PUT' });
}
export const next = () => now.source === 'here' ? tell('nextTrack') : now.source && remote('next', { method: 'POST' });
export const previous = () => now.source === 'here' ? tell('previousTrack') : now.source && remote('previous', { method: 'POST' });

export function seek(ms) {
  ms = Math.round(ms);
  Object.assign(now, { pos: ms, at: Date.now() }); emit();
  now.source === 'here' ? tell('seek', ms) : remote('seek', { method: 'PUT', query: { position_ms: ms } });
}
export function shuffle() {
  now.shuffle = !now.shuffle; emit();
  remote('shuffle', { method: 'PUT', query: { state: now.shuffle } });
}
export function repeat() {
  now.repeat = { off: 'context', context: 'track', track: 'off' }[now.repeat] || 'context'; emit();
  remote('repeat', { method: 'PUT', query: { state: now.repeat } });
}
let volumeTimer;
export function volume(v) {
  now.volume = v; clearTimeout(volumeTimer);
  if (now.source === 'here') { store.volume = v; here.player?.setVolume(v / 100); volumeTimer = setTimeout(save, 300); return; }
  volumeTimer = setTimeout(() => remote('volume', { method: 'PUT', query: { volume_percent: v } }), 180);
}
export async function like(uri = now.uri, on = !now.liked) {
  const mine = uri === now.uri;
  if (mine) { now.liked = on; emit(); }
  try { await api('me/library', { method: on ? 'PUT' : 'DELETE', query: { uris: uri } }); }
  catch (e) { if (mine && now.uri === uri) { now.liked = !on; emit(); } toast(explain(e)); throw e; }
}

// Everything that starts music goes through here, and always plays in this window.
async function start(send) {
  const mine = ++clicks;                                       // a newer click wins
  starting = true;
  if (here.status !== 'ready' && here.status !== 'signin' && here.status !== 'premium') toast('Getting the player ready…');
  try {
    for (let i = 0; ; i++) {
      const id = await device();
      if (mine !== clicks) return false;
      if (!id && here.status === 'retrying' && i < 3) { await wait(1500); continue; }
      if (!id) throw new ApiError(0, here.problem);
      try { await send(id); return true; }
      catch (e) {
        note(`start: ${e.status} ${e.message}`);
        if (e.status !== 404 || i > 7) throw e;
        // Spotify's servers can take seconds to learn about a player that has just connected. Handing it the playback first
        // helps; a player they still do not know after that is replaced by a new one.
        await wait(500 * (i % 4 + 1));
        if (mine !== clicks) return false;
        i === 3 ? restartHere() : await hand(id, false).catch(() => {});
      }
    }
  } catch (e) { if (mine === clicks) toast(explain(e)); return false; }
  finally { if (mine === clicks) starting = false; }
}
// body: { context_uri, offset } or { uris }
export const play = body => start(id => api('me/player/play', { method: 'PUT', query: { device_id: id }, body }));

// Go on with whatever this account played last, or bring the music over from another device.
export async function resume() {
  const from = now.source;
  if (!await start(id => hand(id, true))) return;
  await wait(5000);
  if (now.source === from && !now.playing) toast('Nothing to continue yet. Pick something to play.');
}

export async function initPlayer() {
  await listen('control', a => ({ toggle, next, previous })[a]?.());      // the tray
  if (signedIn()) signedInNow();
  if (await invoke('pending_action') === 'toggle' && signedIn()) resume();   // the tray's Play opened this window
}
export function signedInNow() { claimed = null; startHere(); refresh(); }
