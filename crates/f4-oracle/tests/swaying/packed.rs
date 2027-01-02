use std::ptr;

use f4_core::random::Random;
use f4_formats::nif::shape::{VertexLayout, VertexPart};
use f4_oracle::game::game;
use f4_scene::{
    lightning::{Bolt, Division, Numbers},
    ropes::{Rope, RopeSettings, Tube},
};
use glam::{Vec2, Vec3, Vec4};
use proptest::prelude::*;

/// What the game packs for each corner, in lists. Some shapes do not have directions.
#[derive(Default)]
struct Corners {
    positions: Vec<Vec3>,
    texture: Vec<Vec2>,
    normals: Vec<Vec3>,
    around: Vec<Vec3>,
    along: Vec<Vec3>,
    colors: Vec<Vec4>,
}

/// Corners as the game packs them.
struct Packed {
    layout: VertexLayout,
    /// All but the positions.
    bytes: Vec<u8>,
    /// What stands behind each position.
    along: Vec<u16>,
}

/// `BSGraphics::Utility::PackVertexData`, which makes half floats of positions unless these can change.
type Pack = unsafe extern "win64" fn(
    u32,
    *const Vec3,
    *const Vec2,
    usize,
    *const Vec3,
    *const Vec3,
    *const Vec3,
    *const Vec4,
    usize,
    usize,
    usize,
    usize,
    usize,
    *mut u8,
    *mut u32,
    usize,
    u32,
    *mut u16,
    u32,
) -> u64;

impl Corners {
    /// Lets the game pack them. The positions can change, and so are left out.
    fn pack(&self) -> Packed {
        const MOST: usize = 32;
        const POSITIONS_CHANGE: u32 = 1;
        fn list<T>(items: &[T]) -> *const T {
            if items.is_empty() { ptr::null() } else { items.as_ptr() }
        }
        let count = self.positions.len();
        let mut bytes = vec![0_u8; count * MOST];
        let mut size = bytes.len() as u32;
        let mut along = vec![0_u16; count];
        // SAFETY: the function's signature. All lists have as many items as there are corners, and a packed corner takes
        // less than `MOST` bytes.
        let bits = unsafe {
            game().function::<Pack>(0x1_41d2_3c10)(
                count as u32,
                list(&self.positions),
                list(&self.texture),
                0,
                list(&self.normals),
                list(&self.around),
                list(&self.along),
                list(&self.colors),
                0,
                0,
                0,
                0,
                0,
                bytes.as_mut_ptr(),
                &raw mut size,
                0,
                POSITIONS_CHANGE,
                along.as_mut_ptr(),
                2,
            )
        };
        bytes.truncate(size as usize);
        Packed { layout: VertexLayout { bits }, bytes, along }
    }
}

/// Our corners without their positions, which have to be the first 16 bytes of each.
fn without_positions(vertices: &[u8], layout: VertexLayout) -> Vec<u8> {
    vertices.chunks(layout.size()).flat_map(|corner| &corner[16..]).copied().collect()
}

/// The four numbers in front of each corner.
fn positions(vertices: &[u8], layout: VertexLayout) -> Vec<Vec4> {
    let number = |bytes: &[u8]| f32::from_le_bytes(bytes.try_into().expect("four bytes"));
    let corner = |corner: &[u8]| Vec4::from_array([0, 4, 8, 12].map(|at| number(&corner[at..at + 4])));
    vertices.chunks(layout.size()).map(corner).collect()
}

/// Checks that the same parts are there, in the same order.
fn check_layout(ours: VertexLayout, theirs: VertexLayout) -> Result<(), TestCaseError> {
    prop_assert!(ours.has_full_precision());
    prop_assert_eq!(ours.offset(VertexPart::Position), Some(0));
    for part in [VertexPart::Texture, VertexPart::Normal, VertexPart::Tangent, VertexPart::Color, VertexPart::Bones] {
        prop_assert_eq!(ours.offset(part), theirs.offset(part).map(|offset| offset + 16));
    }
    prop_assert_eq!(ours.size(), theirs.size() + 16);
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn bolts_are_packed_the_same(
        halvings in 1_u16..6, branches in 0_u16..4, length in 1.0_f32..2000.0, width in 0.0_f32..50.0, fades: bool,
        seed in 1_u32..,
    ) {
        let mut dice = Random::new(seed);
        let division = Division { halvings, branches, branches_variation: 0 };
        let mut bolt = Bolt::new(division, &mut dice).expect("it is small");
        let numbers = Numbers {
            division,
            length,
            length_variation: 0.0,
            width,
            branch_width: 0.5,
            bend: 20.0,
            fades,
            branches_fade: true,
            bend_moves: false,
        };
        bolt.strike(&numbers, &mut dice);
        let list = bolt.corners();
        let theirs = Corners {
            positions: list.iter().map(|corner| corner.position).collect(),
            texture: list.iter().map(|corner| corner.texture).collect(),
            colors: list.iter().map(|corner| Vec3::ONE.extend(corner.alpha)).collect(),
            ..Corners::default()
        };
        let packed = theirs.pack();
        check_layout(Bolt::LAYOUT, packed.layout)?;
        let ours = bolt.vertices();
        prop_assert_eq!(without_positions(&ours, Bolt::LAYOUT), packed.bytes);
        let places: Vec<_> = positions(&ours, Bolt::LAYOUT).into_iter().map(Vec4::truncate).collect();
        prop_assert_eq!(places, theirs.positions);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn ropes_are_packed_the_same(
        half in prop::array::uniform3(16.0_f32..1000.0), thickness in 1.0_f32..20.0, sides in 3_u16..9,
        color in prop::array::uniform3(0.0_f32..1.0), swing in 0.0_f32..4.0,
    ) {
        let half = Vec3::from(half);
        let rope = Rope { ends: [-half, half], thickness, sides, color, swing, is_loose: true, ..Rope::default() };
        let tube = rope.tube(&RopeSettings::default(), true);
        let list = &tube.corners;
        let theirs = Corners {
            positions: list.iter().map(|corner| corner.position).collect(),
            texture: list.iter().map(|corner| corner.texture).collect(),
            normals: list.iter().map(|corner| corner.normal).collect(),
            around: list.iter().map(|corner| corner.around).collect(),
            along: list.iter().map(|corner| corner.along).collect(),
            colors: list.iter().map(|corner| corner.color).collect(),
        };
        let packed = theirs.pack();
        let layout = Tube::LAYOUT;
        check_layout(layout, packed.layout)?;
        let ours = tube.vertices();
        prop_assert_eq!(without_positions(&ours, layout), packed.bytes);
        let first = positions(&ours, layout);
        prop_assert_eq!(first.iter().map(|corner| corner.truncate()).collect::<Vec<_>>(), theirs.positions);
        // Ours has more digits.
        let along: Vec<_> = first.iter().map(|corner| half::f16::from_f32(corner.w).to_bits()).collect();
        prop_assert_eq!(along, packed.along);
    }
}
