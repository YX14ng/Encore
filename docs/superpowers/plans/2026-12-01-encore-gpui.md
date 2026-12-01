# Encore on GPUI Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Move Encore's interface from iced 0.14 to GPUI without losing a feature, keeping the program building and tested at every commit.

**Architecture:** First the app logic stops depending on iced (phase A, on `main`): its own `Effect` instead of `iced::Task`, its own color, picture, animation and size types, and a `Wants` description of the timers and keys it needs. Then a second front-end on GPUI grows beside the iced one behind a cargo feature (phase B, branch `gpui`), screen by screen, each checked by a headless screenshot. When it has every screen, GPUI becomes the only front-end (phase C) and ships as 0.10.0.

**Tech Stack:** Rust 2024; `gpui-pre` =0.3.12 and `gpui-pre-platform` =0.3.12 (features `wayland`, `x11`); `gpui-component` =0.10.0 and `gpui-kit-assets` =0.10.0; tokio for the work that rustypipe, reqwest and the processes need.

**Spec:** the analysis of 2026-11-30/12-01 in the conversation (no separate doc) and the prototype on branch `gpui-prototype` (`prototypes/gpui/`), which proved: drawing headless with text and images, a tokio task answering into a GPUI view, BGRA video frames as `RenderImage`s freed with `App::drop_image`.

## Global Constraints

- Pinned versions at least two weeks old: `gpui-pre` 0.3.12 (2026-11-09), `gpui-component` 0.10.0 (2026-11-16). Never `^`; always `=`.
- `gpui-pre-platform` must enable `wayland` and `x11`: without them Linux has no windows and a no-op text system.
- `scripts/check.sh` passes before every commit, run alone. One commit per type of change. No `println!`. Files 200–400 lines, 800 at most.
- UI text, code and commits in English; translations through `rust-i18n` as today (`t!`).
- Tests never touch real user data (`platform::test_root`), never open a window on the user's desktop: GPUI tests use `HeadlessAppContext` with `gpui_platform::current_headless_renderer`.
- No credentials in code. Windows keeps building in CI.

## Review Focus

- Typing in a GPUI text field while Encore rewrites its value (a picked suggestion, a cleared search): the cursor and the text stay where the user put them; only a value that differs is pushed into the field.
- Encore at rest (paused, nothing animating) draws nothing and wakes at most once a second, as the iced front-end does (`Wants::frames == FrameRate::Idle`).
- A video played for a whole song frees every frame on the GPU (`drop_image`); memory after a five-minute video stays within 20 MB of where it started.
- Shortcuts (↑/↓ volume, Space, ←/→) never fire while a text field has the focus; Escape closes, in order, the song menu, the immersive view, the now playing page.
- HiDPI (scale 2): covers and the blurred backdrop are sharp, the 16:9 video keeps its shape.

---

## Phase A — the logic stops depending on iced (on `main`)

Every task here leaves Encore working exactly as before; the iced front-end turns the new types into iced's at its edge.

### Task A1: `Effect` instead of `iced::Task`

**Files:**
- Create: `src/effect.rs`, `src/effect/iced.rs` (the iced edge)
- Modify: every file that returns `Task<Message>` outside views (list in the 2026-12-01 survey: `update/*`, `online/*`, `offline/*`, `playlists/mod.rs`, `rating.rs`, `renewal.rs`, `explore/mod.rs`, `lyrics_translation.rs`, `navigation.rs`, `song_menu/act.rs`, `together/follow.rs`, `shortcuts.rs`, `main.rs`)
- Test: `src/effect.rs` (`mod tests`)

**Interfaces:**
- Produces, in `crate::effect`:
  - `pub enum Effect { None, Batch(Vec<Effect>), Future(BoxFuture<'static, Message>), Detached(BoxFuture<'static, ()>), Window(WindowOp), CopyText(String), ScrollToTop(ScrollId), UnlessTyping(Box<Message>) }`
  - `pub enum WindowOp { FullScreen(bool), EnterMini, LeaveMini(Size) }` (`EnterMini` answers `Message::MiniEntered(Size)`: the window id leaves the message)
  - `pub enum ScrollId { Results, Collection }`
  - `Effect::none()`, `Effect::done(Message)`, `Effect::perform(fut, impl FnOnce(T) -> Message + Send + 'static)`, `Effect::future(fut)`, `Effect::batch(impl IntoIterator<Item = Effect>)` (flattens and drops `None`s), `Effect::discard(fut)`, `Effect::units(&self) -> usize` (futures and operations, as `Task::units` counted)
  - iced edge: `pub fn into_task(effect: Effect) -> iced::Task<Message>`; `UnlessTyping` uses the `AnyFocused` operation moved here from `shortcuts.rs`.

- [ ] **Step 1: Write the failing tests** `batch_flattens_and_drops_nones` (`Effect::batch([none, batch([done(Next), none]), done(Previous)]).units() == 2`), `perform_maps_the_answer` (run the future with `futures::executor::block_on`, expect `Message::Next`).
- [ ] **Step 2: Run** `cargo test effect::` — fails, no module.
- [ ] **Step 3: Implement `Effect`** and `into_task`; replace `Task<Message>`/`Task::` in the logic files; `App::update` returns `Effect`; `main.rs` wraps `update` with `effect::iced::into_task`.
- [ ] **Step 4: Run** `scripts/check.sh` — the 279 tests pass (the `.units()` asserts in `shortcuts.rs` and `renewal.rs` keep their numbers).
- [ ] **Step 5: Commit** `refactor: give the app logic an effect type of its own`

### Task A2: colors, sizes and scroll deltas of Encore's own

**Files:**
- Modify: `src/theme.rs` (palette), `src/themes.rs`, `src/mock.rs`, `src/layout.rs`, `src/main.rs` (`Message::WindowResized`, `VolumeScrolled`, `MiniEntered`), `src/artist_links.rs`
- Create: `src/geometry.rs` (`Size`), color in `src/theme/color.rs` if `theme.rs` passes 400 lines

**Interfaces:**
- Produces: `theme::Rgba { r: f32, g: f32, b: f32, a: f32 }` with `Rgba::from_rgb8`, `with_alpha`, and the iced edge `impl From<Rgba> for iced::Color`; `geometry::Size { width: f32, height: f32 }`; `Message::VolumeScrolled(f32)` in lines (pixels / 40); `Message::MiniEntered(Size)`.

- [ ] **Step 1: Test** `cover_color_is_rgba`: `themes::cover_color(bytes_of_a_red_png)` returns an `Rgba` with `r > 0.8`.
- [ ] **Step 2: Implement**; the palette functions return `Rgba`, views convert with `.into()`.
- [ ] **Step 3: Run** `scripts/check.sh`. **Commit** `refactor: keep colors and sizes in Encore's own types`

### Task A3: `Picture` instead of `image::Handle`

**Files:**
- Create: `src/picture.rs`
- Modify: `src/backdrop.rs`, `src/song.rs`, `src/online/mod.rs` (image cache), `src/playlists/covers.rs`, `src/playlists/mod.rs`, `src/themes.rs`, views that build `image(...)`

**Interfaces:**
- Produces: `#[derive(Clone)] pub struct Picture { id: u64, source: Source }`, `enum Source { Encoded(Arc<[u8]>), File(Arc<Path>), Rgba { width: u32, height: u32, pixels: Arc<[u8]> } }`; `Picture::encoded(Vec<u8>)`, `Picture::file(PathBuf)`, `Picture::rgba(w, h, Vec<u8>)`, `Picture::id()`. The id is unique per `Picture` and kept by clones.
- iced edge: `picture::iced::handle(&Picture) -> image::Handle`, cached in a `HashMap<u64, Handle>` (thread-local), so a picture keeps one iced id and iced's cache keeps working; entries go when `Picture`s drop (a `Drop` on an inner `Arc` token removes its id).

- [ ] **Step 1: Test** `clones_share_the_id` and `handle_is_the_same_for_the_same_picture` (two calls return handles with equal `id()`).
- [ ] **Step 2: Implement** and move the state to `Picture`.
- [ ] **Step 3: Run** `scripts/check.sh`. **Commit** `refactor: hold pictures in a type of Encore's own`

### Task A4: the lyrics glide without iced's `Animation`

**Files:** Create `src/glide.rs`; modify `src/lyrics.rs:149`, `src/update/lyric_scroll.rs:121`.

**Interfaces:** Produces `pub struct Glide { from: f32, to: f32, started: Instant, duration: Duration }` with `Glide::at_rest(value)`, `go_to(&mut self, to, now)`, `value(&self, now) -> f32` (ease-out cubic, 500 ms as today), `is_moving(&self, now) -> bool`.

- [ ] **Step 1: Test** `glides_to_the_target`: value at start = from, at 250 ms strictly between, at 500 ms = to, `is_moving` false after.
- [ ] **Step 2: Implement**, replace `Animation<f32>`. **Run** `scripts/check.sh`. **Commit** `refactor: scroll the lyrics with an easing of Encore's own`

### Task A5: `Wants` describes timers and keys; streams use `futures`

**Files:** Create `src/wants.rs`; modify `src/view.rs:377-443` (subscription becomes the iced edge of `Wants`), `src/media_keys.rs`, `src/discord.rs`, `src/together/{mod,host,guest}.rs` (`iced::futures` → `futures`, `iced::stream::channel` → a `futures::channel::mpsc` stream built by a helper in `src/streams.rs`).

**Interfaces:** Produces `pub struct Wants { pub frames: FrameRate, pub tick: bool, pub escape: Option<Message> }`, `pub enum FrameRate { Idle, Quarter, Song, Display }` (250 ms, 33 ms, every displayed frame) and `App::wants(&self) -> Wants`; streams `media_keys::events()`, `discord::events()`, `together::events(&Together)` return `impl Stream<Item = Message> + Send`.

- [ ] **Step 1: Tests** `at_rest_nothing_runs` (paused, no page: `frames == Idle`, `tick == false`), `immersive_escape_leaves_it` (`escape == Some(ExitImmersive)`), `sliding_lyrics_want_every_frame`.
- [ ] **Step 2: Implement**; iced's `subscription()` reads only `wants()`. **Run** `scripts/check.sh`. **Commit** `refactor: describe the timers and keys the app needs`

Phase A ends with a check and a push of `main`; no release (nothing changes for the user).

## Phase B — a GPUI front-end beside the iced one (branch `gpui`)

### Task B1: two front-ends behind features

**Files:** `Cargo.toml` (features `iced` default, `gpui`; deps optional), `src/main.rs`, `src/ui_iced/mod.rs` (main loop moved from `main.rs`), `src/ui_gpui/mod.rs`, `.github/workflows/release.yml` (job `check-gpui`: `cargo check --no-default-features --features gpui`).

**Interfaces:** `compile_error!` when both or neither feature is on. iced views stay where they are, gated `#[cfg(feature = "iced")]`; GPUI views live in `src/ui_gpui/<area>.rs`.

- [ ] Build both: `cargo test` and `cargo test --no-default-features --features gpui` (only logic tests run there). **Commit** `build: let Encore build with an iced or a GPUI front-end`

### Task B2: the GPUI shell

**Files:** Create `src/ui_gpui/{mod.rs,shell.rs,runtime.rs,keys.rs,testing.rs}`.

**Interfaces:**
- `pub struct Shell { app: App, fields: Fields, lists: Lists, tokio: tokio::runtime::Handle }` implementing `Render`.
- `Shell::send(&mut self, message: Message, window: &mut Window, cx: &mut Context<Shell>)`: `app.update(message)` then `runtime::run(effect, window, cx)`.
- `runtime::run`: `Future` → `tokio.spawn` + `cx.spawn_in(window, …)` sending the answer back with `send`; `Window(FullScreen)` → `window.toggle_fullscreen()`; `EnterMini`/`LeaveMini` → `window.resize` + always-on-top; `CopyText` → `cx.write_to_clipboard`; `ScrollToTop` → the list's `UniformListScrollHandle`; `UnlessTyping(m)` → `send(*m)` only when no `InputState` of `Fields` is focused.
- `Wants` → one timer task restarted when `wants()` changes (`Idle` 1 s, `Quarter` 250 ms, `Song` 33 ms, `Display` via `window.request_animation_frame()`); streams from A5 drained by `cx.spawn`.
- `keys.rs`: actions `PlayPause`, `VolumeUp`, `VolumeDown`, `SeekBack`, `SeekForward`, `Escape` bound in a `"Encore"` key context that text fields do not carry.
- `testing.rs`: `pub fn headless() -> HeadlessAppContext`, `pub fn shot(cx, window, name) -> RgbaImage` saving to `$ENCORE_SHOTS` (default `std::env::temp_dir()/encore-shots`).

- [ ] **Step 1: Tests** `an_effect_answers_into_the_app` (send `Message::Search` with a stub client → `SearchFinished` arrives), `escape_closes_the_menu_first`, `volume_keys_wait_while_typing`.
- [ ] **Step 2: Implement.** **Run** both test commands. **Commit** `feat: run the app logic in a GPUI window`

### Task B3: theme, icons, pictures

**Files:** `src/ui_gpui/{look.rs,icons.rs,pictures.rs}`.

**Interfaces:** `look::apply(cx)` maps `theme::palette()` onto `gpui_component::Theme` and Inter; `icons::icon(name) -> Svg` reading `assets/icons` through an `AssetSource` that chains `gpui_kit_assets::Assets`; `pictures::image(&Picture) -> ImageSource` (`Encoded` → `Arc<gpui::Image>` cached by id, `File` → path, `Rgba` → `Arc<RenderImage>` cached by id, BGRA swizzle once) and `pictures::forget(id, cx)` calling `drop_image`.

- [ ] Test `the_same_picture_is_the_same_source` and a headless shot of a sample cover and icon. **Commit** `feat: draw Encore's theme, icons and covers with GPUI`

### Tasks B4–B11: the screens

One task per area; each ports the iced view functions of the listed files to `src/ui_gpui/<area>.rs` (same names, `fn view(app: &App, cx: &mut Context<Shell>) -> impl IntoElement`), sends the same `Message`s, and adds a headless screenshot test named `draws_<area>` that saves `<area>.png`. The implementer compares each shot with the iced snapshot of the same state (`~/.cache/encore-ref`, `snapshot_tests.rs`) and fixes differences in spacing, colors and text before committing.

| Task | Area | iced files |
|---|---|---|
| B4 | window frame: top bar, sidebar, layout, toasts, banners | `view.rs`, `top_bar.rs`, `sidebar.rs`, `layout.rs` |
| B5 | player bar, volume, mini player | `player.rs`, `volume.rs`, `mini_player.rs`, `artist_links.rs` |
| B6 | home, explore, genre | `home.rs`, `explore/view.rs` |
| B7 | search with suggestions (text field sync: `Fields::search`) | `search.rs` |
| B8 | collection, artist, library, long lists (`uniform_list`) | `collection.rs`, `artist.rs`, `library.rs`, `song_order.rs`, `virtual_list.rs` |
| B9 | song menu, playlist dialogs, context area | `song_menu/mod.rs`, `playlists/view.rs`, `context_area.rs` |
| B10 | now playing, queue, lyrics (focus and glide) | `now_playing.rs`, `queue_view.rs`, `lyrics.rs`, `lyrics_focus.rs` |
| B11 | immersive, visualizer, video (BGRA frames, `drop_image`) | `immersive.rs`, `visualizer.rs`, `video/mod.rs` |
| B12 | settings, audio, plugins, account, together, updater | `settings_view.rs`, `audio_view.rs`, `plugins.rs`, `together/view.rs`, `updater/mod.rs`, `scrobbler.rs` |

Each task: tests `draws_<area>` plus one interaction test (a `simulate_click` on its main control asserts the `App` state the message leads to). **Commit** `feat: draw <area> with GPUI` per task. B11 adds `video_frames_are_freed`: 300 frames through `Playback` leave `pictures` with one cached frame. B7 adds `a_picked_suggestion_keeps_the_cursor`.

## Phase C — GPUI only, 0.10.0

### Task C1: remove the iced front-end

**Files:** delete `src/ui_iced/`, iced views and `#[cfg(feature = "iced")]` code, `src/video/screen.rs`, `src/video/yuv.wgsl` (video goes back to BGRA, see B11), `src/gpu.rs` if `gpui_wgpu` ignores `WGPU_BACKEND` (check `gpui-pre-wgpu` instance creation; keep it if it reads the variable); drop the `iced` dependency and features.

- [ ] `scripts/check.sh` passes; `cargo tree -i iced` finds nothing. **Commit** `refactor: draw Encore with GPUI only`

### Task C2: packages, CI, docs, release

**Files:** `.github/workflows/release.yml` (Ubuntu/Fedora/Arch: `libxkbcommon-x11`, `libwayland`, `vulkan` loader, `fontconfig`; Windows unchanged), `packaging/arch/PKGBUILD` depends, `Cargo.toml` deb/rpm deps, `README.md`, `docs/FEATURES.md`, `THIRD_PARTY.md` (GPUI and gpui-component, Apache-2.0), metainfo 0.10.0.

- [ ] A `gh workflow run release.yml --ref gpui` builds every platform green.
- [ ] **Gate:** the user runs the 0.10.0 build from the branch on their desktop (memory, CPU, every screen, video, Wayland) before the tag.
- [ ] Merge to `main`, tag `v0.10.0`, Arch package bump. **Commits** `build: …`, `docs: …`, `chore: release 0.10.0`.
