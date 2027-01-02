//! What Ruffle draws, against where the game's player has things. The game's player draws nothing in tests, so that there
//! are no pictures of its own to compare with.

use f4_oracle::{
    player::{Data, Shown, Step},
    scaleform::{Files, MENUS, SCREEN, scripts},
};
use ruffle_core::swf::Color;
use ruffle_experiment::{
    Movie,
    both::{Both, with_scaleform},
    canvas,
    mods::GAME,
};

/// A text on the screen: where it can be, and what it says.
#[derive(Debug)]
struct Text {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
    words: String,
}

/// The texts that the game's player shows, by what is there and how wide and high the movie says it is.
fn texts(both: &mut Both) -> Vec<Text> {
    let mut found = Vec::new();
    let shown = both.game.shown().unwrap();
    for thing in &shown.children {
        collect(both, thing, &thing.name, [0.0, 0.0, 1.0, 1.0], &mut found);
    }
    found
}

/// `outer` is where the thing around begins, and how large it is drawn.
fn collect(both: &mut Both, thing: &Shown, path: &str, outer: [f64; 4], found: &mut Vec<Text>) {
    let place = thing.place;
    if !thing.is_visible || place.alpha < 1.0 || place.rotation != 0.0 {
        return;
    }
    let [left, top, scale_x, scale_y] = outer;
    let here = [left + place.x * scale_x, top + place.y * scale_y, scale_x * place.scale_x, scale_y * place.scale_y];
    if let Some(words) = thing.text.as_ref().filter(|words| !words.trim().is_empty()) {
        let sizes = ["width", "height"].map(|size| both.game.variable(&format!("{path}.{size}")));
        // Things without a name cannot be asked.
        if let [Some(Data::Number(width)), Some(Data::Number(height))] = sizes {
            let [left, top, ..] = here;
            found.push(Text { left, top, width: width * scale_x, height: height * scale_y, words: words.clone() });
        }
    }
    for child in &thing.children {
        collect(both, child, &format!("{path}.{}", child.name), here, found);
    }
}

/// How many pixels of a picture are as white as a text of the HUD, within the box of one.
fn white_pixels(picture: &[u8], text: &Text) -> usize {
    let [width, height] = SCREEN.map(|size| size as usize);
    let end = |start: f64, size: f64, most: usize| ((start + size).max(0.0) as usize).min(most);
    let (columns, rows) = (text.left.max(0.0) as usize..end(text.left, text.width, width), text.top.max(0.0) as usize);
    (rows..end(text.top, text.height, height))
        .flat_map(|row| columns.clone().map(move |column| (row * width + column) * 4))
        .filter(|&start| picture[start..start + 3].iter().all(|&color| color > 240))
        .count()
}

#[test]
#[ignore = "needs the game's executable and files, and a driver for Vulkan"]
fn texts_of_the_hud_are_drawn_where_the_game_has_them() {
    const BACKGROUND: Color = Color { r: 40, g: 48, b: 56, a: 255 };
    const MESSAGE: &str = "Stimpak added.";

    let files = Files::open(&GAME);
    let script = scripts::hud();
    let menu = MENUS.iter().find(|menu| menu.name == script.menu).unwrap();
    with_scaleform(&files, |scaleform| {
        let functions = scaleform.functions(menu).to_vec();
        let mut both = Both::open_menu_with(scaleform, &files, menu, &script.opening).unwrap();
        both.ruffle = Movie::open_menu(&files, menu, &functions, &script.opening, Some(canvas().unwrap())).unwrap();
        let mut message = None;
        for step in &script.steps {
            both.step(step);
            if *step != Step::Look {
                continue;
            }
            let texts = texts(&mut both);
            let picture = both.ruffle.picture(BACKGROUND).unwrap();
            for wanted in ["012", "087", "HP"] {
                assert!(texts.iter().any(|text| text.words == wanted), "{wanted}: {texts:?}");
            }
            for text in &texts {
                let count = white_pixels(&picture, text);
                assert!(count > 5 * text.words.len(), "{text:?} has only {count} white pixels");
            }
            match message {
                None => message = texts.into_iter().find(|text| text.words == MESSAGE),
                // It is gone at the second look, and nothing is left of it.
                Some(ref gone) => assert_eq!(white_pixels(&picture, gone), 0),
            }
        }
        assert!(message.is_some());
    });
}
