// Small DOM helpers. Everything from Spotify goes in as text, never as HTML.
export const $ = (s, el = document) => el.querySelector(s);

export function h(tag, props, ...kids) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(props || {})) {
    if (v == null || v === false) continue;
    if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else if (k === 'style') for (const [p, x] of Object.entries(v)) el.style.setProperty(p, x);
    else if (k in el && k !== 'list') el[k] = v;
    else el.setAttribute(k, v === true ? '' : v);
  }
  el.append(...kids.flat(9).filter(k => k != null && k !== false));
  return el;
}

const NS = 'http://www.w3.org/2000/svg';
export function icon(name, cls = '') {
  const s = document.createElementNS(NS, 'svg'), u = document.createElementNS(NS, 'use');
  s.setAttribute('class', `i ${cls}`); s.setAttribute('aria-hidden', 'true');
  u.setAttribute('href', `assets/icons.svg#${name}`); s.append(u);
  return s;
}
export const setIcon = (btn, name) => $('use', btn).setAttribute('href', `assets/icons.svg#${name}`);

export const iconButton = (name, label, onclick, cls = 'icon') =>
  h('button', { className: cls, title: label, 'aria-label': label, onclick }, icon(name));

// Smallest image that still looks sharp at `px` on this screen.
export function pick(images, px) {
  const list = (images || []).filter(i => i?.url);
  if (!list.length) return null;
  const need = px * Math.min(devicePixelRatio, 2) * .9;
  return (list.filter(i => (i.width || 300) >= need).sort((a, b) => a.width - b.width)[0]
    || list.sort((a, b) => (b.width || 0) - (a.width || 0))[0]).url;
}

// Items without a picture wear the logo's camouflage, shifted so neighbours differ.
export function art(images, px, name = '') {
  const url = pick(images, px);
  const box = h('span', { className: 'art' });
  if (url) box.append(h('img', { src: url, alt: '', loading: 'lazy', decoding: 'async', draggable: false, onerror: e => e.target.remove() }));
  let n = 0; for (const c of name) n = (n * 31 + c.charCodeAt()) % 997;
  box.style.backgroundPosition = `${n % 100}% ${(n * 7) % 100}%`;
  return box;
}

export const time = ms => {
  const s = Math.max(0, Math.floor((ms || 0) / 1000)), m = Math.floor(s / 60), p = x => String(x).padStart(2, '0');
  return m >= 60 ? `${Math.floor(m / 60)}:${p(m % 60)}:${p(s % 60)}` : `${m}:${p(s % 60)}`;
};

export function ago(iso) {
  const m = Math.round((Date.now() - Date.parse(iso)) / 60000);
  if (m < 2) return 'just now';
  if (m < 60) return `${m} min ago`;
  if (m < 1440) return `${Math.round(m / 60)} h ago`;
  return m < 2880 ? 'yesterday' : `${Math.round(m / 1440)} days ago`;
}

export const names = list => (list || []).map(a => a.name).join(', ');
export const plural = (n, word) => `${n.toLocaleString('en')} ${word}${n === 1 ? '' : 's'}`;

let toastTimer;
export function toast(text) {
  const t = $('#toast'); t.textContent = text; t.classList.add('on');
  clearTimeout(toastTimer); toastTimer = setTimeout(() => t.classList.remove('on'), 4200);
}
