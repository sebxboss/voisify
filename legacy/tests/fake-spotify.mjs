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
  const s = Object.assign({ playing: true, track: 0, liked: false, device: true, log: [], premium: true, fail: {} }, state);
  const page = (all, q) => { const o = +q.get('offset') || 0, l = +q.get('limit') || 20; return { items: all.slice(o, o + l), total: all.length, next: o + l < all.length ? 'x' : null, offset: o, limit: l }; };
  const routes = {
    'GET me': () => ({ id: 'me', display_name: 'Aki', images: [], uri: 'spotify:user:me', external_urls: ext('user', 'me') }),
    'GET me/player': () => s.device && s.track != null ? { device: { id: 'd1', name: 'DESKTOP', type: 'Computer', volume_percent: 64, supports_volume: true }, is_playing: s.playing, progress_ms: 71000, shuffle_state: true, repeat_state: 'off', item: track(s.track) } : null,
    'GET me/player/devices': () => ({ devices: [{ id: 'd1', name: 'DESKTOP', type: 'Computer', is_active: false, is_restricted: false }] }),
    'GET me/player/recently-played': () => ({ items: range(40, i => ({ track: track((i * 3) % 25), played_at: new Date(Date.now() - i * 11 * 60000).toISOString(), context: i % 4 ? { uri: `spotify:playlist:p${i % 6}`, type: 'playlist' } : null })) }),
    'GET me/playlists': q => page(range(10, list), q), 'GET me/albums': q => page(range(12, i => ({ album: album(i) })), q),
    'GET me/following': () => ({ artists: { items: range(12, artist) } }), 'GET me/tracks': q => page(range(130, i => ({ track: i === 20 ? null : track(i) })), q),
    'GET me/top/artists': () => ({ items: range(12, artist) }), 'GET me/top/tracks': () => ({ items: range(12, i => track(i * 5 % 20)) }),
    'GET me/library/contains': () => [s.liked], 'PUT me/library': () => (s.liked = true, null), 'DELETE me/library': () => (s.liked = false, null),
    'GET search': q => ({ tracks: { items: range(10, i => track(i + 2)) }, artists: { items: range(6, artist) }, albums: { items: [null, ...range(9, album)] }, playlists: { items: [null, ...range(6, list)] } }),
  };
  return (method, path, q, body) => {
    s.log.push([method, path, Object.fromEntries(q), body]);
    if (s.fail[`${method} ${path}`]) return s.fail[`${method} ${path}`](s);
    if (s.late > 0 && method === 'PUT' && (path === 'me/player' || path === 'me/player/play')) { s.late--; return { status: 404, error: 'Device not found' }; }
    if (path === 'me/player/play') { if (!s.device && !q.get('device_id')) return { status: 404, error: 'NO_ACTIVE_DEVICE' }; s.playing = true; s.device = true; return null; }
    if (path === 'me/player' && method === 'PUT') return null;
    if (path === 'me/player/pause') { s.playing = false; return null; }
    if (path === 'me/player/next') { s.track++; return null; }
    if (path === 'me/player/previous') { s.track--; return null; }
    if (/^me\/player\/(seek|shuffle|repeat|volume)$/.test(path)) return null;
    const hit = routes[`${method} ${path}`]; if (hit) return hit(q);
    let m;
    if ((m = path.match(/^playlists\/p(\d+)$/))) return list(+m[1]);
    if ((m = path.match(/^playlists\/p(\d+)\/items$/))) return page(range(120, i => i === 3 ? { item: null } : i % 2 ? { item: track(i) } : { track: track(i) }), q);
    if ((m = path.match(/^albums\/al(\d+)$/))) return { ...album(+m[1]), tracks: { items: range(9, i => track(i + 4)), next: null } };
    if ((m = path.match(/^artists\/ar(\d+)$/))) return artist(+m[1]);
    if (/^artists\/ar\d+\/albums$/.test(path)) return { items: range(5, album, +path.match(/\d+/)[0] % 7) };
    return { status: 404, error: `unmocked ${method} ${path}` };
  };
}
