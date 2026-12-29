package app.voisify;

import android.content.Context;
import android.net.ConnectivityManager;
import android.net.LinkProperties;
import android.system.Os;
import java.io.BufferedInputStream;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.EOFException;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.net.URL;
import java.security.KeyStore;
import java.security.cert.Certificate;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.TimeUnit;
import java.util.function.Consumer;
import java.util.zip.GZIPInputStream;
import org.json.JSONException;
import org.json.JSONObject;

/** The sound: Spotify's own headless player, Soloist, run as a second process and driven over a local socket. Its licence does not allow
 *  passing it on, so VOISIFY fetches it from Spotify on this phone. It is made for Linux on ARM; what Android lacks for that (the GNU C
 *  library and PulseAudio) comes with VOISIFY, see native/. Builds stop working after 90 days; a fresh one is fetched well before that.
 *
 *  The music must outlive every hiccup in here: a lost connection is made anew while Soloist plays on. */
final class Engine implements Runnable {
    static final String NAME = "VOISIFY", DEVICE = "VOISIFY Phone"; // the PC app plays as VOISIFY: each must know its own music from the other’s
    static final int OFF = 0, NO_KEY = 1, FETCHING = 2, STARTING = 3, PAIRING = 4, READY = 5, FAILED = 6;
    interface Listener { void status(int s, String text); void message(JSONObject v); }

    private final Context app; private final Listener to; private final File home; private final String from; private final int fake;
    private final LinkedBlockingQueue<Runnable> orders = new LinkedBlockingQueue<>();
    private final ArrayDeque<String> log = new ArrayDeque<>();
    volatile String device; volatile boolean calm; // calm: nobody looks and nothing plays, so ask seldom
    private boolean on; private Process child; private Socket out; private int run, fails, lost, status = OFF; private String text = "";
    private long heard, asked, since, again = -1;

    /** `fake`: a port where a stand-in for Soloist listens, in tests. */
    Engine(Context app, int fake, Listener to) {
        this.app = app; this.to = to; this.fake = fake; home = new File(app.getFilesDir(), "soloist");
        String abi = android.os.Build.SUPPORTED_ABIS[0]; from = "https://soloist-builds.spotifycdn.com/soloist_release_" + (abi.startsWith("arm64") ? "arm64" : "x86_64") + ".tar.gz";
        new Thread(this, "engine").start();
    }
    private static long ms() { return System.nanoTime() / 1000000; }
    private File f(String n) { return new File(home, n); }
    void start() { orders.add(() -> { if (on && (child != null || out != null || again >= 0)) return; on = true; fails = 0; again = begin(); }); }
    boolean keyed() { return f("key-saved").exists(); }
    void rest() { orders.add(() -> { stop(); on = false; again = -1; status = OFF; }); }
    void key(String k) { orders.add(() -> { stop(); String e = saveKey(k); if (e == null) { fails = 0; on = true; again = begin(); } else say(FAILED, e); }); }
    void unpair() { orders.add(() -> { stop(); again = -1; wipe(f("data")); f("key-saved").delete(); f("paired").delete(); say(NO_KEY, ""); }); }
    void tell(String command, Object... more) {
        try { JSONObject v = new JSONObject().put("type", "command").put("command", command); for (int n = 0; n < more.length; n += 2) v.put((String) more[n], more[n + 1]); orders.add(() -> send(1, Api.utf(v.toString()))); } catch (JSONException e) { throw new IllegalStateException(e); }
    }
    String report() { synchronized (log) { StringBuilder b = new StringBuilder(); for (String l : log) b.append(l).append('\n'); return b.toString(); } }
    void note(String l) {
        if ((app.getApplicationInfo().flags & 2) != 0) android.util.Log.i("VOISIFY", l);
        int i = l.indexOf("device_id="); if (i >= 0) device = l.substring(i + 10).split("\\s")[0];
        synchronized (log) { if (log.size() > 150) log.removeFirst(); log.add(new java.text.SimpleDateFormat("HH:mm:ss ", java.util.Locale.ROOT).format(new java.util.Date()) + (l.length() > 300 ? l.substring(0, 300) : l)); }
    }
    private void say(int s, String t) { if (s == status && t.equals(text)) return; if (s != FETCHING) note("voisify: status " + s + " " + t); status = s; text = t; to.status(s, t); }

    @Override public void run() {
        for (;;) {
            Runnable o = null; long beat = calm ? 60000 : 10000, wait = again >= 0 ? Math.max(0, Math.min(again - ms(), 1500)) : child == null && out == null ? Long.MAX_VALUE : status == STARTING ? 1500 : beat;
            try { o = orders.poll(wait, TimeUnit.MILLISECONDS); } catch (InterruptedException e) { return; }
            if (again >= 0 && again <= ms()) again = begin();
            if (o != null) o.run();
            if (again < 0) beat(beat);
        }
    }
    private Integer ended() { if (child == null) return fake != 0 && out != null ? null : Integer.valueOf(-1); try { return child.exitValue(); } catch (IllegalThreadStateException e) { return null; } }
    /** Every few seconds: is Soloist still there, and does it answer? */
    private void beat(long beat) {
        if (!on || child == null && fake == 0) return;
        if (fake == 0 && ended() != null) { again = over(); return; }
        if (ms() - asked >= (status == STARTING ? 1500 : beat - 200)) { asked = ms(); send(1, Api.utf("{\"type\":\"command\",\"command\":\"get_auth_state\"}")); }
        if (ms() - heard > beat * 3) { note("voisify: no answer from the player"); heard = ms(); run++; gone(); }
    }
    /** The connection is lost. Soloist itself usually still plays, so knock again before anything else. */
    private void gone() {
        out = null; Api.sleep(150);
        if ((fake != 0 || ended() == null) && lost < 5) { lost++; note("voisify: connection lost, trying again (" + lost + ")"); if (connect(3000)) return; }
        again = over();
    }
    private long over() {
        Integer code = ended(); String last = ""; synchronized (log) { for (String l : log) if (!l.contains("voisify: ")) last = l; }
        note("voisify: the player ended, code " + code + ", after " + (ms() - since) / 1000 + " s"); stop();
        if (code != null && code == 10) f("fetched").delete(); // this build has expired: fetch a new one
        if (last.contains("API key")) { f("key-saved").delete(); say(NO_KEY, ""); return -1; }
        if (ms() - since > 60000) fails = 0; // it ran well before
        if (++fails > 2 && (code == null || code != 10)) say(FAILED, "Spotify’s player stopped. " + last.replaceFirst("^[0-9: .-]+", "")); else say(STARTING, "");
        return ms() + new int[] { 200, 1000, 5000, 15000, 30000 }[Math.min(fails - 1, 4)];
    }
    private void stop() {
        run++; device = null;
        if (out != null) try { out.close(); } catch (IOException e) { /* gone anyway */ }
        out = null; if (child != null) { child.destroyForcibly(); try { child.waitFor(3, TimeUnit.SECONDS); } catch (InterruptedException e) { Thread.currentThread().interrupt(); } } child = null;
        f("data/ws.port").delete();
    }
    /** Returns when to try again, or -1. */
    private long begin() {
        stop(); if (!on) return -1;
        if (fake != 0) { say(STARTING, ""); since = ms(); device = "d9"; lost = 0; return connect(20000) ? -1 : over(); }
        if (!f("key-saved").exists()) say(NO_KEY, "");
        try { fetch(); } catch (IOException e) { note("voisify: " + e); say(FAILED, e.getMessage()); fails++; return ms() + 30000; }
        if (!f("key-saved").exists()) { say(NO_KEY, ""); return -1; }
        say(STARTING, "");
        try {
            List<String> c = command(); Collections.addAll(c, "--device-name", DEVICE, "--integrator-name", NAME, "--ws", "127.0.0.1:0", "--cache-size", "500", "--initial-volume", "100", "--volume-normalization", "auto", "--data-dir", f("data").getPath(), "--cache-dir", f("cache").getPath());
            child = process(c).redirectErrorStream(true).start();
            child.getOutputStream().close(); since = ms(); lost = 0;
            InputStream in = child.getInputStream(); // read to the very end: Soloist dies when nobody takes its log
            new Thread(() -> { try { ByteArrayOutputStream l = new ByteArrayOutputStream(); for (int x; (x = in.read()) >= 0; ) if (x != 10) l.write(x); else { note(l.toString().trim()); l.reset(); } } catch (IOException e) { /* over */ } }, "player-log").start();
        } catch (IOException e) { note("voisify: " + e); say(FAILED, "Spotify’s player could not start: " + e.getMessage()); fails++; return ms() + 30000; }
        return connect(25000) ? -1 : over();
    }

    // ---------- a Linux program on Android ----------
    private List<String> command() throws IOException {
        String libs = app.getApplicationInfo().nativeLibraryDir; File dir = f("lib"); dir.mkdirs(); boolean arm = from.contains("arm64");
        String[] names = { "libc.so.6", "libm.so.6", "libpthread.so.0", "libdl.so.2", "librt.so.1", "libatomic.so.1", "libgcc_s.so.1", "libpulse.so.0" }; // Android only unpacks files called lib*.so
        for (String n : names) { File l = new File(dir, n), target = new File(libs, "libgnu_" + n.substring(3, n.indexOf(".so")) + ".so"); l.delete(); try { Os.symlink(target.getPath(), l.getPath()); } catch (android.system.ErrnoException e) { throw new IOException(e.getMessage()); } }
        List<String> c = new ArrayList<>(); Collections.addAll(c, libs + "/libgnu_ld.so", "--library-path", dir.getPath(), "--preload", new File(dir, "libpulse.so.0").getPath(), f("soloist").getPath()); return c;
    }
    private ProcessBuilder process(List<String> c) throws IOException {
        certificates(); names(); ProcessBuilder p = new ProcessBuilder(c).directory(home); p.environment().clear();
        p.environment().put("HOME", home.getPath()); p.environment().put("TMPDIR", app.getCacheDir().getPath()); p.environment().put("SSL_CERT_FILE", f("certs.pem").getPath()); p.environment().put("VOISIFY_AUDIO", Sound.address(app)); p.environment().put("LANG", "C.UTF-8"); return p;
    }
    /** Android keeps its certificates one by one; Linux programs want them in one file. */
    private void certificates() throws IOException {
        File t = f("certs.pem"); if (t.length() > 0 && t.lastModified() > System.currentTimeMillis() - 30L * 86400000) return;
        try {
            KeyStore k = KeyStore.getInstance("AndroidCAStore"); k.load(null); StringBuilder b = new StringBuilder();
            for (String a : Collections.list(k.aliases())) if (a.startsWith("system:")) { Certificate x = k.getCertificate(a); if (x != null) b.append("-----BEGIN CERTIFICATE-----\n").append(android.util.Base64.encodeToString(x.getEncoded(), android.util.Base64.DEFAULT)).append("-----END CERTIFICATE-----\n"); }
            Api.save(t, Api.utf(b.toString()));
        } catch (java.security.GeneralSecurityException e) { throw new IOException(e); }
    }
    /** Where names are looked up: the network's own servers, as Android knows them. Called again whenever the network changes. */
    void names() {
        StringBuilder b = new StringBuilder(); ConnectivityManager m = (ConnectivityManager) app.getSystemService(Context.CONNECTIVITY_SERVICE); LinkProperties l = m.getLinkProperties(m.getActiveNetwork());
        if (l != null) for (java.net.InetAddress a : l.getDnsServers()) b.append("nameserver ").append(a.getHostAddress()).append('\n');
        b.append("nameserver 1.1.1.1\noptions timeout:2\n"); byte[] n = Api.utf(b.toString()); if (!b.toString().equals(Api.text(f("resolv.conf")))) Api.save(f("resolv.conf"), n);
    }
    private String saveKey(String key) {
        try {
            fetch(); f("data").mkdirs(); List<String> c = command(); Collections.addAll(c, "setup-api-key", "--data-dir", f("data").getPath()); Process p = process(c).redirectErrorStream(true).start();
            try (OutputStream o = p.getOutputStream()) { o.write(Api.utf(key + "\n")); } // never on the command line, where others could read it
            String said = new String(Api.read(p.getInputStream()), "UTF-8").trim(); if (!key.isEmpty()) said = said.replace(key, "…"); int code = p.waitFor();
            if (code != 0) { note(said); return "The key was not accepted. " + said; }
            return f("key-saved").createNewFile() || f("key-saved").exists() ? null : "The key could not be saved.";
        } catch (IOException e) { note("voisify: " + e); return e.getMessage(); } catch (InterruptedException e) { return "stopped"; }
    }
    private static void wipe(File d) { File[] l = d.listFiles(); if (l != null) for (File x : l) wipe(x); d.delete(); }
    /** Makes sure a build that still works for a while is there. */
    private void fetch() throws IOException {
        if (f("soloist").exists() && f("fetched").lastModified() > System.currentTimeMillis() - 45L * 86400000) return;
        try { fetchNow(); } catch (IOException e) { if (!f("soloist").exists() || !f("fetched").exists()) throw e; note("voisify: update failed, going on with the old build: " + e); }
    }
    private void fetchNow() throws IOException {
        say(FETCHING, "0"); home.mkdirs(); File tmp = f("new"); boolean there = false; HttpURLConnection c;
        try { c = (HttpURLConnection) new URL(from).openConnection(); c.setConnectTimeout(15000); c.setReadTimeout(30000); c.setRequestProperty("User-Agent", NAME); if (c.getResponseCode() != 200) throw new IOException("Spotify did not hand out its player (error " + c.getResponseCode() + ")."); }
        catch (java.net.SocketException | java.net.UnknownHostException | java.net.SocketTimeoutException | javax.net.ssl.SSLException e) { note("voisify: " + e); throw new IOException("Cannot reach Spotify to fetch its player. Check your connection."); }
        long all = Math.max(1, c.getContentLength()); long[] n = { 0, -1 };
        InputStream counted = new java.io.FilterInputStream(c.getInputStream()) { @Override public int read(byte[] b, int o, int l) throws IOException { int k = super.read(b, o, l); n[0] += Math.max(k, 0); long p = Math.min(99, n[0] * 100 / all); if (p != n[1]) say(FETCHING, "" + (n[1] = p)); return k; } };
        try (DataInputStream in = new DataInputStream(new BufferedInputStream(new GZIPInputStream(counted, 65536), 65536))) { // a tar file: 512 bytes about each file, then the file, filled up to 512
            byte[] h = new byte[512], b = new byte[65536];
            for (;;) {
                try { in.readFully(h); } catch (EOFException e) { break; }
                if (h[0] == 0) break;
                String name = new String(h, 0, 100, "UTF-8").trim(), z = new String(h, 124, 11, "UTF-8").trim(); name = name.substring(name.lastIndexOf('/') + 1); long size = z.isEmpty() ? 0 : Long.parseLong(z, 8), left = (size + 511) / 512 * 512; int dot = name.indexOf('\0'); if (dot >= 0) name = name.substring(0, dot);
                File to = h[156] != '0' && h[156] != 0 ? null : name.equals("soloist") ? tmp : name.startsWith("THIRD_PARTY") ? f(name) : null;
                try (OutputStream o = to == null ? null : new FileOutputStream(to)) { for (long done = 0; done < left; ) { int k = in.read(b, 0, (int) Math.min(b.length, left - done)); if (k < 0) throw new EOFException(); if (o != null && done < size) o.write(b, 0, (int) Math.min(k, size - done)); done += k; } }
                there |= to == tmp;
            }
        } catch (IOException e) { tmp.delete(); note("voisify: " + e); throw new IOException("The download broke off. Trying again soon."); }
        if (!there || !tmp.renameTo(f("soloist"))) throw new IOException("Spotify’s player could not be unpacked.");
        f("fetched").delete(); f("fetched").createNewFile();
    }

    // ---------- the few parts of WebSocket a local client needs ----------
    private boolean connect(long patience) {
        int mine = ++run;
        for (long end = ms() + patience; ms() < end; Api.sleep(60)) {
            if (fake == 0 && ended() != null) return false;
            String p = fake != 0 ? "" + fake : Api.text(f("data/ws.port")).trim(); if (p.isEmpty()) continue;
            try {
                Socket s = new Socket(); s.connect(new InetSocketAddress("127.0.0.1", Integer.parseInt(p)), 1000); s.setTcpNoDelay(true); s.setSoTimeout(5000);
                s.getOutputStream().write(Api.utf("GET / HTTP/1.1\r\nHost: 127.0.0.1:" + p + "\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dm9pc2lmeS1wbGF5ZXItMQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"));
                DataInputStream in = new DataInputStream(new BufferedInputStream(s.getInputStream())); StringBuilder h = new StringBuilder(); while (!h.toString().endsWith("\r\n\r\n") && h.length() < 4096) h.append((char) in.readUnsignedByte());
                if (!h.toString().split("\r\n")[0].contains(" 101")) { s.close(); continue; }
                s.setSoTimeout(0); out = s; heard = asked = ms(); new Thread(() -> listen(in, s, mine), "player-words").start(); return true;
            } catch (IOException | NumberFormatException e) { /* not listening yet */ }
        }
        return false;
    }
    private void listen(DataInputStream in, Socket s, int mine) {
        ByteArrayOutputStream whole = new ByteArrayOutputStream();
        try {
            for (;;) {
                int a = in.readUnsignedByte(), l = in.readUnsignedByte() & 127; long n = l == 126 ? in.readUnsignedShort() : l == 127 ? in.readLong() : l; if (n > 16 << 20) break;
                byte[] d = new byte[(int) n]; in.readFully(d);
                if ((a & 15) == 8) break; else if ((a & 15) == 9) orders.add(() -> send(10, d)); else if ((a & 15) != 10) { whole.write(d); if ((a & 128) != 0) { String t = whole.toString("UTF-8"); whole.reset(); orders.add(() -> { if (mine == run) hear(t); }); } }
            }
        } catch (IOException e) { /* over */ }
        try { s.close(); } catch (IOException e) { /* gone anyway */ }
        orders.add(() -> { if (mine == run) gone(); });
    }
    private void send(int kind, byte[] d) {
        if (out == null) return;
        ByteArrayOutputStream f = new ByteArrayOutputStream(); f.write(128 | kind); if (d.length < 126) f.write(128 | d.length); else { f.write(128 | 126); f.write(d.length >> 8); f.write(d.length); } // commands are short
        byte[] m = new byte[4]; new java.util.Random().nextBytes(m); f.write(m, 0, 4); for (int n = 0; n < d.length; n++) f.write(d[n] ^ m[n % 4]);
        try { out.getOutputStream().write(f.toByteArray()); } catch (IOException e) { /* `listen` notices */ }
    }
    private void hear(String t) {
        heard = ms(); JSONObject v; try { v = new JSONObject(t); } catch (JSONException e) { return; }
        if (v.optString("type").equals("auth_state")) {
            lost = 0;
            if (v.optBoolean("logged_in")) { fails = 0; try { home.mkdirs(); f("paired").createNewFile(); } catch (IOException e) { /* only a hint */ } say(READY, ""); }
            else if (ms() - since > (f("paired").exists() ? 40000 : 3300)) say(PAIRING, ""); // right after the start a player that knows its account says "not logged in" too
        }
        to.message(v);
    }
}
