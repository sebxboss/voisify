package app.voisify;

import java.util.ArrayList;
import java.util.List;
import java.util.Random;
import org.json.JSONObject;

/** What can be checked without a phone: python3 build.py <work folder> --check */
public final class Check {
    static void ok(String what, boolean b) { if (!b) throw new AssertionError(what); }
    static String line(int ms, String more) { return "'position':{'position_ms':" + ms + ",'timestamp_ms':" + System.currentTimeMillis() + ",'speed':1}" + more; }
    static JSONObject j(String s) throws Exception { return new JSONObject(s.replace('\'', '"')); }
    static String song(int n) { return "'item':{'uri':'spotify:track:t" + n + "','entity_type':'track','decorations':{'identity':{'name':'Song " + n + "'},'playback':{'duration_ms':200000}}}"; }
    static Item item(int n) { Item i = Item.of(Item.TRACK, "t" + n, "Song " + n); i.ms = 200000; return i; }

    public static void main(String[] a) throws Exception {
        // moving and removing give the same list as doing it step by step
        Random r = new Random(5);
        for (int round = 0; round < 3000; round++) {
            Page p = new Page(); List<String> all = new ArrayList<>(); int n = 2 + r.nextInt(9);
            for (int k = 0; k < n; k++) { String u = "t" + r.nextInt(7); if (r.nextInt(5) == 0) { all.add("gone"); continue; } all.add(u); Item i = Item.of(Item.TRACK, u, u); i.at = k; p.items.add(i); } // some places hold songs that no longer exist
            int f = r.nextInt(n), t = r.nextInt(n + 1);
            if (r.nextBoolean()) { p.move(f, t); String x = all.remove(f); all.add(t > f ? t - 1 : t, x); } else { String u = all.get(f); if (u.equals("gone")) continue; p.remove("spotify:track:" + u); all.removeIf(x -> x.equals(u)); }
            int before = -1; for (Item i : p.items) { ok("place " + i.at + " in " + all, i.id.equals(all.get(i.at)) && i.at > before); before = i.at; }
        }
        // a tap shows at once; late news about the song before does not bring it back
        Player p = new Player(); p.hear(j("{'type':'device_changed','is_active':true}")); p.hear(j("{'type':'playback_state','status':'playing'," + song(1) + "," + line(5000, "") + "}")); ok("plays", p.sounding() && p.now() >= 5000 && p.now() < 5500);
        p.expect(item(2), 0); ok("new song at once", p.item.id.equals("t2") && p.waiting && p.now() == 0);
        p.hear(j("{'type':'playback_state','status':'playing'," + song(1) + "," + line(9000, "") + "}")); ok("old news", p.item.id.equals("t2") && p.waiting);
        p.hear(j("{'type':'playback_state','status':'buffering','item':{}," + line(0, "") + "}")); ok("an empty report keeps the song", p.item.id.equals("t2"));
        Player.News n = p.hear(j("{'type':'playback_state','status':'playing'," + song(2) + "," + line(100, "") + "}")); ok("sound", p.sounding() && !p.waiting && !n.song);
        // pause and seek show at once, and are taken back when the player does not follow
        p.toggle(false); ok("paused at once", !p.playing.on()); p.hear(j("{'type':'playback_changed','status':'playing'}")); ok("still what was wished", !p.playing.on()); Thread.sleep(Player.PATIENCE + 60); ok("the player has the last word", p.playing.on());
        p.seek(90000); ok("seek at once", p.now() >= 90000); p.hear(j("{'type':'playback_state','status':'playing'," + song(2) + "," + line(3000, "") + "}")); ok("not back", p.now() >= 90000);
        // the queue, shuffle, repeat
        p.hear(j("{'type':'queue_changed','upcoming':[{" + song(3) + "},{" + song(4) + "}]}")); ok("queue", p.next.size() == 2 && p.next.get(0).name.equals("Song 3") && !p.next.get(0).byHand); p.skip(); ok("skip", p.item.id.equals("t3") && p.next.size() == 1);
        p.hear(j("{'type':'options_changed','options':{'shuffle':true,'repeat':'track'}}")); ok("options", p.shuffle.on() && p.repeat.get() == 2);
        p.hear(j("{'type':'queue_changed','upcoming':[{'source':'queue'," + song(5) + "},{'source':'context'," + song(4) + "}]}")); ok("put in between", p.next.get(0).byHand && !p.next.get(1).byHand);
        // only real lists can be started again
        p.hear(j("{'type':'context_changed','context':{'uri':'spotify:playlist:x'}}")); ok("list", p.context.equals("spotify:playlist:x")); p.hear(j("{'type':'context_changed','context':{}}")); ok("nothing said", p.context.equals("spotify:playlist:x")); p.hear(j("{'type':'context_changed','context':{'uri':'spotify:track:t1'}}")); ok("a single song is no list", p.context.isEmpty());
        // colours: readable whatever the cover
        for (int h = 0; h < 360; h += 15) { Pal c = new Pal(Math.toRadians(h), 1.15); ok("muted text on the ground at " + h, Pal.lch(c.muted)[0] - Pal.lch(c.surface)[0] > 0.5); }
        System.out.println("all fine");
    }
}
