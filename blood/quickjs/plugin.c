// Runs one source plugin. The whole process belongs to that plugin: it gives up every system call but reading and
// writing its pipes and managing memory, so a bug in the engine reaches nothing else.
//
// Both ways, a message is one letter, a 4-byte length and that many bytes.
// In:  E code      run it, answer V with its text
//      A code      run it, wait for its promise, answer V with its text
//      R json      the answer to C
//      X text      C failed
//      D id text   request `id` finished
//      N id text   request `id` failed
// Out: C name\0args   ask the server something and wait
//      H id args      start a web request
//      W              waiting for a request to finish
//      V text, F text it finished, or failed
#include <errno.h>
#include <linux/audit.h>
#include <linux/filter.h>
#include <linux/seccomp.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/resource.h>
#include <sys/syscall.h>
#include <time.h>
#include <unistd.h>
#include "quickjs.h"

#ifndef __x86_64__
#error "the system call filter is written for x86-64"
#endif

// prelude.js, what every plugin runs on top of.
__asm__(".section .rodata\n.globl nako_prelude\nnako_prelude:\n.incbin \"prelude.js\"\n.byte 0\nnako_prelude_end:\n.globl nako_prelude_end\n.previous\n");
extern const char nako_prelude[], nako_prelude_end[];

static JSRuntime *rt;
static JSContext *ctx;
static JSValue (*waiting)[2];
static uint32_t started, finished;

static void put(const void *data, size_t n) {
  const char *p = data;
  while (n > 0) {
    ssize_t k = write(1, p, n);
    if (k < 0 && errno == EINTR) continue;
    if (k <= 0) _exit(4);
    p += k;
    n -= k;
  }
}

static void get(void *data, size_t n) {
  char *p = data;
  while (n > 0) {
    ssize_t k = read(0, p, n);
    if (k < 0 && errno == EINTR) continue;
    if (k <= 0) _exit(0);
    p += k;
    n -= k;
  }
}

static void say(char kind, const void *a, uint32_t an, const void *b, uint32_t bn) {
  uint32_t n = an + bn;
  put(&kind, 1);
  put(&n, 4);
  put(a, an);
  put(b, bn);
}

static char hear(char **text, uint32_t *n) {
  char kind;
  get(&kind, 1);
  get(n, 4);
  *text = malloc((size_t)*n + 1);
  if (!*text) _exit(5);
  get(*text, *n);
  (*text)[*n] = 0;
  return kind;
}

static JSValue error_of(const char *text, size_t n) {
  JSValue e = JS_NewError(ctx);
  JS_SetPropertyStr(ctx, e, "message", JS_NewStringLen(ctx, text, n));
  return e;
}

static JSValue send_message(JSContext *c, JSValueConst self, int argc, JSValueConst *argv) {
  size_t nn, an;
  const char *name = JS_ToCStringLen(c, &nn, argc > 0 ? argv[0] : JS_UNDEFINED);
  if (!name) return JS_EXCEPTION;
  const char *args = JS_ToCStringLen(c, &an, argc > 1 ? argv[1] : JS_UNDEFINED);
  if (!args) { JS_FreeCString(c, name); return JS_EXCEPTION; }
  JSValue out = JS_EXCEPTION;
  if (strcmp(name, "http") == 0) {
    void *more = realloc(waiting, (started + 1) * sizeof *waiting);
    if (!more) _exit(5);
    waiting = more;
    out = JS_NewPromiseCapability(c, waiting[started]);
    if (!JS_IsException(out)) {
      say('H', &started, 4, args, an);
      started++;
    }
  } else {
    char *text;
    uint32_t n;
    say('C', name, nn + 1, args, an);
    char kind = hear(&text, &n);
    out = kind == 'R' ? JS_ParseJSON(c, text, n, "answer") : JS_Throw(c, error_of(text, n));
    free(text);
  }
  JS_FreeCString(c, name);
  JS_FreeCString(c, args);
  return out;
}

static void fail_with(JSValue e) {
  JSValue m = JS_IsObject(e) ? JS_GetPropertyStr(ctx, e, "message") : JS_DupValue(ctx, e);
  size_t n = 0;
  const char *text = JS_ToCStringLen(ctx, &n, m);
  say('F', text ? text : "it broke", text ? n : 8, NULL, 0);
  if (text) JS_FreeCString(ctx, text);
  JS_FreeValue(ctx, m);
  JS_FreeValue(ctx, e);
}

static void answer_with(JSValue v) {
  size_t n = 0;
  const char *text = JS_ToCStringLen(ctx, &n, v);
  if (text) say('V', text, n, NULL, 0);
  else fail_with(JS_GetException(ctx));
  if (text) JS_FreeCString(ctx, text);
  JS_FreeValue(ctx, v);
}

static void run_jobs(void) {
  JSContext *c;
  int left;
  while ((left = JS_ExecutePendingJob(rt, &c)) != 0)
    if (left < 0) JS_FreeValue(ctx, JS_GetException(ctx));
}

static void settle(JSValue promise) {
  for (;;) {
    run_jobs();
    JSPromiseStateEnum state = JS_PromiseState(ctx, promise);
    if (state != JS_PROMISE_PENDING) {
      JSValue v = JS_PromiseResult(ctx, promise);
      if (state == JS_PROMISE_FULFILLED) answer_with(v);
      else fail_with(v);
      break;
    }
    if (finished == started) {
      say('F', "it never finished", 17, NULL, 0);
      break;
    }
    say('W', NULL, 0, NULL, 0);
    char *text;
    uint32_t n, id;
    char kind = hear(&text, &n);
    if (n < 4) _exit(6);
    memcpy(&id, text, 4);
    if (id >= started) _exit(6);
    JSValue v = kind == 'D' ? JS_NewStringLen(ctx, text + 4, n - 4) : error_of(text + 4, n - 4);
    JS_FreeValue(ctx, JS_Call(ctx, waiting[id][kind == 'D' ? 0 : 1], JS_UNDEFINED, 1, &v));
    JS_FreeValue(ctx, v);
    free(text);
    finished++;
  }
  JS_FreeValue(ctx, promise);
}

// Everything not named here fails with EPERM. No opening files, no sockets, no signals, no new processes.
static int lock_down(void) {
#define ALLOW(name) BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, __NR_##name, 0, 1), BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ALLOW)
  struct sock_filter rules[] = {
    BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(struct seccomp_data, arch)),
    BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, AUDIT_ARCH_X86_64, 1, 0),
    BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_KILL_PROCESS),
    BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(struct seccomp_data, nr)),
    ALLOW(read), ALLOW(write), ALLOW(mmap), ALLOW(munmap), ALLOW(mremap), ALLOW(brk), ALLOW(madvise),
    ALLOW(futex), ALLOW(getrandom), ALLOW(clock_gettime), ALLOW(gettimeofday), ALLOW(exit), ALLOW(exit_group),
    BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ERRNO | EPERM),
  };
  struct sock_fprog all = {.len = sizeof rules / sizeof *rules, .filter = rules};
  if (prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0) return -1;
  return syscall(__NR_seccomp, SECCOMP_SET_MODE_FILTER, SECCOMP_FILTER_FLAG_TSYNC, &all) == 0 ? 0 : -1;
}

int nako_quickjs_run(uint64_t memory, uint32_t seconds) {
  struct rlimit none = {0, 0};
  // Read now: the time zone file is out of reach later.
  time_t now = time(NULL);
  struct tm local;
  localtime_r(&now, &local);
  setrlimit(RLIMIT_CORE, &none);
  // The server stops a slow plugin itself. This is for one that no longer listens.
  alarm(seconds);
  if (close_range(3, ~0U, 0) != 0 || lock_down() != 0) return 3;
  rt = JS_NewRuntime();
  if (!rt) return 5;
  JS_SetMemoryLimit(rt, memory);
  ctx = JS_NewContext(rt);
  if (!ctx) return 5;
  JSValue all = JS_GetGlobalObject(ctx);
  JS_SetPropertyStr(ctx, all, "sendMessage", JS_NewCFunction(ctx, send_message, "sendMessage", 2));
  JS_FreeValue(ctx, all);
  JSValue ready = JS_Eval(ctx, nako_prelude, nako_prelude_end - nako_prelude - 1, "prelude.js", JS_EVAL_TYPE_GLOBAL);
  if (JS_IsException(ready)) return 7;
  JS_FreeValue(ctx, ready);
  for (;;) {
    char *text;
    uint32_t n;
    char kind = hear(&text, &n);
    JSValue v = JS_Eval(ctx, text, n, "plugin.js", JS_EVAL_TYPE_GLOBAL);
    free(text);
    if (JS_IsException(v)) fail_with(JS_GetException(ctx));
    else if (kind == 'A') settle(v);
    else answer_with(v);
  }
}
