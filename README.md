# RaceWingman

A race planner and live overlay for indoor cycling races on macOS.

- **Planner**: load a route (GPX, FIT, a MyWhoosh event link, or pasted Rouvy route geometry) and your power curve. It simulates the race against the group and gives a pacing plan: climbs, where W′ runs out, attacks and the sprint.
- **Overlay**: a small always-on-top HUD that sits over your cycling app. It reads the race distance, your power and the leaderboard gaps from the screen (on-device OCR with Apple Vision) and coaches you through the plan.

Currently it reads Rouvy’s screen layout. Support for other apps is planned.

RaceWingman is available in English only, and the overlay needs your cycling app set to English: it reads English labels from the screen and won’t work properly if the app uses another language.

Built with Tauri 2: a Rust workspace for the logic and capture, and a Svelte 5 UI.

<p align="center">
  <img src="docs/images/overlay-race.gif" width="600" alt="The overlay during a real race: Bridge mode turns on about 50 m behind the group and counts the gap down, then Sprint mode takes over 110 m from the finish">
  <br><sub>The overlay during a real race: a bridge to the group, then the finish sprint.</sub>
</p>

## Features

### Planner

- **Route input**: GPX, FIT, a MyWhoosh event or mywhooshinfo.com route link (the app downloads the course profile), or route geometry pasted from Rouvy. Multi-lap races and drafting are supported.
- **Power profile**: your power curve (MMP) and critical power (CP), from your rides or a power passport.
- **Simulation**: physics model of speed on the route plus Skiba W′ balance, so you see where your anaerobic reserve runs out.
- **Tactics**: climbs, attack points and the sprint, with target power per zone.

![Planner: route profile with climbs, tactics bar, W′ balance and race summary](docs/images/planner.png)

![Planner: plan by kilometre, with what to do in each zone](docs/images/planner-table.png)

### Overlay

- Always-on-top, transparent HUD that stays over a full-screen app and doesn’t steal focus.
- Reads distance, power and leaderboard gaps from the screen with on-device Apple Vision OCR.
- Coach modes that switch on live: **sprint**, **your planned attack**, **bridge** (closing a gap to the group ahead) and **rival’s attack** (whether to answer or ride steady), each with a target power.

<img src="docs/images/overlay.png" width="470" alt="Overlay between modes: distance, power the group needs, W′ left, grade, place in the group, profile ahead and the current zone">

The four coach modes, each with your power now, the target and the cadence (or, for a bridge, the gap and how fast it’s closing):

![Overlay coach modes: Sprint (green), My attack (purple), Rival’s attack (red) and Bridge (blue)](docs/images/overlay-modes.png)

<sub>Rendered from the app’s UI with sample data. The rider name is made up.</sub>

## Requirements

- macOS 14+ (uses ScreenCaptureKit and Vision; grant Screen Recording permission on first run)
- Your cycling app (Rouvy) set to English
- Rust (stable)
- Node.js 20+

## Build and run

```sh
npm install
npm run tauri dev      # run the app (Vite on :5173 + Tauri)
npm run tauri build    # release .app bundle
```

### Screen Recording permission

- In `npm run tauri dev`, the permission belongs to the terminal or IDE that launched the app, not to the app itself. Grant it there.
- Release bundles need a stable signing identity, or macOS forgets the grant after each rebuild. `src-tauri/tauri.conf.json` sets `bundle.macOS.signingIdentity` to `"RaceOverlay Dev"`, a local self-signed certificate. Create your own certificate with that name in Keychain Access, or change or remove the setting.
- To reset the grant: `tccutil reset ScreenCapture local.raceplan.overlay`

## Tests

```sh
cargo test --workspace                 # all Rust tests (unit + golden parity)
cargo test -p race-core --test golden  # golden parity tests only
cargo test -p race-core coach::        # one module’s unit tests (name filter)
npm run check                          # svelte-check / TypeScript
npm test                               # UI unit tests
```

The core is a port of a reference JS planner, `fixtures/planner-artifact.html`. Golden fixtures in `fixtures/golden/` come from it: run `node tools/golden.mjs` to regenerate them. When you change planner or tactics logic, or user-facing zone texts, change the reference the same way and regenerate the goldens.

## Hotkeys

Global shortcuts while racing:

| Keys | Action |
|---|---|
| ⌥⇧Space | Start or pause the race clock |
| ⌥⇧← / → | Shift distance by −100 m / +100 m |
| ⌥⇧↑ / ↓ | Shift distance by +1 km / −1 km |

## Project layout

- `crates/core` (`race-core`): pure logic, no OS dependencies: planner, physics sim, tactics, live race state and coach, input parsers.
- `crates/core/src/screen`: per-app screen parsers (`ScreenApp` trait; `rouvy.rs`).
- `crates/capture` (`race-capture`): ScreenCaptureKit screenshot + Apple Vision OCR (macOS).
- `src-tauri`: app shell: commands, capture loop, hotkeys, overlay panel, persistence.
- `ui`: Svelte 5 windows (planner, overlay, profile, routes), built with Vite.
- `fixtures`: reference JS planner, golden outputs, sample GPX and FIT files.
- `tools`: golden fixture generator and a synthetic FIT file generator.

## Debug tools

Screen-reading tools (macOS only, in `crates/capture/examples/`):

```sh
# OCR a screenshot and parse it
cargo run -p race-capture --example ocr_png -- shot.png <total m> [--fast]

# Capture any app’s window
cargo run -p race-capture --example snap -- <app name, e.g. rouvy> <out path without .png>

# Replay saved frames against a plan
cargo run -p race-capture --example replay -- <dir of f<sec>.png | readings.jsonl> <plan.json> <race start s> [--dump out.jsonl]
```

For `replay`, OCR the frames once with `--dump`, then replay the `.jsonl` in seconds while tuning the coach.

Set `RACEWINGMAN_FRAMES=<dir>` while running the app to save every 5th live capture (png, -detail.png, json) and log every capture’s power to `power.log`. Frames are saved only when you set this variable.

## Adding a new app

Screen parsing is per app; capture, coach and overlay are app-agnostic. To support another app, add a module under `crates/core/src/screen/` that implements the `ScreenApp` trait (window matching, `parse` of OCR observations into a reading, optional `detail` crop region) and list it in `APPS` in `screen/mod.rs`.

## Roadmap

- Zwift support
- MyWhoosh support
- Windows support

## Data and privacy

Everything runs locally. Screen captures are processed on-device and are not stored or sent anywhere. The only network requests the app makes are when you add a route from a MyWhoosh link: it downloads the event from mywhoosh.com and the course profile from mywhooshinfo.com. Routes you import from Rouvy or MyWhoosh are for your own use: only import routes you have access to.

## Trademarks

Rouvy, Zwift and MyWhoosh are trademarks of their respective owners. RaceWingman is an independent project and is not affiliated with, endorsed by or sponsored by them. The names are used only to describe compatibility.

## License

[MIT](LICENSE)
