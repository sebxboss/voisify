package app.voisify;

import android.graphics.Color;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.VelocityTracker;
import android.view.View;
import android.view.ViewConfiguration;
import android.widget.FrameLayout;
import android.widget.HorizontalScrollView;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import java.util.ArrayList;
import java.util.List;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import org.json.JSONObject;

/** The song as large as the phone, and behind the buttons below it: lyrics, what comes next, the equalizer. */
final class Big extends FrameLayout {
    final Kit.Back back; private final Main m; private final Core core; private final LinearLayout all; private final FrameLayout stage; private final ImageView art, heart, shuffle, prev, play, next, repeat, words, queue, eq; private final TextView from, name, by, now, end, quality; private final Kit.Seek seek;
    boolean open; private String side = "", wordsOf = ""; private List<int[]> times = new ArrayList<>(); private LinearLayout lines; private ScrollView scroll; private int lit = -1; private long touched; private float downX, downY; private boolean pulling; private VelocityTracker speed;

    Big(Main m) {
        super(m); this.m = m; core = m.core; setVisibility(GONE); setClickable(true); back = new Kit.Back(m); addView(back, m.at(Kit.FULL, Kit.FULL, 0)); all = m.box(false); addView(all, m.at(Kit.FULL, Kit.FULL, 0));
        LinearLayout top = m.box(true); from = m.line("", 13, m.medium, 0); from.setGravity(Gravity.CENTER); m.on(from, x -> x.setTextColor(m.pal.muted));
        top.addView(m.icon(R.drawable.ic_chevron_down, "Close", 24, v -> close()), m.dp(48), m.dp(48)); top.addView(from, m.wide()); top.addView(m.icon(R.drawable.ic_ellipsis_vertical, "More", 22, v -> { if (core.player.item != null) m.menu(core.player.item, null); }), m.dp(48), m.dp(48)); all.addView(top, m.lp(Kit.FULL, Kit.WRAP, 8, 6, 8, 0));
        stage = new FrameLayout(m); all.addView(stage, new LinearLayout.LayoutParams(Kit.FULL, 0, 1)); art = m.art(26); art.setElevation(m.dp(14)); stage.addView(art);
        stage.addOnLayoutChangeListener((v, l, t, r, b, a1, a2, a3, a4) -> { int s = Math.min(r - l - m.dp(52), b - t - m.dp(28)); LayoutParams p = (LayoutParams) art.getLayoutParams(); if (s > 0 && p.width != s) { v.post(() -> { art.setLayoutParams(m.at(s, s, Gravity.CENTER)); }); } });
        LinearLayout title = m.box(true), names = m.box(false); name = m.line("", 23, m.bold, Pal.TEXT); by = m.line("", 15.5f, m.regular, 0); m.on(by, x -> x.setTextColor(m.pal.muted)); names.addView(name); names.addView(by, m.lp(Kit.WRAP, Kit.WRAP, 0, 5, 0, 0));
        by.setOnClickListener(v -> { Item i = core.player.item; if (i != null && !i.artists.isEmpty() && !i.artists.get(0)[1].isEmpty()) { close(); m.go("artist:" + i.artists.get(0)[1]); } });
        title.addView(names, m.wide()); heart = m.icon(R.drawable.ic_heart, "Like", 24, v -> { Item i = core.player.item; if (i != null) core.like(i, !Boolean.TRUE.equals(core.liked(i))); }); title.addView(heart, m.dp(48), m.dp(48)); all.addView(title, m.lp(Kit.FULL, Kit.WRAP, 26, 6, 14, 0));
        seek = m.new Seek(); all.addView(seek, m.lp(Kit.FULL, m.dp(40), 17, 6, 17, 0)); LinearLayout t = m.box(true); now = m.text("0:00", 12, m.regular, 0); end = m.text("", 12, m.regular, 0); quality = m.text("", 12, m.regular, 0); quality.setGravity(Gravity.CENTER); for (TextView x : new TextView[] { now, end, quality }) m.on(x, y -> y.setTextColor(m.pal.muted));
        t.addView(now); t.addView(quality, m.wide()); t.addView(end); all.addView(t, m.lp(Kit.FULL, Kit.WRAP, 27, 0, 27, 0)); seek.moving = x -> { if (core.player.item != null) now.setText(Kit.time((int) (x * core.player.item.ms))); }; seek.done = x -> { if (core.player.item != null) core.seek((int) (x * core.player.item.ms)); };
        LinearLayout c = m.box(true); c.setGravity(Gravity.CENTER); shuffle = m.icon(R.drawable.ic_shuffle, "Shuffle", 22, v -> core.shuffle()); prev = m.icon(R.drawable.ic_skip_back, "Previous", 25, v -> core.skip(false)); play = m.icon(R.drawable.ic_play, "Play", 26, v -> core.toggle()); next = m.icon(R.drawable.ic_skip_forward, "Next", 25, v -> core.skip(true)); repeat = m.icon(R.drawable.ic_repeat, "Repeat", 22, v -> core.repeat());
        m.on(play, x -> { x.setBackground(m.touch(m.shape(Pal.TEXT, 24, 0), 24)); m.tint(x, m.pal.bg); }); int q = m.dp(68), i = (q - m.dp(27)) / 2; play.setPadding(i, i, i, i);
        for (ImageView v : new ImageView[] { shuffle, prev, play, next, repeat }) { c.addView(v, v == play ? q : m.dp(48), v == play ? q : m.dp(48)); if (v != repeat) c.addView(new View(m), new LinearLayout.LayoutParams(0, 1, 1)); } all.addView(c, m.lp(Kit.FULL, Kit.WRAP, 20, 12, 20, 0));
        LinearLayout b = m.box(true); words = m.icon(R.drawable.ic_mic_vocal, "Lyrics", 21, v -> side("words")); eq = m.icon(R.drawable.ic_sliders_vertical, "Equalizer", 21, v -> side("eq")); queue = m.icon(R.drawable.ic_list_music, "Up next", 21, v -> side("queue"));
        for (ImageView v : new ImageView[] { words, eq, queue }) { b.addView(new View(m), new LinearLayout.LayoutParams(0, 1, 1)); b.addView(v, m.dp(48), m.dp(48)); } b.addView(new View(m), new LinearLayout.LayoutParams(0, 1, 1)); all.addView(b, m.lp(Kit.FULL, Kit.WRAP, 20, 10, 20, 12));
    }
    boolean inside() { return !side.isEmpty(); }
    void insets(int top, int bottom) { all.setPadding(0, top, 0, bottom); }
    void open() { if (open || core.player.item == null) return; open = true; setVisibility(VISIBLE); setTranslationY(getHeight() > 0 ? getHeight() : m.root.getHeight()); animate().translationY(0).setDuration(260).setInterpolator(new android.view.animation.DecelerateInterpolator(2)).withEndAction(() -> m.under(false)); show(); }
    void close() { if (!open) return; open = false; m.under(true); animate().translationY(getHeight()).setDuration(200).setInterpolator(new android.view.animation.AccelerateInterpolator()).withEndAction(() -> { setVisibility(GONE); side(""); }); }
    /** Pulling the page down closes it. */
    @Override public boolean onInterceptTouchEvent(MotionEvent e) {
        if (e.getActionMasked() == MotionEvent.ACTION_DOWN) { downX = e.getX(); downY = e.getY(); pulling = false; }
        float dy = e.getRawY() - (downY + getTop()), s = ViewConfiguration.get(m).getScaledTouchSlop(); if (e.getActionMasked() == MotionEvent.ACTION_MOVE && e.getY() - downY > s && e.getY() - downY > Math.abs(e.getX() - downX) && (side.isEmpty() || downY < stage.getTop() + all.getPaddingTop() || downY > stage.getBottom())) { pulling = dy > 0; m.under(true); return pulling; } return false;
    }
    @Override public boolean onTouchEvent(MotionEvent e) {
        if (speed == null) speed = VelocityTracker.obtain(); MotionEvent r = MotionEvent.obtain(e); r.setLocation(e.getRawX(), e.getRawY()); speed.addMovement(r); r.recycle();
        if (!pulling && e.getActionMasked() == MotionEvent.ACTION_MOVE && e.getY() - downY > m.dp(8)) { pulling = true; m.under(true); } if (pulling && e.getActionMasked() == MotionEvent.ACTION_MOVE) setTranslationY(Math.max(0, e.getRawY() - downY));
        if (e.getActionMasked() == MotionEvent.ACTION_UP || e.getActionMasked() == MotionEvent.ACTION_CANCEL) { speed.computeCurrentVelocity(1000); boolean go = pulling && (getTranslationY() > getHeight() / 4f || speed.getYVelocity() > m.dp(900)); speed.recycle(); speed = null; if (go) close(); else animate().translationY(0).setDuration(160).withEndAction(() -> { if (open) m.under(false); }); pulling = false; }
        return true;
    }

    private final Runnable tick = this::tick;
    private void tick() { // only while somebody looks
        removeCallbacks(tick); if (!open || !m.seen) return; Player p = core.player; if (p.item == null) return; int t = p.now(); seek.set(p.item.ms == 0 ? 0 : (float) t / p.item.ms); if (seek.drag < 0) now.setText(Kit.time(t)); light(t); if (p.speed() > 0) postDelayed(tick, side.equals("words") ? 100 : 250);
    }
    void show() {
        if (!open) return; Player p = core.player; Item i = p.item; if (i == null) { close(); return; }
        m.cover(art, i, 640); name.setText(i.name); by.setText(i.by()); end.setText(Kit.time(i.ms)); quality.setText(p.quality); from.setText(p.contextName.isEmpty() ? "" : p.contextName);
        play.setImageResource(core.playing() ? R.drawable.ic_pause : R.drawable.ic_play); play.setContentDescription(core.playing() ? "Pause" : "Play"); play.setAlpha(p.waiting ? 0.6f : 1); boolean l = Boolean.TRUE.equals(core.liked(i)); heart.setImageResource(l ? R.drawable.ic_heart_fill : R.drawable.ic_heart); m.tint(heart, l ? m.pal.electric : Pal.TEXT);
        repeat.setImageResource(p.repeat.get() == 2 ? R.drawable.ic_repeat_1 : R.drawable.ic_repeat); m.tint(shuffle, p.shuffle.on() ? m.pal.electric : m.pal.muted); m.tint(repeat, p.repeat.on() ? m.pal.electric : m.pal.muted); m.tint(words, side.equals("words") ? m.pal.electric : m.pal.muted); m.tint(queue, side.equals("queue") ? m.pal.electric : m.pal.muted); m.tint(eq, side.equals("eq") || core.set.getBoolean("eq_on", false) ? m.pal.electric : m.pal.muted);
        float s = core.playing() || !side.isEmpty() ? 1 : 0.92f; if (art.getScaleX() != s) art.animate().scaleX(s).scaleY(s).setDuration(220);
        if (side.equals("words") && !wordsOf.equals(i.uri)) words(); if (side.equals("queue")) queue(); tick();
    }
    void side(String s) {
        side = side.equals(s) ? "" : s; while (stage.getChildCount() > 1) stage.removeViewAt(1); art.setVisibility(side.isEmpty() ? VISIBLE : GONE); wordsOf = ""; shown = null; if (side.equals("eq")) eq(); if (side.equals("queue")) queue(); show();
    }

    // ---------- lyrics ----------
    private static final Pattern STAMP = Pattern.compile("\\[(\\d+):(\\d+(?:[.:]\\d+)?)]");
    private void message(String t) { while (stage.getChildCount() > 1) stage.removeViewAt(1); TextView v = m.muted(t, 15); v.setGravity(Gravity.CENTER); stage.addView(v, m.at(m.dp(270), Kit.WRAP, Gravity.CENTER)); }
    private void words() {
        Item i = core.player.item; wordsOf = i.uri; times = new ArrayList<>(); lines = null; lit = -1; if (i.name.isEmpty()) return; message("Looking for the words…");
        core.job(() -> core.api.words(i), (v, e) -> { if (!wordsOf.equals(i.uri) || !side.equals("words")) return; if (e != null) message(e.getMessage()); else if (v == null) message("Nobody has written down the words of this song yet."); else if (Item.s(v, "syncedLyrics").isEmpty() && v.optBoolean("instrumental")) message("This song has no words."); else fill(v); });
    }
    private void fill(JSONObject v) {
        String timed = Item.s(v, "syncedLyrics"); boolean t = !timed.isEmpty(); List<Object[]> l = new ArrayList<>();
        for (String s : (t ? timed : Item.s(v, "plainLyrics")).split("\n")) {
            if (!t) { l.add(new Object[] { 0, s.trim() }); continue; }
            Matcher x = STAMP.matcher(s); List<Integer> at = new ArrayList<>(); int to = 0; while (x.find() && x.start() == to) { at.add(Integer.parseInt(x.group(1)) * 60000 + Math.round(Float.parseFloat(x.group(2).replace(':', '.')) * 1000)); to = x.end(); while (to < s.length() && s.charAt(to) == ' ') to++; }
            for (int a : at) l.add(new Object[] { a, s.substring(to).replaceAll("<[0-9:.]+>\\s?", "").trim() });
        }
        if (t) java.util.Collections.sort(l, (a, b) -> Integer.compare((Integer) a[0], (Integer) b[0])); if (l.isEmpty()) { message("Nobody has written down the words of this song yet."); return; }
        while (stage.getChildCount() > 1) stage.removeViewAt(1); scroll = new ScrollView(m); scroll.setVerticalScrollBarEnabled(false); scroll.setVerticalFadingEdgeEnabled(true); scroll.setFadingEdgeLength(m.dp(60)); lines = m.box(false); int h = stage.getHeight(); lines.setPadding(m.dp(26), t ? h / 3 : m.dp(30), m.dp(26), t ? h / 2 : m.dp(40)); scroll.addView(lines); scroll.setOnTouchListener((x, e) -> { touched = Player.ms(); return false; });
        for (Object[] o : l) { String s = (String) o[1]; TextView x = m.text(s.isEmpty() ? "·  ·  ·" : s, t ? 23 : 17, t ? m.bold : m.regular, t ? Pal.fade(Pal.TEXT, 0.38) : Pal.TEXT); x.setLineSpacing(0, 1.15f); x.setPadding(0, m.dp(t ? 9 : 4), 0, m.dp(t ? 9 : 4)); int ms = (Integer) o[0]; if (t) { times.add(new int[] { ms }); x.setOnClickListener(k -> { touched = 0; core.seek(ms); }); } lines.addView(x); }
        stage.addView(scroll, m.at(Kit.FULL, Kit.FULL, 0)); tick();
    }
    private void light(int t) {
        if (lines == null || times.isEmpty() || !side.equals("words")) return; int n = -1; while (n + 1 < times.size() && times.get(n + 1)[0] <= t + 150) n++; if (n == lit) return;
        for (int k : new int[] { lit, n }) if (k >= 0 && k < lines.getChildCount()) { TextView x = (TextView) lines.getChildAt(k); x.setTextColor(k == n ? Pal.TEXT : Pal.fade(Pal.TEXT, 0.38)); }
        lit = n; if (n >= 0 && Player.ms() - touched > 3500) { View x = lines.getChildAt(n); scroll.post(() -> scroll.smoothScrollTo(0, x.getTop() - scroll.getHeight() / 3)); }
    }

    // ---------- what comes next ----------
    private List<Item> shown;
    private void queue() {
        if (shown == core.player.next) return; shown = core.player.next; while (stage.getChildCount() > 1) stage.removeViewAt(1); if (shown.isEmpty()) { message("Nothing comes after this song."); return; }
        ScrollView s = new ScrollView(m); s.setVerticalScrollBarEnabled(false); LinearLayout l = m.box(false); l.setPadding(m.dp(12), m.dp(8), m.dp(12), m.dp(8)); for (int n = 0; n < Math.min(30, shown.size()); n++) { int k = n; Item i = shown.get(n); Main.Cell c = m.new Cell(); c.set(i, false, null); c.setOnClickListener(v -> core.jump(k)); l.addView(c); } s.addView(l); stage.addView(s, m.at(Kit.FULL, Kit.FULL, 0));
    }

    // ---------- equalizer ----------
    private void eq() {
        if (!Sound.canShape()) { message("The equalizer needs Android 9 or newer."); return; }
        LinearLayout l = m.box(false); l.setGravity(Gravity.CENTER); int[] c = core.curve(); Kit.Bands b = m.new Bands(c); LinearLayout chips = m.box(true); HorizontalScrollView s = new HorizontalScrollView(m); s.setHorizontalScrollBarEnabled(false); s.addView(chips); chips.setPadding(m.dp(22), 0, m.dp(14), 0);
        Runnable[] mark = { null }; TextView[] t = new TextView[Sound.PRESETS.length + 1];
        for (int n = 0; n < t.length; n++) { int k = n - 1; String name = n == 0 ? "Off" : Sound.PRESETS[k]; t[n] = m.line(name, 14, m.medium, Pal.TEXT); t[n].setPadding(m.dp(15), m.dp(11), m.dp(15), m.dp(11)); t[n].setOnClickListener(v -> { if (k < 0) { core.set.edit().putBoolean("eq_on", false).apply(); core.equalize(); } else { System.arraycopy(Sound.CURVES[k], 0, c, 0, 10); core.curve(c, name); b.invalidate(); } mark[0].run(); show(); }); chips.addView(t[n], m.lp(Kit.WRAP, Kit.WRAP, 0, 0, 8, 0)); }
        mark[0] = () -> { boolean on = core.set.getBoolean("eq_on", false); String name = core.set.getString("eq_name", ""); for (int n = 0; n < t.length; n++) { boolean x = n == 0 ? !on : on && name.equals(Sound.PRESETS[n - 1]); t[n].setBackground(m.touch(m.shape(x ? m.pal.primary : Pal.fade(m.pal.lavender, 0.08), 14, 0), 14)); t[n].setTextColor(x ? m.pal.bg : Pal.TEXT); } b.setAlpha(on ? 1 : 0.5f); }; mark[0].run();
        b.done = v -> { core.curve(v, ""); mark[0].run(); show(); }; l.addView(s, m.lp(Kit.FULL, Kit.WRAP, 0, 0, 0, 18)); l.addView(b, m.lp(Kit.FULL, m.dp(270), 16, 0, 16, 0)); stage.addView(l, m.at(Kit.FULL, Kit.FULL, 0)); l.setBackgroundColor(Color.TRANSPARENT);
    }
}
