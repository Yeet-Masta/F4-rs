//! Textures of the owner's `Data` folder.

use f4_formats::texture::Texture;
use f4_oracle::data::check_archived;

#[test]
#[ignore = "needs the game's files"]
fn every_texture_can_be_read() {
    let count = check_archived(".dds", |entry, contents| {
        let texture = match &entry.texture {
            Some(about) => Texture::from_archive(about, contents),
            None => Texture::read(&contents),
        };
        texture.map(drop).map_err(|error| error.to_string())
    });
    assert!(count >= 41_595, "only {count} textures");
}
