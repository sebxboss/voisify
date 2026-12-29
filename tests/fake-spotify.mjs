// A small Spotify with invented music. Shapes follow the official Personal-tier OpenAPI file.
const ARTISTS = ['Neon Harrow', 'Pale Circuit', 'Mira Voss', 'Static Orchard', 'KORDA', 'Low Tide Radio', 'Ghostlane', 'Yuna Fell', 'Brass Hollow', 'Vantablue', 'Ivory Signal', 'Nightshift Club'];
const ALBUMS = ['Afterglow Protocol', 'Rooms Without Doors', 'Violet Hour', 'Dead Pixels', 'Slow Meteor', 'Glasshouse', 'North of Nowhere', 'Hologram Heart', 'Ultramarine', 'Last Train Home', 'Paper Suns', 'Overclocked'];
const SONGS = ['Midnight Drive', 'Glass', 'Everything We Left on Read', 'Violet Hour', 'Respawn', 'Halcyon', 'Cold Start', 'The Long Way Down to the Sea', 'Paperweight', 'Static Bloom', 'Gravity Assist', 'Two Lights', 'Fade Protocol', 'Kerosene', 'Undertow', 'Satellite Hands', 'Nine Lives', 'Soft Reset', 'Lanterns', 'Overpass'];
const LISTS = ['Ranked grind', 'Late night phonk', 'Focus mode', 'Boss fight', 'Sunday coding', 'Drift playlist', 'Old favourites', 'Discover Weekly', 'Co-op with friends', 'Rain'];
const img = n => [640, 300, 64].map(w => ({ url: `https://i.scdn.co/image/${n}-${w}`, width: w, height: w }));
const ext = (t, id) => ({ spotify: `https://open.spotify.com/${t}/${id}` });
export const artist = i => ({ type: 'artist', id: `ar${i}`, uri: `spotify:artist:ar${i}`, name: ARTISTS[i % 12], images: img(100 + i), external_urls: ext('artist', `ar${i}`) });
export const album = i => ({ type: 'album', id: `al${i}`, uri: `spotify:album:al${i}`, name: ALBUMS[i % 12], images: i === 9 ? [] : img(i), artists: [artist(i)], total_tracks: 9, release_date: `202${6 - i % 5}-0${1 + i % 9}-12`, external_urls: ext('album', `al${i}`) });
export const track = i => ({ type: 'track', id: `t${i}`, uri: `spotify:track:t${i}`, name: SONGS[i % 20], artists: i % 7 ? [artist(i)] : [artist(i), artist(i + 3)], album: album(i % 12), duration_ms: 151000 + (i * 7919) % 160000, external_urls: ext('track', `t${i}`) });
export const list = i => ({ type: 'playlist', id: `p${i}`, uri: `spotify:playlist:p${i}`, name: LISTS[i % 10], images: i % 5 === 3 ? [] : img(200 + i), owner: { id: i === 7 ? 'spotify' : 'me', display_name: i === 7 ? 'Spotify' : 'Aki' }, items: { total: 120 }, external_urls: ext('playlist', `p${i}`) });
const range = (n, f, o = 0) => Array.from({ length: n }, (_, i) => f(i + o));

export function cover(n) {                                     // plain generated sleeves, one idea each
  const P = [['#1b1036', '#ff7a59', '#ffd9c2'], ['#0d2b33', '#57d3c8', '#e9fff9'], ['#3a0d1f', '#ff3d6e', '#ffc9b5'], ['#101426', '#5f7cff', '#dfe5ff'], ['#2b2410', '#f2b632', '#fff3cf'], ['#14251a', '#6fcf6a', '#eaffde'], ['#26123f', '#c56bff', '#f3dcff']][n % 7];
  const s = [
    `<circle cx="50" cy="58" r="27" fill="${P[1]}"/><path d="M0 70h100v30H0z" fill="${P[0]}"/><path d="M0 74h100M0 80h100M0 87h100" stroke="${P[1]}" stroke-width="1.4"/>`,
    range(9, i => `<path d="M${8 + i * 10.5} ${20 + (i * n * 13) % 35}V${88 - (i * 17) % 30}" stroke="${i % 3 ? P[1] : P[2]}" stroke-width="5"/>`).join(''),
    `<path d="M50 12L88 84H12z" fill="none" stroke="${P[2]}" stroke-width="2"/><circle cx="50" cy="60" r="15" fill="${P[1]}"/>`,
    range(6, i => `<circle cx="50" cy="50" r="${8 + i * 7}" fill="none" stroke="${i % 2 ? P[1] : P[2]}" stroke-width="${3 - i * .4}"/>`).join(''),
    `<path d="M0 100L62 20L100 60V100z" fill="${P[1]}"/><path d="M0 100L34 52L70 100z" fill="${P[2]}"/>`,
  ][(n * 3) % 5];
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="640" height="640"><rect width="100" height="100" fill="${P[0]}"/>${s}</svg>`;
}

export function fake(state = {}) {
  const s = Object.assign(state, { playing: true, track: 0, liked: false, device: true, log: [], premium: true, fail: {}, ...state }); // the test can change it while it runs
  const page = (all, q) => { const o = +q.get('offset') || 0, l = +q.get('limit') || 20; return { items: all.slice(o, o + l), total: all.length, next: o + l < all.length ? 'x' : null, offset: o, limit: l }; };
  // playlists that remember what was done to them; every change makes a new version, and places count from the version the request names
  const kept = n => (s.lists ??= {})[n] ??= { v: 1, songs: range(120, i => i === 3 ? null : i), day: i => i * 37 % 120 };
  const change = (n, method, b) => {
    const l = kept(n); if (s.scope && !s.scope.includes('playlist-modify')) return { status: 403, error: 'Insufficient client scope' };
    if (method !== 'POST' && b.snapshot_id !== `v${l.v}`) s.stale = (s.stale || 0) + 1;
    if (method === 'POST') l.songs.push(...b.uris.map(u => +u.match(/t(\d+)$/)[1]));
    if (method === 'DELETE') l.songs = l.songs.filter(i => !b.items.some(x => x.uri === `spotify:track:t${i}`));
    if (method === 'PUT') { const x = l.songs.splice(b.range_start, 1); l.songs.splice(b.insert_before - (b.insert_before > b.range_start), 0, ...x); }
    return { snapshot_id: `v${++l.v}` };
  };
  s.kept = kept;
  const routes = {
    'GET me': () => ({ id: 'me', display_name: 'Aki', images: [], uri: 'spotify:user:me', external_urls: ext('user', 'me') }),
    'GET me/player': () => s.device && s.track != null ? { device: { id: 'd1', name: 'DESKTOP', type: 'Computer', volume_percent: 64, supports_volume: true }, is_playing: s.playing, progress_ms: 71000, shuffle_state: true, repeat_state: 'off', item: track(s.track) } : null,
    'GET me/player/devices': () => ({ devices: [{ id: 'd8', name: 'VOISIFY', type: 'Computer', is_active: true, is_restricted: false }, { id: 'd9', name: 'VOISIFY', type: 'Computer', is_active: false, is_restricted: false }, { id: 'd1', name: 'DESKTOP', type: 'Computer', is_active: false, is_restricted: false }, { id: 'd2', name: 'Aki’s phone', type: 'Smartphone', is_active: false, is_restricted: false }, { id: 'd3', name: 'Living room TV', type: 'TV', is_active: false, is_restricted: false }, { id: 'd4', name: 'Kitchen', type: 'Speaker', is_active: false, is_restricted: true }] }),
    'GET me/player/recently-played': () => ({ items: range(40, i => ({ track: track((i * 3) % 25), played_at: new Date(Date.now() - i * 11 * 60000).toISOString(), context: i % 4 ? { uri: `spotify:playlist:p${i % 6}`, type: 'playlist' } : null })) }),
    'GET me/playlists': q => page(range(10, list), q), 'GET me/albums': q => page(range(12, i => ({ album: album(i) })), q),
    'GET me/following': () => ({ artists: { items: range(12, artist) } }), 'GET me/tracks': q => page(range(130, i => ({ track: i === 20 ? null : track(i) })), q),
    'GET me/top/artists': () => ({ items: range(12, artist) }), 'GET me/top/tracks': () => ({ items: range(12, i => track(i * 5 % 20)) }),
    'GET me/library/contains': () => [s.liked], 'PUT me/library': () => (s.liked = true, null), 'DELETE me/library': () => (s.liked = false, null),
    'GET search': q => Object.fromEntries(Object.entries({ tracks: { items: range(10, i => track(i + 2)) }, artists: { items: range(6, artist) }, albums: { items: [null, ...range(9, album)] }, playlists: { items: [null, ...range(6, list)] } }).filter(([k]) => q.get('type').split(',').includes(k.slice(0, -1)))),
  };
  return (method, path, q, body) => {
    s.log.push([method, path, Object.fromEntries(q), body]);
    if (path === 'oembed' && /track\/t\d+$/.test(q.get('url'))) { const n = +q.get('url').match(/t(\d+)$/)[1]; return { title: { 8: 'BLOC 7', 9: 'HEI', 10: 'Sticla (feat. Doru Vek)', 11: 'Night Shift' }[n], thumbnail_url: `https://i.scdn.co/${n}-300` }; }
    if (path === 'oembed') { s.previews = (s.previews || 0) + 1; return s.noPreviews ? { status: 503, error: 'x' } : { title: 'Ready ' + s.previews, thumbnail_url: `https://i.scdn.co/${[0,1,2,3,4,5,6,7,8,9,10,11,100,101,102,103,104,105,106,107,108,109,110,111,200,201,202,203,204,205,206,207,208,209,210,211][s.previews % 36]}-300` }; }
    if (s.fail.all) return s.fail.all(s);
    { const f = s.fail[`${method} ${path}`]?.(s, body); if (f) return f; }
    if (s.late > 0 && method === 'PUT' && (path === 'me/player' || path === 'me/player/play')) { s.late--; return { status: 404, error: 'Device not found' }; }
    if (path === 'me/player/play') { if (!s.device && !q.get('device_id')) return { status: 404, error: 'NO_ACTIVE_DEVICE' }; s.playing = true; s.device = true; return null; }
    if (path === 'me/player' && method === 'PUT') return null;
    if (path === 'me/player/pause') { s.playing = false; return null; }
    if (path === 'me/player/next') { s.track++; return null; }
    if (path === 'me/player/previous') { s.track--; return null; }
    if (/^me\/player\/(seek|shuffle|repeat|volume)$/.test(path)) return null;
    const hit = routes[`${method} ${path}`]; if (hit) return hit(q);
    let m;
    if ((m = path.match(/^playlists\/p(\d+)$/))) return { ...list(+m[1]), snapshot_id: `v${kept(+m[1]).v}`, items: { total: kept(+m[1]).songs.length } };
    if ((m = path.match(/^playlists\/p(\d+)\/items$/))) return method !== 'GET' ? change(+m[1], method, body) : page(kept(+m[1]).songs.map(i => i == null ? { item: null } : { added_at: new Date(Date.UTC(2026, 0, 1 + i * 37 % 120)).toISOString(), [i % 2 ? 'item' : 'track']: track(i) }), q);
    if ((m = path.match(/^albums\/al(\d+)$/))) return { ...album(+m[1]), tracks: { items: range(9, i => track(i + 4)), next: null } };
    if ((m = path.match(/^tracks\/t(\d+)$/))) return track(+m[1]);
    if ((m = path.match(/^artists\/ar(\d+)$/))) return artist(+m[1]);
    if (/^artists\/ar\d+\/albums$/.test(path)) return { items: range(5, album, +path.match(/\d+/)[0] % 7) };
    return { status: 404, error: `unmocked ${method} ${path}` };
  };
}

// Invented words for invented songs, in the shape of lrclib.net.
const WORDS = ['Headlights fold the rain in half', 'and the dashboard hums in green', 'every exit has your name on it', 'in a font I have not seen', '', 'So keep it running, keep it low', 'there is nowhere left to go but on', 'I count the lamps, you count the turns', 'and the city yawns at dawn', '', 'Somebody left the window down', 'now the seats smell like the sea', 'you say the map has lost its nerve', 'I say the map was never me', '', 'So keep it running, keep it low', 'there is nowhere left to go but on', 'a very long line that does not fit into one row of the window, to see how it breaks and still looks good', 'and the city yawns at dawn', '', 'Headlights fold the rain in half'];
export function words(kind, name) {
  const stamp = s => `${String(Math.floor(s / 60)).padStart(2, '0')}:${(s % 60).toFixed(2).padStart(5, '0')}`, o = { id: 1, trackName: name, artistName: 'x', albumName: 'x', duration: 200, instrumental: false, hasWordSync: false, plainLyrics: WORDS.join('\n'), syncedLyrics: null };
  if (kind === 'timed') o.syncedLyrics = WORDS.map((w, i) => `[${stamp(8 + i * 4.5)}] ${w}`).join('\n');
  if (kind === 'words') o.syncedLyrics = WORDS.map((w, i) => `[${stamp(8 + i * 4.5)}] ` + w.split(' ').map((x, k) => x && `<${stamp(8 + i * 4.5 + k * .5)}>${x}`).join(' ')).join('\n');
  if (kind === 'none') { o.instrumental = true; o.plainLyrics = null; }
  return o;
}
