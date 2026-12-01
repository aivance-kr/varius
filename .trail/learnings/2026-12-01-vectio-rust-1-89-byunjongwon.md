---
title: Vectio 최소 Rust 1.89의 근거와 설계 검토 중 실측한 함정
author: Byunjongwon
date: 2026-12-01
branch: claude/vectio-design-review-54a019
cost: { minutes: 4, tokens: 128900 }
id: l-53f72a08
scope: repo
status: active
src: agent
touches:
  - Vectio/CLAUDE.md
  - Vectio/README.md
---

## Decided
최소 Rust를 1.89로 올린다. 표준 라이브러리 파일 잠금과 UUID 크레이트가 둘 다 1.89를 요구하므로 한쪽을 빼도 낮아지지 않는다.

## Tried and ruled out
- 업로드 도중 413으로 일찍 응답하면 클라이언트가 응답을 못 받을 것으로 의심했으나 루프백에서 reqwest 30/30, Chromium 10/10 정상 수신했다.
- no-referrer 정책이 Origin을 null로 만들 것으로 의심했으나 Chromium의 fetch·XHR에서는 정상 전송됐다.

## Watch out
- 위 두 결과는 루프백·Chromium 기준이다. Safari, Firefox, 실제 네트워크는 미확인이다.
- 바디 제한을 끈 채 멀티파트 텍스트 필드를 통째로 읽으면 크기만큼 메모리에 올라간다(50MB 실측).
- 임시 파일을 옮겨 만든 파일은 기본 권한이 0600이다.
- 1.89 툴체인 빌드와 Windows·Linux 빌드는 검증하지 않았다.

In the code: uuid 1.29.3 rust-version 1.89.0, `File::try_lock`은 clippy incompatible_msrv로 확인, `DefaultBodyLimit::disable()` + `Field::text()`, `tempfile::Builder::permissions(0o666)`은 umask 적용.
