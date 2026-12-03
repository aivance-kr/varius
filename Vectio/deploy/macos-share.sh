#!/bin/sh
# Finder 빠른 동작(Automator)에서 선택한 파일을 받아 Vectio로 올린다.
# 빠른 동작은 터미널의 환경변수를 받지 못하므로 허브 주소를 설정 파일에서 읽는다.
#
#   설정:   mkdir -p ~/.config/vectio && printf 'export VECTIO_URL=%s\n' "$VECTIO_URL" > ~/.config/vectio/env
#   설치:   deploy/macos-quick-action.sh 가 이 파일을 ~/.local/bin/vectio-share 로 복사하고 빠른 동작을 만든다
#
# 인자: 올릴 파일 경로들. 결과는 macOS 알림으로 표시된다.
set -eu

env_file="${VECTIO_ENV_FILE:-$HOME/.config/vectio/env}"
if [ -r "$env_file" ]; then
    # shellcheck disable=SC1090
    . "$env_file"
fi

# Automator 셸은 PATH가 최소라서 흔한 설치 위치를 덧붙인다
PATH="$PATH:/opt/homebrew/bin:/usr/local/bin:$HOME/.cargo/bin:$HOME/.local/bin"
export PATH

bin="${VECTIO_BIN:-$(command -v vectio || true)}"
if [ -z "$bin" ] || [ ! -x "$bin" ]; then
    osascript -e 'display notification "vectio를 찾지 못했습니다. VECTIO_BIN을 지정하거나 PATH에 설치하세요." with title "Vectio 업로드 실패"'
    exit 1
fi

if [ "$#" -eq 0 ]; then
    osascript -e 'display notification "올릴 파일이 없습니다." with title "Vectio 업로드 실패"'
    exit 2
fi

exec "$bin" share -- "$@"
