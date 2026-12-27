import { $, h, icon, setIcon, art, names, toast, pick } from './ui.js';
import { store } from './store.js';
import { invoke, listen, win } from './native.js';
import { showArtwork } from './backdrop.js';
import { initPlayer, signedInNow, onPlayer, emit, now, toggle, next, previous, play } from './player.js';
import { signedIn, loadMe, me, onSignedOut, search } from './spotify.js';
import { transport, timeline } from './parts.js';
import * as views from './views.js';
import { settings, loginPage } from './settings.js';

const DOCK = [['home', 'Home', 'house'], ['discover', 'Discover', 'compass'], ['library', 'Library', 'library'], ['liked', 'Liked Songs', 'heart'], ['search', 'Search', 'search']];
const PAGES = { ...views, search: views.searchPage, settings, login: loginPage };
const page = $('#page'), dock = $('#dock');

// ---------- moving between pages ----------
let trail = [], here = null;
const mark = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
mark.setAttribute('class', 'mark'); mark.setAttribute('viewBox', '0 0 36 8'); mark.setAttribute('aria-hidden', 'true');
mark.innerHTML = '<path d="M1 1.5H13.5L18 6.5L22.5 1.5H35"/>';               // the underline dips into a V
dock.append(...DOCK.map(([id, label, i]) => h('button', { 'data-page': id, onclick: () => go(id), title: label }, icon(i), h('span', {}, label))), mark);

function slideMark() {
  const b = $('[aria-current]', dock);
  mark.classList.toggle('on', !!b);
  if (b) mark.style.transform = `translateX(${b.offsetLeft + b.offsetWidth / 2 - 18}px)`;
}
new ResizeObserver(slideMark).observe(dock);
document.fonts?.ready.then(slideMark);

export function go(id, param = null, { replace, back } = {}) {
  if (here && !replace && !back) { here.scroll = page.scrollTop; trail.push(here); if (trail.length > 40) trail.shift(); }
  here = { id, param };
  for (const b of dock.querySelectorAll('button')) b.dataset.page === id ? b.setAttribute('aria-current', 'page') : b.removeAttribute('aria-current');
  slideMark();
  const deep = ['playlist', 'album', 'artist'].includes(id) || (id === 'settings' && trail.length);
  const view = h('div', { className: 'view' },
    deep && h('div', { className: `backbar ${id === 'settings' ? 'narrow' : ''}` }, h('button', { className: 'back', onclick: goBack }, icon('arrow-left'), 'Back')),
    PAGES[id](param));
  document.body.dataset.page = id;
  page.replaceChildren(view);
  page.scrollTop = back?.scroll || 0;
  (id === 'search' && $('.big', page) || page).focus({ preventScroll: true });
  $('#settings').setAttribute('aria-pressed', id === 'settings');
  measure(); puckVisibility();
  setTimeout(emit, 200);                                       // lets go of the page before, or it would stay in memory
  tidy();
}
// The browser engine keeps tens of MB of discarded objects while the PC has memory to spare. Ask for a cleanup in a quiet moment:
// a few seconds after a page or song change, or when the window goes out of sight. `gc` exists because main.rs starts the engine with it.
let tidyTimer;
function tidy(passes = 2) {                                   // the second pass gets what the first one let go of
  clearTimeout(tidyTimer);
  tidyTimer = setTimeout(() => requestIdleCallback(() => { window.gc?.({ type: 'major', flavor: 'last-resort' }); if (passes > 1) tidy(passes - 1); }, { timeout: 5000 }), 3000);
}
document.addEventListener('visibilitychange', () => tidy());
function goBack() {
  const last = trail.pop();
  last ? go(last.id, last.param, { back: last }) : go('home', null, { replace: true });
}

// ---------- the small player on every page but the top of Home ----------
const puck = $('#puck'), puckArt = h('button', { className: 'face', 'aria-label': 'Back to the player', onclick: () => { here.id === 'home' ? page.scrollTo({ top: 0, behavior: store.gaming ? 'auto' : 'smooth' }) : go('home'); } });
const puckText = h('div', { className: 'txt' }), puckMove = transport(true), puckTime = timeline();
puck.append(puckArt, puckText, puckMove.el, puckTime.el);
let puckKey;
let puckOn = null, scrolled = false, queued = false, heroEnd = 0;         // styles are touched only when something changes, not on every scroll step
function puckVisibility() {
  const top = page.scrollTop, show = !!now.source && here?.id !== 'login' && (!heroEnd || top > heroEnd);
  if (show !== puckOn) { puckOn = show; puck.classList.toggle('on', show); puck.inert = !show; }
  if (top > 6 !== scrolled) { scrolled = !scrolled; document.body.classList.toggle('scrolled', scrolled); }
}
const measure = () => { heroEnd = ($('.hero', page)?.offsetHeight || 0) * .62; };
page.addEventListener('scroll', () => { if (!queued) { queued = true; requestAnimationFrame(() => { queued = false; puckVisibility(); }); } }, { passive: true });

// ---------- Gaming Mode ----------
let byGame = false;
async function setGaming(on, auto = false) {
  store.gaming = on; byGame = on && auto;
  document.body.classList.toggle('gaming', on);
  $('#gaming').setAttribute('aria-pressed', on);
  await invoke('set_gaming', { on });
}
$('#gaming').onclick = () => setGaming(!store.gaming);

// ---------- Ctrl+K ----------
const palette = $('#palette');
function openPalette() {
  if (palette.open) return palette.close();
  const box = h('input', { type: 'text', placeholder: 'Search songs, artists, pages…', 'aria-label': 'Search', spellcheck: false, autocomplete: 'off',
    role: 'combobox', 'aria-expanded': 'true', 'aria-controls': 'found' });
  const list = h('ul', { id: 'found', role: 'listbox' });
  let hits = [], at = 0, timer, last = 0;
  const actions = [
    ...DOCK.map(([id, label, i]) => ({ label, i, run: () => go(id) })),
    { label: 'Settings', i: 'settings', run: () => go('settings') },
    { label: store.gaming ? 'Turn Gaming Mode off' : 'Turn Gaming Mode on', i: 'gamepad-2', run: () => setGaming(!store.gaming) },
    { label: now.playing ? 'Pause' : 'Play', i: now.playing ? 'pause' : 'play', run: toggle },
    { label: 'Next song', i: 'skip-forward', run: next }, { label: 'Previous song', i: 'skip-back', run: previous },
  ];
  const draw = () => {
    at = Math.min(at, Math.max(0, hits.length - 1));
    list.replaceChildren(...hits.map((x, n) => h('li', { role: 'option', id: `hit${n}`, 'aria-selected': n === at, onclick: () => choose(n), onpointermove: () => { if (at !== n) { at = n; select(); } } },
      x.i ? h('span', { className: 'ico' }, icon(x.i)) : art(x.images, 40, x.label), h('span', { className: 'txt' }, h('span', { className: 'name' }, x.label), x.sub && h('small', {}, x.sub)), x.kind && h('em', {}, x.kind))));
    select();
  };
  const select = () => {
    [...list.children].forEach((li, n) => li.setAttribute('aria-selected', n === at));
    list.children[at]?.scrollIntoView({ block: 'nearest' }); box.setAttribute('aria-activedescendant', `hit${at}`);
  };
  const choose = n => { const x = hits[n]; if (x) { palette.close(); x.run(); } };
  const local = q => actions.filter(a => a.label.toLowerCase().includes(q));
  const update = () => {
    const q = box.value.trim().toLowerCase(), mine = ++last;
    clearTimeout(timer);
    hits = local(q); at = 0; draw();
    if (q.length < 2) return;
    timer = setTimeout(async () => {
      try {
        const r = await search(box.value.trim(), undefined, 5);
        if (mine !== last) return;
        const some = (k, n) => (r[k]?.items || []).filter(Boolean).slice(0, n);
        hits = [
          ...some('tracks', 5).map((t, n, all) => ({ label: t.name, sub: names(t.artists), images: t.album.images, kind: 'Play', run: () => play({ uris: all.slice(n).map(x => x.uri) }) })),
          ...some('artists', 3).map(a => ({ label: a.name, images: a.images, kind: 'Artist', run: () => go('artist', a.id) })),
          ...some('albums', 3).map(a => ({ label: a.name, sub: names(a.artists), images: a.images, kind: 'Album', run: () => go('album', a.id) })),
          ...some('playlists', 3).map(p => ({ label: p.name, sub: p.owner?.display_name, images: p.images, kind: 'Playlist', run: () => go('playlist', p.id) })),
          ...local(q), { label: `See everything for “${box.value.trim()}”`, i: 'search', run: () => go('search', box.value.trim()) },
        ];
        draw();
      } catch (e) { if (mine === last) toast(e.message); }
    }, 240);
  };
  box.oninput = update;
  box.onkeydown = e => {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); at = (at + (e.key === 'ArrowDown' ? 1 : -1) + hits.length) % (hits.length || 1); select(); }
    else if (e.key === 'Enter') { e.preventDefault(); choose(at); }
  };
  palette.replaceChildren(h('div', { className: 'ask' }, icon('search'), box, h('kbd', {}, 'Esc')), list);
  palette.showModal(); update(); box.focus();
}
palette.addEventListener('click', e => { if (e.target === palette) palette.close(); });

document.addEventListener('keydown', e => {
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') { e.preventDefault(); if (here?.id !== 'login') openPalette(); return; }
  if (palette.open || document.body.classList.contains('gated')) return;
  if (e.altKey && e.key === 'ArrowLeft') { e.preventDefault(); goBack(); }
  if (e.key === ' ' && !e.target.closest('input,button,select,textarea')) { e.preventDefault(); toggle(); }
});
addEventListener('unhandledrejection', e => toast(e.reason?.message || String(e.reason)));
document.addEventListener('contextmenu', e => { if (!e.target.closest('input')) e.preventDefault(); });

// ---------- window ----------
$('#brand').onclick = () => { if (here?.id !== 'login') go('home'); };
$('#settings').onclick = () => here?.id === 'settings' ? goBack() : go('settings');
$('#win-min').onclick = () => win.minimize();
$('#win-max').onclick = () => win.toggleMaximize();
$('#win-close').onclick = () => win.close();
const maxIcon = async () => setIcon($('#win-max'), await win.isMaximized() ? 'copy' : 'square');
addEventListener('resize', () => { slideMark(); maxIcon(); measure(); });

// ---------- start ----------
function showMe() {
  const b = $('#me'); b.hidden = !me;
  if (!me) return;
  const url = pick(me.images, 34);
  b.replaceChildren(url ? h('img', { src: url, alt: '' }) : h('span', {}, (me.display_name || '?')[0].toUpperCase()));
  b.title = me.display_name; b.onclick = () => go('settings');
}
export async function enter() {
  document.body.classList.remove('gated');
  trail = []; here = null; showMe(); signedInNow(); go('home');
}
function gate(why) { document.body.classList.add('gated'); trail = []; here = null; showMe(); go('login', why, { replace: true }); }

async function boot() {
  onSignedOut(gate);
  invoke('set_close_to_tray', { on: store.closeToTray });
  await setGaming(await invoke('gaming_state') ?? store.gaming, false);   // the tray may have changed it while we were closed
  listen('gaming', on => setGaming(on));
  listen('fullscreen', on => { if (store.autoGaming && (on ? !store.gaming : byGame)) setGaming(on, true); });
  onPlayer(() => {
    showArtwork(now.art);
    const key = now.title + now.art;
    if (key !== puckKey) {
      puckKey = key; tidy();
      puckArt.replaceChildren(art(now.art ? [{ url: now.art, width: 300 }] : [], 44, now.title));
      puckText.replaceChildren(h('span', { className: 'name' }, now.title), h('small', {}, names(now.artists)));
      document.title = now.title ? `${now.title} · VOISIFY` : 'VOISIFY';
    }
    puckMove.draw(); puckTime.draw(); puckVisibility();
  });
  if (signedIn()) loadMe().then(showMe, () => {});
  initPlayer();
  signedIn() ? go('home') : gate();
  maxIcon();
  $('#boot').classList.add('done');
  setTimeout(() => $('#boot').remove(), 400);
}
boot();
