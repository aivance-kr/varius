#!/bin/sh
# Vectio 서버 실행 스크립트. systemd(ExecStart)와 수동 실행이 같은 경로를 타도록
# 환경 파일 읽기·Tailscale IP 조회·인자 조립을 모두 여기서 한다.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$here")

# 선택 설정 파일. 없으면 아래 기본값을 쓴다.
if [ -f "$here/vectio.env" ]; then
    set -a
    # shellcheck source=/dev/null
    . "$here/vectio.env"
    set +a
fi

port=${VECTIO_PORT:-18080}
ttl=${VECTIO_TTL:-24h}
loopback=${VECTIO_LOOPBACK:-0}
data_dir=${VECTIO_DATA_DIR:-$root/data}
bin=${VECTIO_BIN:-$root/target/release/vectio}

# 상대 경로는 Vectio 디렉터리 기준 절대 경로로 바꾼다.
case "$data_dir" in /*) ;; *) data_dir=$root/$data_dir ;; esac
case "$bin" in /*) ;; *) bin=$root/$bin ;; esac

hosts=${VECTIO_ALLOW_HOSTS:-}
if [ -z "$hosts" ]; then
    hosts=$(hostname)
fi

# systemd의 ExecStart에서는 $(...)를 쓸 수 없어 여기서 IP를 구한다.
# 실패하거나 비어 있으면 서버를 띄우지 않는다.
if ! ip=$(tailscale ip -4 2>/dev/null) || [ -z "$ip" ]; then
    echo "serve.sh: Tailscale IPv4 주소를 얻지 못했습니다 (tailscale ip -4 실패)" >&2
    exit 1
fi
ip=$(printf '%s\n' "$ip" | head -n 1)

set -- serve --bind "$ip:$port"
if [ "$loopback" = 1 ]; then
    set -- "$@" --bind "127.0.0.1:$port"
fi
set -- "$@" --ttl "$ttl"

# 공백으로 나눈 허용 호스트를 각각 --allow-host로 넘긴다.
set -f
for host in $hosts; do
    set -- "$@" --allow-host "$host"
done
set +f

set -- "$@" --data-dir "$data_dir"

exec "$bin" "$@"
