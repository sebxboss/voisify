package app.voisify;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.graphics.Bitmap;
import android.graphics.drawable.Icon;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.net.wifi.WifiManager;
import android.os.IBinder;
import android.os.PowerManager;

/** Keeps the music alive with the screen off, and shows it on the lock screen, in the notifications, on headphones and watches. */
public final class PlayService extends Service {
    private static PlayService on; private static boolean coming;
    /** Called whenever something about the music changed. */
    static void update(Core c) {
        boolean need = c.signing || c.playing() || c.status == Engine.PAIRING && c.screen != null;
        if (on != null) on.show(need); else if (need && !coming) { coming = true; c.app.startForegroundService(new Intent(c.app, PlayService.class)); }
    }
    private Core core; private MediaSession session; private PowerManager.WakeLock awake; private WifiManager.WifiLock wifi; private WifiManager.MulticastLock cast; private AudioManager audio; private AudioFocusRequest focus; private boolean focused, back, front; private String shown = "";
    private boolean resting, seen; private final Runnable rest = () -> { resting = false; if (!core.playing() && !core.signing && core.screen == null) { core.engine.rest(); stopForeground(true); stopSelf(); } };
    private final BroadcastReceiver unplugged = new BroadcastReceiver() { @Override public void onReceive(Context c, Intent i) { core.pause(); } };

    @Override public IBinder onBind(Intent i) { return null; }
    @Override public void onCreate() {
        on = this; coming = false; core = Core.get(this); audio = (AudioManager) getSystemService(AUDIO_SERVICE);
        awake = ((PowerManager) getSystemService(POWER_SERVICE)).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "voisify:music"); awake.setReferenceCounted(false);
        WifiManager w = (WifiManager) getApplicationContext().getSystemService(WIFI_SERVICE); wifi = w.createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "voisify:music"); wifi.setReferenceCounted(false); cast = w.createMulticastLock("voisify:pairing"); cast.setReferenceCounted(false);
        NotificationChannel ch = new NotificationChannel("music", "Music", NotificationManager.IMPORTANCE_LOW); ch.setShowBadge(false); ch.setLockscreenVisibility(Notification.VISIBILITY_PUBLIC); ((NotificationManager) getSystemService(NOTIFICATION_SERVICE)).createNotificationChannel(ch);
        focus = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN).setAudioAttributes(new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build()).setOnAudioFocusChangeListener(this::focus, core.main).build();
        session = new MediaSession(this, "VOISIFY");
        session.setCallback(new MediaSession.Callback() {
            @Override public void onPlay() { core.resume(); } @Override public void onPause() { core.pause(); } @Override public void onStop() { core.pause(); }
            @Override public void onSkipToNext() { core.skip(true); } @Override public void onSkipToPrevious() { core.skip(false); } @Override public void onSeekTo(long ms) { core.seek((int) ms); }
        });
        session.setSessionActivity(open()); registerReceiver(unplugged, new IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY));
        startForeground(1, note()); front = true; show(true);
    }
    private PendingIntent open() { return PendingIntent.getActivity(this, 0, new Intent(this, Main.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE); }
    @Override public int onStartCommand(Intent i, int f, int id) {
        String a = i == null || i.getAction() == null ? "" : i.getAction();
        if (a.equals("toggle")) core.toggle(); else if (a.equals("next")) core.skip(true); else if (a.equals("prev")) core.skip(false); else if (a.equals("close")) { core.pause(); core.main.post(rest); }
        return START_NOT_STICKY;
    }
    @Override public void onTaskRemoved(Intent i) { if (!core.playing()) core.main.post(rest); }
    @Override public void onDestroy() { on = null; core.main.removeCallbacks(rest); unregisterReceiver(unplugged); session.release(); awake.release(); wifi.release(); if (cast.isHeld()) cast.release(); audio.abandonAudioFocusRequest(focus); }

    private void focus(int change) {
        if (change == AudioManager.AUDIOFOCUS_GAIN) { core.sound.duck(false); if (back) { back = false; core.resume(); } }
        else if (change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK) core.sound.duck(true);
        else { back = change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT && core.playing(); boolean b = back; if (change == AudioManager.AUDIOFOCUS_LOSS) focused = false; core.pause(); back = b; }
    }
    private void show(boolean need) {
        Player p = core.player; boolean play = core.playing(); Item i = p.item;
        if (play) { back = false; if (!focused) focused = audio.requestAudioFocus(focus) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED; awake.acquire(); wifi.acquire(); } else { if (awake.isHeld()) awake.release(); if (wifi.isHeld()) wifi.release(); if (focused && !back) { audio.abandonAudioFocusRequest(focus); focused = false; } }
        if (core.status == Engine.PAIRING) { if (!cast.isHeld()) cast.acquire(); } else if (cast.isHeld()) cast.release();
        session.setPlaybackState(new PlaybackState.Builder().setActions(PlaybackState.ACTION_PLAY_PAUSE | PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE | PlaybackState.ACTION_SKIP_TO_NEXT | PlaybackState.ACTION_SKIP_TO_PREVIOUS | PlaybackState.ACTION_SEEK_TO | PlaybackState.ACTION_STOP)
            .setState(p.waiting ? PlaybackState.STATE_BUFFERING : play ? PlaybackState.STATE_PLAYING : PlaybackState.STATE_PAUSED, p.now(), (float) p.speed()).build());
        session.setActive(i != null);
        String now = (i == null ? "" : i.uri + i.name) + play + core.signing + core.status;
        if (!now.equals(shown)) { shown = now; meta(null); if (i != null) Pics.get(this).load(i.pic(512), 512, (b, ready) -> { if (b != null && core.player.item != null && i.uri.equals(core.player.item.uri)) meta(b); }); }
        // paused, it stays in the foreground too: Android ends other services after a minute, and the headphones' button would do nothing. After five quiet minutes nothing of VOISIFY runs
        boolean s = core.screen != null; if (need || s != seen) { core.main.removeCallbacks(rest); resting = false; } seen = s;
        if (!front) { startForeground(1, note()); front = true; } if (!need && !resting) { resting = true; core.main.postDelayed(rest, 300000); } // counted from the pause or from leaving the app, whatever the player reports meanwhile
    }
    private Bitmap cover;
    private void meta(Bitmap b) {
        cover = b; Item i = core.player.item;
        if (i != null) session.setMetadata(new MediaMetadata.Builder().putString(MediaMetadata.METADATA_KEY_TITLE, i.name).putString(MediaMetadata.METADATA_KEY_ARTIST, i.by()).putString(MediaMetadata.METADATA_KEY_ALBUM, i.album).putLong(MediaMetadata.METADATA_KEY_DURATION, i.ms).putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, b).build());
        note(note());
    }
    private void note(Notification n) { ((NotificationManager) getSystemService(NOTIFICATION_SERVICE)).notify(1, n); }
    private Notification.Action act(int icon, String name, String what) { return new Notification.Action.Builder(Icon.createWithResource(this, icon), name, PendingIntent.getService(this, what.hashCode(), new Intent(this, PlayService.class).setAction(what), PendingIntent.FLAG_IMMUTABLE)).build(); }
    private Notification note() {
        Item i = core.player.item; Notification.Builder b = new Notification.Builder(this, "music").setSmallIcon(R.drawable.ic_note).setContentIntent(open()).setVisibility(Notification.VISIBILITY_PUBLIC).setShowWhen(false).setColor(0xFF8B5CF6).setOngoing(core.playing());
        if (core.signing) return b.setContentTitle("Waiting for Spotify").setContentText("Press Agree in your browser, then come back.").build();
        if (core.status == Engine.PAIRING && !core.playing()) return b.setContentTitle("Waiting for you in Spotify").setContentText("Tap the devices icon there and choose VOISIFY Phone.").build();
        if (i == null) return b.setContentTitle("VOISIFY").build();
        return b.setContentTitle(i.name).setContentText(i.by()).setLargeIcon(cover).addAction(act(R.drawable.ic_skip_back, "Previous", "prev")).addAction(core.playing() ? act(R.drawable.ic_pause, "Pause", "toggle") : act(R.drawable.ic_play, "Play", "toggle")).addAction(act(R.drawable.ic_skip_forward, "Next", "next"))
            .setDeleteIntent(PendingIntent.getService(this, 9, new Intent(this, PlayService.class).setAction("close"), PendingIntent.FLAG_IMMUTABLE)).setStyle(new Notification.MediaStyle().setMediaSession(session.getSessionToken()).setShowActionsInCompactView(0, 1, 2)).build();
    }
}
