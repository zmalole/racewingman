# CLAUDE.md

RaceWingman: a cross-platform race planner + always-on-top live overlay for indoor cycling (currently Rouvy). Tauri 2 app: Rust workspace + Svelte 5 UI.

## Commands

```sh
npm install
npm run tauri dev                 # run the app (Vite on :5173 + Tauri)
npm run tauri build               # release .app bundle
cargo test --workspace            # all Rust tests (unit + golden parity)
cargo test -p race-core --test golden            # golden parity tests only
cargo test -p race-core coach::                  # one module's unit tests (name filter)
npm run check                     # svelte-check / TypeScript
npm test                          # UI unit tests (node --test on ui/src/**/*.test.ts)
node tools/golden.mjs             # regenerate fixtures/golden/*.json from the reference JS
npm run format                    # Prettier (ui/, tools/) + cargo fmt
```

Claude Code hooks (`.claude/settings.json`, scripts in `.claude/hooks/`): every Edit/MultiEdit/Write formats the file (rustfmt for `.rs`, Prettier for ts/js/svelte/css/html; `.prettierignore` keeps fixtures, JSON and `src-tauri/` untouched). On Stop, if the working tree is dirty, `cargo test --workspace`, `npm test` and `npm run check` run (5 min cap); a failure blocks stopping once and feeds the output back.

Screen-reading debug tools (macOS only, `crates/capture/examples/`):
- `cargo run -p race-capture --example ocr_png -- shot.png <total m> [--fast]` — OCR a screenshot and parse it
- `examples/snap.rs` — capture any app window; `examples/replay.rs` — replay saved frames against a plan (`replay -- <dir of f<sec>.png | readings.jsonl> <plan.json> <race start s> [--dump out.jsonl]`: OCR once with `--dump`, then replay the `.jsonl` in seconds while tuning the coach)
- `RACEWINGMAN_FRAMES=<dir>` while running the app saves every 5th live capture (png, -detail.png, json) and logs every capture's power to `power.log`

## Architecture

Cargo workspace (`Cargo.toml`): three crates.

- **`crates/core` (`race-core`)** — pure logic, no OS deps. Planner pipeline `planner::build_plan`: inputs → `sim` (physics + Skiba W′ balance) → `tactics` → `Plan`. Live side: `race::Race` ingests screen readings and the clock; `coach` turns them into advice/modes (sprint, attack, bridge…). Input parsers: `gpx`, `fit`, `rouvy` (pasted route geometry), `mywhoosh` (event link → public event API → mywhooshinfo.com route page, whose `data-mywhoosh-map-data` attribute holds the km/m profile), `power` (MMP/CP curve).
- **`crates/core/src/screen/`** — per-app screen parsers. `ScreenApp` trait + `APPS` list; `rouvy.rs` is the only impl. To support a new app (Zwift/MyWhoosh planned), add a module and list it in `APPS`; capture, coach and overlay stay app-agnostic. Observations use Vision coordinates (normalized 0…1, origin bottom-left). Rouvy's UI doesn't scale with window size, so the leaderboard parser measures columns relative to the rider-name column rather than fixed screen shares.
- **`crates/capture` (`race-capture`)** — ScreenCaptureKit screenshot + Apple Vision OCR (`macos.rs`), returns raw `Observation`s only. Does a second sharp crop pass over `ScreenApp::detail()`. OCR level is deliberately Accurate (Fast lost data in measurements) — don't switch without asking.
- **`src-tauri`** — app shell. `state::AppState` (plan, race, profile rides, route library behind Mutexes); `commands.rs`/`profile.rs`/`routes.rs` are the `#[tauri::command]`s registered in `lib.rs`; `routes::routes_fetch` (MyWhoosh links, via `reqwest`) is the app's only outbound HTTP; `capture_loop.rs` (capture → parser → `Race::ingest` → `race:update` event, adaptive 0.5/1/3 s rate); `live.rs` (0.25 s tick, persists race position to `race.json` store); `hotkeys.rs` (⌥⇧ global shortcuts); `tray.rs` (menu-bar template icon + menu); `overlay.rs` + `panel.rs` (overlay window as a non-activating NSPanel; panel class is built at runtime padded to Tao's window size). Persistence via `tauri-plugin-store` (`profile.json`, `routes.json`, `race.json`).
  - Icons: sources in `src-tauri/icons/source/`. App icon set: `npx tauri icon src-tauri/icons/source/app-icon-macos.svg -o src-tauri/icons` (delete the generated `ios/`/`android/`). `icons/tray.png` is `racewingman-tray.svg` rasterized at 64×44 with a transparent background (`tauri icon` takes square images only).
  - Capture rate: `capture_loop.rs` waits 0.5 s between captures while racing (1 s / 3 s when idle or paused), but each capture also runs Accurate Vision OCR plus the detail crop pass. Saved frames from a real race (every 5th capture, 5–6 s apart) suggest about 1.0–1.2 s per reading. Not timed directly. A screen power reading stays in use until the next one, and `Race` treats it as fresh for up to `POWER_FRESH_S` = 4 s.
- **`ui/`** — Vite multi-page app (`vite.config.ts`), one entry per window: `planner`, `overlay`, `profile`, `routes` (labels match `tauri.conf.json`). All backend calls and events go through `ui/src/shared/api.ts`; types mirrored in `ui/src/shared/types.ts` — keep them in sync with the Rust serde structs. Windows talk via events (`plan:changed`, `route:selected`, `profile:changed`, `routes:changed`, `race:update`). Closing a window hides it.

### JS parity (golden tests)
The core is a port of a reference JS planner, `fixtures/planner-artifact.html`. `tools/golden.mjs` extracts its JS and writes `fixtures/golden/*.json`; `crates/core/tests/golden.rs` checks the Rust output against them. `core::js` reproduces JS number semantics (`Math.round`, `toFixed`) so numbers and texts match exactly. When changing planner/tactics logic or user-facing zone texts, change the artifact the same way and regenerate goldens. `defaults::inputs()` (bundled route/passport in `crates/core/data/`) exists only for goldens/examples; the app starts blank (`defaults::blank()`).

## Conventions
- English only everywhere (UI, comments, errors, fixtures) — no Cyrillic. Check: `grep -rlP '[\x{0400}-\x{04FF}]' --exclude-dir={node_modules,target,dist,.git} .`
- User-facing texts use typographic apostrophes (’), decimal points and units W, W/kg, km, m, s, kJ.
- Hotkeys are ⌥⇧ (Space start/pause, ←/→ ±100 m, ↑/↓ ±1 km).

## macOS gotchas
- In `tauri dev`, Screen Recording permission belongs to the launching terminal/IDE, not the app. Built bundles need a stable signing identity (`bundle.macOS.signingIdentity`) or the grant is lost; reset with `tccutil reset ScreenCapture local.raceplan.overlay`.
- Overlay dragging: only the header, via `data-tauri-drag-region="deep"` (plain attribute matches only the clicked element; SVGs are ignored) plus `acceptFirstMouse: true`.
- Testing overlay UI in Playwright: serve `dist` with `vite preview` and mock `window.__TAURI_INTERNALS__` (`invoke`, `transformCallback`); `npm run build` empties `dist`.
