//! The game's fonts. Its movies name them by what they are for, such as `$MAIN_Font`, and `FontConfig.txt` says which
//! font of which movie that is.

use f4_oracle::scaleform::Files;
use ruffle_core::{
    Player,
    backend::ui::FontDefinition,
    swf::{self, CharacterId, Font2, FontFlag, SwfStr, Tag, UTF_8},
};

const CONFIG: &str = r"Interface\FontConfig.txt";

/// A name that movies use, and what it stands for.
struct Alias<'a> {
    name: &'a str,
    family: &'a str,
    style: &'a str,
}

/// Gives a player the fonts that the game gives to Scaleform. Without them it has none at all.
pub fn give_fonts(player: &mut Player, files: &Files) {
    let Some(config) = files.read(CONFIG) else { return };
    let config = String::from_utf8_lossy(&config);
    let quoted = |line: &'_ str| -> Vec<String> { line.split('"').skip(1).step_by(2).map(str::to_owned).collect() };
    let lines = || config.lines().map(str::trim);

    let libraries = lines().filter(|line| line.starts_with("fontlib")).filter_map(|line| quoted(line).pop());
    let libraries: Vec<_> = libraries
        .filter_map(|path| files.read(&path))
        .filter_map(|movie| swf::decompress_swf(&movie[..]).ok())
        .collect();
    let libraries: Vec<_> = libraries.iter().filter_map(|movie| swf::parse_swf(movie).ok()).collect();

    let fonts = || libraries.iter().flat_map(|movie| &movie.tags).filter_map(as_font);
    for font in fonts() {
        player.register_device_font(FontDefinition::SwfTag(font.clone(), UTF_8));
    }
    for line in lines().filter(|line| line.starts_with("map")) {
        let names = quoted(line);
        let [name, family] = &names[..] else { continue };
        let alias = Alias { name, family, style: line.rsplit(char::is_whitespace).next().unwrap_or_default() };
        let found = libraries.iter().find_map(|movie| alias.find(&movie.tags));
        if let Some(font) = found {
            let mut font = font.clone();
            font.name = SwfStr::from_utf8_str(alias.name);
            // The name says the style already.
            font.flags.remove(FontFlag::IS_BOLD);
            player.register_device_font(FontDefinition::SwfTag(font, UTF_8));
        }
    }
}

impl Alias<'_> {
    fn find<'a>(&self, tags: &'a [Tag<'a>]) -> Option<&'a Font2<'a>> {
        let is_bold = self.style.eq_ignore_ascii_case("Bold");
        let fonts = || tags.iter().filter_map(as_font);
        let is_named = |font: &&Font2| text(font.name) == self.family;
        // Some fonts have this name only in full, with the style behind it.
        let full_name = format!("{} {}", self.family, self.style);
        fonts()
            .find(|font| is_named(font) && font.flags.contains(FontFlag::IS_BOLD) == is_bold)
            .or_else(|| fonts().find(is_named))
            .or_else(|| fonts().find(|font| name_in_full(tags, font.id) == Some(&*full_name)))
    }
}

fn as_font<'a>(tag: &'a Tag<'a>) -> Option<&'a Font2<'a>> {
    match tag {
        Tag::DefineFont2(font) => Some(font),
        _ => None,
    }
}

fn name_in_full<'a>(tags: &'a [Tag<'a>], font: CharacterId) -> Option<&'a str> {
    tags.iter().find_map(|tag| match tag {
        Tag::DefineFontName { id, name, .. } if *id == font => Some(text(name)),
        _ => None,
    })
}

fn text(text: &SwfStr) -> &str {
    str::from_utf8(text.as_bytes()).unwrap_or_default().trim_end_matches('\0')
}
