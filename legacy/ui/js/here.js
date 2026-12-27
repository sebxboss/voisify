// VOISIFY's own player: Spotify's Web Playback SDK in a hidden frame. No Spotify app, no browser tab.
// Its script can be started only once per page (a second start answers with a device that does not exist),
// so every attempt gets a frame of its own.
import { accessToken, renewToken } from './spotify.js';
import { store } from './store.js';
import { toast } from './ui.js';

export const NAME = 'VOISIFY';                                   // what Spotify lists this player as
// off, starting, ready, retrying (tries again by itself), signin, premium, unsupported
export const here = { status: 'off', id: null, player: null, problem: '', log: [] };
let onState = () => {}, onStatus = () => {};
export const onHere = (state, status) => { onState = state; onStatus = status; };

// How long a start may take before a fresh one is tried, and the pause in between. A slow PC can need well over 15 s.
const PATIENCE = [20000, 30000, 45000], WAITS = [2000, 5000, 15000, 60000];
const nth = list => list[Math.min(failures, list.length - 1)];
let attempt = 0, failures = 0, renewed = false, frame = null, retryTimer, patience, waiting = [];

export const note = text => { here.log.push(`${new Date().toISOString().slice(11, 19)} ${text}`); if (here.log.length > 60) here.log.shift(); };
function set(status, problem = '') {
  if (here.status !== status || problem) note(`${status} ${problem}`);
  Object.assign(here, { status, problem });
  if (status !== 'ready') here.id = null;
  if (status !== 'starting') waiting.splice(0).forEach(ok => ok(here.id));
  onStatus();
}

function close() {
  attempt++; clearTimeout(retryTimer); clearTimeout(patience);
  const p = here.player, f = frame;
  here.player = frame = null;
  p?.disconnect(); setTimeout(() => f?.remove(), 2000);           // time to say goodbye, so Spotify drops the old device
}
function retry(why) {
  close(); set('retrying', why); onState(null);
  retryTimer = setTimeout(open, nth(WAITS)); failures++;
}
function stop(status, why) { close(); set(status, why); onState(null); }
function hurry() { clearTimeout(patience); patience = setTimeout(() => retry('Spotify’s servers are not answering.'), nth(PATIENCE)); }

const loadScript = w => new Promise((ok, no) => {
  w.onSpotifyWebPlaybackSDKReady = ok;
  const s = w.document.createElement('script');
  s.src = 'https://sdk.scdn.co/spotify-player.js'; s.onerror = no;
  w.document.head.append(s);
});

async function open() {
  close(); set('starting'); hurry();
  const mine = attempt, current = fn => x => { if (mine === attempt) fn(x); };
  frame = document.createElement('iframe');
  frame.className = 'speaker'; frame.tabIndex = -1; frame.title = 'Player'; frame.setAttribute('aria-hidden', 'true');
  document.body.append(frame);
  const w = frame.contentWindow;
  try { await loadScript(w); } catch { return current(() => retry('Cannot reach Spotify. Check your internet connection.'))(); }
  if (mine !== attempt) return;

  const p = here.player = new w.Spotify.Player({
    name: NAME, volume: store.volume / 100, enableMediaSession: true,        // media session: keyboard keys and the Windows overlay
    getOAuthToken: give => accessToken().then(give, current(e => retry(e.message))),
  });
  const on = (event, fn) => p.addListener(event, current(fn));
  on('ready', x => { clearTimeout(patience); failures = 0; renewed = false; here.id = x.device_id; set('ready'); });
  on('not_ready', () => { set('starting'); hurry(); });                           // offline, or reconnecting by itself
  on('player_state_changed', x => onState(x));
  on('initialization_error', x => {                                              // no protected audio; Windows may still be setting it up
    note(`initialization: ${x?.message}`);
    failures < 2 ? retry('Windows is not ready to play protected music yet.')
      : stop('unsupported', 'This PC’s WebView2 cannot play protected music. Install the latest Microsoft Edge WebView2 Runtime, then start VOISIFY again.');
  });
  on('authentication_error', x => {
    note(`authentication: ${x?.message}`);
    if (/scope/i.test(x?.message)) stop('signin', 'Spotify needs your permission to play music in VOISIFY. Sign in once more.');
    else if (renewed) stop('signin', 'Spotify did not accept the sign-in. Sign in once more.');
    else { renewed = true; renewToken(); open(); }
  });
  on('account_error', x => { note(`account: ${x?.message}`); stop('premium', 'Spotify only lets Premium accounts play music in other apps.'); });
  on('playback_error', x => { note(`playback: ${x?.message}`); if (!/no list/i.test(x?.message)) toast('Spotify could not play this one.'); });
  on('autoplay_failed', () => { note('autoplay blocked'); toast('Press play once more to start the music.'); });
  p.connect().then(ok => ok || current(() => retry('Spotify’s servers are not answering.'))());
}

export const startHere = () => { if (here.status !== 'starting' && here.status !== 'ready') open(); };
export const restartHere = () => { failures = 0; open(); onState(null); };
export const stopHere = () => { failures = 0; renewed = false; stop('off', ''); };
addEventListener('online', () => here.status === 'retrying' && open());

// The device to play on, waiting for a player that is still starting. Null when it cannot work until the user does something.
export function device() {
  if (here.status === 'ready') return Promise.resolve(here.id);
  if (here.status === 'signin' || here.status === 'premium') return Promise.resolve(null);
  startHere();
  return new Promise(ok => waiting.push(ok));
}

// A command straight to the player, without a trip to Spotify's servers. A player that no longer answers is replaced.
export function tell(command, ...args) {
  const p = here.player, mine = attempt;
  if (!p) return;
  p[command](...args);
  Promise.race([p.getCurrentState().then(() => true), new Promise(ok => setTimeout(ok, 8000))])
    .then(alive => { if (!alive && mine === attempt) { note('no answer to a command'); restartHere(); } });
}
