package app.voisify;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.os.Handler;
import android.os.Looper;
import android.util.LruCache;
import java.io.File;
import java.io.IOException;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.LinkedBlockingDeque;
import java.util.concurrent.ThreadPoolExecutor;
import java.util.concurrent.TimeUnit;

/** Covers: from memory, from the phone, or from Spotify, decoded no larger than they are shown. */
final class Pics {
    interface Got { void go(Bitmap b, boolean ready); } // ready: it was there already, no need to fade it in
    private static Pics it; static Pics get(Context c) { if (it == null) it = new Pics(c.getApplicationContext()); return it; }
    private final LruCache<String, Bitmap> kept = new LruCache<String, Bitmap>(24 << 20) { @Override protected int sizeOf(String k, Bitmap b) { return b.getByteCount(); } };
    private final Map<String, List<Got>> waiting = new HashMap<>(); private final File dir; private final Handler main = new Handler(Looper.getMainLooper());
    private final ThreadPoolExecutor pool = new ThreadPoolExecutor(3, 3, 5, TimeUnit.SECONDS, new LinkedBlockingDeque<Runnable>() { @Override public boolean offer(Runnable r) { return offerFirst(r); } }); // what was asked for last is on the screen now
    private Pics(Context c) { dir = new File(c.getCacheDir(), "pics"); dir.mkdirs(); pool.allowCoreThreadTimeOut(true); pool.execute(this::sweep); }
    private void sweep() { File[] l = dir.listFiles(); if (l == null || l.length < 1500) return; java.util.Arrays.sort(l, (a, b) -> Long.compare(a.lastModified(), b.lastModified())); for (int n = 0; n < l.length - 1000; n++) l[n].delete(); }
    void drop() { kept.evictAll(); }
    /** Main thread only. */
    void load(String url, int px, Got g) {
        if (url == null || url.isEmpty()) { g.go(null, true); return; }
        String key = px + url; Bitmap b = kept.get(key); if (b != null) { g.go(b, true); return; }
        List<Got> w = waiting.get(key); if (w != null) { w.add(g); return; }
        waiting.put(key, w = new ArrayList<>()); w.add(g); List<Got> all = w;
        pool.execute(() -> { Bitmap x = read(url, px); main.post(() -> { waiting.remove(key); if (x != null) kept.put(key, x); for (Got o : all) o.go(x, false); }); });
    }
    private Bitmap read(String url, int px) {
        File f = new File(dir, Api.b64(Api.sha(url)).substring(0, 24));
        try {
            if (f.length() == 0) { Api.Answer a = Api.http("GET", url, null, null, null); if (a.status != 200) return null; Api.save(f, a.body); } else if (f.lastModified() < System.currentTimeMillis() - 7L * 86400000) f.setLastModified(System.currentTimeMillis());
            BitmapFactory.Options o = new BitmapFactory.Options(); o.inJustDecodeBounds = true; BitmapFactory.decodeFile(f.getPath(), o); int s = 1; while (Math.min(o.outWidth, o.outHeight) / (s * 2) >= px) s *= 2;
            o.inJustDecodeBounds = false; o.inSampleSize = s; o.inPreferredConfig = px <= 64 ? Bitmap.Config.ARGB_8888 : Bitmap.Config.RGB_565; Bitmap b = BitmapFactory.decodeFile(f.getPath(), o); if (b == null) { f.delete(); return null; }
            int w = Math.min(b.getWidth(), b.getHeight()); if (w > px * 1.25 || b.getWidth() != b.getHeight()) { int t = Math.min(w, px); Bitmap c = Bitmap.createBitmap(b, (b.getWidth() - w) / 2, (b.getHeight() - w) / 2, w, w); b = Bitmap.createScaledBitmap(c, t, t, true); }
            return b;
        } catch (IOException e) { return null; }
    }
}
