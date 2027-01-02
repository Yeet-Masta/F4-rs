use glam::Mat3;

use super::*;

/// A place in 16-bit floats, a texture, a normal and a tangent.
const PLAIN: VertexLayout = VertexLayout { bits: 0x0001_B000_0043_0205 };
/// The same with a color.
const COLORED: VertexLayout = VertexLayout { bits: 0x0003_B000_0543_0206 };

/// A corner that is this far to the right of the middle, with a normal upwards and a tangent to the right.
fn corner(x: f32, color: &[u8]) -> Vec<u8> {
    let place = [x, 0.0, 0.0, 0.0].map(|number| f16::from_f32(number).to_le_bytes());
    [place.as_flattened(), &[1, 2, 3, 4], &[128, 128, 255, 255], &[255, 128, 128, 128], color].concat()
}

fn copy<'a>(corners: &'a [u8], triangles: &'a [[u16; 3]], x: f32) -> ShapeCopy<'a> {
    let translation = Vec3::new(x, 0.0, 0.0);
    let place = Transform { rotation: Mat3::from_rotation_z(std::f32::consts::FRAC_PI_2), translation, scale: 2.0 };
    ShapeCopy { corners, triangles, place, bound: Sphere { center: translation, radius: 1.0 }, palette_line: None }
}

#[test]
fn copies_are_at_their_places() {
    let corners = [corner(0.0, &[]), corner(1.0, &[]), corner(2.0, &[])].concat();
    let triangles = [[0, 1, 2]];
    let copies = [copy(&corners, &triangles, 100.0), copy(&corners, &triangles, 104.0)];
    let all = join(PLAIN, &copies).unwrap();
    let [joined] = &all[..] else { panic!("{} results", all.len()) };
    assert_eq!(joined.triangles, [[0, 1, 2], [3, 4, 5]]);
    assert_eq!(joined.bound, Sphere { center: Vec3::X * 102.0, radius: 3.0 });
    assert_eq!(joined.place().translation, Vec3::X * 102.0);
    // Places have eight bytes more, and what is behind them has moved.
    let layout = joined.layout;
    let parts = [VertexPart::Position, VertexPart::Texture, VertexPart::Normal, VertexPart::Tangent, VertexPart::Color];
    assert_eq!(parts.map(|part| layout.offset(part)), [Some(0), Some(16), Some(20), Some(24), None]);
    assert!(layout.has_full_precision() && layout.size() == 28);
    let corners: Vec<_> = joined.corners.as_chunks::<28>().0.iter().collect();
    let places = corners.iter().map(|corner| wide_place(corner.as_slice()).truncate());
    for (place, [x, y]) in places.zip([[-2.0, 0.0], [-2.0, 2.0], [-2.0, 4.0], [2.0, 0.0], [2.0, 2.0], [2.0, 4.0]]) {
        assert!(place.abs_diff_eq(Vec3::new(x, y, 0.0), 1e-5), "{place}");
    }
    assert_eq!(corners[0][16..20], [1, 2, 3, 4]);
    // Most directions have no byte that is exact. What is not turned keeps the same one.
    let still = ShapeCopy { place: Transform::IDENTITY, ..copies[0] };
    let corners_again = join(PLAIN, &[still]).unwrap().remove(0).corners;
    assert_eq!(corners_again[20..28], [128, 128, 255, 255, 255, 128, 128, 128]);
    // What was to the right is to the north now, and up is up.
    let [normal, tangent] = [20, 24].map(|at| direction(&corners[0][at..]).truncate());
    assert!(normal.abs_diff_eq(Vec3::Z, 0.02) && tangent.abs_diff_eq(Vec3::Y, 0.02), "{normal} {tangent}");
}

#[test]
fn colors_get_the_lines_of_palettes() {
    let color = |joined: &[Joined], corner: usize| {
        let Joined { layout, corners, .. } = &joined[0];
        let at = layout.offset(VertexPart::Color).unwrap() + corner * layout.size();
        corners[at..at + 4].to_vec()
    };
    let triangles = [[0, 0, 0]];
    let corners = corner(0.0, &[255, 100, 0, 77]);
    let with_line = |corners, line| ShapeCopy { palette_line: Some(line), ..copy(corners, &triangles, 0.0) };
    let joined = join(COLORED, &[with_line(&corners, 0.5), with_line(&corners, 1.0)]).unwrap();
    assert_eq!([color(&joined, 0), color(&joined, 1)], [[128, 50, 0, 77], [255, 100, 0, 77]]);
    // Without a line, colors stay as they are, and corners without any get none.
    assert_eq!(color(&join(COLORED, &[copy(&corners, &triangles, 0.0)]).unwrap(), 0), [255, 100, 0, 77]);
    let corners = corner(0.0, &[]);
    assert_eq!(join(PLAIN, &[copy(&corners, &triangles, 0.0)]).unwrap()[0].layout.offset(VertexPart::Color), None);
    assert_eq!(color(&join(PLAIN, &[with_line(&corners, 0.2)]).unwrap(), 0), [51, 51, 51, 255]);
}

#[test]
fn too_many_corners_become_two_shapes() {
    let corners = corner(0.0, &[]).repeat(0x8000);
    let triangles = [[0, 1, 0x7fff]];
    let copies = [0.0, 1.0, 2.0].map(|x| copy(&corners, &triangles, x));
    let joined = join(PLAIN, &copies).unwrap();
    let triangles: Vec<_> = joined.iter().map(|joined| &joined.triangles[..]).collect();
    assert_eq!(triangles, [&[[0, 1, 0x7fff], [0x8000, 0x8001, 0xffff]][..], &[[0, 1, 0x7fff]]]);
    assert_eq!(join(PLAIN, &[]), Some(Vec::new()));
}

#[test]
fn what_is_broken_is_not_joined() {
    let corners = corner(0.0, &[]);
    assert!(join(PLAIN, &[copy(&corners, &[[0, 0, 0]], 0.0)]).is_some());
    assert_eq!(join(PLAIN, &[copy(&corners, &[[0, 0, 1]], 0.0)]), None);
    assert_eq!(join(PLAIN, &[copy(&corners[1..], &[], 0.0)]), None);
    assert_eq!(join(VertexLayout { bits: 0 }, &[copy(&corners, &[], 0.0)]), None);
    // Without places, with bones, and so large that there is no room for more.
    let [no_place, bones] = [PLAIN.bits & !(1 << 44), PLAIN.bits | 1 << 50];
    let large = PLAIN.bits | 0xf;
    // With a tangent behind the end of a corner, and with corners that are too small for places.
    let [behind, small] = [PLAIN.bits | 0xf << 20, 1 << 44 | 1];
    for bits in [no_place, bones, large, behind, small] {
        assert_eq!(join(VertexLayout { bits }, &[]).map(|joined| joined.len()), None, "{bits:x}");
    }
}

#[test]
fn what_was_joined_can_be_joined_again() {
    let corners = [corner(0.0, &[]), corner(1.0, &[])].concat();
    let triangles = [[0, 1, 0]];
    let pieces = [[100.0, 104.0], [-50.0, -90.0]]
        .map(|places| join(PLAIN, &places.map(|x| copy(&corners, &triangles, x))).unwrap().remove(0));
    let all = join_again(&pieces).unwrap().remove(0);
    let once = join(PLAIN, &[100.0, 104.0, -50.0, -90.0].map(|x| copy(&corners, &triangles, x))).unwrap().remove(0);
    assert_eq!((all.layout, &all.triangles), (once.layout, &once.triangles));
    let size = all.layout.size();
    for (all_corner, corner) in all.corners.chunks_exact(size).zip(once.corners.chunks_exact(size)) {
        let [place, expected] = [(&all, all_corner), (&once, corner)]
            .map(|(joined, corner)| joined.place().point(wide_place(corner).truncate()));
        assert!(place.abs_diff_eq(expected, 1e-4), "{place} is not {expected}");
        assert_eq!(all_corner[WIDE..], corner[WIDE..]);
    }
    assert_eq!(join_again(&[]), Some(Vec::new()));
    let other = Joined { layout: PLAIN, ..pieces[1].clone() };
    assert_eq!(join_again(&[pieces[0].clone(), other]), None);
}

#[test]
fn places_that_have_32_bits_stay_as_they_are() {
    let corners = corner(3.0, &[]);
    let once = join(PLAIN, &[copy(&corners, &[[0; 3]], 50.0)]).unwrap().remove(0);
    let back = copy(&[], &[], 50.0).place.inverse();
    let again = ShapeCopy { corners: &once.corners, place: back * once.place(), ..copy(&corners, &[[0; 3]], 0.0) };
    let twice = join(once.layout, &[again]).unwrap().remove(0);
    assert_eq!(twice.layout, once.layout);
    assert!(wide_place(&twice.corners).truncate().abs_diff_eq(Vec3::X * 3.0, 1e-4));
}
