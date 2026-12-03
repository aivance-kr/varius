#!/bin/sh
# Vectio systemd 유닛을 만들고 등록한다.
#   deploy/install.sh            유닛 생성 + sudo systemctl enable --now
#   deploy/install.sh --render   유닛 파일(deploy/vectio.service)만 만들고 끝낸다
set -eu

here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$here")

render_only=0
case "${1:-}" in
    "") ;;
    --render) render_only=1 ;;
    *)
        echo "사용법: $0 [--render]" >&2
        exit 2
        ;;
esac

if [ "$(id -u)" -eq 0 ]; then
    echo "install.sh: root로 실행할 수 없습니다. 저장소 소유 사용자로 실행하세요." >&2
    exit 1
fi

# systemd 유닛에서 공백·%·따옴표 등은 특별한 의미라 안전한 문자만 허용한다.
check_path() {
    case "$2" in
        *[!A-Za-z0-9._/+-]*)
            echo "install.sh: $1에 공백이나 특수문자(%, 따옴표 등)가 있어 설치할 수 없습니다: $2" >&2
            exit 1
            ;;
    esac
}
check_path "경로" "$here"

# serve.sh와 같은 규칙으로 환경 파일을 읽고 경로를 구한다.
if [ -f "$here/vectio.env" ]; then
    set -a
    # shellcheck source=/dev/null
    . "$here/vectio.env"
    set +a
fi
data_dir=${VECTIO_DATA_DIR:-$root/data}
case "$data_dir" in /*) ;; *) data_dir=$root/$data_dir ;; esac
check_path "데이터 디렉터리 경로" "$data_dir"

user=$(id -un)
sed -e "s|@USER@|$user|g" \
    -e "s|@ROOT@|$root|g" \
    -e "s|@DEPLOY_DIR@|$here|g" \
    -e "s|@DATA_DIR@|$data_dir|g" \
    "$here/vectio.service.in" >"$here/vectio.service"

if [ "$render_only" -eq 1 ]; then
    echo "유닛 파일을 만들었습니다: $here/vectio.service"
    exit 0
fi

bin=${VECTIO_BIN:-$root/target/release/vectio}
case "$bin" in /*) ;; *) bin=$root/$bin ;; esac
if [ ! -x "$bin" ]; then
    echo "install.sh: 바이너리가 없습니다: $bin" >&2
    echo "먼저 Vectio 디렉터리에서 'cargo build --release'를 실행하세요." >&2
    exit 1
fi

# ProtectSystem=strict에서는 ReadWritePaths의 경로가 미리 있어야 서비스가 시작된다.
(umask 077 && mkdir -p "$data_dir")

sudo systemctl enable --now "$here/vectio.service"
echo "등록했습니다. 상태 확인: systemctl status vectio"
