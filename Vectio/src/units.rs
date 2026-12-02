//! 크기·기간 파싱과 표시.

use std::fmt;
use std::time::Duration;

/// 파일 하나의 기본 크기 상한(1GB).
pub const DEFAULT_MAX_FILE: u64 = 1 << 30;
/// 텍스트 항목의 기본 크기 상한(1MB).
pub const DEFAULT_MAX_TEXT: u64 = 1 << 20;
/// 전체 저장 용량의 기본 상한(10GB).
pub const DEFAULT_MAX_TOTAL: u64 = 10 << 30;

/// 크기·기간 인자를 해석하지 못했을 때의 오류.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitError {
    /// 크기 형식이 아니거나 0 또는 표현 범위를 넘는 값.
    Size(String),
    /// 기간 형식이 아니거나 0 또는 표현 범위를 넘는 값.
    Ttl(String),
}

impl fmt::Display for UnitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Size(input) => write!(
                f,
                "크기를 해석할 수 없습니다: \"{input}\" (1 이상의 정수와 B/KB/MB/GB, 예: 512MB)"
            ),
            Self::Ttl(input) => write!(
                f,
                "기간을 해석할 수 없습니다: \"{input}\" (1 이상의 정수와 s/m/h/d, 예: 24h)"
            ),
        }
    }
}

impl std::error::Error for UnitError {}

/// 크기를 바이트 수로 해석한다. 접미사는 1024 기반이며 생략하면 바이트다.
pub fn parse_size(s: &str) -> Result<u64, UnitError> {
    let (number, suffix) = split_number(s);
    let unit = match suffix.to_ascii_uppercase().as_str() {
        "" | "B" => Some(1),
        "KB" => Some(1 << 10),
        "MB" => Some(1 << 20),
        "GB" => Some(1 << 30),
        _ => None,
    };
    unit.and_then(|unit| multiply(number, unit))
        .ok_or_else(|| UnitError::Size(s.to_string()))
}

/// 기간을 해석한다. 접미사(`s`/`m`/`h`/`d`)가 반드시 있어야 한다.
pub fn parse_ttl(s: &str) -> Result<Duration, UnitError> {
    let (number, suffix) = split_number(s);
    let unit = match suffix {
        "s" => Some(1),
        "m" => Some(60),
        "h" => Some(3_600),
        "d" => Some(86_400),
        _ => None,
    };
    unit.and_then(|unit| multiply(number, unit))
        // 만료 시각을 u64 밀리초로 다루므로 밀리초로도 넘치지 않아야 한다
        .filter(|secs| secs.checked_mul(1_000).is_some())
        .map(Duration::from_secs)
        .ok_or_else(|| UnitError::Ttl(s.to_string()))
}

/// 앞쪽의 숫자와 나머지 접미사를 나눈다.
fn split_number(s: &str) -> (&str, &str) {
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    s.split_at(end)
}

/// 0과 오버플로를 거부하며 단위를 곱한다.
fn multiply(number: &str, unit: u64) -> Option<u64> {
    number
        .parse::<u64>()
        .ok()
        .filter(|n| *n > 0)
        .and_then(|n| n.checked_mul(unit))
}

/// 크기를 사람이 읽기 쉬운 문자열로 만든다.
///
/// 10 이상이거나 나누어떨어지면 정수, 아니면 소수 한 자리로 반올림한다.
pub fn format_size(n: u64) -> String {
    const UNITS: [(u64, &str); 3] = [(1 << 10, "KB"), (1 << 20, "MB"), (1 << 30, "GB")];
    if n < 1 << 10 {
        return format!("{n}B");
    }
    let mut text = String::new();
    for (unit, name) in UNITS {
        // 중간 계산이 u64를 넘을 수 있어 u128로 반올림한다
        let round = |scale: u128| {
            let unit = u128::from(unit);
            (u128::from(n) * scale + unit / 2) / unit
        };
        let (whole, tenths) = (round(1), round(10));
        text = if n.is_multiple_of(unit) || tenths >= 100 {
            format!("{whole}{name}")
        } else {
            format!("{}.{}{name}", tenths / 10, tenths % 10)
        };
        // 반올림해서 1024가 되면 다음 단위로 올린다
        if whole < 1024 {
            break;
        }
    }
    text
}

/// 지난 시간을 나타낸다. 시계 차이로 미래 시각이면 "방금"으로 본다.
pub fn format_relative(now_ms: u64, then_ms: u64) -> String {
    const MINUTE: u64 = 60;
    const HOUR: u64 = 60 * MINUTE;
    const DAY: u64 = 24 * HOUR;
    match now_ms.saturating_sub(then_ms) / 1_000 {
        secs if secs < MINUTE => "방금".to_string(),
        secs if secs < HOUR => format!("{}분 전", secs / MINUTE),
        secs if secs < DAY => format!("{}시간 전", secs / HOUR),
        secs => format!("{}일 전", secs / DAY),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 크기() {
        assert_eq!(parse_size("1GB").unwrap(), 1 << 30);
        assert_eq!(parse_size("512kb").unwrap(), 512 << 10);
        assert_eq!(parse_size("7").unwrap(), 7);
        for bad in ["", "0", "-1", "1TBB", "1.5GB", "99999999999GB"] {
            assert!(parse_size(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn 크기_접미사와_경계() {
        assert_eq!(parse_size("7B").unwrap(), 7);
        assert_eq!(parse_size("3Mb").unwrap(), 3 << 20);
        assert_eq!(parse_size("18446744073709551615").unwrap(), u64::MAX);
        for bad in [
            "0GB",
            "+7",
            "GB",
            "1K",
            "1 GB",
            "일GB",
            "18446744073709551616",
        ] {
            assert!(parse_size(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn 기본_상한() {
        assert_eq!(parse_size("1GB").unwrap(), DEFAULT_MAX_FILE);
        assert_eq!(parse_size("1MB").unwrap(), DEFAULT_MAX_TEXT);
        assert_eq!(parse_size("10GB").unwrap(), DEFAULT_MAX_TOTAL);
    }

    #[test]
    fn 기간() {
        assert_eq!(parse_ttl("24h").unwrap().as_secs(), 86_400);
        assert_eq!(parse_ttl("2d").unwrap().as_secs(), 172_800);
        for bad in ["0s", "10", "1w", "h", "18446744073709551615d"] {
            assert!(parse_ttl(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn 기간_접미사와_경계() {
        assert_eq!(parse_ttl("45s").unwrap().as_secs(), 45);
        assert_eq!(parse_ttl("30m").unwrap().as_secs(), 1_800);
        // 만료 시각은 u64 밀리초이므로 밀리초로 넘치는 기간도 거부한다
        for bad in ["", "+1h", "1.5h", "1시", "18446744073709551615s"] {
            assert!(parse_ttl(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn 오류_메시지는_입력을_알려준다() {
        let err: Box<dyn std::error::Error> = Box::new(parse_size("1TBB").unwrap_err());
        assert!(err.to_string().contains("1TBB"), "{err}");
        let err: Box<dyn std::error::Error> = Box::new(parse_ttl("1w").unwrap_err());
        assert!(err.to_string().contains("1w"), "{err}");
    }

    #[test]
    fn 표시() {
        assert_eq!(format_size(1000), "1000B");
        assert_eq!(format_size(1229), "1.2KB");
        assert_eq!(format_size(640 << 20), "640MB");
        assert_eq!(format_relative(200_000, 20_000), "3분 전");
        // 시계 차이로 미래여도 "방금"
        assert_eq!(format_relative(0, 5_000), "방금");
        assert_eq!(format_relative(7_200_000, 0), "2시간 전");
        assert_eq!(format_relative(172_800_000, 0), "2일 전");
    }

    #[test]
    fn 크기_표시_경계() {
        assert_eq!(format_size(0), "0B");
        assert_eq!(format_size(1023), "1023B");
        assert_eq!(format_size(1024), "1KB");
        assert_eq!(format_size(10 << 30), "10GB");
        assert_eq!(format_size(10 * 1024 + 300), "10KB");
        // 반올림으로 10이나 다음 단위에 닿는 값
        assert_eq!(format_size(10 * 1024 - 1), "10KB");
        assert_eq!(format_size((1 << 20) - 1), "1.0MB");
        assert_eq!(format_size(u64::MAX), "17179869184GB");
    }

    #[test]
    fn 상대_시각_경계() {
        assert_eq!(format_relative(59_999, 0), "방금");
        assert_eq!(format_relative(60_000, 0), "1분 전");
        assert_eq!(format_relative(3_599_999, 0), "59분 전");
        assert_eq!(format_relative(3_600_000, 0), "1시간 전");
        assert_eq!(format_relative(86_399_999, 0), "23시간 전");
        assert_eq!(format_relative(86_400_000, 0), "1일 전");
    }
}
