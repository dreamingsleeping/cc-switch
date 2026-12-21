#!/bin/sh
set -eu

case "${CI_RUNNER_DESCRIPTION:-}" in
  ccswitch-nas-compile|nas-distributed-devnas) CARGO_BUILD_JOBS=14 ;;
  ccswitch-nas-compile-402|ccswitch-nas-package|nas-distributed-nas1615|nas-distributed-nas402) CARGO_BUILD_JOBS=3 ;;
  *) CARGO_BUILD_JOBS=1 ;;
esac
export CARGO_BUILD_JOBS
printf 'Cargo --jobs %s on %s\n' "$CARGO_BUILD_JOBS" "${CI_RUNNER_DESCRIPTION:-unknown runner}"

export CARGO_HOME=/work/cargo RUSTUP_HOME=/work/rustup PATH=/work/cargo/bin:$PATH XDG_CACHE_HOME=/work/cache
export CARGO_HTTP_TIMEOUT=120 CARGO_NET_RETRY=2 XWIN_ARCH=x86_64 XWIN_VERSION=17 XWIN_HTTP_RETRIES=2
export TAURI_ENV_TARGET_TRIPLE=x86_64-pc-windows-msvc TAURI_ENV_PLATFORM=windows
mkdir -p /work/source
cd "$CI_PROJECT_DIR"
git archive "$CI_COMMIT_SHA" | tar -xf - -C /work/source
cp -a dist /work/source/dist
python3 .gitlab/nas-windows/package_io.py stage /work/source
cd /work/source
rustc +1.95 --version
cargo +1.95 xwin --version
cargo +1.95 xwin build --manifest-path src-tauri/Cargo.toml --locked --release --target x86_64-pc-windows-msvc --bins --features tauri/custom-protocol --jobs "$CARGO_BUILD_JOBS"
EXE=src-tauri/target/x86_64-pc-windows-msvc/release/cc-switch.exe
python3 - "$EXE" <<'PY'
import pathlib,struct,sys
p=pathlib.Path(sys.argv[1]); b=p.read_bytes(); assert b[:2]==b"MZ"; off=struct.unpack_from("<I",b,60)[0]; assert b[off:off+4]==b"PE\0\0" and struct.unpack_from("<H",b,off+4)[0]==0x8664; print("Windows x86_64 PE:",p.stat().st_size,"bytes")
PY
mkdir -p "$CI_PROJECT_DIR/nas-build"
cp "$EXE" "$CI_PROJECT_DIR/nas-build/cc-switch.exe"
cd "$CI_PROJECT_DIR/nas-build"
sha256sum cc-switch.exe > exe.sha256
printf '%s\n' "$CI_COMMIT_SHA" > source-sha.txt
