package app.voisify;

import android.content.Context;
import android.media.AudioAttributes;
import android.media.AudioFormat;
import android.media.AudioTrack;
import android.media.audiofx.DynamicsProcessing;
import android.net.LocalServerSocket;
import android.net.LocalSocket;
import android.os.Build;
import java.io.BufferedInputStream;
import java.io.DataInputStream;
import java.io.IOException;
import java.io.OutputStream;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.ArrayDeque;

/** Takes the music from native/pulse.c inside Soloist's process and hands it to Android, untouched as 32 bit float in the song's own rate.
 *  The equalizer is Android's own, so it costs next to nothing. */
final class Sound implements Runnable {
    static final int[] BANDS = { 31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000 };
    static final String[] PRESETS = { "Flat", "Bass Boost", "Footsteps", "Rock", "Pop", "Hip-Hop", "Electronic", "Vocal", "Night" };
    static final int[][] CURVES = { new int[10], { 6, 6, 5, 3, 1, 0, 0, 0, 0, 0 }, { -6, -5, -3, -1, 1, 3, 6, 6, 3, 0 }, { 5, 4, 2, 0, -1, 0, 2, 3, 4, 4 }, { -1, 0, 2, 3, 3, 2, 1, 0, 1, 1 }, { 6, 5, 3, 1, -1, 0, 1, 1, 2, 2 }, { 5, 5, 3, 0, -2, 1, 1, 2, 4, 5 }, { -4, -3, -1, 1, 3, 4, 4, 3, 1, 0 }, { -5, -3, 0, 2, 3, 3, 2, 1, -1, -3 } };
    static String address(Context c) { return c.getPackageName() + ".sound." + android.os.Process.myPid(); }

    private final Context app; private volatile float duck = 1; private volatile int[] curve; private volatile Stream now;
    Sound(Context app) { this.app = app; Thread t = new Thread(this, "sound"); t.start(); }
    void duck(boolean on) { duck = on ? 0.2f : 1; Stream s = now; if (s != null) s.level(); }
    /** `null`: off, and the sound untouched. */
    void curve(int[] c) { curve = c; Stream s = now; if (s != null) s.shape(); }
    static boolean canShape() { return Build.VERSION.SDK_INT >= 28; }

    @Override public void run() {
        try (LocalServerSocket s = new LocalServerSocket(address(app))) {
            for (;;) { LocalSocket c = s.accept(); if (c.getPeerCredentials().getUid() != android.os.Process.myUid()) { c.close(); continue; } Stream t = new Stream(c); now = t; new Thread(t, "sound-in").start(); }
        } catch (IOException e) { android.util.Log.e("VOISIFY", "no sound", e); }
    }

    private final class Stream implements Runnable {
        final LocalSocket c; AudioTrack t; DynamicsProcessing eq; float volume = 1; int frame = 8, rate = 44100; boolean corked = true, over;
        final ArrayDeque<ByteBuffer> queue = new ArrayDeque<>(); long base, frames, wrote, silent, mark; int head; // base: bytes played before the last flush; then in frames: the track's own count, music and silence put in, music before the silence
        Stream(LocalSocket c) { this.c = c; }
        void level() { AudioTrack x = t; if (x != null) x.setVolume(volume * volume * volume * duck); } // PulseAudio's volume is cubic
        synchronized void shape() {
            if (t == null || !canShape()) return;
            int[] k = curve; if (k == null) { if (eq != null) { eq.release(); eq = null; } return; }
            try {
                if (eq == null) {
                    DynamicsProcessing.Config.Builder b = new DynamicsProcessing.Config.Builder(DynamicsProcessing.VARIANT_FAVOR_FREQUENCY_RESOLUTION, 2, true, BANDS.length, false, 0, false, 0, true);
                    eq = new DynamicsProcessing(0, t.getAudioSessionId(), b.build()); eq.setLimiterAllChannelsTo(new DynamicsProcessing.Limiter(true, true, 0, 1, 60, 10, -0.5f, 0)); // louder bands must not distort
                }
                for (int n = 0; n < BANDS.length; n++) eq.setPreEqBandAllChannelsTo(n, new DynamicsProcessing.EqBand(true, BANDS[n] * 1.414f, k[n]));
                eq.setEnabled(true);
            } catch (RuntimeException e) { android.util.Log.w("VOISIFY", "no equalizer", e); eq = null; }
        }
        @Override public void run() {
            Thread w = null;
            try (LocalSocket s = c) {
                DataInputStream in = new DataInputStream(new BufferedInputStream(s.getInputStream(), 65536));
                for (;;) {
                    int k = in.readUnsignedByte(), a = Integer.reverseBytes(in.readInt()), b = k == 'F' || k == 'X' ? Integer.reverseBytes(in.readInt()) : 0;
                    if (k == 'F') { open(a, b); w = new Thread(this::feed, "sound-out"); w.start(); OutputStream o = s.getOutputStream(); new Thread(() -> tell(o), "sound-clock").start(); }
                    else if (k == 'D') { if (a < 0 || a > 32 << 20) break; byte[] d = new byte[a]; in.readFully(d); synchronized (this) { queue.add(ByteBuffer.wrap(d).order(ByteOrder.LITTLE_ENDIAN)); notifyAll(); } }
                    else if (k == 'P') synchronized (this) { corked = a != 0; if (corked) t.pause(); else t.play(); notifyAll(); }
                    else if (k == 'X') synchronized (this) { queue.clear(); t.pause(); t.flush(); base = (a & 0xffffffffL) | (long) b << 32; frames = wrote = silent = mark = 0; head = t.getPlaybackHeadPosition(); if (!corked) t.play(); notifyAll(); }
                    else if (k == 'V') { volume = a / 65536f; level(); }
                }
            } catch (IOException | RuntimeException e) { if (!(e instanceof java.io.EOFException)) android.util.Log.w("VOISIFY", "sound ends", e); }
            synchronized (this) { over = true; queue.clear(); if (t != null) t.pause(); notifyAll(); }
            if (w != null) try { w.join(); } catch (InterruptedException e) { return; }
            synchronized (this) { if (eq != null) eq.release(); eq = null; if (t != null) t.release(); t = null; if (now == this) now = null; }
        }
        void open(int hz, int channels) {
            int m = channels == 1 ? AudioFormat.CHANNEL_OUT_MONO : AudioFormat.CHANNEL_OUT_STEREO; frame = 4 * channels; rate = hz;
            AudioTrack x = new AudioTrack.Builder().setAudioAttributes(new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build())
                .setAudioFormat(new AudioFormat.Builder().setEncoding(AudioFormat.ENCODING_PCM_FLOAT).setSampleRate(hz).setChannelMask(m).build())
                .setBufferSizeInBytes(Math.max(AudioTrack.getMinBufferSize(hz, m, AudioFormat.ENCODING_PCM_FLOAT), hz / 5 * frame)).setTransferMode(AudioTrack.MODE_STREAM).build(); // short: Android starts only once it is full
            synchronized (this) { t = x; } level(); shape();
        }
        /** Bytes that came out of the loudspeaker. */
        synchronized long played() {
            int h = t.getPlaybackHeadPosition(); frames += h - head & 0xffffffffL; head = h;
            return base + Math.max(Math.min(frames, mark), frames - silent) * frame;
        }
        /** Puts the music into the track. What little is left at the end of a song is pushed out with silence. */
        void feed() {
            android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_AUDIO); long last = -1; int still = 0;
            for (;;) {
                ByteBuffer b; int k;
                synchronized (this) {
                    if (over) return;
                    b = queue.peek();
                    if (b == null || corked) {
                        boolean rest = !corked && played() < base + wrote * frame; // still something in the track
                        if (rest) { long p = played(); still = p == last ? still + 1 : 0; last = p; }
                        if (rest && still > 5) { mark = wrote; ByteBuffer z = ByteBuffer.allocateDirect(rate / 5 * frame); int n = t.write(z, z.remaining(), AudioTrack.WRITE_NON_BLOCKING); if (n > 0) silent += n / frame; still = 0; }
                        try { wait(rest ? 60 : 0); } catch (InterruptedException e) { return; }
                        continue;
                    }
                    still = 0; k = t.write(b, b.remaining(), AudioTrack.WRITE_NON_BLOCKING); if (k > 0) wrote += k / frame;
                    if (!b.hasRemaining()) queue.poll();
                    if (k < 0) { over = true; android.util.Log.w("VOISIFY", "track says " + k); try { c.close(); } catch (IOException e) { /* the player opens a new one */ } return; }
                    if (k == 0) try { wait(60); } catch (InterruptedException e) { return; }
                }
            }
        }
        /** Tells Soloist how far the music is; its clock and its supply follow from that. */
        void tell(OutputStream o) {
            long last = -1;
            try {
                for (;;) {
                    long p; synchronized (this) { if (over) return; if (corked && last >= 0) wait(1000); else wait(40); if (over) return; p = played(); }
                    if (p != last) { last = p; o.write(ByteBuffer.allocate(8).order(ByteOrder.LITTLE_ENDIAN).putLong(p).array()); }
                }
            } catch (IOException | InterruptedException e) { /* over */ }
        }
    }
}
