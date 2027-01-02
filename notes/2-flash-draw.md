# 2-flash-draw: draw menus into the picture (M8.2, slice 4)

**New packages:** `ruffle_render` and `ruffle_render_wgpu` from our Ruffle, now at `1e71e648`, and with them `lru`, `naga-pixelbender` and `termcolor`. HANDOFF.md section 4 names Ruffle. **No OpenGL:** neither `cargo tree` for Linux and Windows nor `Cargo.lock` has `khronos-egl`, `glow` or `glutin`.

**Begins at** `claude/2-train13`. The first commit takes the three patches of `2-flash-crate` and removes what they made superfluous: `[patch]` for `flash-lso`, the second slash in `deny.toml`, and `classes_of_flash` in `build.rs`. No new patch for Ruffle is needed.

## Result

| Where | What |
|---|---|
| `f4_flash::Canvas` | The graphics card for movies, with the shaders of Ruffle. One for all menus |
| `f4_flash::Flash::open_on` | Opens a movie that one sees, with a size in pixels |
| `f4_flash::Flash::look` | `Drawn`: its texture (`Rgba8Unorm`, colors multiplied with how much they hide), and a version that changes with the pixels |
| `f4_render::menus::MenuPass` | `lay_over` puts menus and glasses over the picture. `on_glass` makes the picture of a glass, with shadow and glow. `on_monitor` makes the screen of the Pip-Boy or a terminal |
| `f4_render::menus::{Layer, Sheet, GlassView, Backdrop}` | What lies over the picture, as plain data |
| `f4_render::menus::part_of` | Where a menu is that has only a part of a picture |
| `f4_render::menus::ScreenLight` | How bright the screens of the Pip-Boy are, by the settings |
| `f4_render::menus::monitor::OldMonitor` | How an old monitor pulses, flickers, shakes and rolls over time |

**The color of the HUD needs no shader.** `f4_ui::objects::color` sets it in the movie, as the game does, and Ruffle draws it. In the original, the rectangles with colors only say where the glass is, and where backdrops are.

**Nothing is drawn twice.** Ruffle says each frame what the movie shows. `Sheet` in `draw.rs` keeps that, and compares it with what is in the texture. It draws when somebody calls `look`, so a menu that is not shown costs no drawing. Glass and the menus on a monitor are kept in the same way.

## What the caller has to do

In `crates/f4/src/view`, which is not mine, or wherever the frame is put together:

```rust
// Once, from the `Card`. The pass once for each format of the picture: that of `FinishPass::colors`.
let canvas = Canvas::new(&card.instance, &card.adapter, &card.device, &card.queue);
let pass = MenuPass::new(&card.device, SCREEN_FORMAT);
let glass = GlassPass::new(&card.device, &groups, &frame, SCREEN_FORMAT)?;
let (mut hud_glass, mut pip_boy) = (KeptGlass::default(), KeptMonitor::default());

// In each frame, after `Stack::let_go`. `look` puts its commands onto the card itself, so it comes
// before those of the picture are submitted.
let sheets_on = |surface| stack.drawn_on(surface, is_ready) /* each: */ .map(|name| {
    let Drawn { image, version } = movie_of(name).look()?;
    Some(Sheet { image, version, corner: [0, view.top] })
});

// 1. Before the world is drawn: the screen of the Pip-Boy, 876 x 700 (`f4_ui::pipboy::extra::Camera`).
let monitor = old_monitor.advance(seconds, &habits, &mut dice, |place| noise.at(place));
let effect = screens::pip_boy(size, &monitor, &colors, wears_power_armor);
let screen = pass.on_monitor(&mut commands, (&effects, [&scan, &vertical_scan]), &mut pip_boy,
    OnMonitor { sheets: &sheets_on(PipboyMenu), effect: Some(effect) }, size)?;

// 2. After `FinishPass::colors`, into its picture: first all glasses, and then the menus on the screen.
let hud = pass.on_glass(&mut commands, &glass, &mut hud_glass,
    OnGlass { sheets: &sheets_on(HUDScreenModel), panels: &panels, look }, size)?;
pass.lay_over(&mut commands, &picture, &[
    Layer::Glass(&hud, GlassView { opacity: look_of_hud.opacity, backdrops: &backdrops, ..Default::default() }),
    Layer::Screen(&pause_menu),
]);
```

- **Order.** The game draws its glasses after smooth edges, and then `Surface::Screen` in the order of the stack. So the HUD is below every menu on the screen, whatever its depth says. Among glasses: `HUDScreenModel`, then `FlatScreenModel`. Both have the same priority in the original, where the order of their making decides, which I did not follow up.
- **Areas of `f4_ui` become** `Panel { sides: [left, right], ends: [top, bottom], opacity: if shadow_has_alpha { alpha } else { 1.0 } }` from `colored_areas`, and `Backdrop` from `shaded_areas`: `left + width * part.left` and so on, `shade.color`, `has_gradient`. `f4-render` does not know `f4-ui`, so this belongs to the caller.
- **The screen on the arm.** `on_monitor` gives the texture. The shader of the geometry pass with `PIPBOY_SCREEN` wants it in slot 4, read smoothly, and constant 16 as (`fPipboyScreenGlassDepth`, `fPipboyScreenRefractionStrength`, `ScreenLight::reflected`, `ScreenLight::own`). `geometry_pass` has neither yet. For effects with `MENU_SCREEN` it is slot 6 and constant 22: 1 if colors are multiplied, 1 after smooth edges, opacity, brightness.
- **In power armor** the Pip-Boy is a model in front of the camera (`PADashPipboyScreen.nif`), without lines (`OldMonitor::has_lines`) and with the brightness `own_in_power_armor`. Slice 26 (models in menus) draws it.
- `f4_ui::pipboy::screen::Disturbance` is `OldMonitor::burst`, `shake` and `roll`, with the same two numbers. `Noise` is `f4_scene::wind::Noise`.
- Opening `Canvas` and the passes compiles shaders: do it while the game loads.

## Together with the other three of Flash

- **`2-flash-movie`** ends a frame with `render_no_draw` in its `run`. That has to become `render`: without a canvas it does the same. `Stage::set_view` can call `Player::set_viewport_dimensions`, and the texture gets the new size by itself.
- **`set_background_alpha`** has no effect while the window is `transparent`, which `begin` sets. A movie with a background needs another window mode and a color with that alpha.
- **`2-flash-files`** changes `Flash::open` too: its `open_with(path, contents, &shared)` and my `open_on` both become a call of `begin(path, contents, &shared, sheet)`. I tried this merge with `15d5df01` of it, and `f4-flash` compiles.

## Proof

`crates/f4-oracle/tests/drawing/menus.rs`, profile `base`, and `crates/f4-oracle/tests/menu_pictures.rs`, profile `exe`, for the two that ask the game:

| Test | What it shows |
|---|---|
| `glass_looks_as_with_the_games_shaders` | The pixels of `lay_over` against the game's two shaders for a glass and its backdrops (effects `40100004` and `48000004`), for seven glasses. They differ by 2 of 255 at most, as the game's picture is rounded after each shader |
| `old_monitors_flicker_the_same` | 64 monitors over 1,000 frames each against `OldScreenEffectControl`, bit for bit |
| `menus_have_the_same_part_of_a_picture` | Against `Interface3D::Renderer::SetViewport` |
| `movies_are_drawn_only_when_they_change` | Five menus: a picture that was kept up to date for 40 frames is the same as one that is drawn once at the end |
| `backdrops_have_their_own_color_and_gradient`, `menus_on_the_screen_lie_over_each_other` | Against arithmetic by hand |
| `what_stays_the_same_is_drawn_once` | Glass and monitor are made again only after a change |
| `what_menus_cost` | Measures, and that a still menu gives memory back |

**Pictures.** I looked at the HUD, Pip-Boy, main menu, terminal and workshop, with made-up content from the conversations of `experiments/ruffle`, drawn through `Sheet` and `MenuPass` with the game's shaders and textures. This was a trial outside of the repository, and no picture is kept. Fonts, icons, shadows, the green of the HUD, lines, glow and backdrops look as I know them. The owner has to see them beside the game.

**Planted errors:** 33, one after the other, and all are found now. Four were missed at first, all in `draw.rs`: a place that is not compared, a part of a movie that is forgotten or is not drawn anew, and a picture that gets other pixels. The three unit tests there were written for them, and two more menus were added to the one for movies.

### What it costs

`what_menus_cost`, for 1920 × 1080 pixels, without content, on 4 cores of a processor (`llvmpipe`). A graphics card draws many times faster, and the rest stays as it is.

In release:

| Menu | 60 frames with its opening | A frame | More for a picture that changed | Until it is drawn | The same picture again | Memory | If it stands still |
|---|---:|---:|---:|---:|---:|---:|---:|
| HUD | 276 ms | 0.37 ms | 2.2 ms | 84 ms | 0.07 ms | 64 MB | 14 MB |
| Pip-Boy | 79 ms | 0.08 ms | 0.9 ms | 28 ms | 0.07 ms | 64 MB | 14 MB |
| Main menu | 157 ms | 0.20 ms | 1.6 ms | 35 ms | 0.09 ms | 61 MB | 20 MB |
| Terminal | 66 ms | 0.02 ms | 0.7 ms | 24 ms | 0.06 ms | 56 MB | 14 MB |
| Workshop | 92 ms | 0.24 ms | 0.8 ms | 31 ms | 0.06 ms | 64 MB | 14 MB |

These are first pictures of a menu. The HUD is the first of all, for which shaders are made ready. "The same picture again" is the call that also gives memory back.

- **A menu that changes needs about 64 MB**, of which its picture is 8. The rest are textures for smooth edges that Ruffle needs on the way, each menu its own. `look` gives them back in the first frame without a change.
- The HUD is drawn nearly each frame without content: a bar pulses that another one hides, and nothing here sees that. With the game behind it, that bar is only shown with an enemy.
- Shapes that are fully clear are left out. The workshop makes one anew in each frame, and was drawn each time before.

## Decisions

- **Drawn when somebody looks**, not in `advance`. `Stack::drawn_on` says who is shown, and `f4-flash` need not know.
- **One shader of our own for all menus**, in place of the game's two and those of Scaleform. It gives the same pixels in one pass and needs no package of shaders. Glow, shadow and the lines of monitors are the game's shaders, which `2-dark-corners` made ready.
- **A glass multiplies colors with how solid they are a second time**, as the original does. So thin letters on it are a little thinner than on the screen.
- **No camera and no model for flat glasses.** The original draws them on a flat model (`HUDGlassFlat.nif`) in front of a camera. With its settings, that fills 99.9 percent of a screen of 16:9. Here it fills all of it, pixel by pixel.
- **The curve for flickering comes in as a function**, as `Noise` is in `f4-scene`, which is above the renderer.

## Rows for CHANGES.md

| What | In the original | Here | Who notices |
|---|---|---|---|
| The HUD and menus on glass | Lie on a model that is 0.1 percent smaller than the screen, so each pixel is mixed from its neighbors | Pixel by pixel | Letters are a little sharper |
| The same on screens that are not 16:9 or 16:10 | The model keeps its shape, and a menu as wide as the screen is squeezed into it | They fill the screen. Read from the code, not seen in the game | Who has a wide screen |
| Backdrops of several colors in one menu | All have the color of the first | Each has its own | Hardly anybody |
| A backdrop with a gradient beside another one | The gradient also fades the other one at the same height | Only its own | Hardly anybody |
| A single backdrop | Its edge is cut off at a pixel | As soft as those of several | Nobody |
| A menu that stays the same | Is drawn in each frame | Is drawn once | Nobody, but it costs less |

## Not tested

- On a graphics card, on Windows, or beside the running game. The pictures of the HUD and others have to be compared there.
- Blend modes of a movie against the world behind it, such as adding light: each menu is mixed in its own texture first. In the original, those on the screen are drawn right into the picture. None of the five menus showed a difference that I could see.
- In my trial, the second line of a terminal's header lay under the line below it, and its text stopped while it was typed. `2-flash-scripts` has patches for the time of text and compares terminals. Look at it again with them.
- `part_of` with shares outside of 0 to 1.
- Movies with Stage3D or shaders of their own are drawn in each frame. No menu has them.
- How long a picture takes with 4K, and many menus at once.

## Ledger

None of these rows was in the brief. `2-ui-stack` left those of drawing to "whoever draws movies", and `2-dark-corners` left `OldScreenEffectControl`.

```bash
T=crates/f4-oracle/tests/drawing/menus.rs
G=crates/f4-oracle/tests/menu_pictures.rs
cargo xtask mark ported "f4_render::menus::monitor::OldMonitor::advance $G::old_monitors_flicker_the_same" 0x1401e2570
cargo xtask mark ported "f4_render::menus::monitor::OldMonitor::default $G::old_monitors_flicker_the_same" 0x1401e24d0
cargo xtask mark ported "f4_render::menus::part_of $G::menus_have_the_same_part_of_a_picture" 0x140ae6c80
cargo xtask mark ported "f4_render::menus::MenuPass::lay_over $T::menus_on_the_screen_lie_over_each_other" 0x142043980 0x142043a80
cargo xtask mark ported "f4_flash::flash::Flash::look $T::movies_are_drawn_only_when_they_change" 0x14210f450 0x14204d9c0
cargo xtask mark crate "ruffle_render_wgpu" 0x14204d890 0x14204d8e0 0x14204d910 0x14204d990
```

Of `Interface3D::Renderer`, parts are answered here (`RenderMain`: backdrops, `RenderPrepassesAndMenus` and `DrawPostFX`: glass and monitor), but its models are not. So its rows stay `todo` for slice 26.

## Slices that should follow

1. **Connect it** in `f4 view`, as above, when `2-flash-movie` is merged. Small.
2. **The screen on the arm** in `geometry_pass`: slot 4 and constant 16. Small.
3. **Models in menus** (slice 26 of `2-map-interface`), among them the Pip-Boy in power armor.
4. If memory gets tight: one pool of textures for all menus, in `Descriptors` of our Ruffle. Each `WgpuRenderBackend` has one of its own (`texture_pool`).

## For other files

- HANDOFF.md, section 6, "Crates": `f4-flash` also draws.
- PROGRESS.md: slice 4 of M8.2 is done, but for connecting it.

**Run:** `cargo fmt --all --check`, `xtask tidy`, `xtask ledger`, clippy with `-D warnings` for all targets, and all tests without the game in debug (2,320 pass). With the game: `drawing::menus` and `flash` in debug and release, and `movies_are_drawn_only_when_they_change` with all menus (`F4_ALL_MENUS`, 25 seconds in debug). Of the other 45 tests of `drawing`, 38 pass in release. Seven ended without what they look for: they need meshes or plugins, which the brief does not name. `cargo deny` is not on this machine, and CI ran it. Profiles: exe, base, and dlc for `flash`.

**Checked against the skill rust-port:** `api-`, `type-`, `name-`, `err-`, `own-`, `num-`, `doc-`, `test-`, `proj-`, `lint-`, `pat-`, `mem-` and `anti-`. Repaired: a type parameter with a long name, types and a function of the tests that were too complex, and errors that the tests missed (above). Left aside: `test-integration-dir` for the device in the tests of `draw.rs`, as `Sheet` is private to its crate; `api-types-send`, as a player is bound to its thread; `pat-exhaustive-enum` in the comparison of two commands, where `_` stands for pairs of different kinds and for what cannot be compared. A new kind is then drawn each time, which is right but slow.
