package app.voisify;

import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.res.ColorStateList;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.Bundle;
import android.text.Editable;
import android.text.InputType;
import android.text.TextWatcher;
import android.view.Gravity;
import android.view.HapticFeedbackConstants;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.widget.AbsListView;
import android.widget.BaseAdapter;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.HorizontalScrollView;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ListView;
import android.widget.ScrollView;
import android.widget.TextView;
import java.text.Collator;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** The window: pages, the small player, the dock, and everything that slides over them. */
public final class Main extends Kit implements Core.Screen {
    static final String DISCORD = "https://discord.gg/qf75pp4BBE";
    private static final String[][] TABS = { { "home", "Home" }, { "search", "Search" }, { "library", "Library" }, { "liked", "Liked Songs" } }; private static final int[] ICONS = { R.drawable.ic_house, R.drawable.ic_search, R.drawable.ic_library, R.drawable.ic_heart };
    private static final String[] SORTS = { "List order", "Title", "Artist", "Album", "Added", "Length" };
    Core core; FrameLayout root; boolean seen; private Back back; private FrameLayout stage, over; private LinearLayout column, mini, dock, bar; private ListView list; private final Rows rows = new Rows(); private Big big; private EditText field; private TextView toast, miniName, miniBy; private ImageView miniArt, miniPlay, miniNext; private View miniLine;
    private final List<String> way = new ArrayList<>(); private final Map<String, int[]> places = new HashMap<>(); private final Map<String, View> made = new HashMap<>(); private String view = "", coverOf = "", tab = "playlists", typed = "", sought = ""; private Item adding; private int top, bottom;

    @Override protected void onCreate(Bundle b) {
        super.onCreate(null); fonts(); test(getIntent()); core = Core.get(this); core.screen = this; core.browser = this::browse; volumeControlStream(); getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN);
        root = new FrameLayout(this); back = new Back(this); back.set(null, pal); root.addView(back, at(FULL, FULL, 0)); column = box(false); root.addView(column, at(FULL, FULL, 0)); bar = box(true); column.addView(bar, lp(FULL, WRAP, 16, 0, 16, 0)); stage = new FrameLayout(this); column.addView(stage, new LinearLayout.LayoutParams(FULL, 0, 1));
        list = new ListView(this); list.setDivider(null); list.setSelector(android.R.color.transparent); list.setCacheColorHint(0); list.setVerticalScrollBarEnabled(false); list.setClipToPadding(false); list.setAdapter(rows); list.setOverScrollMode(View.OVER_SCROLL_NEVER);
        list.setOnScrollListener(new AbsListView.OnScrollListener() { @Override public void onScrollStateChanged(AbsListView v, int s) { if (s == SCROLL_STATE_TOUCH_SCROLL) keys(false); } @Override public void onScroll(AbsListView v, int first, int count, int all) { if (rows.more != null && first + count + 12 > all) core.more(rows.more); } });
        mini(); dock(); toast = text("", 14, medium, Pal.TEXT); toast.setPadding(dp(18), dp(13), dp(18), dp(13)); toast.setMaxWidth(dp(340)); toast.setGravity(Gravity.CENTER); toast.setLineSpacing(0, 1.2f); toast.setVisibility(View.GONE); toast.setElevation(dp(10)); on(toast, x -> x.setBackground(shape(pal.surface, 16, Pal.fade(pal.lavender, 0.16))));
        big = new Big(this); big.back.set(null, pal); root.addView(big, at(FULL, FULL, 0)); over = new FrameLayout(this); over.setVisibility(View.GONE); root.addView(over, at(FULL, FULL, 0)); FrameLayout.LayoutParams t = at(WRAP, WRAP, Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL); t.bottomMargin = dp(168); root.addView(toast, t); setContentView(root);
        root.setOnApplyWindowInsetsListener((v, i) -> { top = i.getSystemWindowInsetTop(); bottom = i.getSystemWindowInsetBottom(); column.setPadding(0, top, 0, bottom); big.insets(top, bottom); boolean typing = bottom > dp(120); dock.setVisibility(typing || !tabs() ? View.GONE : View.VISIBLE); mini.setVisibility(typing || core.player.item == null || !tabs() ? View.GONE : View.VISIBLE); if (typing && field != null && !field.equals(root.getTag())) { root.setTag(field); EditText f = field; root.postDelayed(() -> f.requestRectangleOnScreen(new android.graphics.Rect(0, 0, f.getWidth(), f.getHeight() + dp(74))), 60); } if (!typing) root.setTag(null); return i.consumeSystemWindowInsets(); }); // the field and the button under it stay above the keyboard
        go(core.signedIn() ? "home" : "login"); show();
    }
    private void volumeControlStream() { setVolumeControlStream(android.media.AudioManager.STREAM_MUSIC); }
    /** Builds for testing talk to a made-up Spotify instead of the real one. */
    private void test(Intent i) { if ((getApplicationInfo().flags & 2) == 0 || !i.hasExtra("server")) return; android.content.SharedPreferences.Editor e = getSharedPreferences("voisify", 0).edit(); e.putString("test_server", i.getStringExtra("server").isEmpty() ? null : i.getStringExtra("server")).putInt("test_player", i.getIntExtra("player", 0)); if (i.hasExtra("in")) e.putBoolean("signed_in", true).putString("client_id", "a").putString("refresh", "r"); e.commit(); }
    @Override protected void onNewIntent(Intent i) { super.onNewIntent(i); setIntent(i); }
    @Override protected void onStart() { super.onStart(); seen = true; core.screen = this; if (core.signedIn()) core.engine.start(); show(); fill(); watch.run(); }
    @Override protected void onStop() { super.onStop(); seen = false; core.main.removeCallbacks(watch); if (isFinishing() || !isChangingConfigurations()) { core.screen = null; core.refresh(); } }
    @Override public void onTrimMemory(int level) { super.onTrimMemory(level); if (level >= TRIM_MEMORY_UI_HIDDEN) Pics.get(this).drop(); }
    private final Runnable watch = this::watch;
    private void watch() { core.main.removeCallbacks(watch); if (!seen) return; core.watch(view); core.main.postDelayed(watch, 20000); }
    @Override public void onBackPressed() { if (over.getVisibility() == View.VISIBLE) closeMenu(); else if (big.open) { if (big.inside()) big.side(""); else big.close(); } else if (way.size() > 1) { way.remove(way.size() - 1); enter(way.get(way.size() - 1)); } else moveTaskToBack(true); }

    // ---------- moving around ----------
    private boolean tabs() { return !view.equals("login") && !view.equals("setup"); }
    @Override public void go(String v) {
        if (v.equals(view)) { list.smoothScrollToPosition(0); return; }
        boolean root = v.equals("home") || v.equals("search") || v.equals("library") || v.equals("liked") || v.equals("login"); if (root) { way.clear(); if (!v.equals("home") && !v.equals("login")) way.add("home"); } way.add(v); places.remove(v); if (big.open) big.close(); closeMenu(); enter(v);
    }
    private final Map<String, Item> known = new HashMap<>();
    /** Its name and cover are known already and need no waiting. */
    private void open(Item i) { String v = Item.KINDS[i.kind] + ":" + i.id; known.put(v, i); go(v); }
    private void enter(String v) {
        if (list.getChildCount() > 0) places.put(view, new int[] { list.getFirstVisiblePosition(), list.getChildAt(0).getTop() - list.getPaddingTop() });
        view = v; made.clear(); keys(false); bar.removeAllViews(); field = null; bar(); stage.removeAllViews(); boolean form = v.equals("login") || v.equals("setup") || v.equals("settings"); if (!form) stage.addView(list); core.slots.values().removeIf(s -> !s.busy && s.at < Player.ms() - 1800000 && s != core.slots.get(v)); root.requestApplyInsets(); fill(); int[] p = places.get(v); if (p != null) list.setSelectionFromTop(p[0], p[1]); else list.setSelection(0);
        core.watch(v); dockColors(); if (way.size() < 2 && !seen) return; stage.setAlpha(0); stage.setTranslationY(dp(8)); stage.animate().alpha(1).translationY(0).setDuration(170);
    }
    private void bar() {
        bar.setPadding(0, dp(8), 0, dp(4)); boolean pick = view.startsWith("add:");
        if (view.equals("search") || pick) {
            if (pick) bar.addView(icon(R.drawable.ic_arrow_left, "Back", 22, v -> onBackPressed()), dp(44), dp(48)); if (!pick) adding = null; typed = "";
            field = field(pick ? "Find songs for " + adding.name : "Songs, artists, albums, playlists", false); field.setImeOptions(EditorInfo.IME_ACTION_SEARCH); bar.addView(field, new LinearLayout.LayoutParams(0, dp(50), 1));
            field.addTextChangedListener(new TextWatcher() { @Override public void beforeTextChanged(CharSequence s, int a, int b, int c) {} @Override public void onTextChanged(CharSequence s, int a, int b, int c) {} @Override public void afterTextChanged(Editable e) { typed = e.toString().trim(); core.main.removeCallbacks(seek); core.main.postDelayed(seek, typed.isEmpty() ? 0 : 650); } }); // every search counts against the key's quota
            field.setOnEditorActionListener((v, a, e) -> { core.main.removeCallbacks(seek); seek.run(); keys(false); return true; }); sought = "";
        } else if (view.equals("home")) { ImageView l = new ImageView(this); l.setImageResource(R.drawable.logo); bar.addView(l, dp(38), dp(38)); TextView n = line("VOISIFY", 15.5f, bold, Pal.TEXT); n.setLetterSpacing(0.14f); LinearLayout.LayoutParams p = wide(); p.leftMargin = dp(11); bar.addView(n, p); bar.addView(icon(R.drawable.ic_settings, "Settings", 21, v -> go("settings")), dp(44), dp(48)); }
        else if (view.contains(":") || view.equals("settings")) bar.addView(icon(R.drawable.ic_arrow_left, "Back", 22, v -> onBackPressed()), dp(44), dp(48));
    }
    private final Runnable seek = () -> { if (!typed.equals(sought)) { sought = typed; fill(); list.setSelection(0); } };
    EditText field(String hint, boolean secret) {
        EditText f = new EditText(this); f.setHint(hint); f.setTextSize(15); f.setTypeface(regular); f.setTextColor(Pal.TEXT); f.setSingleLine(); f.setInputType(secret ? InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD : InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS); f.setTypeface(regular); f.setPadding(dp(16), 0, dp(16), 0); f.setGravity(Gravity.CENTER_VERTICAL);
        return on(f, x -> { x.setHintTextColor(Pal.fade(pal.muted, 0.7)); x.setBackground(shape(Pal.fade(pal.bg2, 0.85), 16, Pal.fade(pal.lavender, 0.13))); });
    }
    private void keys(boolean on) { InputMethodManager m = (InputMethodManager) getSystemService(INPUT_METHOD_SERVICE); if (on && field != null) { field.requestFocus(); m.showSoftInput(field, 0); } else if (getCurrentFocus() != null) { m.hideSoftInputFromWindow(root.getWindowToken(), 0); getCurrentFocus().clearFocus(); } }
    void browse(String url) { runOnUiThread(() -> { android.util.Log.i("VOISIFY-OPEN", (getApplicationInfo().flags & 2) != 0 ? url : ""); try { startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url))); } catch (android.content.ActivityNotFoundException e) { say("This phone has no browser VOISIFY could open."); } }); }
    private void copy(String what, String said) { ((ClipboardManager) getSystemService(CLIPBOARD_SERVICE)).setPrimaryClip(ClipData.newPlainText("VOISIFY", what)); say(said); }

    // ---------- always there ----------
    /** The page under the large player need not be drawn. */
    void under(boolean on) { column.setVisibility(on ? View.VISIBLE : View.INVISIBLE); back.setVisibility(column.getVisibility()); }
    private void mini() {
        mini = box(true); mini.setPadding(dp(9), dp(9), dp(5), dp(9)); FrameLayout f = new FrameLayout(this); on(mini, x -> x.setBackground(touch(shape(Pal.fade(pal.surface, 0.94), 20, Pal.fade(pal.lavender, 0.12)), 20))); round(mini, 20); miniArt = art(12); mini.addView(miniArt, dp(46), dp(46)); LinearLayout n = box(false); miniName = line("", 14.5f, medium, Pal.TEXT); miniBy = line("", 12.5f, regular, 0); on(miniBy, x -> x.setTextColor(pal.muted)); n.addView(miniName); n.addView(miniBy, lp(WRAP, WRAP, 0, 4, 0, 0)); miniLine = new View(this); miniLine.setPivotX(0); on(miniLine, x -> x.setBackground(shape(pal.electric, 2, 0))); n.addView(miniLine, lp(FULL, dp(2), 0, 7, 6, 0));
        LinearLayout.LayoutParams p = wide(); p.leftMargin = dp(12); mini.addView(n, p); miniPlay = icon(R.drawable.ic_play, "Play", 22, v -> core.toggle()); miniNext = icon(R.drawable.ic_skip_forward, "Next", 21, v -> core.skip(true)); mini.addView(miniPlay, dp(48), dp(48)); mini.addView(miniNext, dp(44), dp(48)); mini.setOnClickListener(v -> big.open());
        column.addView(mini, lp(FULL, WRAP, 10, 0, 10, 6));
    }
    private void dock() {
        dock = box(true); dock.setPadding(dp(6), 0, dp(6), 0); on(dock, x -> x.setBackground(shape(Pal.fade(pal.bg2, 0.92), 20, Pal.fade(pal.lavender, 0.1))));
        for (int n = 0; n < TABS.length; n++) { String v = TABS[n][0]; LinearLayout t = box(false); t.setGravity(Gravity.CENTER); ImageView i = icon(ICONS[n], TABS[n][1], 22, null); i.setPadding(0, 0, 0, 0); t.addView(i, dp(22), dp(22)); TextView s = line(TABS[n][1], 11, medium, 0); t.addView(s, lp(WRAP, WRAP, 0, 5, 0, 0)); t.setOnClickListener(x -> { if (view.equals(v) && v.equals("search")) keys(true); go(v); }); t.setContentDescription(TABS[n][1]); dock.addView(t, new LinearLayout.LayoutParams(0, dp(58), 1)); }
        column.addView(dock, lp(FULL, WRAP, 10, 0, 10, 8));
    }
    private void dockColors() { String r = way.isEmpty() ? "" : way.size() > 1 && way.get(0).equals("home") && !way.get(1).contains(":") ? way.get(1) : way.get(0); for (int n = 0; n < TABS.length; n++) { LinearLayout t = (LinearLayout) dock.getChildAt(n); int c = TABS[n][0].equals(r) ? pal.electric : pal.muted; tint((ImageView) t.getChildAt(0), c); ((TextView) t.getChildAt(1)).setTextColor(TABS[n][0].equals(r) ? Pal.TEXT : pal.muted); } }
    private final Runnable unsay = () -> toast.animate().alpha(0).setDuration(200).withEndAction(() -> toast.setVisibility(View.GONE));
    @Override public void say(String t) { toast.setText(t); toast.setVisibility(View.VISIBLE); toast.setAlpha(1); toast.animate().cancel(); toast.setAlpha(1); core.main.removeCallbacks(unsay); core.main.postDelayed(unsay, Math.max(2600, t.length() * 65)); }
    private final Runnable tick = this::tick; private void tick() { core.main.removeCallbacks(tick); if (!seen || core.player.item == null) return; miniLine.setScaleX(Math.max(0.002f, core.player.item.ms == 0 ? 0 : (float) core.player.now() / core.player.item.ms)); if (core.player.speed() > 0 && !big.open) core.main.postDelayed(tick, 1000); }
    private String now = "";
    /** Brings what is always there in line with the music. */
    @Override public void show() {
        Item i = core.player.item; if (mini.getVisibility() == View.VISIBLE != (i != null && tabs() && dock.getVisibility() == View.VISIBLE)) root.requestApplyInsets(); if (i == null) { big.show(); return; }
        cover(miniArt, i, 128); miniName.setText(i.name); miniBy.setText(i.by()); miniPlay.setImageResource(core.playing() ? R.drawable.ic_pause : R.drawable.ic_play); miniPlay.setContentDescription(core.playing() ? "Pause" : "Play"); miniPlay.setAlpha(core.player.waiting ? 0.55f : 1); String u = i.pic(64);
        if (u != null && !u.equals(coverOf)) { coverOf = u; Pics.get(this).load(u, 64, (b, ready) -> { if (b == null || !u.equals(coverOf)) return; Pal p = Pal.of(b); back.set(b, p); big.back.set(b, p); recolor(p); dockColors(); made.clear(); fill(); show(); }); }
        big.show(); tick(); String n = i.uri + core.playing(); if (!n.equals(now)) { now = n; rows.notifyDataSetChanged(); }
    }
    @Override public void page(String what) { if (what.isEmpty() || what.equals(view) || !view.contains(":") && !view.equals("liked") || rows.needs.contains(what)) if (!what.equals("login") && !what.equals("setup") || view.equals(what)) fill(); }

    // ---------- lists ----------
    /** A song, or a list among others. */
    final class Cell extends LinearLayout {
        final ImageView pic, more, grip; final TextView name, by, end;
        Cell() {
            super(Main.this); setGravity(Gravity.CENTER_VERTICAL); setPadding(dp(8), dp(7), 0, dp(7)); setBackground(new android.graphics.drawable.RippleDrawable(ColorStateList.valueOf(Pal.fade(pal.lavender, 0.12)), null, shape(Color.WHITE, 16, 0))); pic = art(11); addView(pic, dp(48), dp(48)); LinearLayout t = box(false); name = line("", 15, medium, Pal.TEXT); by = line("", 13, regular, pal.muted); t.addView(name); t.addView(by, lp(WRAP, WRAP, 0, 5, 0, 0)); LayoutParams p = wide(); p.leftMargin = dp(13); p.rightMargin = dp(8); addView(t, p);
            end = line("", 12.5f, regular, pal.muted); addView(end); more = icon(R.drawable.ic_ellipsis_vertical, "More", 18, null); more.setBackground(null); addView(more, dp(44), dp(48)); grip = icon(R.drawable.ic_equal, "Move", 25, null); addView(grip, dp(40), dp(48));
        }
        void set(Item i, boolean moves, Item list) {
            boolean on = core.player.item != null && i.uri.equals(core.player.item.uri) && i.track(); cover(pic, i, 144); round(pic, i.kind == Item.ARTIST ? 24 : 11); name.setText(i.name); name.setTextColor(on ? pal.electric : Pal.TEXT); by.setTextColor(pal.muted);
            by.setText(i.track() ? i.by() : i.kind == Item.ARTIST ? "Artist" : i.kind == Item.ALBUM ? "Album · " + i.by() : i.total >= 0 ? plural(i.total, "song") + (i.owner.isEmpty() ? "" : " · " + i.owner) : "Playlist · " + i.owner);
            end.setText(i.track() && !moves ? time(i.ms) : ""); more.setVisibility(VISIBLE); end.setPadding(0, 0, 0, 0); grip.setVisibility(moves ? VISIBLE : GONE); tint(more, pal.muted); tint(grip, pal.muted); more.setOnClickListener(v -> menu(i, list)); setOnLongClickListener(v -> { menu(i, list); return true; });
        }
    }
    static final class Row { View view; Item item; View.OnClickListener tap; String end; Row(View v) { view = v; } Row(Item i, View.OnClickListener t) { item = i; tap = t; } }
    final class Rows extends BaseAdapter {
        List<Row> all = new ArrayList<>(); String more; Item head; boolean moves; int hidden = -1; final java.util.Set<String> needs = new java.util.HashSet<>();
        @Override public int getCount() { return all.size(); } @Override public Object getItem(int n) { return all.get(n); } @Override public long getItemId(int n) { return n; } @Override public int getItemViewType(int n) { return all.get(n).item != null ? 0 : IGNORE_ITEM_VIEW_TYPE; } @Override public boolean areAllItemsEnabled() { return false; } @Override public boolean isEnabled(int n) { return false; }
        @Override public View getView(int n, View old, ViewGroup g) {
            Row r = all.get(n); if (r.item == null) { if (r.view.getParent() != null) ((ViewGroup) r.view.getParent()).removeView(r.view); return r.view; }
            FrameLayout f = old instanceof FrameLayout && old.getTag() instanceof Cell ? (FrameLayout) old : new FrameLayout(Main.this); if (f.getTag() == null) { Cell c = new Cell(); f.setTag(c); f.setPadding(dp(8), 0, dp(8), 0); f.addView(c, at(FULL, WRAP, 0)); }
            Cell c = (Cell) f.getTag(); c.set(r.item, moves && r.item.track(), head); if (r.end != null) { c.end.setText(r.end); c.end.setTextColor(r.end.equals("Add") ? pal.electric : pal.muted); c.end.setPadding(0, 0, dp(14), 0); c.more.setVisibility(View.GONE); } c.setOnClickListener(r.tap); f.setAlpha(n == hidden ? 0 : 1); c.grip.setOnTouchListener((v, e) -> { if (e.getActionMasked() == MotionEvent.ACTION_DOWN) lift(list.getPositionForView(f), f, e); return true; }); return f;
        }
    }
    private void add(View v) { rows.all.add(new Row(v)); }
    private Core.Slot need(String what, int minutes) { rows.needs.add(what); return core.need(what, minutes); }
    private void title(String t) { TextView v = line(t, 30, bold, Pal.TEXT); v.setPadding(dp(18), dp(10), dp(18), dp(14)); add(v); }
    private void section(String t) { TextView v = line(t, 19, bold, Pal.TEXT); v.setPadding(dp(18), dp(24), dp(18), dp(12)); add(v); }
    private void note(String t, String button, Runnable r) { LinearLayout b = box(false); b.setPadding(dp(18), dp(12), dp(18), dp(12)); b.addView(muted(t, 14.5f)); if (button != null) b.addView(button(button, 0, false, v -> r.run()), lp(WRAP, WRAP, 0, 14, 0, 0)); add(b); }
    /** Whether there is something to show; otherwise says what is going on. */
    private boolean state(Core.Slot s, String what, String none) { if (!s.page.items.isEmpty()) { if (s.page.note != null) note(s.page.note, null, null); return true; } if (s.error != null) note(s.error, "Try again", () -> { core.renew(what); fill(); }); else if (s.loaded) { if (none != null) note(none, null, null); } else note("Loading…", null, null); return false; }

    /** Makes the page anew from what is known. Covers and lists are remembered, so this costs little. */
    private void fill() {
        if (core == null || !seen && !view.isEmpty() && list.getParent() == null) return; if (drag != null) return; rows.all = new ArrayList<>(); rows.more = null; rows.head = null; rows.moves = false; rows.needs.clear();
        switch (view.contains(":") ? view.substring(0, view.indexOf(':')) : view) {
            case "login": login(); return; case "setup": setup(); return; case "settings": settings(); return;
            case "home": home(); break; case "library": library(); break; case "search": case "add": search(); break; case "artist": artist(view.substring(7)); break; default: songs(view);
        }
        View end = new View(this); end.setMinimumHeight(dp(20)); add(end); rows.notifyDataSetChanged();
    }
    private void home() {
        if (core.status == Engine.NO_KEY || core.status == Engine.PAIRING) note("One step is left before VOISIFY can play music by itself.", "Set up the player", () -> go("setup"));
        Core.Slot jump = need("jump", 30); if (!jump.page.items.isEmpty()) { LinearLayout all = box(false); all.setPadding(dp(12), dp(6), dp(12), 0); LinearLayout r = null; int n = 0; for (Item i : jump.page.items.subList(0, Math.min(6, jump.page.items.size()))) { if (n++ % 2 == 0) all.addView(r = box(true)); r.addView(tile(i), new LinearLayout.LayoutParams(0, dp(58), 1)); ((LinearLayout.LayoutParams) r.getChildAt(r.getChildCount() - 1).getLayoutParams()).setMargins(dp(4), dp(4), dp(4), dp(4)); } if (n % 2 == 1) r.addView(new View(this), lp(0, 1, 4, 0, 4, 0)); if (n % 2 == 1) ((LinearLayout.LayoutParams) r.getChildAt(1).getLayoutParams()).weight = 1; add(all); }
        section("Mixes for You"); add(mixes()); cards("Recently Played", "recent", 30); cards("Your Top Artists", "topartists", Api.DAY); cards("Your Top Songs", "toptracks", Api.DAY); for (int n = 0; n < Api.READY.length; n++) cards(Api.READY[n][0], "ready:" + n, Api.DAY);
    }
    private View tile(Item i) { LinearLayout t = box(true); t.setBackground(touch(shape(Pal.fade(pal.lavender, 0.08), 14, 0), 14)); round(t, 14); ImageView a = art(0); cover(a, i, 144); t.addView(a, dp(58), dp(58)); TextView n = text(i.name, 13.5f, medium, Pal.TEXT); n.setMaxLines(2); n.setEllipsize(android.text.TextUtils.TruncateAt.END); LinearLayout.LayoutParams p = wide(); p.leftMargin = dp(11); p.rightMargin = dp(8); t.addView(n, p); t.setOnClickListener(v -> open(i)); t.setOnLongClickListener(v -> { menu(i, null); return true; }); return t; }
    private HorizontalScrollView strip(LinearLayout l) { HorizontalScrollView s = new HorizontalScrollView(this); s.setHorizontalScrollBarEnabled(false); s.setOverScrollMode(View.OVER_SCROLL_NEVER); l.setPadding(dp(18), 0, dp(6), 0); s.addView(l); return s; }
    private View mixes() {
        View old = made.get("mixes"); if (old != null) return old; String[][] m = { { "Heavy rotation", "What you play a lot right now" }, { "Old loves", "Favourites from back then" }, { "Liked, shuffled", "A fresh draw from Liked Songs" } }; int[] ic = { R.drawable.ic_flame, R.drawable.ic_history, R.drawable.ic_heart }; LinearLayout l = box(true);
        for (int n = 0; n < m.length; n++) { int k = n; LinearLayout c = box(false); c.setPadding(dp(16), dp(16), dp(16), dp(16)); GradientDrawable g = new GradientDrawable(GradientDrawable.Orientation.TL_BR, new int[] { Pal.mix(pal.deep, pal.primary, 0.25 * n), Pal.mix(pal.surface, pal.deep, 0.4) }); g.setCornerRadius(dp(20)); c.setBackground(touch(g, 20)); ImageView i = icon(ic[n], "", 22, null); i.setPadding(0, 0, 0, 0); c.addView(i, dp(22), dp(22)); c.addView(new View(this), new LinearLayout.LayoutParams(1, 0, 1)); c.addView(line(m[n][0], 16, bold, Pal.TEXT)); TextView s = text(m[n][1], 12.5f, regular, Pal.fade(Pal.TEXT, 0.72)); s.setLineSpacing(0, 1.15f); c.addView(s, lp(WRAP, WRAP, 0, 5, 0, 0)); c.setOnClickListener(v -> core.mix(k)); l.addView(c, lp(dp(172), dp(132), 0, 0, 12, 0)); }
        HorizontalScrollView s = strip(l); made.put("mixes", s); return s;
    }
    private void cards(String title, String what, int minutes) {
        Core.Slot s = need(what, minutes); if (s.page.items.isEmpty()) return; section(title); String key = what + System.identityHashCode(s.page); View old = made.get(key); if (old != null) { add(old); return; } LinearLayout l = box(true); l.setGravity(Gravity.TOP); List<Item> all = s.page.items;
        for (int n = 0; n < Math.min(16, all.size()); n++) { int k = n; Item i = all.get(n); LinearLayout c = box(false); boolean a = i.kind == Item.ARTIST; if (a) c.setGravity(Gravity.CENTER_HORIZONTAL); int w = dp(a ? 112 : 136); ImageView p = art(a ? 56 : 18); cover(p, i, 300); c.addView(p, w, w); c.addView(line(i.name, 14, medium, Pal.TEXT), lp(WRAP, WRAP, 2, 10, 0, 0)); if (!a) { TextView b = line(i.track() ? i.by() : i.owner, 12.5f, regular, pal.muted); c.addView(b, lp(WRAP, WRAP, 2, 4, 0, 0)); }
            c.setOnClickListener(v -> { if (i.track()) core.play(Core.Play.songs(all, k)); else open(i); }); c.setOnLongClickListener(v -> { menu(i, null); return true; }); l.addView(c, lp(w, WRAP, 0, 0, 13, 0)); }
        HorizontalScrollView h = strip(l); made.put(key, h); add(h);
    }
    private View chips(String[] names, int on, java.util.function.IntConsumer c) { LinearLayout l = box(true); l.setPadding(dp(18), dp(2), dp(10), dp(8)); for (int n = 0; n < names.length; n++) { int k = n; TextView t = line(names[n], 14, medium, n == on ? 0xFF07060B : Pal.TEXT); t.setPadding(dp(16), dp(11), dp(16), dp(11)); t.setBackground(touch(shape(n == on ? pal.primary : Pal.fade(pal.lavender, 0.08), 14, 0), 14)); t.setOnClickListener(v -> c.accept(k)); l.addView(t, lp(WRAP, WRAP, 0, 0, 8, 0)); } return l; }
    private void library() {
        title("Library"); String[] w = { "playlists", "albums", "artists" }; add(chips(new String[] { "Playlists", "Albums", "Artists" }, java.util.Arrays.asList(w).indexOf(tab), n -> { tab = w[n]; fill(); })); Core.Slot s = need(tab, 15); if (state(s, tab, "Nothing in here yet.")) for (Item i : s.page.items) rows.all.add(new Row(i, v -> open(i)));
    }
    private void search() {
        boolean pick = adding != null; if (sought.isEmpty()) { Core.Slot s = need("recent", 30); section(pick ? "Heard lately" : "Recently Played"); if (state(s, "recent", "Songs you play show up here.")) found(s.page.items, pick); return; }
        String what = "search:" + sought; Core.Slot s = need(what, 60); if (s.error != null && s.page.items.isEmpty()) { note(s.error, "Try again", () -> { core.renew(what); fill(); }); List<Item> l = known(sought); if (!l.isEmpty()) { section("From your own lists"); found(l, pick); } return; }
        if (!state(s, what, "Nothing found for “" + sought + "”.")) return; String[] t = { "Songs", "Albums", "Playlists", "Artists" }; for (int k : new int[] { 0, 3, 1, 2 }) { List<Item> l = new ArrayList<>(); for (Item i : s.page.items) if (i.kind == k) l.add(i); if (l.isEmpty() || pick && k != 0) continue; section(t[k]); found(l, pick); }
    }
    private void found(List<Item> l, boolean pick) {
        Core.Slot in = pick ? core.slots.get("playlist:" + adding.id) : null; List<Item> songs = new ArrayList<>(); for (Item i : l) if (i.track()) songs.add(i);
        for (Item i : l) { if (!pick) { rows.all.add(new Row(i, v -> { keys(false); if (i.track()) core.play(Core.Play.songs(songs, songs.indexOf(i))); else open(i); })); continue; }
            if (!i.track()) continue; boolean has = added.contains(adding.id + i.uri); if (in != null) for (Item x : in.page.items) has |= x.uri.equals(i.uri); boolean h = has; Item to = adding; Row r = new Row(i, v -> { if (!h && added.add(to.id + i.uri)) { core.add(to, i); fill(); } }); r.end = has ? "In the list" : "Add"; rows.all.add(r); }
    }
    private final java.util.Set<String> added = new java.util.HashSet<>();
    /** While Spotify answers no searches: what is known already. */
    private List<Item> known(String q) { List<Item> l = new ArrayList<>(); java.util.Set<String> s = new java.util.HashSet<>(); String[] w = plain(q).split(" "); List<Item> all = new ArrayList<>(core.api.heard); for (Core.Slot x : core.slots.values()) all.addAll(x.page.items); for (Item i : all) { String n = plain(i.name + " " + i.by()); boolean fits = true; for (String x : w) fits &= n.contains(x); if (fits && l.size() < 40 && s.add(i.uri)) l.add(i); } return l; }
    private static String plain(String s) { return java.text.Normalizer.normalize(s, java.text.Normalizer.Form.NFD).replaceAll("\\p{M}", "").toLowerCase(java.util.Locale.ROOT); }
    private void artist(String id) {
        Core.Slot s = need(view, Api.DAY); Item h = s.page.head != null ? s.page.head : known.get(view); if (h == null) { state(s, view, null); return; } head(h, "", s.page.items.isEmpty() ? null : Core.Play.all(h)); if (s.error != null) state(s, view, null); if (!s.page.items.isEmpty()) { section("Popular"); List<Item> l = s.page.items; for (int n = 0; n < l.size(); n++) { int k = n; rows.all.add(new Row(l.get(n), v -> core.play(Core.Play.songs(l, k)))); } }
        Core.Slot a = need("artistalbums:" + id, Api.DAY); if (!a.page.items.isEmpty()) { section("Albums and singles"); for (Item i : a.page.items) rows.all.add(new Row(i, v -> open(i))); }
    }
    private void head(Item h, String sub, Core.Play all) {
        LinearLayout b = box(false); b.setGravity(Gravity.CENTER_HORIZONTAL); b.setPadding(dp(18), dp(2), dp(18), dp(10)); int w = dp(188);
        if (view.equals("liked")) { ImageView i = icon(R.drawable.ic_heart_fill, "", 24, null); i.setPadding(dp(58), dp(58), dp(58), dp(58)); GradientDrawable g = new GradientDrawable(GradientDrawable.Orientation.TL_BR, new int[] { pal.electric, pal.deep }); g.setCornerRadius(dp(26)); i.setBackground(g); b.addView(i, lp(w, w, 0, 18, 0, 0)); } else { ImageView a = art(h.kind == Item.ARTIST ? 94 : 26); cover(a, h, 640); b.addView(a, w, w); }
        TextView t = text(h.name, 26, bold, Pal.TEXT); t.setGravity(Gravity.CENTER); t.setMaxLines(3); t.setEllipsize(android.text.TextUtils.TruncateAt.END); b.addView(t, lp(WRAP, WRAP, 0, 18, 0, 0)); if (!sub.isEmpty()) { TextView s = muted(sub, 14); s.setGravity(Gravity.CENTER); b.addView(s, lp(WRAP, WRAP, 0, 7, 0, 0)); }
        LinearLayout r = box(true); r.setGravity(Gravity.CENTER); if (all != null) { r.addView(button("Play", R.drawable.ic_play, true, v -> core.play(all)), lp(WRAP, WRAP, 0, 0, 10, 0)); r.addView(button("Shuffle", R.drawable.ic_shuffle, false, v -> core.shuffled(all))); } if (core.mine(h)) { ImageView a = icon(R.drawable.ic_plus, "Add songs", 21, v -> { adding = h; added.clear(); go("add:" + h.id); core.main.postDelayed(() -> keys(true), 250); }); r.addView(a, lp(dp(48), dp(48), 6, 0, 0, 0)); } b.addView(r, lp(WRAP, WRAP, 0, 18, 0, 0)); add(b);
    }
    private int[] sort(String what) { String[] p = core.set.getString("sort " + what, "0,0").split(","); return new int[] { Integer.parseInt(p[0]), Integer.parseInt(p[1]) }; }
    private void songs(String what) {
        boolean liked = what.equals("liked"), album = what.startsWith("album:"); Core.Slot s = need(what, 60); Item h = liked ? Item.of(Item.PLAYLIST, "", "Liked Songs") : s.page.head != null ? s.page.head : known.get(what); if (h == null) { state(s, what, null); return; }
        int total = s.page.total >= 0 ? s.page.total : h.total; String by = liked ? "" : album ? h.by() : h.owner; int[] o = album ? new int[2] : sort(what); List<Item> l = s.page.items; boolean mine = !liked && core.mine(h);
        if (o[0] > 0 && l.size() > 1) { List<Item> x = new ArrayList<>(l); Collator c = Collator.getInstance(); c.setStrength(Collator.PRIMARY); Comparator<Item> q = (a, b) -> o[0] == 1 ? c.compare(a.name, b.name) : o[0] == 2 ? c.compare(a.by(), b.by()) : o[0] == 3 ? c.compare(a.album, b.album) : o[0] == 4 ? b.added.compareTo(a.added) : Integer.compare(a.ms, b.ms); Collections.sort(x, o[1] == 1 ? q.reversed() : q); l = x; core.more(what); }
        List<Item> all = l; boolean own = o[0] > 0; Core.Play whole = l.isEmpty() && !s.page.hidden ? null : own || liked ? Core.Play.songs(l, 0) : Core.Play.all(h); if (liked && whole != null && !own) whole = Core.Play.within(core.likedList(), l, 0);
        head(h, (by.isEmpty() ? "" : by + (total >= 0 ? " · " : "")) + (total >= 0 ? plural(total, "song") : ""), whole);
        if (!album && s.page.items.size() > 1) { TextView t = line(SORTS[o[0]], 14, medium, Pal.TEXT); t.setCompoundDrawablesRelativeWithIntrinsicBounds(R.drawable.ic_arrow_up_down, 0, 0, 0); t.setCompoundDrawablePadding(dp(8)); t.setCompoundDrawableTintList(ColorStateList.valueOf(pal.muted)); t.setPadding(dp(18), dp(14), dp(18), dp(12)); t.setGravity(Gravity.CENTER_VERTICAL); t.setOnClickListener(v -> sorter(what)); LinearLayout r = box(true); r.addView(t); if (own && s.page.next >= 0) r.addView(muted("Reading the whole list…", 13)); add(r); }
        if (s.page.hidden) { note("Spotify does not tell other apps what is in this list. VOISIFY can still play it.", null, null); return; } if (!state(s, what, "No songs in here yet.")) return;
        rows.more = what; rows.head = h; rows.moves = mine && !own;
        for (int n = 0; n < l.size(); n++) { int k = n; Item i = l.get(n); rows.all.add(new Row(i, v -> { if (own) core.play(Core.Play.songs(all, k)); else core.play(Core.Play.within(liked ? core.likedList() : h.uri, all, k)); })); }
    }

    // ---------- moving a song ----------
    private ImageView drag; private int from, to, first; private float grab, y, y0;
    /** The finger belongs to the song, not to the row it started on: rows come and go while the list scrolls. */
    @Override public boolean dispatchTouchEvent(MotionEvent e) {
        if (drag != null) { dragged(e); return true; }
        boolean b = super.dispatchTouchEvent(e); if (drag != null) { MotionEvent c = MotionEvent.obtain(e); c.setAction(MotionEvent.ACTION_CANCEL); super.dispatchTouchEvent(c); c.recycle(); } return b;
    }
    private void lift(int n, View v, MotionEvent e) {
        if (n < 0 || !rows.moves) return; from = to = n; for (first = 0; first < rows.all.size() && rows.all.get(first).item == null; ) first++; Bitmap b = Bitmap.createBitmap(v.getWidth(), v.getHeight(), Bitmap.Config.ARGB_8888); Canvas c = new Canvas(b); v.draw(c); drag = new ImageView(this); drag.setImageBitmap(b); drag.setBackground(shape(pal.surface, 16, Pal.fade(pal.lavender, 0.3))); drag.setElevation(dp(12)); int[] p = new int[2]; v.getLocationInWindow(p); grab = e.getRawY() - p[1]; y = y0 = e.getRawY(); drag.setTranslationY(p[1]); root.addView(drag, at(v.getWidth(), v.getHeight(), 0)); rows.hidden = n; list.requestDisallowInterceptTouchEvent(true); drag.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS); rows.notifyDataSetChanged(); list.post(pull);
    }
    private final Runnable pull = new Runnable() { @Override public void run() { if (drag == null) return; int[] p = new int[2]; list.getLocationInWindow(p); float a = y - p[1], z = p[1] + list.getHeight() - y, d = a < dp(70) && y < y0 - dp(16) ? a - dp(70) : z < dp(70) && y > y0 + dp(16) ? dp(70) - z : 0; if (d != 0) { list.scrollListBy(Math.round(d / 6)); over(); } list.postOnAnimation(this); } }; // near the edges the list comes along
    private void over() {
        int[] p = new int[2]; list.getLocationInWindow(p); int n = list.pointToPosition(list.getWidth() / 2, (int) (y - grab + dp(31) - p[1])); if (n < first || n >= rows.all.size() || rows.all.get(n).item == null || n == to) return;
        Row r = rows.all.remove(to); rows.all.add(n, r); to = n; rows.hidden = n; drag.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK); rows.notifyDataSetChanged();
    }
    private void dragged(MotionEvent e) {
        int a = e.getActionMasked(); y = e.getRawY(); if (a == MotionEvent.ACTION_MOVE) { drag.setTranslationY(y - grab); over(); } if (a != MotionEvent.ACTION_UP && a != MotionEvent.ACTION_CANCEL) return;
        root.removeView(drag); drag = null; rows.hidden = -1; Item moved = rows.all.get(to).item; Item h = rows.head;
        if (a == MotionEvent.ACTION_UP && to != from && h != null) { Item next = to + 1 < rows.all.size() ? rows.all.get(to + 1).item : null, prev = to > first ? rows.all.get(to - 1).item : null; core.move(h, moved.at, next != null ? next.at : prev.at + 1); } else fill();
    }

    // ---------- what slides up ----------
    private void closeMenu() { if (over.getVisibility() != View.VISIBLE) return; View p = over.getChildAt(0); over.animate().alpha(0).setDuration(140).withEndAction(() -> { over.setVisibility(View.GONE); over.removeAllViews(); }); if (p != null) p.animate().translationY(dp(40)).setDuration(140); }
    private LinearLayout sheet(Item i, String title) {
        over.animate().cancel(); over.removeAllViews(); over.setBackgroundColor(0x99000000); over.setAlpha(0); over.setVisibility(View.VISIBLE); over.setOnClickListener(v -> closeMenu()); LinearLayout l = box(false); l.setClickable(true); l.setBackground(shape(pal.surface, 26, Pal.fade(pal.lavender, 0.12))); l.setPadding(dp(8), dp(10), dp(8), dp(10));
        if (i != null) { LinearLayout h = box(true); h.setPadding(dp(12), dp(8), dp(12), dp(12)); ImageView a = art(i.kind == Item.ARTIST ? 24 : 11); cover(a, i, 144); h.addView(a, dp(48), dp(48)); LinearLayout t = box(false); t.addView(line(i.name, 15.5f, medium, Pal.TEXT)); TextView b = line(i.track() || i.kind == Item.ALBUM ? i.by() : i.owner, 13, regular, pal.muted); t.addView(b, lp(WRAP, WRAP, 0, 5, 0, 0)); LinearLayout.LayoutParams p = wide(); p.leftMargin = dp(13); h.addView(t, p); l.addView(h); } else { TextView t = line(title, 17, bold, Pal.TEXT); t.setPadding(dp(14), dp(10), dp(14), dp(12)); l.addView(t); }
        ScrollView s = new ScrollView(this); s.setVerticalScrollBarEnabled(false); LinearLayout in = box(false); s.addView(in); l.addView(s, new LinearLayout.LayoutParams(FULL, WRAP, 1)); FrameLayout.LayoutParams p = at(FULL, WRAP, Gravity.BOTTOM); p.setMargins(dp(10), top + dp(60), dp(10), bottom + dp(10)); over.addView(l, p); l.setTranslationY(dp(60)); l.animate().translationY(0).setDuration(200).setInterpolator(new android.view.animation.DecelerateInterpolator(2)); over.animate().alpha(1).setDuration(160).withEndAction(null); return in;
    }
    private void act(LinearLayout l, int icon, String name, boolean on, Runnable r) { TextView t = line(name, 15.5f, medium, on ? pal.electric : Pal.TEXT); t.setCompoundDrawablesRelativeWithIntrinsicBounds(icon, 0, 0, 0); t.setCompoundDrawablePadding(dp(16)); t.setCompoundDrawableTintList(ColorStateList.valueOf(on ? pal.electric : pal.muted)); t.setGravity(Gravity.CENTER_VERTICAL); t.setPadding(dp(14), 0, dp(14), 0); t.setBackground(new android.graphics.drawable.RippleDrawable(ColorStateList.valueOf(Pal.fade(pal.lavender, 0.12)), null, shape(Color.WHITE, 14, 0))); t.setOnClickListener(v -> { closeMenu(); r.run(); }); l.addView(t, new LinearLayout.LayoutParams(FULL, dp(50))); }
    /** Everything that can be done with a song or a list. `in`: the playlist on the screen. */
    void menu(Item i, Item in) {
        LinearLayout l = sheet(i, null); if (i.track()) { act(l, R.drawable.ic_list_end, "Play next", false, () -> core.enqueue(i)); boolean k = Boolean.TRUE.equals(core.likes.get(i.uri)); act(l, k ? R.drawable.ic_heart_fill : R.drawable.ic_heart, k ? "Remove from Liked Songs" : "Save to Liked Songs", false, () -> core.like(i, !k)); act(l, R.drawable.ic_list_plus, "Add to a playlist", false, () -> into(i)); if (in != null && core.mine(in)) act(l, R.drawable.ic_trash_2, "Take out of this playlist", false, () -> core.remove(in, i)); if (!i.albumId.isEmpty()) act(l, R.drawable.ic_disc_3, "Go to the album", false, () -> go("album:" + i.albumId)); }
        else { act(l, R.drawable.ic_play, "Play", false, () -> core.play(Core.Play.all(i))); act(l, R.drawable.ic_shuffle, "Shuffle", false, () -> core.shuffled(Core.Play.all(i))); }
        for (String[] a : i.artists) if (!a[1].isEmpty()) act(l, R.drawable.ic_user, "Go to " + a[0], false, () -> go("artist:" + a[1])); act(l, R.drawable.ic_copy, "Copy link", false, () -> copy("https://open.spotify.com/" + Item.KINDS[i.kind] + "/" + i.id, "Link copied"));
    }
    private void into(Item song) { LinearLayout l = sheet(null, "Add “" + song.name + "” to"); Core.Slot s = core.need("playlists", 15); boolean any = false; for (Item p : s.page.items) if (core.mine(p)) { any = true; act(l, R.drawable.ic_list_music, p.name, false, () -> core.add(p, song)); } if (!any) { TextView t = muted(s.busy ? "Loading your playlists… Try again in a moment." : "You have no playlists of your own yet.", 14.5f); t.setPadding(dp(14), dp(6), dp(14), dp(16)); l.addView(t); } }
    private void sorter(String what) { int[] o = sort(what); LinearLayout l = sheet(null, "Sort by"); for (int n = 0; n < SORTS.length; n++) { int k = n; boolean on = n == o[0]; act(l, on ? R.drawable.ic_check : R.drawable.ic_arrow_up_down, SORTS[n] + (on && n > 0 ? o[1] == 1 ? "  ·  reversed" : "  ·  tap to reverse" : ""), on, () -> { core.set.edit().putString("sort " + what, k + "," + (on && k > 0 ? 1 - o[1] : 0)).apply(); fill(); list.setSelection(0); }); } }

    // ---------- signing in, setting up, settings ----------
    private LinearLayout form() { ScrollView s = new ScrollView(this); s.setVerticalScrollBarEnabled(false); LinearLayout l = box(false); l.setPadding(dp(24), dp(12), dp(24), dp(40)); s.addView(l); int y = stage.getChildCount() > 0 && stage.getChildAt(0) instanceof ScrollView ? stage.getChildAt(0).getScrollY() : 0; stage.removeAllViews(); stage.addView(s, at(FULL, FULL, 0)); s.post(() -> s.scrollTo(0, y)); return l; }
    private void head(LinearLayout l, String t, String p) { if (!view.equals("settings")) { ImageView i = new ImageView(this); i.setImageResource(R.drawable.logo); i.setScaleType(ImageView.ScaleType.FIT_START); l.addView(i, lp(dp(84), dp(84), 0, 14, 0, 14)); } l.addView(text(t, 30, bold, Pal.TEXT)); if (!p.isEmpty()) l.addView(muted(p, 14.5f), lp(FULL, WRAP, 0, 12, 0, 0)); }
    private LinearLayout step(LinearLayout l, int n, String t) { LinearLayout r = box(true); r.setGravity(Gravity.TOP); TextView k = text("" + n, 15, bold, pal.lavender); r.addView(k, lp(dp(30), WRAP, 0, 1, 0, 0)); LinearLayout b = box(false); TextView x = text(t, 14.5f, regular, Pal.TEXT); x.setLineSpacing(0, 1.3f); b.addView(x); r.addView(b, wide()); l.addView(r, lp(FULL, WRAP, 0, 26, 0, 0)); return b; }
    private void login() {
        String had = field != null && view.equals("login") ? field.getText().toString() : core.set.getString("client_id", ""); LinearLayout l = form(); head(l, "Connect Spotify", "This is the only time you need Spotify’s website. Spotify gives every personal app its own key. If you use VOISIFY on a PC, take the same one; otherwise you make yours once. It needs a Premium account.");
        LinearLayout a = step(l, 1, "Open the developer dashboard and log in. Choose your app, or make one with Create app: any name without “Spotify” in it will do. Tick Web API if it asks."); a.addView(button("Open dashboard", R.drawable.ic_external_link, false, v -> browse("https://developer.spotify.com/dashboard")), lp(WRAP, WRAP, 0, 12, 0, 0));
        LinearLayout b = step(l, 2, "Its Redirect URI has to be exactly this. An app from the PC has it already."); b.addView(button("127.0.0.1:43127/callback", R.drawable.ic_copy, false, v -> copy(Api.REDIRECT, "Address copied")), lp(WRAP, WRAP, 0, 12, 0, 0));
        LinearLayout c = step(l, 3, "Copy your app’s Client ID in here:"); field = field("32 characters", false); field.setText(had); c.addView(field, lp(FULL, dp(50), 0, 12, 0, 0)); EditText f = field;
        if (!core.signError.isEmpty()) { TextView e = text(core.signError, 14.5f, regular, Pal.BAD); e.setLineSpacing(0, 1.3f); l.addView(e, lp(FULL, WRAP, 0, 22, 0, 0)); } if (core.signing) l.addView(muted("Press Agree in the browser that just opened, then come back here. If the page mentions the redirect URI, the address in step 2 is not saved in your app exactly as shown.", 14.5f), lp(FULL, WRAP, 0, 22, 0, 0));
        l.addView(button(core.signing ? "Try again" : "Connect Spotify", 0, true, v -> { keys(false); core.login(f.getText().toString(), this::browse); }), lp(FULL, WRAP, 0, 24, 0, 0)); credits(l);
    }
    private String shape = ""; private TextView fetching, state; // what may change while somebody types the key
    private void setup() {
        int s = core.status; boolean keyed = core.engine.keyed(); String now = keyed ? "" + s : "typing", got = s == Engine.FETCHING ? "VOISIFY is fetching the player from Spotify… " + core.trouble + " %" : keyed && s >= Engine.STARTING && s != Engine.FAILED ? "The player is on this phone." : "VOISIFY fetches the player from Spotify by itself, about 14 MB.";
        String m = s == Engine.PAIRING ? "Waiting for you to choose VOISIFY Phone in Spotify…" : s == Engine.READY ? "Done. VOISIFY plays by itself from now on." : s == Engine.FAILED ? core.trouble + " Trying again by itself." : s == Engine.STARTING ? "Starting the player…" : s == Engine.NO_KEY ? "Waiting for the key." : "";
        if (now.equals(shape) && state != null && state.isAttachedToWindow()) { fetching.setText(got); state.setText(m); state.setTextColor(s == Engine.FAILED ? Pal.BAD : pal.lavender); return; } shape = now;
        LinearLayout l = form(); head(l, "Set up the player", "VOISIFY plays through Soloist, Spotify’s own small player without a window. It needs a key of its own and has to meet your account once. After that you never see this page again.");
        LinearLayout a = step(l, 1, keyed ? "The key is saved on this phone." : "Open the Soloist key page, make a key and paste it here. If you still have the one from your PC, take the same.");
        if (!keyed) { a.addView(button("Open key page", R.drawable.ic_external_link, false, v -> browse("https://developer.spotify.com/dashboard/soloist")), lp(WRAP, WRAP, 0, 12, 0, 0)); field = field("Soloist API key", true); a.addView(field, lp(FULL, dp(50), 0, 12, 0, 0)); EditText f = field; a.addView(button("Save key", 0, true, v -> { String k = f.getText().toString().trim(); if (k.isEmpty()) return; if (k.length() > 4096 || !k.matches("[!-~]+")) { say("That does not look like a key. Copy it again from the page."); return; } keys(false); core.engine.key(k); }), lp(FULL, WRAP, 0, 10, 0, 0)); }
        fetching = (TextView) step(l, 2, got).getChildAt(0);
        LinearLayout c = step(l, 3, "Open Spotify on this phone, or on another one in the same Wi-Fi. Play any song there, tap the devices icon and choose VOISIFY Phone. This happens once: from then on VOISIFY plays with the Spotify app closed, or gone."); Intent sp = getPackageManager().getLaunchIntentForPackage("com.spotify.music"); if (sp != null && s == Engine.PAIRING) c.addView(button("Open Spotify", R.drawable.ic_external_link, false, v -> startActivity(sp)), lp(WRAP, WRAP, 0, 12, 0, 0));
        state = text(m, 15, medium, s == Engine.FAILED ? Pal.BAD : pal.lavender); state.setLineSpacing(0, 1.3f); l.addView(state, lp(FULL, WRAP, 0, 28, 0, 0));
        if (s == Engine.PAIRING) l.addView(muted("Not in the list? Both have to be in the same Wi-Fi, without a VPN. If it still does not show up, the key is wrong: copy it again.", 13.5f), lp(FULL, WRAP, 0, 10, 0, 0)); if (keyed && (s == Engine.PAIRING || s == Engine.FAILED)) l.addView(button("Use another key", 0, false, v -> core.engine.unpair()), lp(WRAP, WRAP, 0, 16, 0, 0));
        l.addView(button(s == Engine.READY ? "Start listening" : "Later", 0, s == Engine.READY, v -> { way.clear(); view = ""; go("home"); }), lp(FULL, WRAP, 0, 20, 0, 0));
    }
    private void settings() {
        LinearLayout l = form(); head(l, "Settings", ""); String[] st = { "Asleep. It wakes up when you play something.", "Waiting for its key", "Fetching the player from Spotify", "Starting", "Waiting for you in Spotify", "Ready", "Stopped. " + core.trouble }; group(l, "Account", core.me == null || core.me.name.isEmpty() ? "Signed in" : core.me.name, "Sign out", () -> core.logout("")); group(l, "Player", st[core.status] + (core.player.quality.isEmpty() ? "" : "\n" + core.player.quality), core.status == Engine.READY ? null : "Set up the player", () -> go("setup"));
        group(l, "Something is wrong?", "The report holds what the player said last, song titles included. It has no passwords or keys in it.", "Copy report", () -> copy("VOISIFY " + version() + " Android " + android.os.Build.VERSION.RELEASE + " " + android.os.Build.MODEL + "\n" + core.engine.report(), "Report copied")); credits(l);
    }
    private String version() { try { return getPackageManager().getPackageInfo(getPackageName(), 0).versionName; } catch (android.content.pm.PackageManager.NameNotFoundException e) { return ""; } }
    private void group(LinearLayout l, String t, String s, String b, Runnable r) { LinearLayout g = box(false); g.setBackground(shape(Pal.fade(pal.lavender, 0.06), 22, Pal.fade(pal.lavender, 0.1))); g.setPadding(dp(18), dp(17), dp(18), dp(17)); g.addView(text(t, 16.5f, bold, Pal.TEXT)); g.addView(muted(s, 14), lp(FULL, WRAP, 0, 7, 0, 0)); if (b != null) g.addView(button(b, 0, false, v -> r.run()), lp(WRAP, WRAP, 0, 14, 0, 0)); l.addView(g, lp(FULL, WRAP, 0, 18, 0, 0)); }
    /** At the very bottom, as asked. */
    private void credits(LinearLayout l) { LinearLayout r = box(true); r.setGravity(Gravity.CENTER); TextView t = text("Made by SebX  ·  ", 13.5f, regular, pal.muted), d = text("Discord", 13.5f, medium, pal.lavender); d.setPadding(0, dp(14), 0, dp(14)); d.setOnClickListener(v -> browse(DISCORD)); r.addView(t); r.addView(d); r.addView(text("  ·  VOISIFY " + version(), 13.5f, regular, pal.muted)); l.addView(r, lp(FULL, WRAP, 0, 30, 0, 0)); }
}
