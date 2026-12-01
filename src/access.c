/* The executable's own libc `access`, so the GPU driver's per-GL-call probes for its debug-switch
 * files are answered in user space instead of by a failing path lookup in the kernel.
 *
 * LG's 2020 Realtek sets (k6lp and k6hp, webOS 5.x; Mali-G31, `libmali.so.1.0` r11p0) call
 * `access("/tmp/API_PRINT", F_OK)` at the top of every exported `gl*` function, `/tmp/SKIP_PRINT`
 * in `glDrawArrays`, `glDrawElements` and `eglSwapBuffers`, `/tmp/GM_FPS_PRINT` on every swap and
 * `/tmp/SHADER_PRINT` from `glUseProgram`, unconditionally. Each failing lookup costs about 8.5 us
 * on that kernel and a Home frame makes 850-950 GL calls, so 7-8 ms of every frame went to asking
 * whether files exist that never do. The Realtek k5lp webOS 4.5 driver probes `/tmp/GM_FPS_PRINT`
 * once per swap. Upstream PlxNative measured it (#1438, a webOS 5.6.2 k6lp set, Home scroll against
 * a mock server, 55 s legs): frames over 18 ms fell from ~1600 to ~55 and the per-second p95 from
 * 31 ms to 18 ms; their sweep of 21 firmware images found the per-call probe in that driver only,
 * so on other sets this costs a few byte compares per `access` call.
 *
 * How: the link exports this definition (Makefile: --export-dynamic-symbol=access), so every shared
 * object's `access` PLT slot binds here, as `ioctl` does for src/es_swap.c. The four paths in
 * `probe_paths` get -1/ENOENT with no system call, even if such a file exists (the driver's own
 * SKIP_PRINT switch can then never skip a draw). Every other path goes to the kernel through the
 * raw system call glibc's `access` makes, so result and errno are the kernel's. Past `/tmp/` the
 * match is on the whole name: `/tmp/API_PRINT/` and `/tmp/api_print` reach the kernel.
 *
 * `access` is async-signal-safe in POSIX, so this is too: no allocation, no lock, no stdio, no
 * `strcmp`. The only libc entries reached are `syscall` and the `errno` accessor, and
 * `nj_crash_install` (src/crashtrace.c) binds both PLT slots in `main` before any GL call, so the
 * lazy resolver never runs inside a signal handler on their account.
 *
 * Linux only: the system call numbers are Linux's, and a Darwin dylib's two-level namespace would
 * not bind here anyway. ci/test_access_interpose.py proves the binding from a dlopen'd library. */
#if defined(__linux__)
#include <errno.h>
#include <fcntl.h>
#include <stddef.h>
#include <sys/syscall.h>
#include <unistd.h>

/* Every entry starts with "/tmp/": that prefix is checked before the table is read. */
static const char *const probe_paths[] = {
    "/tmp/API_PRINT",
    "/tmp/SKIP_PRINT",
    "/tmp/GM_FPS_PRINT",
    "/tmp/SHADER_PRINT",
};

static int same_tail(const char *a, const char *b) {
    while (*a && *a == *b) {
        a++;
        b++;
    }
    return *a == *b;
}

static int is_probe_path(const char *path) {
    static const char prefix[] = "/tmp/";
    if (path == NULL)
        return 0;
    for (size_t i = 0; i < sizeof prefix - 1; i++)
        if (path[i] != prefix[i])
            return 0;
    for (size_t i = 0; i < sizeof probe_paths / sizeof probe_paths[0]; i++)
        if (same_tail(path + sizeof prefix - 1, probe_paths[i] + sizeof prefix - 1))
            return 1;
    return 0;
}

int access(const char *path, int mode) {
    if (is_probe_path(path)) {
        errno = ENOENT;
        return -1;
    }
#ifdef SYS_access
    return (int)syscall(SYS_access, path, mode);
#else
    return (int)syscall(SYS_faccessat, AT_FDCWD, path, mode);
#endif
}
#endif
