package app.voisify;

import java.util.ArrayList;
import java.util.List;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** A song, album, playlist or artist. */
final class Item {
    static final int TRACK = 0, ALBUM = 1, PLAYLIST = 2, ARTIST = 3;
    static final String[] KINDS = { "track", "album", "playlist", "artist" };
    int kind, ms, total = -1, at;
    String id = "", uri = "", name = "", album = "", albumId = "", owner = "", ownerId = "", version = "", added = "", played = "", date = "";
    boolean shared; // friends may change it too
    boolean byHand; // put in between with "Play next"
    List<String[]> artists = new ArrayList<>(); // name, id
    List<String> pics = new ArrayList<>();
    List<Integer> sizes = new ArrayList<>();

    static Item of(int kind, String id, String name) { Item i = new Item(); i.kind = kind; i.id = id; i.uri = "spotify:" + KINDS[kind] + ":" + id; i.name = name; return i; }
    static String s(JSONObject o, String k) { return o == null || o.isNull(k) ? "" : o.optString(k, ""); }
    boolean track() { return kind == TRACK; }

    static Item parse(JSONObject v) {
        if (v == null) return null;
        Item i = new Item();
        String type = s(v, "type");
        if (type.equals("episode")) type = "track";
        i.kind = java.util.Arrays.asList(KINDS).indexOf(type);
        if (i.kind < 0) return null;
        i.id = s(v, "id"); i.uri = s(v, "uri"); i.name = s(v, "name"); i.ms = v.optInt("duration_ms"); i.version = s(v, "snapshot_id"); i.shared = v.optBoolean("collaborative"); i.date = s(v, "release_date");
        JSONObject al = v.optJSONObject("album"), show = v.optJSONObject("show"), own = v.optJSONObject("owner");
        i.images(v.optJSONArray("images"));
        if (i.pics.isEmpty()) i.images(al != null ? al.optJSONArray("images") : show != null ? show.optJSONArray("images") : null);
        JSONArray a = v.optJSONArray("artists");
        for (int n = 0; a != null && n < a.length(); n++) { JSONObject x = a.optJSONObject(n); if (x != null) i.artists.add(new String[] { s(x, "name"), s(x, "id") }); }
        if (i.artists.isEmpty() && show != null) i.artists.add(new String[] { s(show, "name"), "" });
        if (al != null) { i.album = s(al, "name"); i.albumId = s(al, "id"); }
        if (own != null) { i.owner = s(own, "display_name"); i.ownerId = s(own, "id"); }
        for (String k : new String[] { "items", "tracks" }) { JSONObject t = v.optJSONObject(k); if (i.total < 0 && t != null) i.total = t.optInt("total", -1); }
        if (i.total < 0) i.total = v.optInt("total_tracks", -1);
        return i;
    }
    private void images(JSONArray a) {
        for (int n = 0; a != null && n < a.length(); n++) { JSONObject x = a.optJSONObject(n); if (x != null && !s(x, "url").isEmpty()) { pics.add(s(x, "url")); sizes.add(x.optInt("width", 300)); } }
    }
    /** In Spotify's own form, so `parse` reads it back. */
    JSONObject json() {
        try {
            JSONArray im = new JSONArray(), ar = new JSONArray();
            for (int n = 0; n < pics.size(); n++) im.put(new JSONObject().put("url", pics.get(n)).put("width", sizes.get(n)));
            for (String[] a : artists) ar.put(new JSONObject().put("name", a[0]).put("id", a[1]));
            return new JSONObject().put("type", KINDS[kind]).put("id", id).put("uri", uri).put("name", name).put("duration_ms", ms).put("images", im).put("artists", ar)
                .put("album", new JSONObject().put("name", album).put("id", albumId)).put("owner", new JSONObject().put("display_name", owner).put("id", ownerId));
        } catch (JSONException e) { throw new IllegalStateException(e); }
    }
    String by() { StringBuilder b = new StringBuilder(); for (String[] a : artists) b.append(b.length() > 0 ? ", " : "").append(a[0]); return b.toString(); }
    /** The smallest picture that still looks sharp at `px` pixels. */
    String pic(int px) {
        int best = -1;
        for (int n = 0; n < pics.size(); n++) { int s = sizes.get(n), b = best < 0 ? 0 : sizes.get(best); if (best < 0 || (b < px * 0.9 ? s > b : s >= px * 0.9 && s < b)) best = n; }
        return best < 0 ? null : pics.get(best);
    }
}
