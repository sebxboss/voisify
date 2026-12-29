// Plays two seconds of a tone through pulse.c the way a player does. The other end is test.py.
#include <pulse/pulseaudio.h>
#include <assert.h>
#include <math.h>
#include <stdio.h>
#include <unistd.h>
#include <errno.h>
#include <sys/syscall.h>
static pa_threaded_mainloop *l; static int started, under;
static void cs(pa_context *c, void *u) { (void)c; (void)u; pa_threaded_mainloop_signal(l, 0); }
static void ss(pa_stream *s, void *u) { (void)s; if (u) ++*(int *)u; pa_threaded_mainloop_signal(l, 0); }
int main(void) {
  l = pa_threaded_mainloop_new(); pa_context *c = pa_context_new(pa_threaded_mainloop_get_api(l), "t"); pa_context_set_state_callback(c, cs, 0);
  pa_threaded_mainloop_start(l); pa_threaded_mainloop_lock(l); pa_context_connect(c, 0, 0, 0);
  while (pa_context_get_state(c) != PA_CONTEXT_READY) pa_threaded_mainloop_wait(l);
  pa_sample_spec f = { PA_SAMPLE_FLOAT32LE, 44100, 2 }; pa_stream *s = pa_stream_new(c, "t", &f, 0);
  pa_stream_set_state_callback(s, ss, 0); pa_stream_set_started_callback(s, ss, &started); pa_stream_set_underflow_callback(s, ss, &under);
  assert(!pa_stream_connect_playback(s, 0, 0, 0, 0, 0)); while (pa_stream_get_state(s) != PA_STREAM_READY) pa_threaded_mainloop_wait(l);
  int n = 0;
  while (n < 88200) {
    size_t w = pa_stream_writable_size(s) / 8; static float b[2 * 88200]; if (w > (size_t)(88200 - n)) w = 88200 - n;
    for (size_t i = 0; i < w; i++) b[2 * i] = b[2 * i + 1] = .5f * sinf((n + i) * .0627f);
    if (w) assert(!pa_stream_write(s, b, w * 8, 0, 0, PA_SEEK_RELATIVE)); n += w;
    pa_threaded_mainloop_unlock(l); usleep(20000); pa_threaded_mainloop_lock(l);
  }
  while (!under) pa_threaded_mainloop_wait(l);
  const pa_timing_info *t = pa_stream_get_timing_info(s); assert(t->read_index == 88200 * 8 && t->write_index == t->read_index); assert(started == 1);
  pa_stream_flush(s, 0, 0); pa_stream_disconnect(s); pa_stream_unref(s); pa_threaded_mainloop_unlock(l); pa_threaded_mainloop_stop(l);
  puts("sound ok"); return 0;
}
