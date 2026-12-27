// Pieces shared by the pages: transport, hero, shelves, cards, track rows.
import { h, icon, iconButton, setIcon, art, time, names, toast, pick } from './ui.js';
import { now, onPlayer, position, toggle, resume, next, previous, seek, shuffle, repeat, volume, like, play } from './player.js';
import { here, restartHere } from './here.js';
import { store, save } from './store.js';
import { go } from './app.js';

const live = [];      // progress bars on screen; one timer moves them all
function tick() {
  if (document.hidden || !now.playing) return;
  for (let i = live.length; i--;) live[i].el.isConnected ? live[i].draw() : live.splice(i, 1);
}
setInterval(tick, 500);

export function timeline() {
  let held = false;
  const a = h('time', {}), b = h('time', {});
  const range = h('input', {
    type: 'range', min: 0, max: 1000, step: 1, className: 'timeline', 'aria-label': 'Position in song',
    oninput: () => { held = true; paint(range.value / 1000 * now.dur); },
    onchange: () => { held = false; seek(range.value / 1000 * now.dur); },
  });
  const paint = ms => {
    a.textContent = time(ms);
    range.style.setProperty('--p', now.dur ? ms / now.dur : 0);
    range.setAttribute('aria-valuetext', `${time(ms)} of ${time(now.dur)}`);
  };
  const draw = () => {
    if (held) return;
    range.value = now.dur ? position() / now.dur * 1000 : 0;
    paint(position()); b.textContent = time(now.dur);
    range.disabled = !now.dur || !now.canSeek;
  };
  const el = h('div', { className: 'time' }, a, range, b);
  live.push({ el, draw });
  return { el, draw };
}

export function transport(small) {
  const bPlay = iconButton('play', 'Play', toggle, small ? 'icon' : 'play');
  const bShuffle = iconButton('shuffle', 'Shuffle', shuffle, 'icon toggle'), bRepeat = iconButton('repeat', 'Repeat', repeat, 'icon toggle');
  const el = h('div', { className: 'transport' }, !small && bShuffle, iconButton('skip-back', 'Previous', previous), bPlay,
    iconButton('skip-forward', 'Next', next), !small && bRepeat);
  const draw = () => {
    setIcon(bPlay, now.playing ? 'pause' : 'play');
    bPlay.title = now.playing ? 'Pause' : 'Play'; bPlay.setAttribute('aria-label', bPlay.title);
    bShuffle.disabled = now.shuffle == null; bRepeat.disabled = now.repeat == null;
    bShuffle.setAttribute('aria-pressed', !!now.shuffle);
    bRepeat.setAttribute('aria-pressed', !!now.repeat && now.repeat !== 'off');
    setIcon(bRepeat, now.repeat === 'track' ? 'repeat-1' : 'repeat');
  };
  return { el, draw };
}

export function heart() {
  const el = iconButton('heart', 'Save to Liked Songs', () => like().catch(() => {}), 'icon heart');
  return {
    el, draw: () => {
      el.hidden = now.liked == null; el.setAttribute('aria-pressed', !!now.liked);
      el.title = now.liked ? 'Remove from Liked Songs' : 'Save to Liked Songs'; el.setAttribute('aria-label', el.title);
    },
  };
}

const artistLinks = list => list.map((a, i) => [i ? ', ' : '', a.id ? h('button', { className: 'link', onclick: () => go('artist', a.id) }, a.name) : a.name]);

// What the player is up to while nothing plays: the line under "Nothing playing" and the button that helps.
const IDLE = {
  ready: ['Pick something below, or go on with your last song.', 'Continue where you left off', resume],
  retrying: ['Trying again by itself.', 'Try now', restartHere],
  signin: ['', 'Sign in again', () => go('login')],
  premium: ['', 'Check again', restartHere],
  unsupported: ['', 'Check again', restartHere],
};

export function hero() {
  const cover = h('div', { className: 'cover' });
  const title = h('h1', {}), who = h('p', { className: 'who' }), album = h('p', { className: 'from' });
  const t = transport(), line = timeline(), fav = heart();
  const vol = h('input', { type: 'range', min: 0, max: 100, className: 'volume', 'aria-label': 'Volume', oninput: () => { volume(+vol.value); vol.style.setProperty('--p', vol.value / 100); } });
  const volBox = h('label', { className: 'vol', title: 'Volume' }, icon('volume-2'), vol);
  const start = h('button', { className: 'button', onclick: () => IDLE[here.status][2]() });
  const other = h('p', { className: 'other' }), deviceName = h('span', {});
  other.append(deviceName, h('button', { className: 'link', onclick: resume }, 'Play it here'));
  const el = h('section', { className: 'hero', 'aria-label': 'Now playing' },
    cover,
    h('div', { className: 'info' }, title, who, album, other, line.el, h('div', { className: 'deck' }, t.el, h('div', { className: 'side' }, fav.el, volBox)), start));

  let shown, shownArt;
  const draw = () => {
    const idle = !now.source, key = idle ? here.status + here.problem : now.title + names(now.artists) + now.uri;
    el.classList.toggle('idle', idle);
    if (key !== shown) {
      shown = key;
      title.textContent = idle ? 'Nothing playing' : now.title;
      const n = title.textContent.length;
      title.className = n < 13 ? 'xl' : n < 25 ? 'l' : n < 46 ? 'm' : 's';
      who.replaceChildren(...(idle ? [IDLE[here.status] ? `${here.problem} ${IDLE[here.status][0]}`.trim() : 'Getting the player ready…'] : artistLinks(now.artists).flat()));
      album.replaceChildren(...(now.album ? [now.albumId ? h('button', { className: 'link', onclick: () => go('album', now.albumId) }, now.album) : now.album] : []));
    }
    if (now.art !== shownArt || !cover.firstChild) {
      shownArt = now.art;
      cover.replaceChildren(art(now.art ? [{ url: now.art, width: 640 }] : [], 460, 'V'));
      if (!now.art) cover.firstChild.append(h('img', { src: 'assets/logo.webp', className: 'mark', alt: '' }));
    }
    volBox.hidden = now.volume == null;
    if (now.volume != null && document.activeElement !== vol) { vol.value = now.volume; vol.style.setProperty('--p', now.volume / 100); }
    start.hidden = !idle || !IDLE[here.status];
    if (!start.hidden) start.textContent = IDLE[here.status][1];
    other.hidden = now.source !== 'remote'; deviceName.textContent = `Playing on ${now.device}. `;
    t.draw(); line.draw(); fav.draw();
  };
  const stop = onPlayer(() => el.isConnected || !shown ? draw() : stop());
  return el;
}

// ---------- cards ----------
export function pinned(uri) { return store.pins.some(p => p.uri === uri); }
export function togglePin(p) {
  if (pinned(p.uri)) store.pins = store.pins.filter(x => x.uri !== p.uri);
  else store.pins.push({ uri: p.uri, id: p.id, name: p.name, type: 'playlist', owner: { display_name: p.owner?.display_name || '' }, images: [{ url: pick(p.images, 190), width: 300 }].filter(i => i.url) });
  save();
  toast(pinned(p.uri) ? `Pinned ${p.name} to Home` : `Unpinned ${p.name}`);
}
export function pinButton(p) {
  const b = iconButton('pin', 'Pin to Home', e => { e.stopPropagation(); togglePin(p); draw(); }, 'icon toggle pin');
  const draw = () => { const on = pinned(p.uri); b.setAttribute('aria-pressed', on); b.title = on ? 'Unpin from Home' : 'Pin to Home'; b.setAttribute('aria-label', b.title); };
  draw(); return b;
}

const under = o => o.type === 'playlist' ? (o.owner?.display_name || 'Playlist') : o.type === 'artist' ? 'Artist' : names(o.artists);

// The play button sits beside the caption, not on the artwork: Spotify asks apps not to cover covers.
export function card(o, { sub = under(o), px = 190, pin } = {}) {
  const open = () => go(o.type, o.id);
  return h('article', { className: `card ${o.type}`, style: { '--w': `${px}px` } },
    h('button', { className: 'face', onclick: open, 'aria-label': o.name }, art(o.images, px, o.name)),
    h('div', { className: 'cap' },
      h('div', { className: 'txt' }, h('button', { className: 'link name', onclick: open, tabIndex: -1, title: o.name }, o.name), h('small', {}, sub)),
      pin && pinButton(o),
      iconButton('play', `Play ${o.name}`, () => play({ context_uri: o.uri }), 'icon go')));
}

export function portrait(a) {
  return h('article', { className: 'portrait' },
    h('button', { onclick: () => go('artist', a.id), 'aria-label': a.name }, h('span', { className: 'shield' }, art(a.images, 210, a.name)), h('span', { className: 'name' }, a.name)));
}

export function mini(t, { sub, rank, onplay }) {
  return h('article', { className: 'mini' },
    rank && h('b', { className: 'rank', 'aria-hidden': 'true' }, String(rank)),
    h('button', { onclick: onplay, 'aria-label': `Play ${t.name} by ${names(t.artists)}` }, art(t.album?.images, rank ? 84 : 56, t.name),
      h('span', { className: 'txt' }, h('span', { className: 'name' }, t.name), h('small', {}, sub))));
}

export function row(t, { n, onplay, extra, cover = true }) {
  const current = () => el.classList.toggle('now', !!now.uri && now.uri === t.uri);
  const el = h('li', { className: 'row', ondblclick: onplay },
    h('button', { className: 'num', onclick: onplay, 'aria-label': `Play ${t.name}` }, h('span', {}, String(n)), icon('play')),
    cover && art(t.album?.images, 44, t.name),
    h('div', { className: 'txt' }, h('span', { className: 'name' }, t.name), h('small', {}, names(t.artists))),
    cover ? h('button', { className: 'link rowalbum', onclick: () => t.album?.id && go('album', t.album.id) }, t.album?.name || '') : h('span'),
    extra || h('span'), h('time', {}, time(t.duration_ms)));
  const stop = onPlayer(() => el.isConnected || !el.dataset.seen ? (el.dataset.seen = 1, current()) : stop());
  return el;
}

// ---------- shelves ----------
export function shelf(title, load, render, { cls = '', empty, ghosts = 7, note } = {}) {
  const track = h('div', { className: `track ${cls}` }, Array.from({ length: ghosts }, () => h('div', { className: 'ghost' })));
  const by = d => track.scrollBy({ left: d * track.clientWidth * .8, behavior: store.gaming ? 'auto' : 'smooth' });
  const left = iconButton('chevron-left', `${title}: scroll back`, () => by(-1)), right = iconButton('chevron-right', `${title}: scroll on`, () => by(1));
  const el = h('section', { className: 'shelf' }, h('header', {}, h('h2', {}, title), note && h('small', {}, note), h('div', { className: 'arrows' }, left, right)), track);
  const edges = () => { left.disabled = track.scrollLeft < 4; right.disabled = track.scrollLeft + track.clientWidth > track.scrollWidth - 4; };
  track.addEventListener('scroll', edges, { passive: true });
  el.addEventListener('pointerenter', edges); el.addEventListener('focusin', edges);     // the arrows show only then; measuring earlier slows every page change
  Promise.resolve().then(load).then(list => {
    if (!list?.length) return empty ? (track.className = 'track', track.replaceChildren(empty)) : el.remove();
    track.replaceChildren(...list.map(render));
  }).catch(e => { track.className = 'track'; track.replaceChildren(h('p', { className: 'hint' }, e.message)); });
  return el;
}

