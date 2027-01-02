//! Draws menus with things in them, without a window: `pictures <folder> [<menu>]`.
//!
//! `VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json` chooses the driver that needs no graphics card. Pictures of the
//! game never go into this repository.

use std::{fs::File, path::Path, time::Instant};

use f4_oracle::{
    player::{Controls, Opening, Script, Step},
    scaleform::{Files, MENUS, SCREEN, scripts},
};
use ruffle_core::swf::Color;
use ruffle_experiment::{
    Movie,
    both::with_scaleform,
    canvas,
    mods::{FallUi, GAME, Mods},
};

/// Most menus are in front of the world, or of a picture that the game draws.
const BACKGROUND: Color = Color { r: 40, g: 48, b: 56, a: 255 };

fn main() {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let [folder, chosen @ ..] = &arguments[..] else { return println!("pictures <folder> [<menu>]") };
    let plain = |menu| Script { menu, opening: Opening::default(), steps: vec![Step::Frames(60), Step::Look] };
    let drawings = [
        ("HUD", scripts::hud(), false),
        ("HUD-FallUI", scripts::hud(), true),
        ("Pip-Boy", scripts::pipboy(Controls::MouseAndKeyboard), false),
        ("Saves", scripts::saves(), false),
        ("Container", scripts::container(), false),
        ("Main", plain("MainMenu"), false),
        ("Loading", plain("LoadingMenu"), false),
    ];
    for (name, script, is_fallui) in drawings {
        if chosen.is_empty() || chosen.iter().any(|chosen| chosen == name) {
            let mods = is_fallui.then(|| Mods::fallui(&FallUi { layout: None, has_framework: false }));
            let files = mods.as_ref().map_or_else(|| Files::open(&GAME), |mods| mods.files.clone());
            draw(Path::new(folder), name, &script, &files);
        }
    }
}

/// Draws a menu each time that a script looks at it.
fn draw(folder: &Path, name: &str, script: &Script, files: &std::sync::Arc<Files>) {
    let menu = MENUS.iter().find(|menu| menu.name == script.menu).expect("the menu is in the list");
    let functions = with_scaleform(files, |scaleform| scaleform.functions(menu).to_vec());
    let canvas = canvas().expect("there is a graphics device");
    let mut movie = Movie::open_menu(files, menu, &functions, &script.opening, Some(canvas)).expect("the menu opens");
    let mut looks = 0;
    for step in &script.steps {
        movie.step(step);
        if *step == Step::Look {
            let start = Instant::now();
            let picture = movie.picture(BACKGROUND).expect("the movie has a canvas");
            println!("{name}-{looks}: {:?}", start.elapsed());
            write(&folder.join(format!("{name}-{looks}.png")), &picture);
            looks += 1;
        }
    }
}

fn write(path: &Path, pixels: &[u8]) {
    let file = File::create(path).expect("the folder is there");
    let mut encoder = png::Encoder::new(file, SCREEN[0], SCREEN[1]);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header().and_then(|mut writer| writer.write_image_data(pixels)).expect("a file can be written");
}
