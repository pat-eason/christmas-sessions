<p align="center"><img src="assets/icon.png" alt="The Christmas Sessions app icon" width="128"></p>

<h1 align="center">Christmas Sessions</h1>

![A log cabin at night: stone fireplace, stockings, and a Christmas tree lit with coloured bulbs](docs/images/hero.jpg)

A log cabin on a snowy night, where the Christmas tree is lit by your [Claude Code](https://claude.com/claude-code) sessions. Each session gets a share of the bulbs and an ornament of its own:

- **The colour of a bulb is the session's project.**
- **What a bulb does is what the session is doing.** Running sessions twinkle, finished ones glow steadily, and a session waiting for your answer blinks until you get to it.

Click a light to see what its session is doing, and open it in Terminal, Claude Desktop or Orca. You can walk around the room, decorate it, change the weather and time of day, light the fire, and let a cinematic camera drift around the tree. The picture is ray traced in real time: firelight flickers on the walls, the tree reflects in the dark windows, and the sun moves across the floor as the day goes by.

**[Read the user guide](docs/user-guide.md)** for how to get around, use the menus, read the lights, and pick a look for the menus.

## Requirements

- A Mac with Apple silicon (M1 or later), running macOS 13 or newer. It has been tested on an M4 Max.
- Claude Code, if you want real sessions on the tree. Without it, the app can show made-up ones.
- Optional: [Claude Desktop](https://claude.ai/download) or Orca, to open sessions there from the tree.

The app needs a graphics card that can trace rays. On Linux or Windows that means one with Vulkan ray queries; those builds have not been tried.

## Install

Build it from source with [Rust](https://rustup.rs) 1.85 or later:

```bash
git clone git@github.com:pat-eason/christmas-sessions.git
cd christmas-sessions
./scripts/bundle.sh
open "dist/Christmas Sessions.app"
```

`scripts/bundle.sh` builds a release binary and wraps it in a Mac app in `dist/`. Drag that into Applications if you want to keep it. To run without bundling, use `cargo run --release`.

## Privacy

Everything stays on your Mac. The app only reads, and only these:

- `~/.claude/sessions/` to see which sessions are running and what state they are in.
- `~/.claude/projects/` for each session's title, last prompt and background tasks.
- The environment of each running `claude` process, for two variables Orca sets (`ORCA_TERMINAL_HANDLE`, `ORCA_TAB_ID`), so it can jump to the right tab. Nothing else in the environment is kept.
- `~/Library/Application Support/Claude/claude-code-sessions/`, for the session ids in Claude Desktop's records, so it knows which sessions Desktop started.
- If Orca is installed, `orca worktree list`, to know which folders Orca can open a tab in.

These are Claude Code's and Claude Desktop's internal files, not a published interface, so a Claude Code update could change them. All of that reading lives in `src/sessions/`.

Your room, colours and settings are saved in `~/Library/Application Support/Christmas Sessions/settings.json`.

## How it is built

Rust with [wgpu](https://wgpu.rs) for graphics and [egui](https://github.com/emilk/egui) for the menus. Every model, texture and sound is generated in code; there are no asset files.

| Folder | What is in it |
| --- | --- |
| `src/sessions/` | Finding sessions, working out their state, opening them in Terminal, Claude Desktop or Orca |
| `src/scene/` | The cabin, the tree, the hand and glasses, and the 40 pieces in the decorating catalog |
| `src/render/`, `src/shaders/` | The renderer: G-buffer, ray-traced lighting and reflections, denoising, temporal anti-aliasing, depth of field, the astigmatism effect, grading |
| `src/core.rs`, `src/core/` | The app without a window, so tests and screenshots run the real thing |
| `src/player.rs`, `src/camera.rs` | First-person walking and the free camera; neither can leave the room |
| `src/stations.rs` | What you can walk up to and use with E |
| `src/ui/` | Menus, the session card, the HUD, and the looks they can wear (`theme.rs`) |
| `src/audio.rs` | Synthesised fire crackle and weather sounds: wind, a breeze, snow tapping on the roof |

To add something to the decorating catalog, write a function in `src/scene/catalog.rs` that builds its model, and list it in `ITEMS`.

## Development

```bash
cargo test                      # everything, including tests that drive the real app off screen
cargo run --release -- --demo   # made-up sessions, and your saved room left alone
cargo run --release -- --measure
```

`--measure` opens the window, times a few seconds of frames, prints the frame rate and quits.

Screenshots come from the same code, without a window:

```bash
cargo run --release -- --shot out.png --view tree --hour 22 --weather clear --profile
cargo run --release -- --shot out.png --ui --first --feet -0.6,0,1.1 --look 0.6,1.3,-1.6 --glasses 1
```

`--profile` prints the GPU time of each render pass. The guide's numbered badges are added with `--annotate in.png out.png x,y,n …`.

With `--ui`, the shot runs the real app with made-up sessions, menus included. The guide's screenshots were taken at `--size 1440x900 --points 1440` with:

| Screenshot | Options |
| --- | --- |
| Session card | `--show 7` |
| Free camera menu | `--dock --panel sessions` |
| Lights, Settings | `--dock --panel lights`, `--dock --panel settings` |
| First person | `--first --feet 0.6,0,-0.35 --look 0.70,1.32,-1.62 --hold e --hold-for 14` |
| Tree menu | the same pose with `--hold e --hold-for 60 --frames 200 --points 1640` |
| Glasses | `--first --feet 1.2,0,-0.3 --look 3.0,1.2,-2.0 --glasses 0.62` (and `0`, `1`) |

`--theme <look>` picks one of the looks; the default is Frosted.

The app icon is made from `assets/icon-source.png` with `--make-icon assets/icon-source.png assets/icon.png`. It removes the black background, fits a clean rounded outline and adds the gold rim. `scripts/bundle.sh` turns `assets/icon.png` into the app's icon set.

There are a few things in wgpu's Metal backend to know about if you work on the renderer. Its acceleration-structure builds are not ordered with later submissions, so `src/render/scene.rs` waits after each build; without that wait, rays silently miss everything. The comments there explain more.

The Frosted look bundles two fonts from Google Fonts in `assets/fonts`: Mountains of Christmas by Tart Workshop (Apache License 2.0) and Fredoka by Milena Brandão and Hafontia (SIL Open Font License 1.1). Their licences sit beside them.

## Licence

MIT, © 2026 Pat Eason. See [LICENSE](LICENSE). The bundled fonts keep their own licences, listed above.
