---
title: Vectio pull은 저장할 때만 공백을 밑줄로 바꾸고 허브의 원래 이름은 그대로 둔다
author: Byunjongwon
date: 2026-12-02
branch: feature/vectio-pull-filename
cost: { minutes: 4, tokens: 111951 }
id: l-5b4d561b
scope: repo
status: active
src: agent
touches:
  - Vectio/CLAUDE.md
  - Vectio/README.md
  - Vectio/src/names.rs
  - Vectio/tests/cli_pull.rs
  - Vectio/src/cli/pull.rs
---

## Decided
- `pull --file` saves to a local name with every whitespace character replaced by `_` (e.g. `Tab 1 widget.png` -> `Tab_1_widget.png`), on all OSes. The user wants pulled files usable in a shell without quoting.
- The hub keeps the original name; lookup still uses the original name (unquoted words are joined with one space by the earlier fix).

## Tried and ruled out
- Renaming on upload: would change the name shown in the web UI and list, and break lookup by the name people actually see.

## Watch out
- The replacement runs after the Windows trailing dot/space trim, so `a b. ` becomes `a_b` on Windows, not `a_b._`.
- `char::is_whitespace` includes U+202F, U+3000 and NBSP, so these become `_` too. A test checking the bidi-control range edge uses U+202F and expects `_`.
- The saved name differs from the hub name for names with spaces; tests that expected the original name on disk had to change.

In the code:
- Vectio/src/names.rs `local_name` (the replace sits just before the empty-name check)
- Vectio/tests/cli_pull.rs `공백이_있는_이름은_밑줄로_저장`
