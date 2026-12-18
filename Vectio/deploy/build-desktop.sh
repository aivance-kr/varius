#!/bin/sh
# macOS: 데스크톱 앱(CLI 포함)을 빌드해 /Applications에 설치하고 실행한다.
#
#   deploy/build-desktop.sh
#
# 1. CLI(vectio)를 릴리스 빌드해 앱 번들에 넣을 위치(vectio-app/binaries/)에 복사한다.
# 2. Tauri로 Vectio.app을 만들고 /Applications/Vectio.app을 교체한다(실행 중인 앱은 끝낸다).
# 3. 앱을 실행한다. 앱이 CLI 경로(~/.local/bin/vectio)와 Finder 빠른 동작을 등록한다.
# 필요: Xcode 명령행 도구, Rust. tauri-cli가 없으면 설치한다.
set -eu

fail() {
    echo "build-desktop.sh: $1" >&2
    exit 1
}

[ "$(uname -s)" = Darwin ] || fail "macOS에서만 실행할 수 있습니다. Windows는 deploy/build-desktop.ps1을 쓰세요."
command -v cargo >/dev/null 2>&1 || fail "Rust(cargo)를 찾지 못했습니다. SETUP.md 5절로 Rust를 먼저 설치하세요."

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

if ! command -v cargo-tauri >/dev/null 2>&1; then
    echo "==> tauri-cli 설치(처음 한 번)"
    cargo install tauri-cli --version "^2" --locked
fi

triple=$(rustc -vV | sed -n 's/^host: //p')
[ -n "$triple" ] || fail "rustc 대상(host)을 읽지 못했습니다."

echo "==> CLI 빌드"
cargo build --release --locked -p vectio-cli
mkdir -p vectio-app/binaries
cp target/release/vectio "vectio-app/binaries/vectio-$triple"

echo "==> 앱 빌드"
(cd vectio-app && cargo tauri build --bundles app --config tauri.bundle.conf.json)

app="$root/target/release/bundle/macos/Vectio.app"
[ -x "$app/Contents/MacOS/vectio" ] || fail "앱 번들에 CLI가 없습니다: $app"
dest=/Applications/Vectio.app

echo "==> $dest 설치"
pkill -x vectio-app 2>/dev/null || true
rm -rf "$dest"
cp -R "$app" "$dest"
open "$dest"

echo "설치했습니다: $dest"
echo "앱이 처음 실행되면 허브 주소를 입력하세요. 그 주소를 CLI(vectio)와 Finder 빠른 동작도 씁니다."
echo "CLI는 새 터미널 창에서 vectio list로 확인하세요."
