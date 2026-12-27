// Settings live in the webview's localStorage; the Spotify sign-in lives in Windows Credential Manager.
const DEFAULTS = {
  clientId: '', mode: null,                 // 'spotify' once signed in
  gaming: false, autoGaming: true, closeToTray: true, pins: [], volume: 60,
  backdrop: { blur: 25, purple: 72, brightness: 36 },
};
let saved = {};
try { saved = JSON.parse(localStorage.voisify || '{}'); } catch { /* damaged settings: start fresh */ }

export const store = { ...DEFAULTS, ...saved, backdrop: { ...DEFAULTS.backdrop, ...saved.backdrop } };
export const backdropDefaults = DEFAULTS.backdrop;
// Gaming Mode is not saved: the tray process remembers it, and a fresh start is a normal start.
export const save = () => { localStorage.voisify = JSON.stringify({ ...store, gaming: undefined }); };
