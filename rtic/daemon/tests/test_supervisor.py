"""SupervisedPipeline 재시작 반복 시 자원 누수를 검증한다.

운영에서 LiveKit 연결 거부로 파이프라인이 30초마다 재구성되자, 옛 파이프라인의
bus 시그널 워치(add_signal_watch)가 해제되지 않아 fd가 쌓였다. 한도(1024)에 닿은 뒤
GStreamer가 GstPoll을 만들지 못하고(`gst_poll_get_read_gpollfd: assertion 'set != NULL'`),
메트릭 서버 스레드가 accept EMFILE 루프로 CPU 100%를 썼다.
"""

import os

import gi

gi.require_version("Gst", "1.0")
from gi.repository import GLib, Gst

from rtic_daemon.supervisor import SupervisedPipeline

# 유한 스트림이라 곧바로 EOS가 나서 재시작이 반복된다.
_EOS_SOURCE = "audiotestsrc num-buffers=1 ! fakesink"


def _open_fd_count() -> int:
    fd_dir = "/proc/self/fd" if os.path.isdir("/proc/self/fd") else "/dev/fd"
    return len(os.listdir(fd_dir))


def _run_restarts(target: int) -> SupervisedPipeline:
    """EOS -> 재시작 사이클을 target회 돌린 뒤 감독자를 돌려준다."""
    Gst.init(None)
    loop = GLib.MainLoop()
    builds = 0

    def _build() -> Gst.Pipeline:
        nonlocal builds
        builds += 1
        if builds > target:
            loop.quit()
        return Gst.parse_launch(_EOS_SOURCE)

    supervisor = SupervisedPipeline("test", _build, backoff_base=0, backoff_max=0)
    supervisor.start()
    timeout_id = GLib.timeout_add_seconds(30, loop.quit)  # 무한 대기 방지
    loop.run()
    GLib.source_remove(timeout_id)
    assert builds > target, f"재시작이 {builds}회에 그쳤습니다"
    return supervisor


def test_restarts_do_not_leak_file_descriptors():
    _run_restarts(5).stop()  # 플러그인 로딩 등 1회성 fd를 먼저 소진한다
    before = _open_fd_count()

    _run_restarts(100).stop()

    leaked = _open_fd_count() - before
    # 재시작마다 fd가 새면 100회에 수백 개가 늘어난다. 작은 오차만 허용한다.
    assert leaked < 10, f"재시작 100회 동안 fd가 {leaked}개 늘었습니다"


def test_stop_releases_bus_watch():
    supervisor = _run_restarts(1)
    pipeline = supervisor.pipeline
    assert pipeline is not None
    bus = pipeline.get_bus()

    supervisor.stop()

    # 워치가 해제됐으면 다시 붙일 수 있다. 남아 있으면 GStreamer가 CRITICAL을 내고 무시한다.
    bus.add_signal_watch()
    bus.remove_signal_watch()
    assert supervisor.pipeline is None
