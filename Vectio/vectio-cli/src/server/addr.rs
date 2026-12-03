//! 바인딩·접속 상대 주소와 Host/Origin 판정(순수 함수).

use std::net::{IpAddr, Ipv6Addr, SocketAddr};

const HTTP_PORT: u16 = 80;
const HTTPS_PORT: u16 = 443;

/// 바인딩하거나 접속을 받아도 되는 주소인지 확인한다.
///
/// 루프백과 Tailscale 대역(`100.64.0.0/10`, `fd7a:115c:a1e0::/48`)만 허용한다.
/// IPv4 매핑 IPv6 주소는 IPv4로 바꿔 판정한다.
pub fn is_allowed_ip(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            v4.is_loopback() || (a == 100 && b & 0b1100_0000 == 64)
        }
        IpAddr::V6(v6) => v6.is_loopback() || v6.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0],
    }
}

/// `--bind`로 받은 주소를 검사한다.
pub fn validate_bind(a: SocketAddr) -> Result<(), String> {
    if is_allowed_ip(a.ip()) {
        Ok(())
    } else {
        Err(format!(
            "바인딩할 수 없는 주소입니다: {a} \
             (루프백과 Tailscale 대역 100.64.0.0/10, fd7a:115c:a1e0::/48만 허용)"
        ))
    }
}

/// 허용할 `Host`와 `Origin`을 판정한다.
#[derive(Debug, Clone)]
pub struct HostPolicy {
    /// 실제로 바인딩한 주소. IP는 정규화되어 있다.
    binds: Vec<(IpAddr, u16)>,
    /// 소문자이고 끝의 점이 없는 허용 이름.
    allow_hosts: Vec<String>,
}

impl HostPolicy {
    /// `binds`는 포트 0이 풀린 실제 `local_addr`이어야 한다.
    pub fn new(binds: Vec<SocketAddr>, allow_hosts: Vec<String>) -> Self {
        Self {
            binds: binds
                .iter()
                .map(|a| (a.ip().to_canonical(), a.port()))
                .collect(),
            allow_hosts: allow_hosts
                .iter()
                .map(|name| normalize_name(name))
                .filter(|name| !name.is_empty())
                .collect(),
        }
    }

    /// `Host` 헤더 값을 허용하는지 판정한다.
    ///
    /// 바인딩한 주소는 포트까지 일치해야 하고(HTTP 기본 포트는 생략 가능),
    /// 허용 이름은 포트가 없거나 바인딩한 포트여야 한다.
    pub fn host_allowed(&self, host: &str) -> bool {
        let Some((host, port)) = parse_authority(host) else {
            return false;
        };
        let bind_port = port.unwrap_or(HTTP_PORT);
        match host {
            Host::Ip(ip) => self.binds.contains(&(ip, bind_port)),
            Host::Name(name) => {
                (self.allow_hosts.contains(&name)
                    && port.is_none_or(|port| self.binds.iter().any(|(_, p)| *p == port)))
                    || (name == "localhost"
                        && self
                            .binds
                            .iter()
                            .any(|(ip, p)| ip.is_loopback() && *p == bind_port))
            }
        }
    }

    /// `Origin` 헤더 값을 허용하는지 판정한다.
    ///
    /// 허용된 Host의 `http` 주소이거나, 허용 이름의 기본 포트 `https` 주소(`tailscale serve`)여야 한다.
    pub fn origin_allowed(&self, origin: &str) -> bool {
        if let Some(host) = origin.strip_prefix("http://") {
            return self.host_allowed(host);
        }
        match origin.strip_prefix("https://").and_then(parse_authority) {
            Some((Host::Name(name), port)) => {
                port.is_none_or(|port| port == HTTPS_PORT) && self.allow_hosts.contains(&name)
            }
            _ => false,
        }
    }
}

enum Host {
    Ip(IpAddr),
    Name(String),
}

/// `호스트[:포트]`를 나눈다. 형식이 잘못되었으면 `None`이다.
fn parse_authority(s: &str) -> Option<(Host, Option<u16>)> {
    if let Some(rest) = s.strip_prefix('[') {
        let (ip, port) = rest.split_once(']')?;
        let ip = IpAddr::V6(ip.parse::<Ipv6Addr>().ok()?).to_canonical();
        let port = match port {
            "" => None,
            port => Some(parse_port(port.strip_prefix(':')?)?),
        };
        return Some((Host::Ip(ip), port));
    }
    let (name, port) = match s.split_once(':') {
        Some((name, port)) => (name, Some(parse_port(port)?)),
        None => (s, None),
    };
    let name = normalize_name(name);
    let host = match name.parse() {
        Ok(ip) => Host::Ip(IpAddr::V4(ip)),
        Err(_) => Host::Name(name),
    };
    Some((host, port))
}

/// 포트를 해석한다. `u16::from_str`은 `+`를 받아들이므로 숫자만 있는지 먼저 확인한다.
fn parse_port(s: &str) -> Option<u16> {
    if !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

/// 이름을 소문자로 바꾸고 끝의 점 하나를 뗀다.
fn normalize_name(name: &str) -> String {
    name.strip_suffix('.').unwrap_or(name).to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy(binds: &[&str], allow_hosts: &[&str]) -> HostPolicy {
        HostPolicy::new(
            binds.iter().map(|b| b.parse().unwrap()).collect(),
            allow_hosts.iter().map(|h| h.to_string()).collect(),
        )
    }

    fn p() -> HostPolicy {
        policy(
            &["100.64.0.1:8080", "127.0.0.1:8080", "[::1]:8080"],
            &["ubuntu-server", "u.t.ts.net"],
        )
    }

    #[test]
    fn 주소() {
        for ok in [
            "127.0.0.1",
            "::1",
            "100.64.0.1",
            "100.127.255.255",
            "fd7a:115c:a1e0::1",
            "::ffff:100.64.0.1",
        ] {
            assert!(is_allowed_ip(ok.parse().unwrap()), "{ok}");
        }
        for no in [
            "0.0.0.0",
            "::",
            "192.168.0.9",
            "100.63.255.255",
            "100.128.0.0",
            "fd7a:115c:a1e1::1",
            "::ffff:192.168.0.9",
        ] {
            assert!(!is_allowed_ip(no.parse().unwrap()), "{no}");
        }
    }

    #[test]
    fn 바인딩_검사() {
        for ok in ["100.64.0.1:8080", "127.0.0.1:0", "[fd7a:115c:a1e0::1]:80"] {
            assert_eq!(validate_bind(ok.parse().unwrap()), Ok(()), "{ok}");
        }
        for no in ["0.0.0.0:8080", "[::]:8080", "192.168.0.9:8080"] {
            let error = validate_bind(no.parse().unwrap()).unwrap_err();
            assert!(error.contains(no), "{error}");
        }
    }

    #[test]
    fn 호스트() {
        for ok in [
            "100.64.0.1:8080",
            "127.0.0.1:8080",
            "[::1]:8080",
            "localhost:8080",
            "ubuntu-server",
            "UBUNTU-server.:8080",
            "u.t.ts.net",
        ] {
            assert!(p().host_allowed(ok), "{ok}");
        }
        for no in [
            "100.64.0.1",
            "100.64.0.1:80",
            "127.0.0.1:9",
            "localhost",
            "ubuntu-server:9",
            "evil.com",
            "",
            "a@ubuntu-server",
            "ubuntu-server:",
            "ubuntu-server:080800",
        ] {
            assert!(!p().host_allowed(no), "{no}");
        }
        let no_lo = policy(&["100.64.0.1:8080"], &[]);
        assert!(!no_lo.host_allowed("localhost:8080"));
    }

    #[test]
    fn 호스트_형식_오류() {
        for no in [
            ".",
            ":8080",
            ".:8080",
            "ubuntu-server..",
            "ubuntu-server:+8080",
            "ubuntu-server:-1",
            "ubuntu-server: 8080",
            "ubuntu-server:8080:8080",
            " ubuntu-server",
            "ubuntu-server.evil.com",
            "::1:8080",
            "[::1]",
            "[::1]8080",
            "[::1:8080",
            "[127.0.0.1]:8080",
            "[ubuntu-server]:8080",
        ] {
            assert!(!p().host_allowed(no), "{no}");
        }
    }

    #[test]
    fn 빈_허용_이름은_무시() {
        let p = policy(&["127.0.0.1:8080"], &["", ".", "Server."]);
        for no in ["", ".", ":8080"] {
            assert!(!p.host_allowed(no), "{no}");
        }
        assert!(p.host_allowed("server:8080"));
    }

    #[test]
    fn 기본_포트_바인딩은_포트를_생략할_수_있다() {
        let p = policy(&["100.64.0.1:80", "127.0.0.1:80"], &[]);
        for ok in ["100.64.0.1", "100.64.0.1:80", "localhost"] {
            assert!(p.host_allowed(ok), "{ok}");
            assert!(p.origin_allowed(&format!("http://{ok}")), "{ok}");
        }
        assert!(!p.origin_allowed("https://100.64.0.1"));
    }

    #[test]
    fn 바인딩마다_포트가_다르면_짝이_맞아야_한다() {
        let p = policy(&["100.64.0.1:8080", "127.0.0.1:9090"], &["ubuntu-server"]);
        for ok in ["localhost:9090", "ubuntu-server:8080", "ubuntu-server:9090"] {
            assert!(p.host_allowed(ok), "{ok}");
        }
        for no in ["localhost:8080", "100.64.0.1:9090", "127.0.0.1:8080"] {
            assert!(!p.host_allowed(no), "{no}");
        }
    }

    #[test]
    fn 출처() {
        for ok in [
            "http://100.64.0.1:8080",
            "http://ubuntu-server:8080",
            "https://u.t.ts.net",
            "https://u.t.ts.net:443",
            "http://localhost:8080",
        ] {
            assert!(p().origin_allowed(ok), "{ok}");
        }
        for no in [
            "null",
            "",
            "https://ubuntu-server:8080",
            "https://100.64.0.1:8080",
            "http://evil.com",
            "ftp://ubuntu-server",
            "http://ubuntu-server:8080/x",
            "http://",
            "https://",
            "https://localhost",
            "https://evil.com",
            "https://u.t.ts.net/",
            "http://a@ubuntu-server:8080",
        ] {
            assert!(!p().origin_allowed(no), "{no}");
        }
    }
}
