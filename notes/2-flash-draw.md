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
- **`2-flash-files`** changes `Flash::open` too: its `open_with(path, contents, &shared)` and my `open_on` both become a call of `begin(path, contents, &shared, sheet)`. I tried this merge, and the result compiles up to `f4-flash`.

## Proof

`crates/f4-oracle/tests/drawing/menus.rs`, profiles `exe` and `base`:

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

TODO-TABLES
