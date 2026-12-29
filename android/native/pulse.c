// What Soloist expects from Linux and Android does not have, built as "libpulse.so.0":
//  - the PulseAudio calls it plays through; the sound goes over a local socket to the app, which hands it to Android's AudioTrack
//  - files under /etc that hold certificates
//  - an answer to system calls that Android forbids: "not available" instead of the end of the program
// To the app: 'F' rate channels | 'D' length bytes | 'P' 0/1 (corked) | 'X' (flush) | 'V' volume (65536 = 100 %), each number 32 bit.
// From the app: 64 bit, bytes played since the last flush.
#define _GNU_SOURCE
#include <pulse/pulseaudio.h>
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <signal.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/syscall.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <sys/un.h>
#include <ucontext.h>
#include <unistd.h>

struct pa_threaded_mainloop { pthread_mutex_t m; pthread_cond_t c; pa_mainloop_api api; pthread_t t; int run; };
struct pa_context { pa_threaded_mainloop *l; pa_context_state_t state, told; pa_context_notify_cb_t cb; void *u; int ref; pa_volume_t vol;
  pa_context_subscribe_cb_t scb; void *su; int vchanged; struct pa_stream *s; };
struct pa_stream { pa_context *c; pa_stream_state_t state, told; pa_stream_notify_cb_t cb, started, under; void *u, *su, *uu; pa_sample_spec ss;
  int fd, ref, corked, begun, empty; int64_t wrote, played; uint32_t target; pa_timing_info ti; pthread_t rd; };
struct pa_operation { int x; };
struct pa_proplist { int x; };
static pa_operation OP;
static pa_threaded_mainloop *L;                                  // Soloist has one

static int all(int fd, const void *p, size_t n) { while (n) { ssize_t k = send(fd, p, n, MSG_NOSIGNAL); if (k <= 0) { if (k < 0 && errno == EINTR) continue; return -1; } p = (char *)p + k; n -= k; } return 0; }
static void say(pa_stream *s, char k, int n, uint32_t a, uint32_t b) { char m[9] = { k }; memcpy(m + 1, &a, 4); memcpy(m + 5, &b, 4); if (s && s->fd >= 0) all(s->fd, m, 1 + 4 * n); }

// One thread stands in for PulseAudio's: it tells about new states with the lock held, as the real one does.
static void *loop(void *p) {
  pa_threaded_mainloop *l = p;
  pthread_mutex_lock(&l->m);
  while (l->run) {
    pa_context *c = (pa_context *)l->api.userdata; pa_stream *s = c ? c->s : 0;
    if (c && c->state == PA_CONTEXT_CONNECTING) c->state = PA_CONTEXT_READY;
    if (c && c->told != c->state) { c->told = c->state; if (c->cb) c->cb(c, c->u); continue; }
    if (c && c->vchanged) { c->vchanged = 0; if (c->scb) c->scb(c, PA_SUBSCRIPTION_EVENT_SINK_INPUT | PA_SUBSCRIPTION_EVENT_CHANGE, 1, c->su); continue; }
    if (s) {
      if (s->told != s->state) { s->told = s->state; if (s->cb) s->cb(s, s->u); continue; }
      if (!s->begun && !s->empty && s->played > 0) { s->begun = 1; if (s->started) s->started(s, s->su); continue; }
      if (s->begun && !s->empty && !s->corked && s->played >= s->wrote) { s->empty = 1; s->begun = 0; if (s->under) s->under(s, s->uu); continue; }
    }
    struct timespec t; clock_gettime(CLOCK_REALTIME, &t); t.tv_sec += 1;
    pthread_cond_timedwait(&l->c, &l->m, &t);
  }
  pthread_mutex_unlock(&l->m); return 0;
}
static void *heard(void *p) {
  pa_stream *s = p; int64_t n; int fd = s->fd; pa_threaded_mainloop *l = s->c->l;
  while (recv(fd, &n, 8, MSG_WAITALL) == 8) { pthread_mutex_lock(&l->m); s->played = n > s->wrote ? s->wrote : n; pthread_cond_broadcast(&l->c); pthread_mutex_unlock(&l->m); }
  pthread_mutex_lock(&l->m); if (s->state == PA_STREAM_READY) s->state = PA_STREAM_FAILED; pthread_cond_broadcast(&l->c); pthread_mutex_unlock(&l->m);
  return 0;
}

pa_threaded_mainloop *pa_threaded_mainloop_new(void) {
  pa_threaded_mainloop *l = calloc(1, sizeof *l); pthread_mutexattr_t a;
  pthread_mutexattr_init(&a); pthread_mutexattr_settype(&a, PTHREAD_MUTEX_RECURSIVE); pthread_mutex_init(&l->m, &a); pthread_cond_init(&l->c, 0); return L = l;
}
int pa_threaded_mainloop_start(pa_threaded_mainloop *l) { l->run = 1; return pthread_create(&l->t, 0, loop, l) ? -1 : 0; }
void pa_threaded_mainloop_stop(pa_threaded_mainloop *l) { if (!l->run) return; pthread_mutex_lock(&l->m); l->run = 0; pthread_cond_broadcast(&l->c); pthread_mutex_unlock(&l->m); pthread_join(l->t, 0); }
void pa_threaded_mainloop_free(pa_threaded_mainloop *l) { pa_threaded_mainloop_stop(l); if (L == l) L = 0; free(l); }
void pa_threaded_mainloop_lock(pa_threaded_mainloop *l) { pthread_mutex_lock(&l->m); }
void pa_threaded_mainloop_unlock(pa_threaded_mainloop *l) { pthread_mutex_unlock(&l->m); }
void pa_threaded_mainloop_wait(pa_threaded_mainloop *l) { pthread_cond_wait(&l->c, &l->m); }
void pa_threaded_mainloop_signal(pa_threaded_mainloop *l, int w) { (void)w; pthread_cond_broadcast(&l->c); }
pa_mainloop_api *pa_threaded_mainloop_get_api(pa_threaded_mainloop *l) { return &l->api; }

pa_context *pa_context_new(pa_mainloop_api *a, const char *n) { (void)n; (void)a; pa_context *c = calloc(1, sizeof *c); c->l = L; c->ref = 1; c->vol = PA_VOLUME_NORM; return c; }
int pa_context_connect(pa_context *c, const char *s, pa_context_flags_t f, const pa_spawn_api *a) { (void)s; (void)f; (void)a; c->l->api.userdata = c; c->state = PA_CONTEXT_CONNECTING; pthread_cond_broadcast(&c->l->c); return 0; }
void pa_context_disconnect(pa_context *c) { c->state = PA_CONTEXT_TERMINATED; if (c->l->api.userdata == c) c->l->api.userdata = 0; }
void pa_context_unref(pa_context *c) { if (!--c->ref) { if (c->l->api.userdata == c) c->l->api.userdata = 0; free(c); } }
int pa_context_errno(const pa_context *c) { (void)c; return 0; }
pa_context_state_t pa_context_get_state(const pa_context *c) { return c->state; }
void pa_context_set_state_callback(pa_context *c, pa_context_notify_cb_t cb, void *u) { c->cb = cb; c->u = u; }
void pa_context_set_subscribe_callback(pa_context *c, pa_context_subscribe_cb_t cb, void *u) { c->scb = cb; c->su = u; }
pa_operation *pa_context_subscribe(pa_context *c, pa_subscription_mask_t m, pa_context_success_cb_t cb, void *u) { (void)m; if (cb) cb(c, 1, u); return &OP; }
pa_operation *pa_context_get_sink_input_info(pa_context *c, uint32_t i, pa_sink_input_info_cb_t cb, void *u) {
  pa_sink_input_info v; memset(&v, 0, sizeof v); v.index = i; v.name = "VOISIFY"; v.has_volume = v.volume_writable = 1; v.sample_spec.channels = 2;
  pa_cvolume_set(&v.volume, 2, c->vol); if (cb) { cb(c, &v, 0, u); cb(c, 0, 1, u); } return &OP;
}
pa_operation *pa_context_set_sink_input_volume(pa_context *c, uint32_t i, const pa_cvolume *v, pa_context_success_cb_t cb, void *u) {
  (void)i; c->vol = pa_cvolume_avg(v); say(c->s, 'V', 1, c->vol, 0); c->vchanged = 1; if (cb) cb(c, 1, u); pthread_cond_broadcast(&c->l->c); return &OP;
}

pa_stream *pa_stream_new(pa_context *c, const char *n, const pa_sample_spec *ss, const pa_channel_map *m) { (void)n; (void)m; pa_stream *s = calloc(1, sizeof *s); s->c = c; s->ref = 1; s->ss = *ss; s->fd = -1; return s; }
pa_stream *pa_stream_new_with_proplist(pa_context *c, const char *n, const pa_sample_spec *ss, const pa_channel_map *m, pa_proplist *p) { (void)p; return pa_stream_new(c, n, ss, m); }
static uint32_t rate(pa_stream *s) { return s->ss.rate * s->ss.channels * 4; }
int pa_stream_connect_playback(pa_stream *s, const char *d, const pa_buffer_attr *a, pa_stream_flags_t f, const pa_cvolume *v, pa_stream *y) {
  (void)d; (void)y;
  struct sockaddr_un to = { .sun_family = AF_UNIX }; const char *name = getenv("VOISIFY_AUDIO");
  if (!name || s->ss.format != PA_SAMPLE_FLOAT32LE) { fprintf(stderr, "voisify-audio: cannot play format %d\n", s->ss.format); return -1; }
  size_t n = strlen(name); if (n > sizeof to.sun_path - 2) return -1; memcpy(to.sun_path + 1, name, n);     // abstract: a name, not a file
  s->fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
  if (s->fd < 0 || connect(s->fd, (void *)&to, offsetof(struct sockaddr_un, sun_path) + 1 + n)) { perror("voisify-audio"); if (s->fd >= 0) close(s->fd); s->fd = -1; return -1; }
  s->target = a && a->tlength != (uint32_t)-1 && a->tlength ? a->tlength : rate(s) / 2;
  s->corked = !!(f & PA_STREAM_START_CORKED); s->empty = 1;
  if (v) s->c->vol = pa_cvolume_avg(v);
  say(s, 'F', 2, s->ss.rate, s->ss.channels); say(s, 'V', 1, s->c->vol, 0); say(s, 'P', 1, s->corked, 0);
  s->state = PA_STREAM_READY; s->c->s = s; pthread_create(&s->rd, 0, heard, s); pthread_cond_broadcast(&s->c->l->c); return 0;
}
int pa_stream_disconnect(pa_stream *s) {
  if (s->fd >= 0) { shutdown(s->fd, SHUT_RDWR); int d = 0; s->state = PA_STREAM_TERMINATED; while (!pthread_mutex_unlock(&s->c->l->m)) d++; pthread_join(s->rd, 0); while (d--) pthread_mutex_lock(&s->c->l->m); close(s->fd); s->fd = -1; }
  s->state = PA_STREAM_TERMINATED; if (s->c->s == s) s->c->s = 0; return 0;
}
void pa_stream_unref(pa_stream *s) { if (!--s->ref) { pa_stream_disconnect(s); free(s); } }
pa_stream_state_t pa_stream_get_state(const pa_stream *s) { return s->state; }
uint32_t pa_stream_get_index(const pa_stream *s) { (void)s; return 1; }
int pa_stream_is_corked(const pa_stream *s) { return s->corked; }
void pa_stream_set_state_callback(pa_stream *s, pa_stream_notify_cb_t cb, void *u) { s->cb = cb; s->u = u; }
void pa_stream_set_started_callback(pa_stream *s, pa_stream_notify_cb_t cb, void *u) { s->started = cb; s->su = u; }
void pa_stream_set_underflow_callback(pa_stream *s, pa_stream_notify_cb_t cb, void *u) { s->under = cb; s->uu = u; }
size_t pa_stream_writable_size(const pa_stream *s) { int64_t w = (int64_t)s->target - (s->wrote - s->played); size_t f = 4 * s->ss.channels; return w > 0 ? w / f * f : 0; }
int pa_stream_write(pa_stream *s, const void *d, size_t n, pa_free_cb_t fr, int64_t o, pa_seek_mode_t m) {
  (void)o; (void)m; uint32_t k = n; char h[5] = { 'D' }; memcpy(h + 1, &k, 4);
  int r = s->fd < 0 || all(s->fd, h, 5) || all(s->fd, d, n); if (!r) { s->wrote += n; s->empty = 0; } if (fr) fr((void *)d); return r ? -PA_ERR_BADSTATE : 0;
}
pa_operation *pa_stream_cork(pa_stream *s, int b, pa_stream_success_cb_t cb, void *u) { s->corked = b; say(s, 'P', 1, b, 0); if (cb) cb(s, 1, u); return &OP; }
pa_operation *pa_stream_flush(pa_stream *s, pa_stream_success_cb_t cb, void *u) { s->wrote = s->played; s->empty = 1; s->begun = 0; say(s, 'X', 2, (uint32_t)s->wrote, (uint32_t)(s->wrote >> 32)); if (cb) cb(s, 1, u); return &OP; }
pa_operation *pa_stream_update_timing_info(pa_stream *s, pa_stream_success_cb_t cb, void *u) { if (cb) cb(s, 1, u); return &OP; }
const pa_timing_info *pa_stream_get_timing_info(pa_stream *s) {
  pa_timing_info *t = &s->ti; pa_gettimeofday(&t->timestamp); t->synchronized_clocks = 1; t->playing = !s->corked && s->wrote > s->played; t->write_index = s->wrote; t->read_index = s->played; t->configured_sink_usec = 0; return t;
}

pa_operation_state_t pa_operation_get_state(const pa_operation *o) { (void)o; return PA_OPERATION_DONE; }
void pa_operation_unref(pa_operation *o) { (void)o; }
pa_proplist *pa_proplist_new(void) { return calloc(1, sizeof(pa_proplist)); }
void pa_proplist_free(pa_proplist *p) { free(p); }
int pa_proplist_sets(pa_proplist *p, const char *k, const char *v) { (void)p; (void)k; (void)v; return 0; }
pa_cvolume *pa_cvolume_set(pa_cvolume *a, unsigned n, pa_volume_t v) { a->channels = n; for (unsigned i = 0; i < n; i++) a->values[i] = v; return a; }
pa_volume_t pa_cvolume_avg(const pa_cvolume *a) { uint64_t n = 0; for (int i = 0; i < a->channels; i++) n += a->values[i]; return a->channels ? n / a->channels : 0; }
struct timeval *pa_gettimeofday(struct timeval *t) { gettimeofday(t, 0); return t; }
pa_usec_t pa_timeval_diff(const struct timeval *a, const struct timeval *b) { int64_t d = (a->tv_sec - b->tv_sec) * 1000000LL + a->tv_usec - b->tv_usec; return d < 0 ? -d : d; }
size_t pa_usec_to_bytes(pa_usec_t t, const pa_sample_spec *s) { return t * s->rate / 1000000 * s->channels * 4; }
const char *pa_strerror(int e) { (void)e; return "Android audio"; }

// ---- files and forbidden calls (also loaded first, as a preload) ----
static const char *other(const char *p) { const char *c = getenv("SSL_CERT_FILE"); return p && c && !strcmp(p, "/etc/ssl/certs/ca-certificates.crt") ? c : p; }
#define REAL(n) static __typeof__(&n) real; if (!real) real = dlsym(RTLD_NEXT, #n)
FILE *fopen(const char *p, const char *m) { REAL(fopen); return real(other(p), m); }
FILE *fopen64(const char *p, const char *m) { REAL(fopen64); return real(other(p), m); }
int access(const char *p, int m) { REAL(access); return real(other(p), m); }
#define OPEN(n) int n(const char *p, int f, ...) { mode_t m = 0; if (f & (O_CREAT | O_TMPFILE)) { va_list a; va_start(a, f); m = va_arg(a, int); va_end(a); } REAL(n); return real(other(p), f, m); }
OPEN(open) OPEN(open64)

// Android stops an app's program at every call that is not on its list. This answers instead: the call does not exist, which every
// program has to cope with; and accept, which Soloist waits for VOISIFY with, is passed on as accept4, which is on the list.
static void forbidden(int n, siginfo_t *i, void *u) {
  (void)n; long r = -ENOSYS; int e = errno; mcontext_t *m = &((ucontext_t *)u)->uc_mcontext;
#ifdef __aarch64__
  long a = m->regs[0], b = m->regs[1], c = m->regs[2];
#else
  long a = m->gregs[REG_RDI], b = m->gregs[REG_RSI], c = m->gregs[REG_RDX];
#endif
  if (i->si_syscall == SYS_accept && (r = syscall(SYS_accept4, a, b, c, 0)) < 0) r = -errno;
  errno = e;
#ifdef __aarch64__
  m->regs[0] = r;
#else
  m->gregs[REG_RAX] = r;
#endif
}
__attribute__((constructor)) static void begin(void) { struct sigaction a = { .sa_sigaction = forbidden, .sa_flags = SA_SIGINFO | SA_NODEFER | SA_ONSTACK }; sigaction(SIGSYS, &a, 0); }
