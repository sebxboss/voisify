package app.voisify;

import android.animation.ValueAnimator;
import android.app.Activity;
import android.content.res.ColorStateList;
import android.graphics.Bitmap;
import android.graphics.BitmapShader;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.LinearGradient;
import android.graphics.Outline;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.Rect;
import android.graphics.RectF;
import android.graphics.Shader;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.HapticFeedbackConstants;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.ViewOutlineProvider;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.util.WeakHashMap;
import java.util.function.Consumer;

/** The pieces every page is built from. No layout files, no libraries: only what Android itself draws. */
abstract class Kit extends Activity {
    static final int FULL = ViewGroup.LayoutParams.MATCH_PARENT, WRAP = ViewGroup.LayoutParams.WRAP_CONTENT;
    Pal pal = Pal.purple(); Typeface regular, medium, bold; private final WeakHashMap<View, Consumer<View>> tinted = new WeakHashMap<>();

    void fonts() { regular = Typeface.createFromAsset(getAssets(), "geist-regular.ttf"); medium = Typeface.createFromAsset(getAssets(), "geist-medium.ttf"); bold = Typeface.createFromAsset(getAssets(), "geist-semibold.ttf"); }
    int dp(float v) { return Math.round(v * getResources().getDisplayMetrics().density); }
    /** Colours a view now and whenever a song brings new colours. `c` must not hold on to the view itself. */
    @SuppressWarnings("unchecked") <T extends View> T on(T v, Consumer<T> c) { tinted.put(v, (Consumer<View>) c); c.accept(v); return v; }
    void recolor(Pal p) { pal = p; for (java.util.Map.Entry<View, Consumer<View>> e : new java.util.ArrayList<>(tinted.entrySet())) if (e.getKey() != null) e.getValue().accept(e.getKey()); }

    TextView text(String s, float size, Typeface f, int color) { TextView t = new TextView(this); t.setText(s); t.setTextSize(size); t.setTypeface(f); t.setTextColor(color); t.setIncludeFontPadding(false); return t; }
    TextView line(String s, float size, Typeface f, int color) { TextView t = text(s, size, f, color); t.setSingleLine(); t.setEllipsize(TextUtils.TruncateAt.END); return t; }
    TextView muted(String s, float size) { TextView t = text(s, size, regular, 0); t.setLineSpacing(0, 1.3f); return on(t, x -> x.setTextColor(pal.muted)); }
    GradientDrawable shape(int color, float r, int line) { GradientDrawable g = new GradientDrawable(); g.setColor(color); g.setCornerRadius(dp(r)); if (line != 0) g.setStroke(Math.max(1, dp(1)), line); return g; }
    RippleDrawable touch(GradientDrawable g, float r) { return new RippleDrawable(ColorStateList.valueOf(Pal.fade(pal.lavender, 0.18)), g, shape(Color.WHITE, r, 0)); }
    /** `strong`: the one thing to do here. */
    TextView button(String s, int icon, boolean strong, View.OnClickListener c) {
        TextView b = line(s, 14.5f, medium, 0); b.setGravity(Gravity.CENTER); b.setMinHeight(dp(46)); b.setPadding(dp(icon != 0 ? 15 : 20), 0, dp(20), 0); b.setOnClickListener(c);
        if (icon != 0) { b.setCompoundDrawablesRelativeWithIntrinsicBounds(icon, 0, 0, 0); b.setCompoundDrawablePadding(dp(9)); }
        return on(b, x -> { int ink = strong ? 0xFF07060B : Pal.TEXT; x.setTextColor(ink); x.setCompoundDrawableTintList(ColorStateList.valueOf(ink)); x.setBackground(touch(strong ? shape(pal.primary, 16, 0) : shape(Pal.fade(pal.lavender, 0.07), 16, Pal.fade(pal.lavender, 0.13)), 16)); });
    }
    ImageView icon(int res, String name, int size, View.OnClickListener c) {
        ImageView i = new ImageView(this); i.setImageResource(res); i.setScaleType(ImageView.ScaleType.FIT_CENTER); int p = (dp(48) - dp(size)) / 2; i.setPadding(p, p, p, p); i.setContentDescription(name); i.setImageTintList(ColorStateList.valueOf(Pal.TEXT));
        if (c != null) { i.setOnClickListener(c); i.setBackground(new RippleDrawable(ColorStateList.valueOf(0x33C4B5FD), null, shape(Color.WHITE, 24, 0))); } return i;
    }
    void tint(ImageView i, int color) { i.setImageTintList(ColorStateList.valueOf(color)); }
    LinearLayout box(boolean across) { LinearLayout l = new LinearLayout(this); l.setOrientation(across ? LinearLayout.HORIZONTAL : LinearLayout.VERTICAL); if (across) l.setGravity(Gravity.CENTER_VERTICAL); return l; }
    LinearLayout.LayoutParams lp(int w, int h, int l, int t, int r, int b) { LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(w, h); p.setMargins(dp(l), dp(t), dp(r), dp(b)); return p; }
    LinearLayout.LayoutParams wide() { return new LinearLayout.LayoutParams(0, WRAP, 1); }
    FrameLayout.LayoutParams at(int w, int h, int gravity) { return new FrameLayout.LayoutParams(w, h, gravity); }
    void round(View v, float r) { v.setClipToOutline(true); int px = dp(r); v.setOutlineProvider(new ViewOutlineProvider() { @Override public void getOutline(View x, Outline o) { o.setRoundRect(0, 0, x.getWidth(), x.getHeight(), Math.min(px, x.getWidth() / 2)); } }); }
    ImageView art(float r) { ImageView i = new ImageView(this); i.setScaleType(ImageView.ScaleType.CENTER_CROP); round(i, r); on(i, x -> x.setBackgroundColor(Pal.fade(pal.lavender, 0.08))); return i; }
    /** Shows a cover, faded in unless it is there already. */
    void cover(ImageView v, Item i, int size) {
        String u = i == null ? null : i.pic(size); if (u != null && u.equals(v.getTag())) return; v.setTag(u); v.setImageDrawable(null); v.setImageTintList(null);
        Pics.get(this).load(u, size, (b, ready) -> { if (u != v.getTag() && (u == null || !u.equals(v.getTag()))) return; if (b == null) { blank(v, i); return; } v.setScaleType(ImageView.ScaleType.CENTER_CROP); v.setImageBitmap(b); v.animate().cancel(); if (ready) v.setAlpha(1f); else { v.setAlpha(0f); v.animate().alpha(1).setDuration(180); } });
    }
    private void blank(ImageView v, Item i) { v.setAlpha(1f); v.setScaleType(ImageView.ScaleType.CENTER); v.setImageResource(i != null && i.kind == Item.ARTIST ? R.drawable.ic_user : i != null && i.kind == Item.PLAYLIST ? R.drawable.ic_list_music : R.drawable.ic_disc_3); tint(v, Pal.fade(pal.lavender, 0.5)); }
    static String time(int ms) { return ms / 60000 + ":" + String.format(java.util.Locale.ROOT, "%02d", ms / 1000 % 60); }
    static String plural(int n, String s) { return n + " " + s + (n == 1 ? "" : "s"); }

    /** The song's cover behind everything: tinted, far out of focus and darker towards the bottom. A tiny picture that Android enlarges. */
    static final class Back extends View {
        private Bitmap now, old; private float t = 1; private final Paint p = new Paint(Paint.FILTER_BITMAP_FLAG), grain = new Paint(); private int base = 0xFF07060B;
        Back(android.content.Context c) {
            super(c); int[] n = new int[64 * 64]; java.util.Random r = new java.util.Random(7); for (int k = 0; k < n.length; k++) n[k] = r.nextBoolean() ? 0x05FFFFFF : 0x08000000; // against stripes in dark gradients
            grain.setShader(new BitmapShader(Bitmap.createBitmap(n, 64, 64, Bitmap.Config.ARGB_8888), Shader.TileMode.REPEAT, Shader.TileMode.REPEAT));
        }
        void set(Bitmap cover, Pal pal) {
            int w = 60, h = 130; float[][] f = new float[3][w * h]; Bitmap c = cover == null ? null : Bitmap.createScaledBitmap(cover, 24, 24, true); int[] out = new int[w * h];
            for (int y = 0; y < h; y++) for (int x = 0; x < w; x++) { int q = c == null ? pal.deep : c.getPixel(4 + x * 16 / w, y * 24 / h); q = Pal.mix(q, pal.deep, 0.5); for (int k = 0; k < 3; k++) f[k][y * w + x] = q >> 16 - 8 * k & 255; }
            for (float[] a : f) for (int n = 0; n < 3; n++) { blur(a, w, h, 1, w, 9); blur(a, h, w, w, 1, 9); }
            for (int y = 0; y < h; y++) { float d = 0.62f - 0.47f * Math.min(1, y / (h * 0.75f)); for (int x = 0; x < w; x++) { int o = 0xFF; for (int k = 0; k < 3; k++) { float b = pal.bg >> 16 - 8 * k & 255; o = o << 8 | Math.round(b + (f[k][y * w + x] - b) * d); } out[y * w + x] = o; } }
            old = now; now = Bitmap.createBitmap(out, w, h, Bitmap.Config.ARGB_8888); base = pal.bg; t = old == null ? 1 : 0; invalidate();
            if (t == 0) { ValueAnimator a = ValueAnimator.ofFloat(0, 1); a.setDuration(500); a.addUpdateListener(v -> { t = (float) v.getAnimatedValue(); if (t == 1) old = null; invalidate(); }); a.start(); }
        }
        private static void blur(float[] a, int len, int rows, int step, int next, int r) { float[] l = new float[len]; for (int j = 0; j < rows; j++) { float s = 0; for (int i = -r; i <= r; i++) s += a[j * next + Math.max(0, Math.min(len - 1, i)) * step]; for (int i = 0; i < len; i++) { l[i] = s / (2 * r + 1); s += a[j * next + Math.min(len - 1, i + r + 1) * step] - a[j * next + Math.max(0, i - r) * step]; } for (int i = 0; i < len; i++) a[j * next + i * step] = l[i]; } }
        @Override protected void onDraw(Canvas c) { c.drawColor(base); Rect r = new Rect(0, 0, getWidth(), getHeight()); if (old != null) { p.setAlpha(255); c.drawBitmap(old, null, r, p); } if (now != null) { p.setAlpha(Math.round(t * 255)); c.drawBitmap(now, null, r, p); } c.drawRect(r, grain); }
    }
    /** The line that shows how far the song is, with VOISIFY's V as its handle. */
    final class Seek extends View {
        float at, drag = -1; Consumer<Float> done, moving; private final Paint p = new Paint(Paint.ANTI_ALIAS_FLAG); private final RectF r = new RectF(); private final Path v = new Path();
        Seek() { super(Kit.this); setContentDescription("Position in the song"); }
        void set(float x) { if (drag < 0 && Math.abs(x - at) * getWidth() >= 0.5f) { at = x; invalidate(); } }
        @Override protected void onDraw(Canvas c) {
            float a = drag >= 0 ? drag : at, h = dp(4), y = getHeight() / 2f, l = dp(9), w = getWidth() - 2 * l, x = l + w * a, s = dp(drag >= 0 ? 10 : 8);
            p.setShader(null); p.setStyle(Paint.Style.FILL); p.setColor(Pal.fade(pal.lavender, 0.2)); r.set(l, y - h / 2, l + w, y + h / 2); c.drawRoundRect(r, h, h, p);
            p.setColor(Color.BLACK); p.setShader(new LinearGradient(l, 0, Math.max(x, l + 1), 0, pal.primary, pal.electric, Shader.TileMode.CLAMP)); r.right = x; c.drawRoundRect(r, h, h, p); p.setShader(null);
            v.rewind(); v.moveTo(x - s, y - s * 0.85f); v.lineTo(x, y + s * 0.95f); v.lineTo(x + s, y - s * 0.85f); p.setStyle(Paint.Style.STROKE); p.setStrokeJoin(Paint.Join.ROUND); p.setStrokeCap(Paint.Cap.ROUND); p.setStrokeWidth(dp(7)); p.setColor(pal.bg2); c.drawPath(v, p); p.setStrokeWidth(dp(3.5f)); p.setColor(Pal.TEXT); c.drawPath(v, p);
        }
        @Override public boolean onTouchEvent(MotionEvent e) {
            float l = dp(9), x = Math.max(0, Math.min(1, (e.getX() - l) / (getWidth() - 2 * l)));
            switch (e.getActionMasked()) { case MotionEvent.ACTION_DOWN: getParent().requestDisallowInterceptTouchEvent(true); case MotionEvent.ACTION_MOVE: drag = x; moving.accept(x); break; case MotionEvent.ACTION_UP: at = drag; drag = -1; performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK); done.accept(at); break; default: drag = -1; }
            invalidate(); return true;
        }
    }
    /** The ten sliders of the equalizer. */
    final class Bands extends View {
        int[] v; Consumer<int[]> done; private final Paint p = new Paint(Paint.ANTI_ALIAS_FLAG); private int held = -1;
        Bands(int[] v) { super(Kit.this); this.v = v; setContentDescription("Equalizer"); p.setTextAlign(Paint.Align.CENTER); p.setTypeface(medium); }
        @Override protected void onDraw(Canvas c) {
            float w = getWidth() / 10f, top = dp(26), bot = getHeight() - dp(26), mid = (top + bot) / 2;
            for (int n = 0; n < 10; n++) {
                float x = w * (n + 0.5f), y = mid - v[n] / 12f * (bot - top) / 2; p.setStrokeCap(Paint.Cap.ROUND); p.setStrokeWidth(dp(5)); p.setColor(Pal.fade(pal.lavender, 0.14)); c.drawLine(x, top, x, bot, p); p.setColor(pal.electric); if (v[n] != 0) c.drawLine(x, mid, x, y, p);
                p.setColor(Pal.TEXT); c.drawCircle(x, y, dp(n == held ? 10 : 8), p); p.setTextSize(dp(11)); p.setColor(pal.muted); int f = Sound.BANDS[n]; c.drawText(f < 1000 ? "" + f : f / 1000 + "k", x, getHeight() - dp(3), p); if (v[n] != 0 || n == held) { p.setColor(Pal.TEXT); c.drawText((v[n] > 0 ? "+" : "") + v[n], x, dp(12), p); }
            }
        }
        @Override public boolean onTouchEvent(MotionEvent e) {
            int a = e.getActionMasked(); if (a == MotionEvent.ACTION_DOWN) { held = Math.max(0, Math.min(9, (int) (e.getX() / (getWidth() / 10f)))); getParent().requestDisallowInterceptTouchEvent(true); }
            float top = dp(26), bot = getHeight() - dp(26); if (held >= 0 && a != MotionEvent.ACTION_CANCEL) { int n = Math.max(-12, Math.min(12, Math.round((1 - 2 * (e.getY() - top) / (bot - top)) * 12))); if (n != v[held]) { v[held] = n; performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK); done.accept(v); } }
            if (a == MotionEvent.ACTION_UP || a == MotionEvent.ACTION_CANCEL) held = -1; invalidate(); return true;
        }
    }
}
