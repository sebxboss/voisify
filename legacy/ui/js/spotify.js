// Spotify Web API (Personal tier), called straight from the page. Sign-in is OAuth with PKCE: no secret, no server.
import { invoke } from './native.js';
import { store, save } from './store.js';

const API = 'https://api.spotify.com/v1/', ACCOUNTS = 'https://accounts.spotify.com/';
export const REDIRECT = 'http://127.0.0.1:43127/callback';      // must match ADDR in src-tauri/src/login.rs
const SCOPES = [
  'user-read-playback-state', 'user-modify-playback-state', 'user-read-currently-playing', 'user-read-recently-played',
  'user-top-read', 'user-library-read', 'user-library-modify', 'user-follow-read',
  'playlist-read-private', 'playlist-read-collaborative',
  'streaming', 'user-read-email', 'user-read-private',          // Spotify's player asks for these three
].join(' ');

export class ApiError extends Error {
  constructor(status, message, reason) { super(message); this.status = status; this.reason = reason; }
}

let access = null, expires = 0, refreshing = null, cache = new Map();
export let me = null;
export const signedIn = () => store.mode === 'spotify';
const signedOut = new Set();
export const onSignedOut = fn => signedOut.add(fn);

const b64url = bytes => btoa(String.fromCharCode(...bytes)).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
const random = n => b64url(crypto.getRandomValues(new Uint8Array(n)));

async function token(params) {
  let r;
  try {
    r = await fetch(`${ACCOUNTS}api/token`, { method: 'POST', body: new URLSearchParams({ client_id: store.clientId, ...params }) });
  } catch { throw new ApiError(0, 'Cannot reach Spotify. Check your connection.'); }
  const t = await r.json().catch(() => ({}));
  if (t.error === 'invalid_client') throw new ApiError(r.status, 'Spotify does not know this Client ID. Copy it again from your app in the dashboard.', t.error);
  if (!r.ok) throw new ApiError(r.status, t.error_description || t.error || 'Spotify refused the sign-in.', t.error);
  access = t.access_token; expires = Date.now() + (t.expires_in - 60) * 1000;
  if (t.refresh_token) await invoke('secret_set', { value: t.refresh_token });   // Spotify may rotate it on every refresh
}

export async function login(clientId) {
  const verifier = random(64), state = random(16);
  const challenge = b64url(new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(verifier))));
  store.clientId = clientId; save();
  const url = `${ACCOUNTS}authorize?` + new URLSearchParams({
    response_type: 'code', client_id: clientId, scope: SCOPES, redirect_uri: REDIRECT, state,
    code_challenge_method: 'S256', code_challenge: challenge, show_dialog: 'true',   // otherwise a wrong account is reused without asking
  });
  const code = await invoke('login', { url, state });
  await token({ grant_type: 'authorization_code', code, redirect_uri: REDIRECT, code_verifier: verifier });
  cache.clear(); wipe(true);
  // Signing in works for any account; only a real request shows whether the key accepts it.
  try { await loadMe(); }
  catch (e) { access = null; expires = 0; await invoke('secret_clear'); throw e; }
  store.mode = 'spotify'; save();
}

export async function signOut(why) {
  access = null; expires = 0; me = null; cache.clear(); wipe(true);
  await invoke('secret_clear');
  store.mode = null; save();
  signedOut.forEach(fn => fn(why));
}

function refresh() {
  return refreshing ??= (async () => {
    const saved = await invoke('secret_get');
    if (!saved) { await signOut('The saved Spotify sign-in is missing on this PC. Connect again to go on.'); throw new ApiError(401, 'Connect Spotify again.'); }
    try { await token({ grant_type: 'refresh_token', refresh_token: saved }); }
    catch (e) { if (e.reason === 'invalid_grant') await signOut('Your Spotify sign-in has ended. Spotify ends it after 6 months, or when you remove the app’s access. Connect again to go on.'); throw e; }
  })().finally(() => { refreshing = null; });
}

export const renewToken = () => { access = null; };
export async function accessToken() {
  if (!access || Date.now() > expires) await refresh();
  return access;
}

export async function api(path, { method = 'GET', query, body } = {}, attempt = 0) {
  await accessToken();
  const url = new URL(path, API);
  for (const [k, v] of Object.entries(query || {})) if (v != null) url.searchParams.set(k, v);
  let r;
  try {
    r = await fetch(url, { method, headers: { Authorization: `Bearer ${access}`, ...(body && { 'Content-Type': 'application/json' }) }, body: body && JSON.stringify(body) });
  } catch { throw new ApiError(0, 'Cannot reach Spotify. Check your connection.'); }
  if (r.status === 401 && !attempt) { access = null; return api(path, { method, query, body }, 1); }
  const text = await r.text();
  let data = null;
  try { data = text ? JSON.parse(text) : null; } catch { /* player commands may answer with plain text */ }
  if (r.status === 429) {
    // Personal keys have a quota. Once it is used up, asking again only makes it worse.
    if (data?.error?.reason === 'QUOTA_EXCEEDED') throw new ApiError(429, 'Your Spotify key has used up its quota for now. Playback on this PC still works.', 'QUOTA_EXCEEDED');
    if (attempt > 1) throw new ApiError(429, 'Spotify asked VOISIFY to slow down. Try again in a minute.');
    await new Promise(ok => setTimeout(ok, [2000, 5000][attempt]));      // Retry-After exists, but browsers may not read it here
    return api(path, { method, query, body }, attempt + 1);
  }
  if (r.status === 403 && /not be registered|not registered/i.test(text)) throw new ApiError(403, 'This Spotify account is not allowed to use this key. Sign in with the account that made the key, or have its owner add your email under User Management in the dashboard.', 'NOT_REGISTERED');
  if (!r.ok) throw new ApiError(r.status, data?.error?.message || (!data && text.length < 200 && text.trim()) || `Spotify error ${r.status}`, data?.error?.reason);
  return data;
}

// Reads that several pages share. Failures are not remembered. Anything good for an hour or more also
// survives closing the window, because every request counts against the key's quota.
const KEEP = 'cache:';
const wipe = all => {
  for (const k of Object.keys(localStorage)) {
    if (k.startsWith(KEEP) && (all || !(JSON.parse(localStorage[k]).until > Date.now()))) delete localStorage[k];
  }
};
wipe(false);
export function read(path, query, minutes = 5) {
  const key = path + JSON.stringify(query || {}), hit = cache.get(key);
  if (hit && Date.now() < hit.until) return hit.data;
  const until = Date.now() + minutes * 60000, kept = minutes >= 60 && localStorage[KEEP + key];
  if (kept) {
    const k = JSON.parse(kept);
    if (k.until > Date.now()) { const data = Promise.resolve(k.data); cache.set(key, { until: k.until, data }); return data; }
  }
  const data = api(path, { query });
  cache.set(key, { until, data });
  data.then(d => { if (minutes >= 60) try { localStorage[KEEP + key] = JSON.stringify({ until, data: d }); } catch { /* storage full: memory is enough */ } }, () => cache.delete(key));
  return data;
}

export const loadMe = async () => (me = await read('me', null, 600));

export async function readAll(path, query, max = 200) {
  const out = [];
  for (let offset = 0; offset < max; offset += 50) {
    const p = await read(path, { ...query, limit: 50, offset });
    out.push(...(p.items || []).filter(Boolean));
    if (!p.next) break;
  }
  return out;
}

export const search = (q, type = 'track,artist,album,playlist', limit = 10) => read('search', { q, type, limit }, 10);
// Current field is `item`; `track` is its deprecated name.
export const entryTrack = e => e?.item ?? e?.track ?? null;
export const idOf = uri => uri?.split(':').pop();
