package app.voisify;

import android.content.SharedPreferences;
import android.net.Uri;
import android.util.Base64;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.net.SocketTimeoutException;
import java.net.URL;
import java.security.MessageDigest;
import java.security.SecureRandom;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.function.Consumer;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** Spotify's Web API, asked as seldom as possible: answers are kept on the phone. Sign-in is OAuth with PKCE, no secret and no server.
 *  Everything here blocks and runs on worker threads. */
final class Api {
    static final String REDIRECT = "http://127.0.0.1:43127/callback"; // must be registered in the Spotify dashboard exactly like this
    private static final String SCOPES = "user-read-playback-state user-modify-playback-state user-read-currently-playing user-read-recently-played user-top-read "
        + "user-library-read user-library-modify user-follow-read playlist-read-private playlist-read-collaborative playlist-modify-private playlist-modify-public";
    private static final String FIELDS = "type,id,uri,name,images,owner(id,display_name),collaborative,snapshot_id,items(total),tracks(total)";
    static final int DAY = 1440; // minutes
    /** Spotify's own lists, for the rows that would stay empty while Spotify answers no questions. */
    static final String[][] READY = {
        { "Big Right Now", "Today’s Top Hits", "37i9dQZF1DXcBWIGoYBM5M", "Top 50 Global", "37i9dQZEVXbMDoHDwVN2tF", "RapCaviar", "37i9dQZF1DX0XUsuxWHRQd", "mint", "37i9dQZF1DX4dyzvuaRJ0n", "Viva Latino", "37i9dQZF1DX10zKzsJ2jva", "Rock This", "37i9dQZF1DXcF6B6QPhFDv", "Viral 50 Global", "37i9dQZEVXbLiRSasKsNU9", "New Music Friday", "37i9dQZF1DX4JAvHpjipBk" },
        { "For Your Game", "Top Gaming Tracks", "37i9dQZF1DWTyiBJ6yEqeu", "Beast Mode", "37i9dQZF1DX76Wlfdnj7AP", "Phonk", "37i9dQZF1DWWY64wDtewQt", "Power Gaming", "37i9dQZF1DX6taq20FeuKj", "Bass Arcade", "37i9dQZF1DX0hvSv9Rf41p", "Dubstep Don", "37i9dQZF1DX5Q27plkaOQ3", "Massive Drum & Bass", "37i9dQZF1DX5wDmLW735Yd", "Kickass Metal", "37i9dQZF1DWTcqUzwhNmKv" } };

    private final File dir; private final SharedPreferences set; private final String api, embed, accounts, lyrics; final boolean test;
    private String access; private long until; // of the token, in nanoTime
    volatile int scope; // may VOISIFY change playlists? 0: not known yet, 1: no, 2: yes
    private final Map<String, Long> blocked = new HashMap<>(); // kinds of requests Spotify does not answer for now, and until when
    private final Set<String> asking = new HashSet<>();
    private final Map<String, String> versions = Collections.synchronizedMap(new HashMap<>());
    private final ThreadLocal<Boolean> fresh = new ThreadLocal<>(), asked = new ThreadLocal<>(); private final ThreadLocal<String> old = new ThreadLocal<>();
    final List<Item> heard = Collections.synchronizedList(new ArrayList<>()); // played here, the newest first; `owner` holds where it came from

    Api(File files, SharedPreferences set, String test) {
        dir = files; this.set = set; this.test = test != null;
        api = test == null ? "https://api.spotify.com/v1/" : test + "/v1/"; embed = test == null ? "https://open.spotify.com/oembed" : test + "/v1/oembed";
        accounts = test == null ? "https://accounts.spotify.com/" : test + "/accounts/"; lyrics = test == null ? "https://lrclib.net/api/" : test + "/lyrics/";
        try { JSONArray a = new JSONArray(text(new File(dir, "history.json"))); for (int n = 0; n < a.length(); n++) { Item i = Item.parse(a.getJSONObject(n)); if (i != null) heard.add(i); } } catch (JSONException e) { /* none yet */ }
        try { JSONObject b = new JSONObject(set.getString("blocked", "{}")); for (java.util.Iterator<String> k = b.keys(); k.hasNext(); ) { String x = k.next(); blocked.put(x, b.getLong(x)); } } catch (JSONException e) { /* nothing blocked */ }
    }

    // ---------- small helpers ----------
    static long now() { return System.currentTimeMillis() / 1000; }
    static byte[] read(InputStream in) throws IOException { ByteArrayOutputStream o = new ByteArrayOutputStream(); byte[] b = new byte[16384]; int n; while ((n = in.read(b)) > 0) o.write(b, 0, n); return o.toByteArray(); }
    static String text(File f) { try (InputStream in = new FileInputStream(f)) { return new String(read(in), "UTF-8"); } catch (IOException e) { return ""; } }
    static void save(File f, byte[] b) {
        f.getParentFile().mkdirs(); File t = new File(f.getPath() + "." + Thread.currentThread().getId());
        try (OutputStream o = new FileOutputStream(t)) { o.write(b); } catch (IOException e) { t.delete(); return; }
        if (!t.renameTo(f)) t.delete();
    }
    static byte[] utf(String s) { try { return s.getBytes("UTF-8"); } catch (IOException e) { throw new IllegalStateException(e); } }
    static byte[] sha(String s) { try { return MessageDigest.getInstance("SHA-256").digest(utf(s)); } catch (java.security.GeneralSecurityException e) { throw new IllegalStateException(e); } }
    static String b64(byte[] b) { return Base64.encodeToString(b, Base64.URL_SAFE | Base64.NO_PADDING | Base64.NO_WRAP); }
    private static String random(int n) { byte[] b = new byte[n]; new SecureRandom().nextBytes(b); return b64(b); }
    static String clock(long at) { return new java.text.SimpleDateFormat(at - now() > 72000 ? "'on' EEEE 'at' HH:mm" : "'at' HH:mm", Locale.ENGLISH).format(new java.util.Date(at * 1000)); }
    static final class Answer { int status; byte[] body = {}; String retry; String text() { try { return new String(body, "UTF-8"); } catch (IOException e) { return ""; } } JSONObject json() { try { return new JSONObject(text()); } catch (JSONException e) { return new JSONObject(); } } }
    static Answer http(String method, String url, String auth, String type, byte[] body) throws IOException {
        HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
        try {
            c.setConnectTimeout(12000); c.setReadTimeout(20000); c.setRequestMethod(method); c.setRequestProperty("User-Agent", "VOISIFY");
            if (auth != null) c.setRequestProperty("Authorization", auth);
            if (body != null) { c.setDoOutput(true); if (type != null) c.setRequestProperty("Content-Type", type); try (OutputStream o = c.getOutputStream()) { o.write(body); } } // no fixed length: only then does Android send it again by itself when the connection it had kept is dead
            Answer a = new Answer(); a.status = c.getResponseCode(); a.retry = c.getHeaderField("Retry-After");
            InputStream in = a.status >= 400 ? c.getErrorStream() : c.getInputStream();
            if (in != null) try { a.body = read(in); } finally { in.close(); }
            return a;
        } catch (IOException e) { c.disconnect(); throw e; }
    }
    private static Oops offline() { return new Oops(0, "offline", "Spotify cannot be reached. Check your connection."); }
    private static Oops quota(long t) { return new Oops(429, "QUOTA_EXCEEDED", "Spotify has had enough questions of this kind from your key and answers again " + clock(t) + ". Music plays as always."); }

    // ---------- signing in ----------
    private String token(String... form) throws Oops {
        Uri.Builder b = new Uri.Builder(); for (int n = 0; n < form.length; n += 2) b.appendQueryParameter(form[n], form[n + 1]);
        b.appendQueryParameter("client_id", set.getString("client_id", ""));
        Answer r; try { r = http("POST", accounts + "api/token", null, "application/x-www-form-urlencoded", utf(b.build().getEncodedQuery())); } catch (IOException e) { throw offline(); }
        JSONObject v = r.json();
        if (r.status / 100 != 2) {
            String e = Item.s(v, "error");
            throw new Oops(r.status, e, e.equals("invalid_client") ? "Spotify does not know this Client ID. Copy it again from your app in the dashboard."
                : e.equals("invalid_grant") ? "Your Spotify sign-in has ended. Spotify ends it after 6 months, or when you remove the app’s access. Connect again to go on."
                : Item.s(v, "error_description").isEmpty() ? "Spotify refused the sign-in." : Item.s(v, "error_description"));
        }
        if (!Item.s(v, "refresh_token").isEmpty()) set.edit().putString("refresh", Item.s(v, "refresh_token")).commit();
        if (!Item.s(v, "scope").isEmpty()) scope = Item.s(v, "scope").contains("playlist-modify-private") ? 2 : 1;
        access = Item.s(v, "access_token"); until = System.nanoTime() + (v.optLong("expires_in", 3600) - 60) * 1000000000L;
        return access;
    }
    private synchronized String access() throws Oops { // one at a time: Spotify may replace the refresh token on every use
        if (access != null && until - System.nanoTime() > 0) return access;
        String r = set.getString("refresh", "");
        if (r.isEmpty()) throw new Oops(401, "invalid_grant", "The saved Spotify sign-in is missing on this phone. Connect again to go on.");
        return token("grant_type", "refresh_token", "refresh_token", r);
    }
    private static volatile int attempt;
    /** `open`: shows an address in the browser. Spotify sends the browser back to this phone. */
    void consent(Consumer<String> open) throws Oops {
        int me = ++attempt; String verifier = random(64), state = random(16);
        ServerSocket s = null;
        for (int n = 0; s == null; n++) { try { ServerSocket x = new ServerSocket(); x.setReuseAddress(true); x.bind(new InetSocketAddress(InetAddress.getByName("127.0.0.1"), 43127)); s = x; } catch (IOException e) { if (n > 20) throw new Oops(0, "", "Another app is using 127.0.0.1:43127, so Spotify cannot report back."); sleep(100); } }
        String code = null;
        try {
            s.setSoTimeout(300);
            open.accept(accounts + "authorize?" + new Uri.Builder().appendQueryParameter("response_type", "code").appendQueryParameter("client_id", set.getString("client_id", "")).appendQueryParameter("scope", SCOPES).appendQueryParameter("redirect_uri", REDIRECT)
                .appendQueryParameter("state", state).appendQueryParameter("code_challenge_method", "S256").appendQueryParameter("code_challenge", b64(sha(verifier))).appendQueryParameter("show_dialog", "true").build().getEncodedQuery());
            for (long end = System.nanoTime() + 600 * 1000000000L; code == null; ) {
                if (attempt != me) throw new Oops(0, "replaced", ""); // a second press replaces the first
                if (System.nanoTime() - end > 0) throw new Oops(0, "", "Spotify sign-in timed out. Try again.");
                try (Socket c = s.accept()) {
                    c.setSoTimeout(2000); ByteArrayOutputStream b = new ByteArrayOutputStream(); InputStream in = c.getInputStream(); int x; while (b.size() < 8192 && !b.toString().endsWith("\r\n\r\n") && (x = in.read()) >= 0) b.write(x);
                    String[] line = b.toString().split("\r\n", 2)[0].split(" "); Uri u = Uri.parse("http://x" + (line.length > 1 && line[0].equals("GET") ? line[1] : "/"));
                    boolean ours = "/callback".equals(u.getPath()) && state.equals(u.getQueryParameter("state")); // anything else is a page guessing, or the browser asking for an icon
                    code = ours ? u.getQueryParameter("code") : null; boolean ok = code != null && !code.isEmpty();
                    String title = ok ? "VOISIFY is connected" : ours ? "Spotify was not connected" : "Nothing here";
                    byte[] page = utf("<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width'><title>" + title + "</title><body style=\"margin:0;height:100vh;display:grid;place-content:center;text-align:center;background:#07060B;color:#F5F3FF;font:17px system-ui\"><h1 style=\"font-size:26px;font-weight:600;margin:0 0 22px\">" + title + "</h1>"
                        + (ours ? "<a href=\"voisify://back\" style=\"background:#8B5CF6;color:#07060B;padding:15px 26px;border-radius:18px;text-decoration:none;font-weight:600\">Back to VOISIFY</a><script>location.href='voisify://back'</script>" : ""));
                    OutputStream o = c.getOutputStream(); o.write(utf("HTTP/1.1 " + (ours ? "200 OK" : "404 Not Found") + "\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: " + page.length + "\r\nConnection: close\r\n\r\n")); o.write(page); o.flush();
                    if (ours && !ok) throw new Oops(0, "", "access_denied".equals(u.getQueryParameter("error")) ? "You cancelled the Spotify sign-in." : "Spotify said: " + u.getQueryParameter("error"));
                } catch (SocketTimeoutException e) { /* keep waiting */ }
            }
        } catch (IOException e) { throw new Oops(0, "", "The sign-in did not work: " + e.getMessage()); } finally { try { s.close(); } catch (IOException e) { /* gone anyway */ } }
        synchronized (this) { token("grant_type", "authorization_code", "code", code, "redirect_uri", REDIRECT, "code_verifier", verifier); }
    }
    static void sleep(long ms) { try { Thread.sleep(ms); } catch (InterruptedException e) { Thread.currentThread().interrupt(); } }
    Item me() throws Oops { JSONObject v = get("me", 7 * DAY); Item i = new Item(); i.kind = Item.ARTIST; i.id = Item.s(v, "id"); i.name = Item.s(v, "display_name"); return i; }
    void forget() {
        File[] l = new File(dir, "api").listFiles(); if (l != null) for (File f : l) f.delete();
        new File(dir, "history.json").delete(); heard.clear(); versions.clear(); synchronized (blocked) { blocked.clear(); }
        access = null; scope = 0; set.edit().remove("refresh").remove("blocked").remove("last").commit();
    }

    // ---------- asking ----------
    JSONObject call(String method, String path, String query, JSONObject body) throws Oops {
        // Spotify counts by groups of requests and does not say which belong together, so each kind is blocked on its own
        String kind = method + " " + path.replaceAll("[A-Za-z0-9]{20,}", "*");
        synchronized (blocked) { Long t = blocked.get(kind); if (t != null && t > now()) throw quota(t); }
        for (int n = 0; ; n++) {
            Answer r;
            String key = access();
            try { r = http(method, api + path + (query.isEmpty() ? "" : "?" + query), "Bearer " + key, "application/json", body != null ? utf(body.toString()) : method.equals("PUT") || method.equals("POST") ? new byte[0] : null); } catch (IOException e) { throw offline(); }
            if (r.status / 100 == 2) { String t = r.text().trim(); try { return t.startsWith("[") ? new JSONObject().put("list", new JSONArray(t)) : r.json(); } catch (JSONException e) { return new JSONObject(); } }
            JSONObject e = r.json().optJSONObject("error"); String reason = Item.s(e, "reason"), said = Item.s(e, "message"), all = r.text();
            long wait = 0; try { wait = r.retry == null ? 0 : Long.parseLong(r.retry.trim()); } catch (NumberFormatException x) { /* a date: take the usual time */ }
            if (r.status == 401 && n == 0) { synchronized (this) { if (key.equals(access)) access = null; } continue; }
            if (r.status == 429 && reason.equals("QUOTA_EXCEEDED")) {
                long t = now() + Math.min(Math.max(wait == 0 ? 900 : wait, 30), 3 * 86400);
                synchronized (blocked) { blocked.put(kind, t); set.edit().putString("blocked", new JSONObject(blocked).toString()).apply(); }
                throw quota(t);
            }
            if (r.status == 429) { if (n < 2 && wait <= 15) { sleep(1000 * (wait == 0 ? 2 + n * 3 : wait)); continue; } throw new Oops(429, "", "Spotify asked VOISIFY to slow down. Try again in a minute."); }
            if (r.status == 403 && (all.contains("not be registered") || all.contains("not registered"))) throw new Oops(403, "NOT_REGISTERED", "This Spotify account is not allowed to use this key. Sign in with the account that made the key, or have its owner add your email under User Management in the dashboard.");
            if (r.status == 403 && said.toLowerCase(Locale.ROOT).contains("scope")) { scope = 1; throw new Oops(403, "SCOPE", "Spotify has not allowed VOISIFY to change playlists yet."); }
            throw new Oops(r.status, reason, !said.isEmpty() ? said : "Spotify error " + r.status);
        }
    }
    static String q(String... kv) { Uri.Builder b = new Uri.Builder(); for (int n = 0; n < kv.length; n += 2) b.appendQueryParameter(kv[n], kv[n + 1]); return b.build().getEncodedQuery(); }
    private JSONObject get(String path, int minutes, String... query) throws Oops { return get(path, minutes, "", query); }
    /** Answers are kept on the phone. One that is too old is still better than none: when Spotify refuses or cannot be reached it is used
     *  again, and the page says so. `version`: remembered apart from other states of the same list. */
    private JSONObject get(String path, int minutes, String version, String[] query) throws Oops {
        String ask = query.length == 0 ? "" : q(query), key = path + "?" + ask + " " + version; File f = kept(key);
        asked.set(false);
        synchronized (asking) { while (asking.contains(key)) try { asking.wait(); } catch (InterruptedException e) { throw offline(); } asking.add(key); } // two that need the same share one question
        try {
            JSONObject was = null; try { was = new JSONObject(text(f)); } catch (JSONException e) { /* not asked yet */ }
            if (was != null && was.optLong("at") + minutes * 60L > now() && !Boolean.TRUE.equals(fresh.get())) return was.getJSONObject("data");
            try {
                JSONObject v = call("GET", path, ask, null); asked.set(true); slim(v);
                save(f, utf(new JSONObject().put("at", now()).put("data", v).toString())); return v;
            } catch (Oops e) { if (!e.passing() || was == null) throw e; old.set(e.getMessage()); return was.getJSONObject("data"); }
        } catch (JSONException e) { throw new Oops(0, "", "Spotify’s answer cannot be read."); } finally { synchronized (asking) { asking.remove(key); asking.notifyAll(); } }
    }
    private File kept(String key) { return new File(dir, "api/" + b64(sha(key)).substring(0, 20)); }
    private static final String[] USELESS = { "available_markets", "external_ids", "external_urls", "href", "preview_url", "copyrights", "linked_from", "video_thumbnail", "added_by", "disc_number", "is_local", "popularity" };
    private static void slim(Object v) {
        if (v instanceof JSONObject) { JSONObject o = (JSONObject) v; for (String k : USELESS) o.remove(k); for (java.util.Iterator<String> k = o.keys(); k.hasNext(); ) slim(o.opt(k.next())); }
        if (v instanceof JSONArray) { JSONArray a = (JSONArray) v; for (int n = 0; n < a.length(); n++) slim(a.opt(n)); }
    }
    void sweep() { File[] l = new File(dir, "api").listFiles(); if (l != null) for (File f : l) if (f.lastModified() < System.currentTimeMillis() - 60L * 86400000) f.delete(); }

    // ---------- lists ----------
    private static List<Item> items(JSONArray a, String in, int from) {
        List<Item> l = new ArrayList<>();
        for (int n = 0; a != null && n < a.length(); n++) {
            JSONObject o = a.optJSONObject(n); if (o == null) continue;
            JSONObject x = in == null ? o : o.optJSONObject(in); if (x == null && in != null) x = o.optJSONObject("item");
            Item i = Item.parse(x); if (i == null || i.name.isEmpty() && i.uri.isEmpty()) continue;
            i.at = from + n; i.added = Item.s(o, "added_at"); i.played = Item.s(o, "played_at"); if (in != null) { JSONObject c = o.optJSONObject("context"); if (c != null) i.owner = Item.s(c, "uri"); }
            l.add(i);
        }
        return l;
    }
    private static List<Item> once(List<Item> l, int max) { Set<String> s = new HashSet<>(); List<Item> o = new ArrayList<>(); for (Item i : l) if (o.size() < max && s.add(i.uri)) o.add(i); return o; }
    private List<Item> all(String path, String in, int max, int minutes) throws Oops {
        List<Item> l = new ArrayList<>();
        for (int at = 0; at < max; at += 50) { JSONObject v = get(path, minutes, "limit", "50", "offset", "" + at); l.addAll(items(v.optJSONArray("items"), in, at)); if (v.isNull("next")) break; }
        return l;
    }
    /** What was played last: here, as VOISIFY itself knows, and on other devices, as Spotify tells every few hours. */
    private List<Item> recent() throws Oops {
        List<Item> l; synchronized (heard) { l = new ArrayList<>(heard); }
        try { l.addAll(items(get("me/player/recently-played", 180, "limit", "50").optJSONArray("items"), "track", 0)); } catch (Oops e) { if (l.isEmpty()) throw e; }
        Collections.sort(l, (a, b) -> b.played.compareTo(a.played)); return l;
    }
    void hear(Item i, String context) {
        synchronized (heard) {
            if (!heard.isEmpty() && heard.get(0).uri.equals(i.uri)) return;
            Item n = Item.parse(i.json()); n.owner = context; java.text.SimpleDateFormat f = new java.text.SimpleDateFormat("yyyy-MM-dd'T'HH:mm:ss'Z'", Locale.ROOT); f.setTimeZone(java.util.TimeZone.getTimeZone("UTC")); n.played = f.format(new java.util.Date());
            heard.add(0, n); while (heard.size() > 100) heard.remove(heard.size() - 1);
            JSONArray a = new JSONArray(); for (Item h : heard) a.put(h.json()); save(new File(dir, "history.json"), utf(a.toString()));
        }
    }
    private Item seen(Item i) { // title and cover from Spotify's page for link previews: open to everyone, no key, no quota
        try { Answer a = http("GET", embed + "?" + q("url", "https://open.spotify.com/" + Item.KINDS[i.kind] + "/" + i.id), null, null, null); if (a.status == 404) return null; JSONObject v = a.json(); if (a.status == 200) { if (!Item.s(v, "title").isEmpty()) i.name = Item.s(v, "title"); if (!Item.s(v, "thumbnail_url").isEmpty()) { i.pics.add(Item.s(v, "thumbnail_url")); i.sizes.add(300); } } } catch (IOException e) { /* the name is there already */ }
        return i;
    }
    /** One of the lists VOISIFY makes itself: what you play a lot now, what you used to play, a draw from Liked Songs. */
    List<Item> mix(int n) throws Oops {
        List<Item> l;
        if (n == 2) {
            JSONObject v = get("me/tracks", 7 * DAY, "limit", "50", "offset", "0"); int all = v.optInt("total"); l = items(v.optJSONArray("items"), "track", 0);
            if (all > 50) { l.clear(); for (int k = 0; k < 2; k++) l.addAll(items(get("me/tracks", 7 * DAY, "limit", "50", "offset", "" + 50 * new SecureRandom().nextInt((all - 1) / 50 + 1)).optJSONArray("items"), "track", 0)); }
        } else {
            List<Item> now = items(get("me/top/tracks", DAY, "time_range", "short_term", "limit", "50").optJSONArray("items"), null, 0); l = now;
            if (n == 1) { Set<String> s = new HashSet<>(); for (Item i : now) s.add(i.uri); l = new ArrayList<>(); for (Item i : items(get("me/top/tracks", DAY, "time_range", "long_term", "limit", "50").optJSONArray("items"), null, 0)) if (!s.contains(i.uri)) l.add(i); }
        }
        l = once(l, 100); Collections.shuffle(l); return l;
    }

    Page load(String what, int from, boolean anew, int upto) throws Oops {
        fresh.set(anew); old.set(null);
        try {
            Page p = page(what, from);
            while (from == 0 && p.next >= 0 && p.items.size() < upto && (what.equals("liked") || what.startsWith("playlist:"))) { Page m = page(what, p.next); p.items.addAll(m.items); p.next = m.next; } // nobody loses their place
            if (p.note == null) p.note = old.get(); return p;
        } finally { fresh.set(false); }
    }
    private static Page part(JSONObject v, List<Item> l, int from) {
        Page p = new Page(l); JSONArray a = v.optJSONArray("items"); int n = a == null ? 0 : a.length(); // songs Spotify has removed come back empty but still count
        p.next = v.isNull("next") || n == 0 ? -1 : from + n; p.total = v.optInt("total", -1); return p;
    }
    private JSONObject head(String id, int minutes) throws Oops { JSONObject v = get("playlists/" + id, minutes, "fields", FIELDS); return v.has("type") && v.has("snapshot_id") ? v : get("playlists/" + id, minutes); }
    private JSONObject newest(int minutes) throws Oops { return get("me/tracks", minutes, "limit", "50", "offset", "0"); }
    private static String state(JSONObject v) { JSONArray a = v.optJSONArray("items"); return v.optInt("total") + " " + (a == null || a.length() == 0 ? "" : Item.s(a.optJSONObject(0), "added_at")); }
    /** Which state a list is in now, by Spotify's word. */
    String version(String what) throws Oops { return what.equals("liked") ? state(newest(0)) : Item.s(head(what.substring(9), 0), "snapshot_id"); }
    private Page page(String what, int from) throws Oops {
        String[] fifty = { "limit", "50", "offset", "" + from }; int c = what.indexOf(':'); String id = what.substring(c + 1);
        switch (c < 0 ? what : what.substring(0, c)) {
            case "playlists": return new Page(all("me/playlists", null, 200, 15));
            case "albums": return new Page(all("me/albums", "album", 300, 720));
            case "artists": { JSONObject a = get("me/following", DAY, "type", "artist", "limit", "50").optJSONObject("artists"); return new Page(items(a == null ? null : a.optJSONArray("items"), null, 0)); }
            case "recent": return new Page(once(recent(), 30));
            case "topartists": return new Page(items(get("me/top/artists", DAY, "time_range", "medium_term", "limit", "20").optJSONArray("items"), null, 0));
            case "toptracks": return new Page(items(get("me/top/tracks", DAY, "time_range", "short_term", "limit", "20").optJSONArray("items"), null, 0));
            case "jump": { // the lists and albums the last songs came from
                Map<String, Item> mine = new HashMap<>(); try { for (Item p : all("me/playlists", null, 200, 15)) mine.put(p.uri, p); } catch (Oops e) { /* albums will do */ }
                List<Item> l = new ArrayList<>();
                for (Item t : recent()) { Item p = mine.get(t.owner); if (p == null && !t.albumId.isEmpty()) { p = Item.of(Item.ALBUM, t.albumId, t.album); p.artists = t.artists; p.pics = t.pics; p.sizes = t.sizes; } if (p != null) l.add(p); }
                return new Page(once(l, 14));
            }
            case "ready": {
                String[] r = READY[Integer.parseInt(id)]; File f = new File(dir, "ready" + id + ".json"); List<Item> l = new ArrayList<>();
                if (f.lastModified() > System.currentTimeMillis() - 7L * 86400000) try { JSONArray a = new JSONArray(text(f)); l = items(a, null, 0); } catch (JSONException e) { /* made again */ }
                if (l.isEmpty()) { boolean whole = true; for (int n = 1; n < r.length; n += 2) { Item i = seen(Item.of(Item.PLAYLIST, r[n + 1], r[n])); if (i != null) { i.owner = "Spotify"; whole &= !i.pics.isEmpty(); l.add(i); } } if (whole) { JSONArray a = new JSONArray(); for (Item i : l) a.put(i.json()); save(f, utf(a.toString())); } }
                return new Page(l);
            }
            case "liked": {
                JSONObject v; String s;
                if (from == 0) { v = newest(10); s = state(v); versions.put("liked", s); } else { s = versions.containsKey("liked") ? versions.get("liked") : ""; v = get("me/tracks", DAY, s, fifty); }
                Page p = part(v, items(v.optJSONArray("items"), "track", from), from); p.version = s; p.asked = from == 0 && Boolean.TRUE.equals(asked.get()); return p;
            }
            case "playlist": {
                Item h = null; boolean a = false; if (from == 0) { h = Item.parse(head(id, 10)); a = Boolean.TRUE.equals(asked.get()); if (h != null) versions.put(id, h.version); }
                String s = versions.containsKey(id) ? versions.get(id) : ""; Page p;
                try { JSONObject v = get("playlists/" + id + "/items", s.isEmpty() ? 60 : 14 * DAY, s, fifty); p = part(v, items(v.optJSONArray("items"), "track", from), from); }
                catch (Oops e) { if (h == null) throw e; p = new Page(); if (e.passing()) old.set(e.getMessage()); else p.hidden = true; } // playable, but not listed for other apps
                p.head = h; p.version = s; p.asked = a; return p;
            }
            case "album": {
                JSONObject v, a = from == 0 ? get("albums/" + id, 14 * DAY) : null; v = a != null ? a.optJSONObject("tracks") : get("albums/" + id + "/tracks", 14 * DAY, fifty); if (v == null) v = new JSONObject();
                Page p = part(v, items(v.optJSONArray("items"), null, from), from); p.head = Item.parse(a); if (p.head != null) for (Item i : p.items) { i.pics = p.head.pics; i.sizes = p.head.sizes; i.album = p.head.name; i.albumId = id; } return p;
            }
            case "artist": { Page p = new Page(); p.head = Item.parse(get("artists/" + id, 14 * DAY)); if (p.head != null) for (Item i : find("artist:\"" + p.head.name + "\"", "track", 10)) for (String[] x : i.artists) if (x[1].equals(id)) { p.items.add(i); break; } return p; }
            case "artistalbums": return new Page(items(get("artists/" + id + "/albums", 2 * DAY, "include_groups", "album,single", "limit", "10").optJSONArray("items"), null, 0));
            case "search": return new Page(find(id, "track,artist,album,playlist", 10));
            default: throw new Oops(0, "", what);
        }
    }
    private List<Item> find(String q, String kinds, int limit) throws Oops {
        JSONObject v = get("search", 7 * DAY, "q", q, "type", kinds, "limit", "" + limit); List<Item> l = new ArrayList<>();
        for (String k : new String[] { "tracks", "artists", "albums", "playlists" }) { JSONObject o = v.optJSONObject(k); if (o != null) l.addAll(items(o.optJSONArray("items"), null, 0)); }
        return l;
    }
    Item track(String id) throws Oops { return Item.parse(get("tracks/" + id, 60 * DAY)); }

    // ---------- changing ----------
    /** Sends one change of a playlist and returns the state it is in then. */
    String edit(String id, String method, JSONObject body, String version) throws Oops {
        try { if (!version.isEmpty() && !method.equals("POST")) body.put("snapshot_id", version); } catch (JSONException e) { throw new IllegalStateException(e); }
        try {
            String s = Item.s(call(method, "playlists/" + id + "/items", "", body), "snapshot_id");
            kept("playlists/" + id + "?" + q("fields", FIELDS) + " ").delete(); versions.put(id, s); return s;
        } catch (Oops e) { throw e.status == 403 && !e.notAllowed() ? new Oops(403, "", "Spotify does not let you change this playlist.") : e; }
    }

    // ---------- lyrics ----------
    /** Null: nobody has written them down yet. */
    JSONObject words(Item i) throws Oops {
        String by = i.artists.isEmpty() ? "" : i.artists.get(0)[0]; if (by.isEmpty()) return null;
        File f = kept("lyrics " + i.uri); String had = text(f); if (!had.isEmpty() && (had.length() > 3 || f.lastModified() > System.currentTimeMillis() - 3L * 86400000)) try { return had.length() > 3 ? new JSONObject(had) : null; } catch (JSONException e) { /* asked again */ }
        try {
            Answer a = http("GET", lyrics + "get?" + q("track_name", i.name, "artist_name", by, "album_name", i.album, "duration", "" + Math.round(i.ms / 1000f)), null, null, null); JSONObject v = a.status == 200 ? a.json() : null;
            if (v == null || Item.s(v, "syncedLyrics").isEmpty()) { // the same song under a slightly different name: about as long, and with times if there is one
                Answer s = http("GET", lyrics + "search?" + q("track_name", i.name.split(" - ")[0].replaceAll("(?i)\\s*[(\\[](feat|ft|with )[^)\\]]*[)\\]]", ""), "artist_name", by), null, null, null);
                try { JSONArray l = new JSONArray(s.text()); for (int n = 0; n < l.length(); n++) { JSONObject x = l.getJSONObject(n); boolean timed = !Item.s(x, "syncedLyrics").isEmpty(); if (Math.abs(x.optDouble("duration") - i.ms / 1000.0) < 4 && (timed || v == null && !Item.s(x, "plainLyrics").isEmpty())) { v = x; if (timed) break; } } } catch (JSONException e) { /* nothing there */ }
            }
            save(f, utf(v == null ? "-" : v.toString())); return v;
        } catch (IOException e) { throw new Oops(0, "offline", "The lyrics service cannot be reached."); }
    }
}
