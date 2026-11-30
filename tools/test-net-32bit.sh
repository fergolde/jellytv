#!/usr/bin/env bash
# Run the nj_net unit tests with a 32-bit `usize`, the width the television has.
#
# The host suite runs with a 64-bit `usize`, where narrowing an i64 byte count to `usize` loses
# nothing; on the TV it keeps only the low 32 bits. Issue #36 (direct play of any file over 4 GiB
# stopped at `size mod 2^32`) was exactly that, and no host run could see it. This builds the
# crate for i686-unknown-linux-musl, which runs natively on an x86_64 Linux host with no
# emulator and no 32-bit system libraries: musl is bundled and rust-lld links it.
#
# `ring` (a dev-dependency, for the TLS fixtures) compiles C, and the host has no 32-bit libc
# headers, so it is pointed at the webOS NDK sysroot's — a 32-bit glibc tree, which is all a
# compile of ring's portable C needs.
#
# Known failures: the `net::request_tests` cases load the HOST libcurl, which a static 32-bit
# binary cannot dlopen. Pass a test-name filter to run what matters, e.g.
#   tools/test-net-32bit.sh exceeds_32_bits
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
sdk="${WEBOS_SDK:-$HOME/webos-ndk/arm-webos-linux-gnueabi_sdk-buildroot}"
headers="$sdk/arm-webos-linux-gnueabi/sysroot/usr/include"
[ -d "$headers" ] || { echo "no webOS NDK headers at $headers (set WEBOS_SDK; see the setup-environment skill)" >&2; exit 2; }
[ "$(uname -s)" = Linux ] || { echo "needs a Linux host: the i686 binary runs natively" >&2; exit 2; }

rustup target add --toolchain nightly i686-unknown-linux-musl >/dev/null

export CARGO_INCREMENTAL=0
export CARGO_TARGET_DIR="$root/rust-modules/target/i686-test"
export CARGO_TARGET_I686_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
# libc marks time_t deprecated on 32-bit musl; the workspace denies warnings.
export RUSTFLAGS="-C linker-flavor=ld.lld -A deprecated"
export CC_i686_unknown_linux_musl=gcc
export CFLAGS_i686_unknown_linux_musl="-m32 -nostdinc -isystem $(gcc -print-file-name=include) -isystem $headers"

exec cargo +nightly test --manifest-path "$root/rust-modules/Cargo.toml" -p nj_net \
    --target i686-unknown-linux-musl --lib -- "$@"
