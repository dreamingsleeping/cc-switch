#!/bin/sh
set -eu
. "$CI_PROJECT_DIR/.gitlab/nas-windows/phases.sh"
phase package.prepare_and_input_verify
export PATH=/opt/wine-stable/bin:$PATH
export WINEARCH=win64 TMPDIR=/tmp XDG_RUNTIME_DIR=/tmp/wine-runtime
export WINEDLLOVERRIDES='mshtml=d' WINEDEBUG=-all
cd "$CI_PROJECT_DIR"
test "$(cat nas-build/source-sha.txt)" = "$CI_COMMIT_SHA"
EXE_INPUT="$CI_PROJECT_DIR/nas-build"
if [ "${NAS_WINDOWS_LOCAL_MSI:-0}" = 1 ] && [ "${NAS_WINDOWS_EXE_ON_402:-0}" = 1 ]; then
  EXE_INPUT="/work/cache/windows-exe/$CI_PROJECT_ID/$CI_PIPELINE_ID/$CI_COMMIT_SHA"
fi
(cd "$EXE_INPUT" && sha256sum -c "$CI_PROJECT_DIR/nas-build/exe.sha256")
mkdir -p /work/source /work/wix-temp /tmp/tauri-cli /tmp/tauri-native /tmp/wix
# Preserve the same source tree, omitting Git metadata and downloaded job artifacts.
tar --exclude='./.git' --exclude='./nas-build' --exclude='./node_modules' --exclude='./.pnpm-store' -cf - . | tar -xf - -C /work/source
mkdir -p /work/source/src-tauri/target/x86_64-pc-windows-msvc/release
cp "$EXE_INPUT/cc-switch.exe" /work/source/src-tauri/target/x86_64-pc-windows-msvc/release/cc-switch.exe
phase package.sidecar
python3 .gitlab/nas-windows/package_io.py stage /work/source
phase package.licenses
mkdir -p /work/source/src-tauri/distribution-licenses/frontend /work/source/src-tauri/distribution-licenses/rust
cp -a nas-licenses/frontend/. /work/source/src-tauri/distribution-licenses/frontend/
cp -a nas-build/licenses-rust/. /work/source/src-tauri/distribution-licenses/rust/
python3 .gitlab/nas-windows/collect_licenses.py /work/source/src-tauri/qoder-sidecar.zip /work/source/src-tauri/distribution-licenses/sdk
V=$(python3 -c 'import json;print(json.load(open("package.json"))["version"])')
phase package.tools_and_wine
WINE_VERSION=$(wine --version)
WINE_KEY=$(printf '%s\n' "$WINE_VERSION" | sha256sum | cut -c1-24)
export WINEPREFIX="/work/cache/wine-prefixes/$WINE_KEY"
mkdir -p "$WINEPREFIX"
mkdir -m 700 /tmp/wine-runtime
Xvfb :99 -screen 0 1024x768x24 -nolisten tcp >/tmp/xvfb.log 2>&1 &
export DISPLAY=:99
sleep 3
tar -xzf /ci-tools/tauri-cli-2.12.4.tgz -C /tmp/tauri-cli
tar -xzf /ci-tools/tauri-cli-win32-x64-msvc-2.12.4.tgz -C /tmp/tauri-native
cp /tmp/tauri-native/package/cli.win32-x64-msvc.node /tmp/tauri-cli/package/
unzip -q /ci-tools/wix314-binaries.zip -d /tmp/wix
printf '%s\n' "$WINE_VERSION"
if [ ! -f "$WINEPREFIX/.ccswitch-win10-ready" ]; then
  wineboot --init
  winecfg -v win10
  touch "$WINEPREFIX/.ccswitch-win10-ready"
fi
wine cmd /c echo WINE_CONSOLE_OK
wine /ci-tools/windows-node/node.exe --version
wine cmd /c 'Z:\ci-tools\windows-node\node.exe Z:\work\source\scripts\stage-distribution-licenses.mjs > Z:\work\license-stage-output.log 2>&1' || { cat /work/license-stage-output.log; exit 1; }
cat /work/license-stage-output.log
wine cmd /c 'Z:\ci-tools\windows-node\node.exe Z:\tmp\tauri-cli\package\tauri.js --version > Z:\tmp\tauri-version.txt 2>&1' || { cat /tmp/tauri-version.txt; exit 1; }
cat /tmp/tauri-version.txt
LOCALAPPDATA_WIN=$(wine cmd /c echo %LOCALAPPDATA% | tr -d '\r')
LOCALAPPDATA_LINUX=$(winepath -u "$LOCALAPPDATA_WIN")
mkdir -p "$LOCALAPPDATA_LINUX/tauri/WixTools314"
cp -R /tmp/wix/. "$LOCALAPPDATA_LINUX/tauri/WixTools314/"
export WINEPATH='Z:\ci-tools\windows-cargo\cargo-1.95.0-x86_64-pc-windows-msvc\cargo\bin'
export CARGO_NET_OFFLINE=true
cd /work/source
wine /ci-tools/windows-cargo/cargo-1.95.0-x86_64-pc-windows-msvc/cargo/bin/cargo.exe --version
RELEASE=/work/source/src-tauri/target/x86_64-pc-windows-msvc/release
MSI="$RELEASE/bundle/msi/CC Switch_${V}_x64_en-US.msi"
phase package.tauri_bundle
if wine cmd /d /c 'cd /d Z:\work\source&& set "PATH=Z:\ci-tools\windows-cargo\cargo-1.95.0-x86_64-pc-windows-msvc\cargo\bin;%PATH%"&& set TEMP=Z:\work\wix-temp&& set TMP=Z:\work\wix-temp&& set WIX_TEMP=Z:\work\wix-temp&& Z:\ci-tools\windows-node\node.exe Z:\tmp\tauri-cli\package\tauri.js bundle --target x86_64-pc-windows-msvc --bundles msi --no-sign > Z:\work\bundle-output.log 2>&1'; then
  cat /work/bundle-output.log
else
  cat /work/bundle-output.log
  # Only the measured Wine Windows Installer validation API error permits a
  # candidate build. Native ICE validation is still required for release.
  grep -F 'LGHT0216 : An unexpected Win32 exception with error code 0x65B' /work/bundle-output.log
  phase package.wine_fallback_link
  cd "$RELEASE/wix/x64"
  test -s main.wixobj && test -s qoder-sidecar.generated.wixobj && test -s distribution-licenses.generated.wixobj && test -s locale.wxl
  mkdir -p /work/wix-temp-link
  wine cmd /d /c 'cd /d Z:\work\source\src-tauri\target\x86_64-pc-windows-msvc\release\wix\x64&& set TEMP=Z:\work\wix-temp-link&& set TMP=Z:\work\wix-temp-link&& set WIX_TEMP=Z:\work\wix-temp-link&& Z:\tmp\wix\light.exe -o output.msi -cultures:en-us -loc locale.wxl -ext Z:\tmp\wix\WixUIExtension.dll -ext Z:\tmp\wix\WixUtilExtension.dll -sval *.wixobj > Z:\work\wix-link-output.log 2>&1' || { cat /work/wix-link-output.log; exit 1; }
  cat /work/wix-link-output.log
  test -s output.msi
  mv output.msi "$MSI"
fi
phase package.payload_validation
msiinfo suminfo "$MSI"
msiinfo export "$MSI" Property > /work/msi-properties.txt
grep -F "ProductVersion$(printf '\t')$V" /work/msi-properties.txt
grep -F 'UpgradeCode' /work/msi-properties.txt
grep -F 'REBOOT' /work/msi-properties.txt
mkdir -p /work/msi-payload
msiextract -C /work/msi-payload "$MSI" >/work/msi-extract.log
EXE=$(find /work/msi-payload -name cc-switch.exe -type f)
SIDECAR=$(find /work/msi-payload -name qoder-sidecar.zip -type f)
test -n "$EXE" && test -n "$SIDECAR"
cmp "$EXE" "$RELEASE/cc-switch.exe"
cmp "$SIDECAR" /work/source/src-tauri/qoder-sidecar.zip
python3 "$CI_PROJECT_DIR/.gitlab/nas-windows/verify_installer_licenses.py" /work/source "$(dirname "$EXE")" > "$CI_PROJECT_DIR/nas-license-verification.json"
cat "$CI_PROJECT_DIR/nas-license-verification.json"
sha256sum "$EXE" "$SIDECAR" "$MSI"
CANDIDATE="$RELEASE/bundle/msi/CC-Switch_${V}_x64_en-US.msi"
mv "$MSI" "$CANDIDATE"
phase package.spool
python3 "$CI_PROJECT_DIR/.gitlab/nas-windows/package_io.py" spool "$CANDIDATE" "$RELEASE/cc-switch.exe"
cp /work/msi-properties.txt "$CI_PROJECT_DIR/nas-msi-properties.txt"
printf 'MSI payload verified; native Windows ICE validation is required before formal release.\n'
wineserver -w
