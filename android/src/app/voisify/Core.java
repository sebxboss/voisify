package app.voisify;

import android.content.Context;
import android.content.SharedPreferences;
import android.net.ConnectivityManager;
import android.net.LinkProperties;
import android.net.Network;
import android.os.Handler;
import android.os.Looper;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** Everything VOISIFY knows and does, apart from drawing it. Lives on the main thread; what takes time runs in `job`. */
final class Core implements Engine.Listener {
    private static Core it;
    static Core get(Context c) { if (it == null) it = new Core(c.getApplicationContext()); return it; }

    interface Work<T> { T go() throws Oops; }
    interface Done<T> { void go(T t, Oops e); }
    interface Screen { void show(); void page(String what); void say(String t); void go(String view); }
    static final class Slot { Page page = new Page(); boolean busy, loaded; long at, checked; String error; }
    /** What to play: a whole list, a song in it, or just songs. `first`: shown at once. `mixed`: shuffled, otherwise the songs come as they are listed. */
    static final class Play { String context = ""; int at = -1; List<String> songs = new ArrayList<>(); Item first; List<Item> rest = new ArrayList<>(); boolean mixed;
        static Play all(Item i) { Play p = new Play(); p.context = i.uri; return p; }
        static Play songs(List<Item> l, int from) { Play p = new Play(); for (Item i : l.subList(from, Math.min(l.size(), from + 1000))) p.songs.add(i.uri); p.first = l.get(from); p.rest = new ArrayList<>(l.subList(from + 1, Math.min(l.size(), from + 100))); return p; }
        static Play within(String context, List<Item> l, int n) { Play p = songs(l, n); p.context = context; p.at = l.get(n).at; return p; } }
    private static final class Start { Play play; double ms; boolean second; long sent = -1, begun = Player.ms(); String old, why; int id; boolean sure = true; } // sure: nothing else can have changed the song since
    private static final int BATCH = 100; // songs Spotify's servers get at once; the rest is handed over here when their turn comes
    private static final class Edit { Item list; String method; JSONObject body; Runnable here; String done; }

    final Context app; final SharedPreferences set; final Handler main = new Handler(Looper.getMainLooper()); final Api api; final Engine engine; final Sound sound; final Player player = new Player();
    final Map<String, Slot> slots = new HashMap<>(); final Map<String, Boolean> likes = new HashMap<>(); Screen screen; Item me;
    int status; String trouble = ""; boolean signing; String signError = "";
    private final ExecutorService pool = Executors.newFixedThreadPool(4); private final java.util.Set<String> asked = new java.util.HashSet<>();
    private Start start; private Play pending; private double pendingAt; private int clicks; private boolean claimed; private String device;
    private List<String> own; private List<Item> ownRest = new ArrayList<>(); private int ownAt; private boolean ownQueued; // songs handed over one by one, when Spotify's servers do not take the list
    private List<String> line = new ArrayList<>(); private int lineAt; // the songs of a start that is no list of Spotify's, and which of them plays
    private final Map<String, Long> leftover = new HashMap<>(); // songs that were lined up already when something else was started, and when they left the queue. The player cannot take them back, so they are passed over when they come
    private boolean mixed, noLiked; private long mixedUntil; // whether the last start was a shuffled one, and until when the player is held to it
    private final ArrayDeque<Edit> edits = new ArrayDeque<>(); private boolean editing;

    private Core(Context c) {
        app = c; set = c.getSharedPreferences("voisify", 0); boolean test = (c.getApplicationInfo().flags & 2) != 0; // only builds for testing listen to these
        api = new Api(c.getFilesDir(), set, test ? set.getString("test_server", null) : null); sound = new Sound(c); engine = new Engine(c, test ? set.getInt("test_player", 0) : 0, this); equalize();
        try { JSONObject l = new JSONObject(set.getString("last", "")); player.item = Item.parse(l.getJSONObject("item")); player.context = l.getString("context"); player.rest(l.getDouble("ms")); player.shuffle.tell(l.optBoolean("mixed") ? 1 : 0); JSONArray n = l.optJSONArray("line"); for (int k = 0; n != null && k < n.length(); k++) line.add(n.getString(k)); n = l.getJSONArray("next"); for (int k = 0; k < n.length(); k++) player.next.add(Item.parse(n.getJSONObject(k))); } catch (JSONException e) { /* first run */ }
        ((ConnectivityManager) c.getSystemService(Context.CONNECTIVITY_SERVICE)).registerDefaultNetworkCallback(new ConnectivityManager.NetworkCallback() { @Override public void onLinkPropertiesChanged(Network n, LinkProperties p) { pool.execute(engine::names); } });
        if (signedIn()) { engine.start(); pool.execute(api::sweep); who(); }
    }
    boolean signedIn() { return set.getBoolean("signed_in", false); }
    private void who() { job(api::me, (i, e) -> { if (i != null) { me = i; page(""); } else failed(e); }); }
    <T> void job(Work<T> w, Done<T> d) {
        pool.execute(() -> { T t = null; Oops x = null; try { t = w.go(); } catch (Oops e) { x = e; } catch (RuntimeException e) { android.util.Log.e("VOISIFY", "job", e); x = new Oops(0, "", "Something went wrong: " + e); } T r = t; Oops o = x; main.post(() -> d.go(r, o)); });
    }
    void say(String t) { if (screen != null && !t.isEmpty()) screen.say(t); }
    private void page(String what) { if (screen != null) screen.page(what); }
    void failed(Oops e) { if (e != null && e.signedOut() && signedIn()) logout(e.getMessage()); }

    // ---------- the account ----------
    void login(String id, java.util.function.Consumer<String> open) {
        id = id.trim(); signError = "";
        if (!id.matches("[0-9a-zA-Z]{32}")) { signError = "A Client ID has 32 letters and digits. Copy it from your app in the dashboard."; page("login"); return; }
        set.edit().putString("client_id", id).apply(); signing = true; page("login"); PlayService.update(this);
        job(() -> { api.consent(open); return api.me(); }, (i, e) -> { // signing in works for any account; only a real request shows whether the key accepts it
            if (e != null && e.reason.equals("replaced")) return;
            signing = false; if (e != null) { signError = e.getMessage(); api.forget(); page("login"); } else { me = i; set.edit().putBoolean("signed_in", true).apply(); slots.clear(); engine.start(); if (screen != null) screen.go(new java.io.File(app.getFilesDir(), "soloist/key-saved").exists() ? "home" : "setup"); }
            PlayService.update(this);
        });
    }
    void logout(String why) { set.edit().putBoolean("signed_in", false).commit(); engine.unpair(); engine.rest(); api.forget(); slots.clear(); likes.clear(); player.item = null; player.active = false; player.next.clear(); player.giveUp(); player.playing.tell(0); start = null; pending = null; me = null; signError = why; claimed = false; refresh(); if (screen != null) screen.go("login"); }

    // ---------- lists ----------
    /** The list as it is known, and fetched when it is older than `minutes`. */
    Slot need(String what, int minutes) { Slot s = slots.get(what); if (s == null) slots.put(what, s = new Slot()); if (!s.busy && (!s.loaded && s.error == null || Player.ms() - s.at > (s.error != null ? 1 : minutes) * 60000L)) fetch(what, 0, false); return s; }
    void renew(String what) { Slot s = slots.get(what); if (s == null || !s.busy) fetch(what, 0, true); }
    void more(String what) { Slot s = slots.get(what); if (s != null && !s.busy && s.page.next >= 0 && s.error == null) fetch(what, s.page.next, false); }
    private void fetch(String what, int from, boolean anew) {
        for (Edit e : edits) if (what.equals("playlist:" + e.list.id)) return; // what comes back now would be older than the screen
        Slot s = slots.get(what); if (s == null) slots.put(what, s = new Slot()); Slot f = s; s.busy = true; int upto = from == 0 ? s.page.items.size() : 0;
        job(() -> api.load(what, from, anew, upto), (p, e) -> {
            f.busy = false; f.at = Player.ms(); failed(e);
            for (Edit x : edits) if (what.equals("playlist:" + x.list.id)) return;
            if (e != null) f.error = e.getMessage();
            else if (from == 0) { f.page = p; f.loaded = true; f.error = null; if (p.asked) f.checked = Player.ms(); if (what.equals("liked")) for (Item i : p.items) likes.put(i.uri, true); }
            else if (f.page.next == from && f.page.version.equals(p.version)) { f.page.items.addAll(p.items); f.page.next = p.next; if (what.equals("liked")) for (Item i : p.items) likes.put(i.uri, true); }
            page(what);
        });
    }
    /** Notices what was changed in Spotify: asks for the list's state when it is opened and once a minute while it is on the screen. */
    void watch(String what) {
        Slot s = slots.get(what); if (s == null || !s.loaded || s.busy || !(what.equals("liked") || what.startsWith("playlist:")) || Player.ms() - s.checked < 55000 && s.checked != 0) return;
        s.checked = Player.ms();
        job(() -> api.version(what), (v, e) -> { failed(e); if (v != null && !v.isEmpty() && !s.busy && edits.isEmpty() && !v.equals(s.page.version)) fetch(what, 0, false); });
    }
    boolean mine(Item list) { return list != null && list.kind == Item.PLAYLIST && (list.shared || me != null && !me.id.isEmpty() && me.id.equals(list.ownerId)); }
    private static JSONObject json(Object... kv) { try { JSONObject o = new JSONObject(); for (int n = 0; n < kv.length; n += 2) o.put((String) kv[n], kv[n + 1]); return o; } catch (JSONException e) { throw new IllegalStateException(e); } }
    void move(Item list, int from, int to) { edit(list, "PUT", json("range_start", from, "insert_before", to, "range_length", 1), "", () -> { Slot s = slots.get("playlist:" + list.id); if (s != null) s.page.move(from, to); }); }
    void add(Item list, Item song) { edit(list, "POST", json("uris", new JSONArray(Collections.singletonList(song.uri))), song.name + " is in " + list.name + " now", () -> {}); }
    void remove(Item list, Item song) { edit(list, "DELETE", json("items", new JSONArray(Collections.singletonList(json("uri", song.uri)))), "Taken out of " + list.name, () -> { Slot s = slots.get("playlist:" + list.id); if (s != null) s.page.remove(song.uri); }); }
    private void edit(Item list, String method, JSONObject body, String done, Runnable here) {
        Edit e = new Edit(); e.list = list; e.method = method; e.body = body; e.here = here; e.done = done;
        if (api.scope == 1) { allow(e); return; }
        here.run(); page("playlist:" + list.id); edits.add(e); sendEdit();
    }
    private void sendEdit() { // one after the other: each counts from the state the one before has made
        Edit e = edits.peek(); if (editing || e == null) return; editing = true; String what = "playlist:" + e.list.id; Slot s = slots.get(what); String v = s == null ? "" : s.page.version;
        job(() -> api.edit(e.list.id, e.method, e.body, v), (n, x) -> {
            editing = false; edits.poll();
            if (x == null) { if (s != null) { s.page.version = n; s.checked = Player.ms(); } say(e.done); if (e.method.equals("POST") && s != null) { boolean more = false; for (Edit o : edits) more |= o.list.id.equals(e.list.id); if (!more) fetch(what, 0, true); } }
            else { failed(x); edits.removeIf(o -> o.list.id.equals(e.list.id)); if (s != null) fetch(what, 0, true); if (x.notAllowed()) allow(e); else say(e.list.name + " was not changed. " + x.getMessage()); }
            sendEdit();
        });
    }
    java.util.function.Consumer<String> browser = u -> {};
    /** A sign-in from before VOISIFY could change playlists: Spotify asks once more. */
    private void allow(Edit e) {
        say("Spotify asks once whether VOISIFY may change your playlists. Press Agree in your browser, the rest happens by itself."); signing = true; PlayService.update(this);
        job(() -> { api.consent(browser); return null; }, (n, x) -> { signing = false; PlayService.update(this); if (x == null && api.scope != 1) { e.here.run(); edits.add(e); page("playlist:" + e.list.id); sendEdit(); } else if (x != null && !x.reason.equals("replaced")) say(x.getMessage()); });
    }

    // ---------- likes ----------
    Boolean liked(Item i) {
        if (i == null || !i.uri.startsWith("spotify:track:")) return null;
        Boolean b = likes.get(i.uri);
        if (b == null && signedIn() && screen != null && asked.add("like " + i.uri)) job(() -> api.call("GET", "me/library/contains", Api.q("uris", i.uri), null), (v, e) -> { JSONArray a = v == null ? null : v.optJSONArray("list"); if (a != null) { likes.put(i.uri, a.optBoolean(0)); refresh(); } });
        return b;
    }
    void like(Item i, boolean on) {
        likes.put(i.uri, on); refresh(); page("");
        job(() -> api.call(on ? "PUT" : "DELETE", "me/library", Api.q("uris", i.uri), null), (v, e) -> { if (e != null) { failed(e); likes.put(i.uri, !on); say(e.getMessage()); refresh(); page(""); } else { Slot s = slots.get("liked"); if (s != null) { s.checked = 0; if (!on) { s.page.remove(i.uri); page("liked"); } } } });
    }

    // ---------- what the player says ----------
    @Override public void status(int s, String t) { main.post(() -> {
        int was = status; status = s; trouble = t; if (!signedIn()) return;
        if (s != Engine.READY && was == Engine.READY) { // the player went away in the middle of a song: remember where, and go on from there
            if ((player.sounding() || start != null) && pending == null) { pending = here(); pendingAt = player.now(); }
            claimed = false; start = null; player.hear(json("type", "device_changed", "is_active", false)); if (pending != null) player.expect(pending.first, pendingAt);
        }
        if (s == Engine.FAILED || s == Engine.PAIRING || s == Engine.NO_KEY) player.giveUp();
        if (s == Engine.READY && was != Engine.READY) { device = null; if (pending != null) { Play p = pending; pending = null; begin(p, pendingAt); } else claim(); }
        refresh(); page(s == was ? "setup" : "");
    }); }
    @Override public void message(JSONObject v) { main.post(() -> { if (signedIn()) heard(v); }); }
    private void heard(JSONObject v) {
        String list = player.context, listName = player.contextName; Player.News n = player.hear(v);
        if (own != null && player.context.isEmpty()) { player.context = list; player.contextName = listName; } // song by song is still that list
        if (!leftover.isEmpty() && v.optString("type").equals("queue_changed")) {
            for (Map.Entry<String, Long> l : leftover.entrySet()) { boolean in = false; for (Item i : player.next) in |= i.byHand && i.uri.equals(l.getKey()); if (!in && l.getValue() == 0) l.setValue(Player.ms()); }
            List<Item> l = new ArrayList<>(); for (Item i : player.next) if (!i.byHand || !leftover.containsKey(i.uri)) l.add(i); player.next = l;
        }
        if (own != null && v.optString("type").equals("queue_changed")) { // the player knows of one song at a time; what follows is for VOISIFY to know
            String ours = ownQueued && ownAt + 1 < own.size() ? own.get(ownAt + 1) : ""; List<Item> l = new ArrayList<>(); for (Item i : player.next) if (i.byHand && !i.uri.equals(ours)) l.add(i); l.addAll(ownNext()); player.next = l;
        }
        if (n.ask) engine.tell("get_state");
        if (n.song || n.on) engine.tell("get_queue", "limit", 30);
        if (n.song || n.on || player.bare != null || v.optString("type").equals("queue_changed")) fill();
        if (start != null) {
            if (player.sounding() && !player.waiting && (player.item == null || !player.item.uri.equals(start.old) || player.now() < start.ms + (Player.ms() - start.begun) + 3000)) {
                Start s = start; Item i = player.item, f = s.play.first; // neither what was tapped nor what comes right after it (Spotify passes over songs it may not play)
                if (s.sure && !s.second && !s.play.mixed && i != null && f != null && !i.uri.equals(s.old) && !i.name.isEmpty() && !i.name.equals(f.name) && !s.play.songs.subList(0, Math.min(4, s.play.songs.size())).contains(i.uri)) {
                    if (s.play.context.endsWith(":collection")) noLiked = true;
                    player.expect(f, s.ms); s.why = "Spotify started another song"; notHeard(); // what the player says about the other song is old news from now on
                } else { start = null; remember(); }
            }
        } else if (n.song && leftover.containsKey(player.item.uri) && (leftover.get(player.item.uri) == 0 || Player.ms() - leftover.get(player.item.uri) < 3000)) {
            leftover.remove(player.item.uri); engine.tell("skip_next"); player.skip();
        } else if (n.song) {
            boolean hand = false; for (Item x : player.next) if (x.byHand && x.uri.equals(player.item.uri)) hand = true; // comes in between
            int k = find(player.item.uri); if (k >= 0) lineAt = k;
            if (own != null && !hand) { if (ownQueued) { ownAt++; ownQueued = false; } else own = null; }
            remember();
        }
        inOrder();
        if (n.error != null) { engine.note("voisify: the player says: " + n.error); if (start != null && start.sent >= 0) { start.why = "Spotify’s player: " + n.error; notHeard(); } }
        refresh();
    }
    private final Runnable tick = this::tick;
    /** Things that are due although nobody said anything. */
    private void tick() {
        main.removeCallbacks(tick); long wait = 60000;
        if (start != null && start.sent >= 0) { long left = start.sent + 10000 - Player.ms(); if (left <= 0) notHeard(); else wait = left; }
        if (own == null && start == null && line.size() > BATCH && player.context.isEmpty() && !player.shuffle.on() && player.item != null && find(player.item.uri) == BATCH - 1) { own = line; ownRest = new ArrayList<>(); ownAt = BATCH - 1; ownQueued = false; } // the last one Spotify was given
        if (own != null && !ownQueued && ownAt + 1 < own.size() && player.sounding() && start == null && player.item != null) { long left = player.item.ms - player.now() - 9000; if (left <= 0) { ownQueued = true; engine.tell("add_to_queue", "uri", own.get(ownAt + 1)); } else wait = Math.min(wait, left + 20); }
        if (start != null || playing()) main.postDelayed(tick, wait);
    }
    boolean playing() { return player.playing.on() || player.waiting; }
    void refresh() { liked(player.item); tick(); PlayService.update(this); engine.calm = screen == null && !playing(); if (screen != null) screen.show(); }
    void remember() {
        Item i = player.item; if (i == null) return; if (player.sounding() && i.track() && !i.name.isEmpty()) { Item h = i; String c = player.context; pool.execute(() -> api.hear(h, c)); for (String w : new String[] { "recent", "jump" }) { Slot s = slots.get(w); if (s != null) s.at = 0; } }
        JSONArray n = new JSONArray(); for (Item x : player.next.subList(0, Math.min(20, player.next.size()))) n.put(x.json()); Play p = here(); set.edit().putString("last", json("item", i.json(), "context", p.context, "mixed", p.mixed, "ms", player.now(), "next", n, "line", new JSONArray(p.context.isEmpty() ? p.songs.subList(0, Math.min(300, p.songs.size())) : new ArrayList<String>())).toString()).apply();
    }
    private void fill() { // names of songs that came without
        List<Item> l = new ArrayList<>(player.next.subList(0, Math.min(6, player.next.size()))); if (player.item != null) l.add(player.item); if (player.bare != null) l.add(player.bare);
        for (Item i : l) if (i.name.isEmpty() && i.uri.startsWith("spotify:track:") && asked.add(i.id)) job(() -> api.track(i.id), (t, e) -> { if (t != null) { player.learn(t); refresh(); } });
    }
    /** Like Spotify's own apps: on start this phone becomes the device, unless music plays elsewhere. */
    private void claim() { if (claimed) return; claimed = true; job(() -> api.call("GET", "me/player", "", null), (v, e) -> { JSONObject d = v == null ? null : v.optJSONObject("device"); if (!(v != null && v.optBoolean("is_playing") && d != null && !Engine.DEVICE.equals(Item.s(d, "name"))) && start == null) engine.tell("activate"); engine.tell("get_state"); }); }

    // ---------- playing ----------
    /** The newest tap wins. */
    void play(Play p) { begin(p, 0); }
    private void begin(Play p, double ms) {
        leave(); own = null;
        if (status != Engine.READY) {
            pending = p; pendingAt = ms; if (status == Engine.OFF) engine.start();
            if (status == Engine.NO_KEY || status == Engine.PAIRING) { if (screen != null) screen.go("setup"); return; }
            player.expect(p.first, ms); refresh(); say(status == Engine.FAILED ? trouble : "Connecting to the player. Your song starts in a moment."); return;
        }
        Start s = new Start(); s.play = p; s.ms = ms; s.old = player.item == null ? null : player.item.uri; s.id = ++clicks; player.expect(p.first, ms); if (!p.rest.isEmpty()) player.next = new ArrayList<>(p.rest); start = s;
        if (!player.context.equals(p.context)) { player.context = Player.isList(p.context) ? p.context : ""; player.contextName = ""; }
        line = p.context.isEmpty() ? p.songs : new ArrayList<>(); lineAt = 0; mixed = p.mixed; mixedUntil = Player.ms() + 15000; inOrder();
        // a whole list from its beginning needs nobody but the player itself, unless it still shuffles
        if (!p.context.isEmpty() && !p.context.endsWith(":collection") && ms == 0 && (p.mixed || !player.shuffle.on()) && (p.songs.isEmpty() && p.first == null || p.at == 0 && !p.mixed)) { engine.tell("play", "uri", p.context); s.sent = Player.ms(); } else byServers();
        refresh();
    }
    /** Songs come as they are listed, unless Shuffle was pressed for this list. The player itself carries shuffling along from one list to the next, and takes it over from the account when it becomes the device. */
    private void inOrder() {
        if (Player.ms() > mixedUntil || !player.active || player.shuffle.on() == mixed) return;
        player.shuffle.want(mixed ? 1 : 0); engine.tell("set_shuffle", "enabled", mixed); engine.tell("get_queue", "limit", 30);
    }
    private boolean mixed() { return Player.ms() < mixedUntil ? mixed : player.shuffle.on(); }
    /** The place of a song in the line, from the one that plays on first: the same song can be in a list twice. */
    private int find(String uri) { int k = lineAt < line.size() ? line.subList(lineAt, line.size()).indexOf(uri) : -1; return k >= 0 ? k + lineAt : line.indexOf(uri); }
    /** What comes next when songs are handed over one by one, for the screen. */
    private List<Item> ownNext() {
        List<Item> l = new ArrayList<>(); for (String u : own.subList(Math.min(own.size(), ownAt + 1), Math.min(own.size(), ownAt + 31))) { Item i = named(u); if (i == null) { i = new Item(); i.uri = u; i.id = u.substring(u.lastIndexOf(':') + 1); } l.add(i); } return l;
    }
    private Item named(String uri) { for (Item i : ownRest) if (i.uri.equals(uri)) return i; for (Slot s : slots.values()) for (Item i : s.page.items) if (i.uri.equals(uri)) return i; return null; }
    /** Liked Songs as a list of Spotify's, which goes on past what is loaded here. */
    String likedList() { return me == null || me.id.isEmpty() || noLiked ? "" : "spotify:user:" + me.id + ":collection"; }
    private void byServers() {
        Start s = start; s.sent = -1; Play p = s.play; JSONObject b = p.context.isEmpty() ? json("uris", new JSONArray(p.songs.subList(0, Math.min(BATCH, p.songs.size())))) : json("context_uri", p.context);
        try { if (!p.context.isEmpty()) { if (p.at >= 0) b.put("offset", json("position", p.at)); else if (!p.songs.isEmpty()) b.put("offset", json("uri", p.songs.get(0))); else if (!p.mixed && (p.context.startsWith("spotify:playlist:") || p.context.startsWith("spotify:album:"))) b.put("offset", json("position", 0)); } if (s.ms > 0) b.put("position_ms", (long) s.ms); } catch (JSONException e) { throw new IllegalStateException(e); }
        String known = device, told = engine.device;
        job(() -> {
            Oops why = null; String d = known != null ? known : told;
            for (int n = 0; n < 5; n++) {
                if (clicks != s.id) return null;
                try {
                    if (d == null) { JSONArray l = api.call("GET", "me/player/devices", "", null).optJSONArray("devices"); for (int k = 0; l != null && k < l.length(); k++) { JSONObject x = l.optJSONObject(k); if (Engine.DEVICE.equals(Item.s(x, "name")) && (d == null || Item.s(x, "id").equals(told) || x.optBoolean("is_active"))) d = Item.s(x, "id"); } }
                    if (d == null) why = new Oops(404, "", "Spotify does not see this phone yet."); else { api.call("PUT", "me/player/play", Api.q("device_id", d), b); return d; }
                } catch (Oops e) { why = e; if (e.status != 404 && e.status < 500) throw e; d = null; } // Spotify's servers need a moment to learn about a new player
                if (n == 0) engine.tell("activate");
                Api.sleep(300 + 200 * n);
            }
            throw why;
        }, (d, e) -> { failed(e); if (e != null && e.status >= 400 && e.status < 404 && p.context.endsWith(":collection")) noLiked = true; if (d != null) device = d; else if (e != null) device = null; if (start != s) return; s.sent = Player.ms(); if (e != null) { s.why = e.getMessage(); notHeard(); } tick(); });
    }
    /** A start brought no sound. Take the other route once; after that, say so. */
    private void notHeard() {
        Start s = start; engine.note("voisify: start " + (s.second ? 2 : 1) + " not heard: " + (s.why == null ? "no answer" : s.why));
        if (s.second) { start = null; player.giveUp(); engine.tell("get_state"); say(s.why != null ? s.why : "Spotify did not start this song. It may not be available in your country, or the connection is slow."); refresh(); return; }
        s.second = true; if (s.play.songs.isEmpty()) { byServers(); return; }
        s.sent = Player.ms(); s.why = null; engine.tell("play", "uri", s.play.songs.get(0)); if (s.ms > 1000) engine.tell("seek", "position_ms", (long) s.ms); own = s.play.songs; ownRest = s.play.rest; ownAt = 0; ownQueued = false; player.next = ownNext(); tick();
    }
    /** What plays here now, as something that can be started again. */
    private Play here() {
        Item i = player.item; if (i == null) return null; Play p = new Play(); p.first = i; for (Item n : player.next) if (!n.name.isEmpty()) p.rest.add(n);
        if (own != null) { p.songs = new ArrayList<>(own.subList(ownAt, own.size())); return p; }
        p.context = player.context; p.mixed = mixed(); int k = find(i.uri);
        if (p.context.isEmpty() && !p.mixed && k >= 0) p.songs = new ArrayList<>(line.subList(k, line.size())); // the player tells only the next few
        else { p.songs.add(i.uri); for (Item n : player.next) p.songs.add(n.uri); }
        return p;
    }
    void toggle() { if (playing()) pause(); else resume(); }
    void pause() { if (!playing()) return; start = null; player.waiting = false; pending = null; player.toggle(false); engine.tell("pause"); remember(); refresh(); }
    void resume() {
        if (playing()) return;
        if (player.item == null) { job(() -> api.load("recent", 0, false, 0), (p, e) -> { failed(e); if (p != null && !p.items.isEmpty()) play(Play.songs(p.items, 0)); else say(e != null ? e.getMessage() : "Pick something to play first."); }); return; }
        if (!player.active || status != Engine.READY) { begin(here(), player.now()); return; }
        player.toggle(true); engine.tell("play"); refresh();
        main.postDelayed(() -> { if (player.playing.on() && !player.toldPlaying() && start == null && player.item != null) begin(here(), player.now()); }, 2300); // play must mean sound
    }
    void skip(boolean fwd) {
        if (player.item == null) return;
        if (!player.active) { Play p = here(); if (fwd && p.songs.size() > 1) { p.songs.remove(0); p.first = null; for (Item n : p.rest) if (p.first == null && n.uri.equals(p.songs.get(0))) p.first = n; p.rest.remove(p.first); begin(p, 0); } else seek(0); return; }
        if (start != null) start.sure = false;
        if (own != null && !(fwd && !player.next.isEmpty() && player.next.get(0).byHand)) {
            int to = fwd ? ownAt + 1 : player.now() > 3000 || ownAt == 0 ? ownAt : ownAt - 1;
            if (fwd && ownQueued) { ownAt++; ownQueued = false; } else if (to < own.size()) { beginOwn(to); return; } // the first: the player has it already
        }
        if (fwd) player.skip(); engine.tell(fwd ? "skip_next" : "skip_prev"); engine.tell("get_queue", "limit", 30); refresh();
    }
    private void leave() { if (own != null && ownQueued && ownAt + 1 < own.size()) leftover.put(own.get(ownAt + 1), 0L); }
    private void beginOwn(int to) {
        leave();
        Start s = new Start(); s.play = new Play(); s.play.songs = own.subList(to, own.size()); s.play.first = named(own.get(to)); s.play.rest = ownRest; s.second = true; s.sent = Player.ms(); s.old = player.item == null ? null : player.item.uri; s.id = ++clicks;
        player.expect(s.play.first, 0); start = s; engine.tell("play", "uri", own.get(to)); ownAt = to; ownQueued = false; player.next = ownNext(); refresh();
    }
    /** To a song that is coming up; the list goes on from there. */
    void jump(int n) {
        List<Item> l = player.next; if (n >= l.size()) return; Item i = l.get(n); int to = ownAt + 1; for (Item x : l.subList(0, n)) if (!x.byHand) to++;
        if (!i.byHand && own != null && to < own.size() && !(ownQueued && to == ownAt + 1)) { beginOwn(to); return; }
        if (!i.byHand && own == null && (n > 2 || !player.active)) {
            Play p = new Play(); p.context = player.context; p.mixed = mixed(); p.first = i; p.rest = new ArrayList<>(l.subList(n + 1, l.size())); int k = p.context.isEmpty() && !p.mixed ? find(i.uri) : -1;
            if (k >= 0) p.songs = new ArrayList<>(line.subList(k, line.size())); else for (Item x : l.subList(n, l.size())) p.songs.add(x.uri);
            begin(p, 0); return;
        }
        for (int k = 0; k <= n; k++) skip(true);
    }
    void seek(int ms) { if (player.item == null) return; player.seek(ms); if (player.active) engine.tell("seek", "position_ms", ms); else player.rest(ms); refresh(); }
    void shuffle() { boolean on = !player.shuffle.on(); mixedUntil = 0; player.shuffle.want(on ? 1 : 0); engine.tell("set_shuffle", "enabled", on); engine.tell("get_queue", "limit", 30); refresh(); }
    /** Only this start is shuffled. Lists of Spotify's are mixed by Spotify, other songs here. */
    void shuffled(Play p) {
        List<Item> all = new ArrayList<>(p.rest); if (p.first != null) all.add(p.first); Play q = new Play(); q.context = p.context; q.mixed = !p.context.isEmpty(); q.songs = new ArrayList<>(p.songs); Collections.shuffle(q.songs);
        for (String u : q.songs) for (Item i : all) if (i.uri.equals(u)) { if (u.equals(q.songs.get(0))) q.first = i; else if (q.rest.size() < 99) q.rest.add(i); break; }
        play(q);
    }
    void repeat() { int n = (player.repeat.get() + 1) % 3; player.repeat.want(n); if (n == 2) engine.tell("set_repeat_track", "enabled", true); else { engine.tell("set_repeat_track", "enabled", false); engine.tell("set_repeat_context", "enabled", n == 1); } refresh(); }
    void enqueue(Item i) { if (!player.active) { play(Play.songs(Collections.singletonList(i), 0)); return; } engine.tell("add_to_queue", "uri", i.uri); engine.tell("get_queue", "limit", 30); say(i.name + " plays next"); }
    void mix(int n) { say("Putting it together…"); job(() -> api.mix(n), (l, e) -> { failed(e); if (l != null && !l.isEmpty()) play(Play.songs(l, 0)); else say(e != null ? e.getMessage() : "Not enough songs for this mix yet."); }); }

    // ---------- equalizer ----------
    int[] curve() { String s = set.getString("eq", ""); int[] c = new int[10]; if (!s.isEmpty()) { String[] p = s.split(","); for (int n = 0; n < 10; n++) c[n] = Integer.parseInt(p[n]); } return c; }
    void curve(int[] c, String name) { set.edit().putString("eq", Arrays.toString(c).replaceAll("[\\[\\] ]", "")).putString("eq_name", name).putBoolean("eq_on", true).apply(); equalize(); }
    void equalize() { sound.curve(set.getBoolean("eq_on", false) ? curve() : null); }
}
