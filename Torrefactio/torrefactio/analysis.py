"""온도 곡선(timex·temp1·temp2)으로 로스팅을 분석한다.

Artisan의 `computed`에는 이벤트 시점 값만 있고, 구간별 RoR·크래시/플릭·배출 지연 같은 곡선 해석은 없다.
여기서는 BT(원두 온도) 곡선에서 그 값들을 직접 계산한다.

- RoR(℃/분)은 30초 뒤로 본 차분이다: (BT(t) - BT(t-30s)) / 30s × 60.
- 건조 종료(옐로우 지점)는 Artisan의 DRY 이벤트를 찍었으면 그 시점, 아니면 BT가 150℃에 처음 닿은 시점이다.
  Artisan의 구간 경계 설정(phases)은 로스팅마다 달라서 서로 비교할 수 없기 때문에 고정 기준을 쓴다.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any, Optional, Sequence

DRY_END_BT = 150.0
ROR_SPAN = 30.0
# 배출 버튼이 실제 배출보다 늦게 눌렸다고 볼 BT 하락폭(℃)
LATE_DROP_DROP = 3.0


@dataclass
class Analysis:
    charge_et: Optional[float] = None
    drop_et: Optional[float] = None
    dry_end_time: Optional[float] = None
    dry_end_bt: Optional[float] = None
    fc_time: Optional[float] = None
    drop_time: Optional[float] = None  # 분석에 쓴 배출 시점(늦게 누른 경우 보정값)
    drop_bt: Optional[float] = None
    drop_corrected: bool = False
    recorded_drop_time: Optional[float] = None
    recorded_drop_bt: Optional[float] = None
    dry_time: Optional[float] = None
    maillard_time: Optional[float] = None
    dev_time: Optional[float] = None
    dry_ror: Optional[float] = None
    maillard_ror: Optional[float] = None
    dev_ror: Optional[float] = None
    max_ror: Optional[float] = None
    max_ror_time: Optional[float] = None
    fc_ror: Optional[float] = None
    drop_ror: Optional[float] = None
    dev_rise: Optional[float] = None
    crash: bool = False
    flick: bool = False
    events: list[str] = field(default_factory=list)


def _f(v: Any) -> Optional[float]:
    if isinstance(v, bool) or not isinstance(v, (int, float)):
        return None
    return float(v)


def _idx(timeindex: Sequence[Any], pos: int) -> Optional[int]:
    """Artisan timeindex: [CHARGE, DRY, FCs, FCe, SCs, SCe, DROP, COOL]. CHARGE 외에는 0이면 미기록."""
    if len(timeindex) <= pos:
        return None
    v = timeindex[pos]
    if not isinstance(v, int) or isinstance(v, bool):
        return None
    if pos == 0:
        return v if v >= 0 else None
    return v if v > 0 else None


def _ror_series(t: Sequence[float], bt: Sequence[float]) -> list[Optional[float]]:
    out: list[Optional[float]] = []
    j = 0
    for i in range(len(t)):
        while j < i and t[i] - t[j + 1] >= ROR_SPAN:
            j += 1
        dt = t[i] - t[j]
        out.append((bt[i] - bt[j]) / dt * 60 if dt >= ROR_SPAN * 0.8 else None)
    return out


def _phase_ror(t: Sequence[float], bt: Sequence[float], a: int, b: int) -> Optional[float]:
    dt = t[b] - t[a]
    return (bt[b] - bt[a]) / dt * 60 if dt > 0 else None


def _fmt(sec: float) -> str:
    s = int(round(sec))
    return f"{s // 60}:{s % 60:02d}"


def analyze(data: dict[str, Any]) -> Analysis:
    a = Analysis()
    t = data.get("timex") or []
    et = data.get("temp1") or []
    bt = data.get("temp2") or []
    ti = data.get("timeindex") or []
    n = min(len(t), len(et), len(bt))
    ci = _idx(ti, 0)
    di = _idx(ti, 6)
    if n < 10 or ci is None or di is None or not (ci < di < n):
        return a
    t = [float(x) - float(t[ci]) for x in t[:n]]
    et = [float(x) for x in et[:n]]
    bt = [float(x) for x in bt[:n]]

    a.charge_et = et[ci]
    a.recorded_drop_time, a.recorded_drop_bt = t[di], bt[di]

    fi = _idx(ti, 2)
    if fi is not None and not (ci < fi < di):
        fi = None

    # 배출 버튼이 늦게 눌렸는지: 배출 전 BT 최고점 이후 BT가 뚜렷이 떨어졌으면 최고점을 실제 배출로 본다.
    search_from = fi if fi is not None else ci + (di - ci) // 2
    peak = max(range(search_from, di + 1), key=lambda i: bt[i])
    if bt[peak] - bt[di] >= LATE_DROP_DROP and peak < di:
        di = peak
        a.drop_corrected = True
    a.drop_time, a.drop_bt, a.drop_et = t[di], bt[di], et[di]

    # 터닝포인트(충전 후 BT 최저점) 이후에서 건조 종료를 찾는다.
    tp = min(range(ci, di + 1), key=lambda i: bt[i])
    dry_i = _idx(ti, 1)
    if dry_i is None or not (ci < dry_i < di):
        dry_i = next((i for i in range(tp, di + 1) if bt[i] >= DRY_END_BT), None)
    if dry_i is not None and fi is not None and dry_i >= fi:
        dry_i = None

    ror = _ror_series(t, bt)
    after_tp = [(ror[i], i) for i in range(tp, di + 1) if ror[i] is not None and t[i] - t[tp] >= ROR_SPAN]
    if after_tp:
        r, i = max(after_tp)
        a.max_ror, a.max_ror_time = r, t[i]
    a.drop_ror = ror[di]

    if dry_i is not None:
        a.dry_end_time, a.dry_end_bt = t[dry_i], bt[dry_i]
        a.dry_time = t[dry_i]
        a.dry_ror = _phase_ror(t, bt, tp, dry_i)  # 충전 직후 급락 구간은 빼고 TP부터 계산
    if fi is not None:
        a.fc_time = t[fi]
        a.fc_ror = ror[fi]
        a.dev_time = t[di] - t[fi]
        a.dev_ror = _phase_ror(t, bt, fi, di)
        a.dev_rise = bt[di] - bt[fi]
        if dry_i is not None:
            a.maillard_time = t[fi] - t[dry_i]
            a.maillard_ror = _phase_ror(t, bt, dry_i, fi)
        # 크래시: 1차 크랙 뒤 RoR이 크랙 시점의 절반 아래로 급락. 플릭: 그 최저점 뒤 다시 2℃/분 넘게 반등.
        post = [(ror[i], i) for i in range(fi, di + 1) if ror[i] is not None]
        if a.fc_ror and a.fc_ror > 0 and post:
            low, li = min(post)
            a.crash = low < a.fc_ror * 0.5
            later = [r for r, i in post if i > li]
            a.flick = bool(later) and max(later) - low >= 2.0

    names = data.get("etypes") or []
    for i, ty, val, label in zip(
        data.get("specialevents") or [],
        data.get("specialeventstype") or [],
        data.get("specialeventsvalue") or [],
        data.get("specialeventsStrings") or [],
    ):
        if not isinstance(i, int) or not (0 <= i < n):
            continue
        name = str(names[ty]) if isinstance(ty, int) and 0 <= ty < len(names) and names[ty] != "--" else ""
        text = (str(label).strip() or (str(val) if val is not None else "")).strip()
        a.events.append(f"{_fmt(t[i])} {name} {text}".replace("  ", " ").strip())
    return a


def assess(a: Analysis) -> list[str]:
    """곡선 분석 결과로 짧은 평가 문장을 만든다. 일반적인 기준이며 생두·로스터마다 다를 수 있다."""
    notes: list[str] = []
    if a.drop_time is None:
        return ["온도 곡선이 없어 분석하지 못했습니다."]
    if a.drop_corrected and a.recorded_drop_time is not None:
        notes.append(
            f"배출 버튼이 실제 배출보다 약 {int(round(a.recorded_drop_time - a.drop_time))}초 늦게 눌린 것으로 보여 "
            f"BT 최고점({_fmt(a.drop_time)}, {a.drop_bt:.1f}℃)을 배출로 보고 분석했습니다."
        )
    if a.fc_time is None:
        notes.append("1차 크랙을 기록하지 않아 메일라드·발현 구간과 DTR을 계산하지 못했습니다. 다음에는 FC 버튼을 눌러 주세요.")
    total = a.drop_time
    if total < 8 * 60:
        notes.append(f"총 {_fmt(total)}로 짧은 편입니다. 겉과 속의 익음 차이가 생기기 쉽습니다.")
    elif total > 15 * 60:
        notes.append(f"총 {_fmt(total)}로 긴 편입니다. 향이 눌리거나 밋밋해질 수 있습니다.")
    if a.dev_time is not None and a.drop_time:
        dtr = a.dev_time / a.drop_time * 100
        if dtr < 15:
            notes.append(f"발현 비율 {dtr:.1f}%로 짧습니다. 산미가 날카롭거나 풋내가 남을 수 있습니다.")
        elif dtr > 25:
            notes.append(f"발현 비율 {dtr:.1f}%로 깁니다. 쓴맛·탄 향이 늘 수 있습니다.")
        else:
            notes.append(f"발현 비율 {dtr:.1f}%로 일반적인 범위(15~25%)입니다.")
    if a.crash:
        notes.append("1차 크랙 뒤 RoR이 급락(크래시)했습니다. 화력을 크랙 직전에 미리 조금씩 줄이면 완만해집니다.")
    if a.flick:
        notes.append("크래시 뒤 RoR이 다시 올라가는 플릭이 있습니다. 배출 직전 화력을 점검해 보세요.")
    if a.drop_ror is not None and a.drop_ror < 2.0:
        notes.append(f"배출 시 RoR이 {a.drop_ror:.1f}℃/분으로 거의 멈춰 있습니다. 오래 끌면 맛이 밋밋해지는(베이크드) 위험이 있습니다.")
    if a.dry_time is not None and a.drop_time:
        dry_pct = a.dry_time / a.drop_time * 100
        if dry_pct > 50:
            notes.append(f"건조 구간이 전체의 {dry_pct:.0f}%로 깁니다. 투입 온도나 초반 화력을 높여 볼 수 있습니다.")
    return notes
