//! What covers land: textures, grass and trees, and materials for cover.

use f4_formats::plugin::Tag;
use f4_forms::{
    Form,
    landscape::{Grass, GroundTexture, Tree},
    material::CoverMaterial,
};
use f4_oracle::records::GameForm;

use crate::{
    Special, compare, compare_one, field, list,
    models::{same_model, same_swapped_model},
    raw, shown, text,
};

pub const SPECIAL: Special = Special::NONE;

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn landscape_means_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    compare::<GroundTexture>(&[], &[], true, |ours, theirs| unsafe {
        let GroundTexture { textures, material, friction, restitution, specular_exponent, grasses } = &ours.data;
        assert_eq!([raw(*textures), raw(*material)], [theirs.get(0x20), theirs.get::<u64>(0x30)]);
        assert_eq!(([*friction, *restitution], *specular_exponent), (theirs.get(0x28), theirs.get(0x38)));
        let theirs: Vec<_> = list(theirs, 0x40).iter().map(|grass| grass.address as u32).collect();
        assert_eq!(grasses.iter().map(|grass| grass.id.0).collect::<Vec<_>>(), theirs);
    });
    compare::<Grass>(&[b"MODL", b"MODT"], &[], false, |ours, theirs| unsafe {
        let ours = &ours.data;
        same_model(&ours.model, theirs, 0x68);
        let [least, greatest] = ours.slopes;
        assert_eq!([ours.density, least, greatest], theirs.get::<[u8; 3]>(0x98));
        assert_eq!((ours.water_distance, ours.water), (theirs.get(0x9c), theirs.get(0xa0)));
        let ranges = [ours.position_range, ours.height_range, ours.color_range, ours.wave_period];
        assert_eq!((ranges.map(f32::to_bits), ours.flags), (theirs.get(0xa4), theirs.get(0xb4)));
    });
    let rare = [b"SNAM", b"PFIG", b"MODS", b"MODC", b"MODD"];
    let same_tree = |ours: &Form<Tree>, theirs: &GameForm| unsafe {
        let ours = &ours.data;
        assert_eq!(shown(&ours.title), text(theirs, 0xb0));
        same_swapped_model(&ours.model, theirs, 0x68);
        assert_eq!([raw(ours.harvest_sound), raw(ours.product)], theirs.get::<[u64; 2]>(0xc0));
        assert_eq!((ours.chances, ours.movement.numbers().map(f32::to_bits)), (theirs.get(0xd0), theirs.get(0xd8)));
    };
    compare::<Tree>(&[b"MODL", b"MODT"], &rare, false, same_tree);
    // Its numbers are only read if there are all of them.
    for size in [0, 44, 48, 52] {
        compare_one(131, &field(Tag(*b"CNAM"), &vec![1; size]), same_tree);
    }
    let same_cover = |ours: &Form<CoverMaterial>, theirs: &GameForm| unsafe {
        let ours = &ours.data;
        same_model(&ours.model, theirs, 0x20);
        let scales = [ours.falloff_scale, ours.falloff_bias, ours.noise_scale, ours.material_scale];
        assert_eq!((scales.map(f32::to_bits), ours.direction.map(f32::to_bits)), (theirs.get(0x58), theirs.get(0x68)));
        assert_eq!((ours.normal_dampener.to_bits(), ours.single_pass), (theirs.get(0x74), theirs.get(0x84)));
        assert_eq!(ours.color.map(f32::to_bits), theirs.get::<[u32; 3]>(0x78));
        let files = theirs.array::<[u64; 2]>(0xa0);
        assert_eq!(ours.properties.len(), files.len());
        for (ours, [address, size]) in ours.properties.iter().zip(files) {
            assert_eq!(**ours, *std::slice::from_raw_parts(address as *const u8, size as u32 as usize));
        }
    };
    compare::<CoverMaterial>(&[b"MODL", b"DNAM"], &[], false, same_cover);
    let files = [&b"One"[..], b"", b"Two"].map(|file| field(Tag(*b"DNAM"), file)).concat();
    compare_one(131, &files, same_cover);
}
