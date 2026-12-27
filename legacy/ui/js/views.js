import { h, icon, iconButton, art, ago, names, plural } from './ui.js';
import { hero, shelf, card, portrait, mini, row, pinButton } from './parts.js';
import { api, read, readAll, search, entryTrack } from './spotify.js';
import { play, like } from './player.js';
import { store } from './store.js';
import { go } from './app.js';

const fail = e => h('p', { className: 'hint' }, e.message);
const uniq = (list, key) => { const seen = new Set(); return list.filter(x => x && !seen.has(key(x)) && seen.add(key(x))); };

// ---------- Home ----------
const recent = async () => ((await read('me/player/recently-played', { limit: 50 }, 2)).items || []).filter(i => i.track);
const playlists = () => readAll('me/playlists', {}, 200);
const top = (type, range) => read(`me/top/${type}`, { time_range: range, limit: 20 }, 60).then(r => r.items);

async function jumpBackIn() {
  const [items, mine] = await Promise.all([recent(), playlists().catch(() => [])]);
  const byUri = new Map(mine.map(p => [p.uri, p]));
  // Playlists we know keep their own cover; anything else falls back to the song's album.
  return uniq(items.map(i => byUri.get(i.context?.uri) || i.track.album), x => x.uri).slice(0, 14);
}

export function home() {
  const page = h('div', { className: 'home' }, hero());
  page.append(
    shelf('Jump Back In', jumpBackIn, o => card(o, { px: 200 })),
    shelf('Recently Played', async () => uniq(await recent(), i => i.track.uri).slice(0, 24),
      (i, n, all) => mini(i.track, { sub: `${names(i.track.artists)} · ${ago(i.played_at)}`, onplay: () => play({ uris: all.slice(n).map(x => x.track.uri) }) }), { cls: 'stack', ghosts: 9 }),
    shelf('Your Favorite Artists', () => top('artists', 'medium_term'), portrait, { cls: 'portraits' }),
    shelf('Pinned Playlists', () => store.pins, p => card(p, { px: 160, pin: true }),
      { empty: h('p', { className: 'hint' }, 'Nothing pinned yet. In ', h('button', { className: 'link', onclick: () => go('library') }, 'Library'), ', use the pin on any playlist to keep it here.') }),
    shelf('Most Played', async () => {
      const list = await top('tracks', 'short_term');
      return list.map((t, i) => ({ t, i, uris: list.slice(i).map(x => x.uri) }));
    }, x => mini(x.t, { rank: x.i + 1, sub: names(x.t.artists), onplay: () => play({ uris: x.uris }) }), { cls: 'ranks', note: 'last 4 weeks' }),
    // Spotify hides its own mixes from other apps. Only the ones saved to your library come through.
    shelf('Made For You', async () => (await playlists()).filter(p => p.owner?.id === 'spotify'), p => card(p, { px: 160, sub: 'Spotify' })),
  );
  return page;
}

// ---------- Discover ----------
const MOODS = ['phonk', 'drum and bass', 'synthwave', 'metal', 'hyperpop', 'techno', 'lo-fi', 'dubstep', 'hip hop', 'ambient'];

async function freshFromArtists() {
  const artists = (await top('artists', 'medium_term')).slice(0, 8);
  const lists = await Promise.all(artists.map(a => read(`artists/${a.id}/albums`, { include_groups: 'album,single', limit: 5 }, 360).then(r => r.items, () => [])));
  return uniq(lists.flat(), a => a.uri).sort((a, b) => (b.release_date || '').localeCompare(a.release_date || '')).slice(0, 20);
}
const year = a => (a.release_date || '').slice(0, 4);

export function discover() {
  const y = new Date().getFullYear();
  return h('div', { className: 'pad' }, h('h1', { className: 'title' }, 'Discover'),
    h('div', { className: 'moods', role: 'group', 'aria-label': 'Browse by genre' }, MOODS.map(m => h('button', { onclick: () => go('search', `genre:"${m}"`) }, m))),
    shelf('New from artists you play', freshFromArtists, a => card(a, { px: 200, sub: `${names(a.artists)} · ${year(a)}` })),
    shelf('Out in the last two weeks', async () => (await search('tag:new', 'album')).albums?.items.filter(Boolean), a => card(a, { px: 160 })),
    shelf('Barely heard this year', async () => (await search(`tag:hipster year:${y}`, 'album')).albums?.items.filter(Boolean), a => card(a, { px: 160 }),
      { note: 'albums with almost no listeners' }));
}

// ---------- Library ----------
const TABS = {
  Playlists: { load: playlists, draw: p => card(p, { px: 168, pin: true }) },
  Albums: { load: async () => (await readAll('me/albums', {}, 300)).map(x => x.album), draw: a => card(a, { px: 168 }) },
  Artists: { load: async () => (await read('me/following', { type: 'artist', limit: 50 })).artists.items, draw: portrait },
};
let libraryTab = 'Playlists';

export function library() {
  const grid = h('div', { className: 'grid' }), find = h('input', { type: 'search', placeholder: 'Filter', 'aria-label': 'Filter library', oninput: () => fill() });
  let items = [], loading = 0;
  const fill = () => {
    const q = find.value.toLowerCase().trim();
    const list = items.filter(i => !q || i.name.toLowerCase().includes(q) || names(i.artists).toLowerCase().includes(q));
    grid.replaceChildren(...(list.length ? list.map(TABS[libraryTab].draw) : [h('p', { className: 'hint' }, q ? `No match for “${find.value}”.` : 'Nothing saved here yet.')]));
  };
  const tabs = h('div', { className: 'tabs', role: 'tablist' }, Object.keys(TABS).map(name => h('button', { role: 'tab', onclick: () => choose(name) }, name)));
  const choose = async name => {
    libraryTab = name; const mine = ++loading;
    for (const b of tabs.children) b.setAttribute('aria-selected', b.textContent === name);
    grid.classList.toggle('people', name === 'Artists');
    grid.replaceChildren(...Array.from({ length: 12 }, () => h('div', { className: 'ghost' })));
    try { const got = await TABS[name].load(); if (mine === loading) { items = got.filter(Boolean); fill(); } }
    catch (e) { if (mine === loading) grid.replaceChildren(fail(e)); }
  };
  choose(libraryTab);
  return h('div', { className: 'pad' }, h('div', { className: 'headline' }, h('h1', { className: 'title' }, 'Library'), tabs, find), grid);
}

// Loads 50 more when the end of the list comes into view.
function endless(list, load) {
  const end = h('div', { className: 'end' }); let busy = false, done = false;
  const more = async () => {
    if (busy || done) return;
    busy = true;
    try { done = !(await load()); } catch (e) { done = true; list.after(fail(e)); }
    busy = false;
    if (done) { seen.disconnect(); end.remove(); }
    else if (end.isConnected && end.getBoundingClientRect().top < innerHeight + 600) more();
  };
  const seen = new IntersectionObserver(e => e[0].isIntersecting && more(), { rootMargin: '600px' });
  seen.observe(end);
  return end;
}

export function liked() {
  const list = h('ol', { className: 'rows' }), count = h('p', { className: 'meta' }), all = [];
  let offset = 0;
  const from = i => play({ uris: all.slice(i, i + 100).map(t => t.uri) });
  const end = endless(list, async () => {
    const p = await api('me/tracks', { query: { limit: 50, offset } });
    offset += p.items.length;                      // songs Spotify has removed come back empty but still count
    count.textContent = plural(p.total, 'song');
    for (const { track: t } of p.items) {
      if (!t) continue;
      const i = all.push(t) - 1;
      const off = iconButton('heart', 'Remove from Liked Songs', () => like(t.uri, off.getAttribute('aria-pressed') !== 'true')
        .then(() => off.setAttribute('aria-pressed', off.getAttribute('aria-pressed') !== 'true')).catch(() => {}), 'icon heart');
      off.setAttribute('aria-pressed', 'true');
      list.append(row(t, { n: i + 1, onplay: () => from(i), extra: off }));
    }
    if (!p.total) list.replaceWith(h('p', { className: 'hint' }, 'Songs you heart appear here.'));
    return p.next;
  });
  return h('div', { className: 'pad' },
    h('div', { className: 'headline' }, h('div', {}, h('h1', { className: 'title' }, 'Liked Songs'), count),
      h('button', { className: 'button', onclick: () => all.length && from(0) }, icon('play'), 'Play')), list, end);
}

// ---------- Playlist, album, artist ----------
function masthead(o, kind, lines, extra) {
  return h('header', { className: `mast ${kind}` },
    kind === 'artist' ? h('span', { className: 'shield' }, art(o.images, 220, o.name)) : art(o.images, 220, o.name),
    h('div', {}, h('h1', { className: 'title' }, o.name), h('p', { className: 'meta' }, lines),
      h('div', { className: 'acts' }, h('button', { className: 'button', onclick: () => play({ context_uri: o.uri }) }, icon('play'), 'Play'), extra)));
}
const detail = (load, draw) => {
  const page = h('div', { className: 'pad' }, h('div', { className: 'mast ghosted' }, h('div', { className: 'ghost' })));
  load().then(o => page.replaceChildren(...draw(o)), e => page.replaceChildren(fail(e)));
  return page;
};

export const playlist = id => detail(() => read(`playlists/${id}`), p => {
  const list = h('ol', { className: 'rows' }); let n = 0, offset = 0;
  const total = p.items?.total ?? p.tracks?.total;
  const end = endless(list, async () => {
    let page;
    try { page = await api(`playlists/${id}/items`, { query: { limit: 50, offset } }); }
    catch (e) {
      if (e.status === 403 || e.status === 404) e.message = 'Spotify does not let other apps list the songs in this playlist. Play still works.';
      throw e;
    }
    page.items.forEach((entry, i) => {
      const t = entryTrack(entry), position = offset + i;
      if (t) list.append(row(t, { n: ++n, onplay: () => play({ context_uri: p.uri, offset: { position } }) }));
    });
    offset += page.items.length;
    if (!n && !page.next) list.replaceWith(h('p', { className: 'hint' }, 'This playlist is empty.'));
    return page.next && page.items.length;
  });
  return [masthead(p, 'playlist', [p.owner?.display_name, total != null && plural(total, 'song')].filter(Boolean).join(' · '), pinButton({ ...p, type: 'playlist' })), list, end];
});

export const album = id => detail(() => read(`albums/${id}`), a => {
  const list = h('ol', { className: 'rows plain' }); let n = 0;
  const add = items => items.forEach(t => list.append(row(t, { n: ++n, cover: false, onplay: () => play({ context_uri: a.uri, offset: { uri: t.uri } }) })));
  add(a.tracks?.items || []);
  const end = a.tracks?.next ? endless(list, async () => { const p = await api(`albums/${id}/tracks`, { query: { limit: 50, offset: n } }); add(p.items); return p.next; }) : '';
  const who = a.artists.map((x, i) => [i ? ', ' : '', h('button', { className: 'link', onclick: () => go('artist', x.id) }, x.name)]);
  return [masthead(a, 'album', [who, ` · ${year(a)} · ${plural(a.total_tracks, 'song')}`]), list, end];
});

export const artist = id => detail(() => read(`artists/${id}`), a => {
  const songs = h('ol', { className: 'rows' });
  search(`artist:"${a.name}"`, 'track').then(r => {
    const list = r.tracks.items.filter(t => t?.artists.some(x => x.id === id)).slice(0, 6);
    songs.append(...list.map((t, i) => row(t, { n: i + 1, onplay: () => play({ uris: list.slice(i).map(x => x.uri) }) })));
  }).catch(() => {});
  const by = group => async () => (await read(`artists/${id}/albums`, { include_groups: group, limit: 10 }, 60)).items;
  const draw = o => card(o, { px: 168, sub: year(o) });
  return [masthead(a, 'artist', 'Artist'), songs, shelf('Albums', by('album'), draw), shelf('Singles and EPs', by('single'), draw), shelf('Appears on', by('appears_on'), draw)];
});

// ---------- Search ----------
export function searchPage(q = '') {
  const out = h('div', { className: 'results' });
  let timer, last = 0;
  const run = async () => {
    const text = box.value.trim(), mine = ++last;
    if (text.length < 2) { out.replaceChildren(h('p', { className: 'hint' }, 'Songs, artists, albums and playlists. ', h('kbd', {}, 'Ctrl K'), ' opens search from anywhere.')); return; }
    try {
      const r = await search(text, text.startsWith('genre:') ? 'track,artist' : undefined);
      if (mine !== last) return;
      const items = k => (r[k]?.items || []).filter(Boolean), tracks = items('tracks'), artists = items('artists');
      out.replaceChildren(...[
        tracks.length && h('ol', { className: 'rows' }, tracks.map((t, i) => row(t, { n: i + 1, onplay: () => play({ uris: tracks.slice(i).map(x => x.uri) }) }))),
        artists.length && shelf('Artists', () => artists, portrait, { cls: 'portraits' }),
        items('albums').length && shelf('Albums', () => items('albums'), a => card(a, { px: 168 })),
        items('playlists').length && shelf('Playlists', () => items('playlists'), p => card(p, { px: 168, pin: true })),
      ].filter(Boolean));
      if (!out.children.length) out.append(h('p', { className: 'hint' }, `Spotify found nothing for “${text}”.`));
    } catch (e) { if (mine === last) out.replaceChildren(fail(e)); }
  };
  const box = h('input', { type: 'search', className: 'big', placeholder: 'What do you want to hear?', 'aria-label': 'Search Spotify', value: q, spellcheck: false,
    oninput: () => { clearTimeout(timer); timer = setTimeout(run, 280); } });
  run();
  return h('div', { className: 'pad' }, box, out);
}
