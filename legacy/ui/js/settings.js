import { h, toast } from './ui.js';
import { store, save, backdropDefaults } from './store.js';
import { repaint } from './backdrop.js';
import { invoke, openLink, version } from './native.js';
import { login, signOut, me, REDIRECT } from './spotify.js';
import { go, enter } from './app.js';
import { here } from './here.js';

const versionLine = () => { const el = h('p', { className: 'version' }); version.then(v => { el.textContent = `VOISIFY ${v}`; }); return el; };
const line = (label, note, control) => h('label', { className: 'line' }, h('span', {}, h('b', {}, label), note && h('small', {}, note)), control);
const check = (on, set) => h('input', { type: 'checkbox', className: 'switch', role: 'switch', checked: on, onchange: e => { set(e.target.checked); save(); } });

export function settings() {
  const f = store.backdrop;
  const saver = h('input', { type: 'checkbox', className: 'switch', role: 'switch', onchange: () => invoke('set_memory_saver', { on: saver.checked }) });
  invoke('memory_saver').then(on => { saver.checked = !!on; });
  let queued;
  const slider = (key, label) => {
    const el = h('input', { type: 'range', min: 0, max: 100, value: f[key], 'aria-label': label, oninput: () => {
      f[key] = +el.value; el.style.setProperty('--p', f[key] / 100);
      queued ??= requestAnimationFrame(() => { queued = null; repaint(); save(); });
    } });
    el.style.setProperty('--p', f[key] / 100);
    return el;
  };

  return h('div', { className: 'pad narrow settings' }, h('h1', { className: 'title' }, 'Settings'),
    h('section', {}, h('h2', {}, 'Background'), h('p', { className: 'meta' }, 'The artwork of the current song.'),
      line('Blur', null, slider('blur', 'Background blur')),
      line('Purple', null, slider('purple', 'Purple tint')),
      line('Brightness', null, slider('brightness', 'Background brightness')),
      h('button', { className: 'link reset', onclick: () => { Object.assign(f, backdropDefaults); save(); repaint(); go('settings', null, { replace: true }); } }, 'Reset background')),
    h('section', {}, h('h2', {}, 'Gaming'),
      line('Turn on Gaming Mode by itself', 'When a fullscreen game or video takes over the screen, and off again afterwards.', check(store.autoGaming, v => { store.autoGaming = v; })),
      line('Keep running in the tray when closed', 'Music goes on after you close the window. When it has been paused for 10 minutes, everything but the tray icon leaves the memory.',
        check(store.closeToTray, v => { store.closeToTray = v; invoke('set_close_to_tray', { on: v }); }))),
    h('section', {}, h('h2', {}, 'Memory'),
      line('Save memory', 'Draws without the graphics card, which also leaves its memory to your game. Scrolling can be less smooth. VOISIFY restarts to change this.', saver)),
    h('section', {}, h('h2', {}, 'Player'),
      h('div', { className: 'line' }, h('span', {}, h('b', {}, here.status === 'ready' ? 'The player works' : 'The player is not ready'), h('small', {}, here.problem || 'If music does not play, copy this report and send it along when you ask for help. It holds no passwords.')),
        h('button', { className: 'button quiet', onclick: async () => navigator.clipboard.writeText(await report()).then(() => toast('Report copied')) }, 'Copy report'))),
    h('section', {}, h('h2', {}, 'Spotify'),
      h('div', { className: 'line' }, h('span', {}, h('b', {}, me?.display_name || 'Connected'), h('small', {}, 'Your sign-in is stored in Windows Credential Manager, on this PC only.')),
        h('button', { className: 'button quiet', onclick: () => signOut() }, 'Disconnect'))), versionLine());
}

// Enough to find out from a distance why music does not play. No tokens, no account data.
async function report() {
  const drm = await navigator.requestMediaKeySystemAccess?.('com.widevine.alpha', [{ initDataTypes: ['cenc'], audioCapabilities: [{ contentType: 'audio/mp4; codecs="mp4a.40.2"' }] }]).then(() => 'yes', e => e.name);
  return [`VOISIFY ${await version}`, `player: ${here.status} ${here.problem}`, `protected music: ${drm}`, navigator.userAgent, ...here.log].join('\n');
}

export function loginPage(why) {
  const id = h('input', { type: 'text', id: 'client-id', placeholder: '32 characters', value: store.clientId, spellcheck: false, autocomplete: 'off' });
  const error = h('p', { className: 'error', role: 'alert' }, why);
  const waiting = h('p', { className: 'waiting', role: 'status', hidden: true }, 'Approve your app in the browser tab that just opened. No tab, or you closed it? Press Connect Spotify again. ',
    'If the page mentions the redirect URI, the address in step 3 is not saved in your app exactly as shown.');
  const connect = h('button', { className: 'button', type: 'submit' }, 'Connect Spotify');
  const submit = async e => {
    e.preventDefault(); error.textContent = '';
    const value = id.value.trim();
    if (!/^[0-9a-f]{32}$/i.test(value)) { error.textContent = 'A Client ID is 32 letters and digits. Copy it from your app’s page in the dashboard.'; id.focus(); return; }
    waiting.hidden = false;
    try { await login(value); await enter(); }
    catch (err) { const m = err?.message || String(err); if (m !== 'replaced') { error.textContent = m; waiting.hidden = true; } }
  };
  const copy = h('button', { type: 'button', className: 'copy', title: 'Copy', onclick: () => navigator.clipboard.writeText(REDIRECT).then(() => toast('Address copied'), () => toast('Select the address and press Ctrl+C')) }, h('code', {}, REDIRECT), h('span', {}, 'Copy'));
  const web = (url, text) => h('button', { type: 'button', className: 'link', onclick: () => openLink(url) }, text);
  return h('div', { className: 'login' },
    h('img', { src: 'assets/logo.webp', alt: 'VOISIFY', width: 210, height: 210 }),
    h('form', { onsubmit: submit },
      h('h1', {}, 'Connect Spotify'),
      h('p', {}, 'This is the only time you need Spotify’s website. After it, VOISIFY plays everything by itself. Spotify gives every personal app its own key: you make yours once, and it needs a Premium account.'),
      h('ol', {},
        h('li', {}, web('https://accounts.spotify.com/login', 'Log in to Spotify'), ' in your browser first. The dashboard uses the same login.'),
        h('li', {}, 'Open the ', web('https://developer.spotify.com/dashboard', 'developer dashboard'), ' and choose Create app. Any name without “Spotify” in it will do. Tick Web API and Web Playback SDK if it asks.'),
        h('li', {}, 'Paste this as the Redirect URI, then save:', copy),
        h('li', {}, h('label', { htmlFor: 'client-id' }, 'Copy your app’s Client ID in here:'), id)),
      error, waiting,
      h('div', { className: 'acts' }, connect), versionLine()));
}
