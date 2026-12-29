package app.voisify;

import java.util.ArrayList;
import java.util.Iterator;
import java.util.List;
import org.json.JSONArray;
import org.json.JSONObject;

/** What this phone plays, put together from what Soloist reports and what was asked for a moment ago; the same rules as in the PC app:
 *  - what you just tapped shows at once and is only taken back when the player has not followed after a while;
 *  - a song stays on screen until another one is there, whatever half-empty reports come in between;
 *  - the clock runs only while sound comes out. */
final class Player {
    static final long PATIENCE = 2500;
    static long ms() { return System.nanoTime() / 1000000; }
    static final class Held { int told, want; long until; Held(int v) { told = v; } void tell(int v) { told = v; if (want == v) until = 0; } void want(int v) { want = v; until = ms() + PATIENCE; } int get() { return until > ms() ? want : told; } boolean on() { return get() != 0; } }
    static final class News { boolean song, ask, on, off; String error; }

    boolean active, waiting; Item item, bare; final Held playing = new Held(0), shuffle = new Held(0), repeat = new Held(0);
    String quality = "", context = "", contextName = ""; List<Item> next = new ArrayList<>();
    private double pos, speed, ahead, seek; private boolean compared; private long at = ms(), seekAt = -PATIENCE, leftUntil; private final List<String> left = new ArrayList<>(); // songs just left: late reports about them are old news

    double speed() { return waiting || !playing.on() ? 0 : speed; }
    int now() {
        boolean s = ms() - seekAt < PATIENCE; double p = (s ? seek : pos) + (ms() - (s ? seekAt : at)) * speed();
        return (int) Math.max(0, Math.min(p, item == null ? 0 : Math.max(item.ms, 1)));
    }
    private void anchor(double p) { pos = p; at = ms(); }
    boolean sounding() { return active && playing.told != 0 && speed > 0; }
    boolean toldPlaying() { return playing.told != 0; }

    private void status(String s) {
        anchor(now());
        if (s.equals("playing")) { playing.tell(1); if (speed == 0) speed = 1; }
        else if (s.equals("buffering")) { playing.tell(1); speed = 0; }
        else if (s.equals("paused") || s.equals("idle")) { playing.tell(0); speed = 0; }
    }
    /** `fresh`: sent because the position changed just now; that also shows how far the two clocks are apart. */
    private void position(JSONObject p, boolean fresh) {
        if (p == null || !p.has("position_ms")) return;
        double t = p.optDouble("timestamp_ms", 0), gap = t > 0 ? System.currentTimeMillis() - t : 0; if (fresh) { ahead = gap; compared = true; }
        double s = p.optDouble("speed", playing.told), age = gap - (compared ? ahead : 0); if (age < 0 || age > (item == null ? 1 : Math.max(item.ms, 1))) age = 0; // clocks that far apart tell nothing
        speed = s; anchor(p.optDouble("position_ms") + age * s);
        if (Math.abs(pos - (seek + (ms() - seekAt) * s)) < 2500) seekAt = -PATIENCE;
    }
    private boolean oldNews(String uri) { return ms() < leftUntil && left.contains(uri); }
    private boolean song(Item n) {
        boolean same = item != null && item.uri.equals(n.uri);
        if (same && (n.name.isEmpty() || n.pics.isEmpty())) n = item; // reports can come without the details
        if (n.name.isEmpty()) for (Item x : next) if (x.uri.equals(n.uri) && !x.name.isEmpty()) { n = x; break; }
        if (n.name.isEmpty() && item != null && !same) { bare = n; return false; } // shown as soon as somebody knows its name
        bare = null; item = n; return !same;
    }
    News hear(JSONObject v) {
        News n = new News(); String type = v.optString("type"), status = v.optString("status"); Item i = entity(v.optJSONObject("item"));
        switch (type) {
            case "auth_state": case "device_changed": if (v.has("is_active")) { turn(v.optBoolean("is_active"), n); n.ask |= n.on; } break;
            case "playback_state": {
                if (v.has("is_active")) turn(v.optBoolean("is_active"), n);
                if (i != null && oldNews(i.uri)) return n;
                options(v.optJSONObject("options")); String q = quality(v.optJSONObject("audio_quality")); if (q != null) quality = q; context(v.optJSONObject("context"));
                if (i == null) { status(status); return n; } // nothing named: the last song stays on screen
                n.song = song(i); if (n.song) seekAt = -PATIENCE;
                status(status); position(v.optJSONObject("position"), false); if (status.equals("buffering")) speed = 0;
                if (playing.told != 0 && speed > 0) waiting = false;
                break;
            }
            case "track_changed": if (i == null || oldNews(i.uri)) return n; n.song = song(i); if (n.song) { seekAt = -PATIENCE; anchor(0); } n.ask = true; break;
            case "playback_changed": { boolean on = status.equals("playing"); if (ms() >= leftUntil) { status(status); if (on) waiting = false; } else if (on) status(status); n.ask = on; break; }
            case "position_sync": position(v.optJSONObject("position"), true); break;
            case "options_changed": options(v.optJSONObject("options")); break;
            case "context_changed": context(v.optJSONObject("context")); break;
            case "queue_changed": {
                next = new ArrayList<>(); JSONArray a = v.optJSONArray("upcoming");
                for (int k = 0; a != null && k < a.length(); k++) { JSONObject o = a.optJSONObject(k); Item x = o == null ? null : entity(o.optJSONObject("item")); if (x != null) { x.byHand = Item.s(o, "source").equals("queue"); next.add(x); } }
                if (ms() < leftUntil && item != null) for (int k = 0; k < next.size(); k++) if (next.get(k).uri.equals(item.uri)) { next = new ArrayList<>(next.subList(k + 1, next.size())); break; } // the screen is ahead of the player after fast skips
                break;
            }
            case "error": n.error = v.optString("message", "unknown error"); break;
            default:
        }
        return n;
    }
    private void options(JSONObject o) { if (o == null) return; shuffle.tell(o.optBoolean("shuffle") ? 1 : 0); String r = o.optString("repeat"); repeat.tell(r.equals("context") ? 1 : r.equals("track") ? 2 : 0); }
    /** Playlists and the like. What plays song by song gets addresses of other kinds, and those cannot be started again. */
    static boolean isList(String uri) { for (String k : new String[] { "playlist:", "album:", "artist:", "show:", "user:" }) if (uri.startsWith("spotify:" + k)) return true; return false; }
    private void context(JSONObject c) { String u = Item.s(c, "uri"); if (u.isEmpty()) return; boolean list = isList(u); context = list ? u : ""; contextName = list ? Item.s(at(c, "decorations", "identity"), "name") : ""; }
    private void turn(boolean on, News n) { if (on == active) return; active = on; n.on = on; n.off = !on; if (!on) { anchor(now()); playing.tell(0); speed = 0; } }

    // ---------- wishes ----------
    /** Shows a song before the player has got to it. */
    void expect(Item n, double p) {
        boolean keep = n != null && item != null && n.uri.equals(item.uri);
        if (ms() >= leftUntil) left.clear();
        if (item != null && !keep) left.add(item.uri);
        if (n != null) { left.remove(n.uri); item = n; }
        leftUntil = ms() + (keep ? 0 : PATIENCE); seekAt = -PATIENCE; anchor(p); speed = 0; playing.want(1); waiting = true;
    }
    void skip() { if (!next.isEmpty() && !next.get(0).name.isEmpty()) expect(next.remove(0), 0); }
    void toggle(boolean on) { anchor(now()); seekAt = -PATIENCE; playing.want(on ? 1 : 0); if (on && speed == 0) speed = 1; }
    void seek(double p) { seek = p; seekAt = ms(); }
    void rest(double p) { seekAt = -PATIENCE; speed = 0; anchor(p); }
    void learn(Item i) {
        if (bare != null && bare.uri.equals(i.uri)) { bare = null; item = i; }
        if (item != null && item.uri.equals(i.uri) && item.name.isEmpty()) item = i;
        for (int k = 0; k < next.size(); k++) if (next.get(k).uri.equals(i.uri) && next.get(k).name.isEmpty()) next.set(k, i);
    }
    void giveUp() { waiting = false; leftUntil = 0; playing.until = 0; }

    private static JSONObject at(JSONObject o, String... way) { for (String k : way) o = o == null ? null : o.optJSONObject(k); return o; }
    private static String tail(String uri) { return uri.substring(uri.lastIndexOf(':') + 1); }
    private static String quality(JSONObject v) {
        switch (Item.s(v, "tier")) { case "lossless": return v.has("source_bit_depth") ? "Lossless, " + v.optInt("source_bit_depth") + " bit" : "Lossless"; case "very_high": return "Very high"; case "high": return "High"; case "normal": return "Normal"; case "low": return "Low"; default: return null; }
    }
    /** Soloist's description of a song. */
    static Item entity(JSONObject v) {
        String uri = Item.s(v, "uri"); if (uri.isEmpty()) return null;
        JSONObject d = v.optJSONObject("decorations"), p = at(d, "parent", "entity"), pd = at(p, "decorations"); Item i = new Item();
        i.uri = uri; i.id = tail(uri); i.name = Item.s(at(d, "identity"), "name"); JSONObject b = at(d, "playback"); i.ms = b == null ? 0 : b.optInt("duration_ms");
        for (JSONObject from : new JSONObject[] { at(d, "visual_identity"), at(pd, "visual_identity") }) {
            JSONArray c = from == null || !i.pics.isEmpty() ? null : from.optJSONArray("cover");
            for (int n = 0; c != null && n < c.length(); n++) { JSONObject x = c.optJSONObject(n); String s = Item.s(x, "size"); if (Item.s(x, "url").isEmpty()) continue; i.pics.add(Item.s(x, "url")); i.sizes.add(s.equals("small") ? 64 : s.equals("large") ? 640 : s.equals("xlarge") ? 1000 : 300); }
        }
        JSONArray c = d == null ? null : d.optJSONArray("creators");
        for (int n = 0; c != null && n < c.length(); n++) { JSONObject e = at(c.optJSONObject(n), "entity"); if (e != null) i.artists.add(new String[] { Item.s(at(e, "decorations", "identity"), "name"), tail(Item.s(e, "uri")) }); }
        i.album = Item.s(at(pd, "identity"), "name"); if (Item.s(p, "entity_type").equals("album")) i.albumId = tail(Item.s(p, "uri"));
        return i;
    }
}
