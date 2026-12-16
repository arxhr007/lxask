#!/usr/bin/env bash
# Portable lxask binaries and the Python wheel, for a release.
#
#   scripts/build_release.sh OUT_DIR [variant ...]
#
# Variants: x86_64-v3 (AVX2/FMA, nearly every x86 PC since 2015), x86_64 (SSE4.2, the
# older ones), aarch64-dotprod (ARMv8.2-A with dot product and half-precision arithmetic:
# Raspberry Pi 5 and CM5, Graviton, Apple and most ARM servers; faster at reading the
# prompt), aarch64 (ARMv8-A with NEON only: Raspberry Pi 4 and older), wheel
# (lxask._core for training and evaluation, abi3 for Python 3.10+). Default: all five.
#
# Needs: rustup with the aarch64-unknown-linux-gnu target, cargo-zigbuild and zig
# (pip install ziglang), maturin, and libclang for bindgen (pip install libclang). Each
# binary links glibc 2.28 or newer and nothing else but libm and libc; llama.cpp uses
# its own thread pool (no OpenMP) and zig links the C++ runtime in.
set -euo pipefail
OUT=${1:?usage: build_release.sh OUT_DIR [variant ...]}
shift
VARIANTS=${*:-x86_64-v3 x86_64 aarch64-dotprod aarch64 wheel}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
PY=${PYTHON:-python3}
export LIBCLANG_PATH=${LIBCLANG_PATH:-$("$PY" -c 'import clang, os; print(os.path.join(os.path.dirname(clang.__file__), "native"))')}
export BINDGEN_EXTRA_CLANG_ARGS="-I$(gcc -print-file-name=include) ${BINDGEN_EXTRA_CLANG_ARGS:-}"
export CMAKE_BUILD_PARALLEL_LEVEL=${CMAKE_BUILD_PARALLEL_LEVEL:-2} CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-2}
GLIBC=2.28

build() {  # build NAME TARGET CPU [extra cargo env]
    local name=$1 target=$2 cpu=$3
    local dir=${TARGET_BASE:-$HOME/.cache/lxask-release-target}/$name
    echo "== $name ($target, $cpu)"
    # llama-cpp-sys-2 does not rebuild ggml when a GGML_* variable is first set, so a
    # cached ggml built with the other GGML_CPU_REPACK is cleaned out first
    local want=${GGML_CPU_REPACK:-ON} cache
    for cache in "$dir/$target"/release/build/llama-cpp-sys-2-*/out/build/CMakeCache.txt; do
        [ -f "$cache" ] || continue
        if ! grep -qix "GGML_CPU_REPACK:BOOL=$want" "$cache"; then
            echo "   ggml was built with another GGML_CPU_REPACK; rebuilding it"
            cargo clean -q --release --target "$target" --target-dir "$dir" -p llama-cpp-sys-2 \
                --manifest-path "$ROOT/rust/Cargo.toml"
            break
        fi
    done
    CARGO_TARGET_DIR=$dir \
    RUSTFLAGS="-C target-cpu=$cpu" \
        cargo zigbuild --release --manifest-path "$ROOT/rust/Cargo.toml" -p lxask --target "$target.$GLIBC"
    cp "$dir/$target/release/lxask" "$OUT/lxask-$name"
}

# On x86_64, ggml's load-time repacking of the weights costs more than it gains for a
# one-shot CLI: without it (and with mmap, which lxask-llm turns on when the linked ggml
# does not copy the weights) the weights are ready in 0.7 s instead of 3.2 s at the same
# prompt speed and peak memory. ARM keeps the repacked kernels, which are faster there.
for variant in $VARIANTS; do
    case $variant in
        x86_64-v3) GGML_CPU_REPACK=OFF build x86_64-v3 x86_64-unknown-linux-gnu x86-64-v3 ;;
        x86_64) GGML_CPU_REPACK=OFF build x86_64 x86_64-unknown-linux-gnu x86-64-v2 ;;
        aarch64) build aarch64 aarch64-unknown-linux-gnu generic ;;
        # llama-cpp-sys-2 pins ggml's -march to armv8-a on aarch64, whatever GGML_CPU_ARM_ARCH
        # says, so the features go in through CFLAGS as -mcpu, which zig's clang keeps
        aarch64-dotprod)
            CFLAGS_aarch64_unknown_linux_gnu="-mcpu=generic+dotprod+fullfp16" \
            CXXFLAGS_aarch64_unknown_linux_gnu="-mcpu=generic+dotprod+fullfp16" \
                build aarch64-dotprod aarch64-unknown-linux-gnu generic ;;
        wheel)
            echo "== wheel"
            (cd "$ROOT" && GGML_CPU_REPACK=OFF CARGO_TARGET_DIR=${TARGET_BASE:-$HOME/.cache/lxask-release-target}/wheel \
                maturin build --release --zig --compatibility manylinux_2_28 --target x86_64-unknown-linux-gnu --out "$OUT")
            ;;
        *) echo "unknown variant $variant" >&2; exit 2 ;;
    esac
done
# secask-pack.json is a release asset too: what lxask sec --install downloads
"$PY" "$ROOT/scripts/secask_pack.py" >/dev/null && cp "$ROOT/secask/secask-pack.json" "$OUT/secask-pack.json"

ls -la "$OUT"
