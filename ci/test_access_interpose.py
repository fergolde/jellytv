#!/usr/bin/env python3
"""src/access.c binds a SHARED LIBRARY's access() and answers only the four GPU probe paths.

A call made from the executable binds to the executable's own definition and proves nothing about
libmali's, so the probe is made from a dlopen'd library (the shape of the driver's per-GL-call
probe). With src/access.c linked and the Makefile's ACCESS_INTERPOSER_LDFLAG, the library's access()
of each probe path, which this test creates, must be -1/ENOENT; every other path must get the
kernel's answer. Without src/access.c the same library must see the probe file (0), which is what
proves the test can fail. The probe paths are the driver's and so fixed: a flock on a /tmp lock file
makes concurrent runs take turns, and a probe file that already existed is left in place.

Linux only (Darwin's two-level namespace never binds a dylib's access() to the executable).
"""
import fcntl
import os
import re
import subprocess
import sys
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PROBES = ["/tmp/API_PRINT", "/tmp/SKIP_PRINT", "/tmp/GM_FPS_PRINT", "/tmp/SHADER_PRINT"]

LIB = r"""
#include <errno.h>
#include <unistd.h>
int lib_access(const char *p, int mode, int *err) { errno = 0; int r = access(p, mode); *err = errno; return r; }
"""

MAIN = r"""
#include <dlfcn.h>
#include <stdio.h>
#include <stdlib.h>
int main(int argc, char **argv) {
    void *h = dlopen(argv[1], RTLD_NOW);
    if (!h) { fprintf(stderr, "%s\n", dlerror()); return 2; }
    int (*f)(const char *, int, int *) = (int (*)(const char *, int, int *))dlsym(h, "lib_access");
    for (int i = 2; i + 1 < argc; i += 2) {
        int err = 0;
        int r = f(argv[i], atoi(argv[i + 1]), &err);
        printf("%d %d\n", r, r < 0 ? err : 0);
    }
    return 0;
}
"""


def ldflag():
    with open(os.path.join(ROOT, "Makefile"), encoding="utf-8") as f:
        m = re.search(r"^ACCESS_INTERPOSER_LDFLAG\s*=\s*(\S+)\s*$", f.read(), re.M)
    assert m, "Makefile defines ACCESS_INTERPOSER_LDFLAG"
    return m.group(1)


@unittest.skipUnless(sys.platform.startswith("linux"), "only Linux binds a library's access() here")
class AccessInterposeTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory(prefix="nj-access-")
        d = cls.tmp.name
        for name, text in (("lib.c", LIB), ("main.c", MAIN)):
            with open(os.path.join(d, name), "w") as f:
                f.write(text)
        cc = os.environ.get("CC_HOST", "cc")
        flags = ["-O1", "-Wall", "-Wextra", "-Werror"]
        cls.lib = os.path.join(d, "libprobe.so")
        subprocess.run([cc, *flags, "-shared", "-fPIC", "-o", cls.lib, os.path.join(d, "lib.c")], check=True)
        cls.fixed = os.path.join(d, "interposed")
        subprocess.run([cc, *flags, "-o", cls.fixed, os.path.join(d, "main.c"),
                        os.path.join(ROOT, "src/access.c"), ldflag(), "-ldl"], check=True)
        cls.control = os.path.join(d, "control")
        subprocess.run([cc, *flags, "-o", cls.control, os.path.join(d, "main.c"), "-ldl"], check=True)
        cls.existing = os.path.join(d, "present")
        open(cls.existing, "w").close()
        os.chmod(cls.existing, 0o400)

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def run_probe(self, binary, calls):
        argv = [binary, self.lib]
        for path, mode in calls:
            argv += [path, str(mode)]
        out = subprocess.run(argv, check=True, capture_output=True, text=True).stdout.split("\n")
        return [tuple(map(int, line.split())) for line in out if line]

    def kernel(self, path, mode):
        try:
            return (0, 0) if os.access(path, mode) else (-1, -1)
        except OSError as e:
            return (-1, e.errno)

    def test_probe_paths_are_absent_only_when_interposed(self):
        with open("/tmp/nj-access-interpose.lock", "w") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            made = []
            try:
                for p in PROBES:
                    try:
                        os.close(os.open(p, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600))
                        made.append(p)
                    except FileExistsError:
                        pass
                calls = [(p, os.F_OK) for p in PROBES]
                self.assertEqual(self.run_probe(self.fixed, calls), [(-1, 2)] * 4)
                self.assertEqual(self.run_probe(self.control, calls), [(0, 0)] * 4,
                                 "without src/access.c the library sees the files")
            finally:
                for p in made:
                    os.unlink(p)

    def test_every_other_path_gets_the_kernels_answer(self):
        missing = os.path.join(self.tmp.name, "missing")
        cases = [(self.existing, os.F_OK), (self.existing, os.R_OK), (self.existing, os.X_OK),
                 (missing, os.F_OK), ("/tmp/API_PRINT/", os.F_OK), ("/tmp/api_print", os.F_OK),
                 ("/tmp/API_PRINT_x", os.F_OK), (os.path.join(self.tmp.name, "API_PRINT"), os.F_OK)]
        got = self.run_probe(self.fixed, cases)
        self.assertEqual(got, self.run_probe(self.control, cases))
        self.assertEqual(got[3], (-1, 2))
        if os.geteuid() != 0:
            self.assertEqual(got[2], (-1, 13), "mode bits reach the kernel")


if __name__ == "__main__":
    unittest.main()
