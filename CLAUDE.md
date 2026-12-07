# connect_4_solver

A Connect 4 solver. Public repo: https://github.com/dhairyakantawala/connect_4_solver

A perfect play engine in dependency-free Rust plus a one-page website, live at http://hub:4444 (tailnet only).

## Layout

- `src/board.rs`: bitboard rules, threats, follow-up bound. `src/table.rs`: lock-free transposition table, no false hits.
- `src/search.rs`: exact null-window negamax, multi-threaded `analyse` scores every column.
- `src/book.rs`: opening books. 7x6 uses Pascal Pons' book (AGPL project, downloaded to `book/`, never committed).
  It has gaps, so the search also consults it at every node up to 14 discs. `openings/` holds our own small books.
- `src/sizes.rs`: supported board sizes. Only sizes that can be proven live are offered; keep `SIZES` in `web/index.html` in sync.
- `src/main.rs`: HTTP server, `GET /api/solve?w=7&h=6&b=<columns>`; columns are bottom up, 1 = first player, 2 = second.
- `web/index.html`: the whole UI. `tests/exact.rs`: checks against an independent minimax and the book.

Value: 0 draw, +k win with k-1 of the winner's discs unused, -k loss.

## Commands

- Test: `cargo test --release`
- Run locally: `cargo run --release --bin connect4-server 4455 4 book`
- Benchmark: `cargo run --release --bin bench 12 30`
- Make a book: `cargo run --release --bin makebook 6 6 2 openings/6x6.book`
- Deploy: `deploy/deploy.sh` (needs `pip install ziglang cargo-zigbuild` on PATH). Installs to `C:\connect4`, task
  `\Connect4\Connect4Solver`, below normal priority, 4 threads. Read `../hub/AGENTS.md` first: hub must never go down.

## Working rules

- **Keep this file current.** Claude maintains it: update it in the same commit as any change to
  the project's structure, commands, architecture, or conventions.
- **Commit small and often.** Commit and push each change, even small ones, directly to `main`
  without asking.
- **The user is the only author and committer.** Use the existing git identity
  (`dhairyakantawala`). Never add `Co-Authored-By`, "Generated with", or any other agent
  attribution to commits or pull requests.
- The repo is public: never commit secrets or personal data.
- UI text is simple, with no em dashes.
