//! Pictures for finding errors: the lines and surfaces that the game's libraries give to whoever draws them.

use std::{
    cell::RefCell,
    ffi::{CStr, c_char, c_void},
};

use f4_core::{
    debug::{Color, Drawing, Line},
    random::Random,
};
use f4_formats::visibility::{Bounds, Place, Target, Tile, TreeNode, VisibilityMap};
use f4_oracle::{
    data::{archives, path_of},
    game::game,
};
use f4_render::{
    View,
    visibility::{
        Visible,
        debug::{self, Rays},
    },
};
use f4_ui::debug::DebugTextLook;
use glam::Vec3;

use super::{
    describe::write,
    library::{MuchRoom, Original, Question, random_question},
    original::get,
};

/// What the game's libraries gave to draw.
#[derive(Clone, Debug, Default)]
pub struct Drawn {
    pub lines: Vec<([Vec3; 2], [f32; 4])>,
    quads: Vec<([Vec3; 4], [f32; 4])>,
    boxes: Vec<([Vec3; 2], [f32; 4])>,
}

thread_local! {
    static DRAWN: RefCell<Drawn> = RefCell::default();
}

type Corner = *const [f32; 3];

/// Reads places that the library points to.
///
/// # Safety
///
/// Each must point to three numbers.
unsafe fn places<const N: usize>(corners: [Corner; N]) -> [Vec3; N] {
    // SAFETY: the caller vouches for it.
    corners.map(|corner| unsafe { *corner }.into())
}

unsafe extern "win64" fn draw_line(_: usize, start: Corner, end: Corner, color: *const [f32; 4]) {
    // SAFETY: the library gives two places and a color.
    let line = unsafe { (places([start, end]), *color) };
    DRAWN.with_borrow_mut(|drawn| drawn.lines.push(line));
}

unsafe extern "win64" fn draw_quad(_: usize, a: Corner, b: Corner, c: Corner, d: Corner, color: *const [f32; 4]) {
    // SAFETY: the library gives four places and a color.
    let quad = unsafe { (places([a, b, c, d]), *color) };
    DRAWN.with_borrow_mut(|drawn| drawn.quads.push(quad));
}

unsafe extern "win64" fn draw_box(_: usize, low: Corner, high: Corner, color: *const [f32; 4]) {
    // SAFETY: the library gives two places and a color.
    let bounds = unsafe { (places([low, high]), *color) };
    DRAWN.with_borrow_mut(|drawn| drawn.boxes.push(bounds));
}

/// What the library calls a renderer: an address of its methods.
struct Renderer {
    methods: Box<[usize; 5]>,
}

impl Renderer {
    fn new() -> Self {
        Self {
            methods: Box::new([
                0,
                draw_line as *const () as usize,
                0,
                draw_box as *const () as usize,
                draw_quad as *const () as usize,
            ]),
        }
    }

    /// Lets the library of a map draw with this.
    fn watch(&self, original: &mut Original) {
        const RENDERER: usize = 0x40;
        write(original.query.start() as usize, RENDERER, (&raw const self.methods) as usize);
    }
}

pub fn taken() -> Drawn {
    DRAWN.take()
}

pub fn parts(Color { red, green, blue, opacity }: Color) -> [f32; 4] {
    [red, green, blue, opacity]
}

/// The library's tools, by their flags.
mod flags {
    pub const RAYS: u32 = 1 << 2;
    pub const CELLS: u32 = 1 << 4;
    pub const OPENINGS: u32 = 1 << 5;
    pub const LINES_OF_RAYS: u32 = 1 << 6;
    pub const OBJECTS: u32 = 1 << 7;
    pub const VIEW: u32 = 1 << 9;
}

/// Calls something with maps of the game and questions for them, until it was useful this many times.
fn look_around(seed: u32, looks: usize, mut look: impl FnMut(&mut Original, &VisibilityMap, &Question) -> bool) {
    let mut game = game();
    let _room = MuchRoom::new(&mut game);
    let archives = archives();
    let entries = archives.iter().flat_map(|(_, archive)| archive.entries().iter().map(move |entry| (archive, entry)));
    let maps: Vec<_> = entries.filter(|(_, entry)| path_of(entry).to_ascii_lowercase().ends_with(".uvd")).collect();
    assert!(!maps.is_empty(), "no maps were found");
    let mut random = Random::new(seed);
    let mut useful = 0;
    for _ in 0..looks * 20 {
        let (archive, entry) = maps[random.below(maps.len() as u32) as usize];
        let file = archive.read(entry).unwrap();
        let map = VisibilityMap::read(&file).unwrap();
        let leaves = map.tiles.iter().zip(&map.tree.nodes).filter(|(_, node)| matches!(node, TreeNode::Leaf(_)));
        let tiles: Vec<&Tile> =
            leaves.filter_map(|(tile, _)| tile.as_ref()).filter(|tile| !tile.cells.is_empty()).collect();
        if tiles.is_empty() || map.objects.len() < 20 {
            continue;
        }
        let question = random_question(&map, &tiles, &mut random);
        let mut original = Original::new(&game, &file, map.objects.len());
        useful += usize::from(look(&mut original, &map, &question));
        if useful == looks {
            return;
        }
    }
    panic!("only {useful} looks were of use");
}

fn view_of(question: &Question) -> View {
    View::new(&question.camera, &question.frustum)
}

/// How far two places are apart, as a part of how far they are from the origin.
fn off(ours: Vec3, theirs: Vec3) -> f32 {
    ours.distance(theirs) / theirs.length().max(1.0)
}

#[test]
#[ignore = "needs the game and its files"]
fn rays_get_as_far() {
    const LOOKS: usize = 12;

    let renderer = Renderer::new();
    let (mut rays, mut other_rays, mut seen, mut other_objects) = (0, 0, 0, 0);
    look_around(3, LOOKS, |original, map, question| {
        let question = Question { settings: Default::default(), doors: question.doors.clone(), ..*question };
        renderer.watch(original);
        let theirs = original.look_in_part(&question, flags::RAYS | flags::LINES_OF_RAYS, [0, 1]);
        let drawn = taken();
        let ours = Rays::new(map, &view_of(&question), |door| question.doors[door]);
        let (Ok(theirs), Some(ours)) = (theirs, ours) else { return false };
        let mut is_seen = vec![false; map.objects.len()];
        theirs.iter().for_each(|&object| is_seen[object as usize] = true);
        seen += theirs.len();
        other_objects += is_seen.iter().zip(&ours.objects).filter(|(a, b)| a != b).count();
        let mut drawing = Drawing::default();
        ours.draw(&mut drawing);
        assert_eq!(drawing.lines.len(), drawn.lines.len());
        for (ours, theirs) in drawing.lines.chunks(5).zip(drawn.lines.chunks(5)) {
            rays += 1;
            let is_same = ours.iter().zip(theirs).all(|(line, (ends, color))| {
                assert_eq!(parts(line.color), *color);
                line.ends.iter().zip(ends).all(|(&a, &b)| off(a, b) < 1e-2)
            });
            other_rays += usize::from(!is_same);
        }
        true
    });
    println!("{rays} rays, {other_rays} others; {seen} objects, {other_objects} others");
    assert!(seen > 500, "{seen}");
    assert!(other_rays * 200 <= rays && other_objects * 200 <= seen);
}

/// Two corners of a box, or the ends of a line, with the color.
type Marked = ([Vec3; 2], [f32; 4]);

fn is_near((corners, color): &Marked, (other_corners, other_color): &Marked) -> bool {
    corners.iter().zip(other_corners).all(|(a, b)| a.distance(*b) < 0.2)
        && color.iter().zip(other_color).all(|(a, b)| (a - b).abs() < 1e-4)
}

/// How many of some boxes are not among the others.
fn missing(boxes: &[Marked], others: &[Marked]) -> usize {
    boxes.iter().filter(|one| !others.iter().any(|other| is_near(one, other))).count()
}

/// The solid boxes of a drawing.
fn solid_boxes(drawing: &Drawing) -> Vec<Marked> {
    drawing
        .triangles
        .chunks(12)
        .map(|sides| {
            let corners = || sides.iter().flat_map(|side| side.corners);
            let (low, high) = (corners().reduce(Vec3::min).unwrap(), corners().reduce(Vec3::max).unwrap());
            ([low, high], parts(sides[0].color))
        })
        .collect()
}

/// The boxes of a drawing of which only the edges are there.
fn empty_boxes(drawing: &Drawing) -> Vec<Marked> {
    drawing
        .lines
        .chunks(12)
        .map(|edges| {
            let corners = || edges.iter().flat_map(|edge| edge.ends);
            let (low, high) = (corners().reduce(Vec3::min).unwrap(), corners().reduce(Vec3::max).unwrap());
            ([low, high], parts(edges[0].color))
        })
        .collect()
}

#[test]
#[ignore = "needs the game and its files"]
fn the_same_openings_are_drawn() {
    let renderer = Renderer::new();
    let (mut count, mut less, mut more) = (0, 0, 0);
    look_around(4, 60, |original, map, question| {
        renderer.watch(original);
        for part in 0..4 {
            if original.look_in_part(question, flags::OPENINGS, [part, 4]).is_err() {
                taken();
                return false;
            }
        }
        let theirs = taken().boxes;
        let mut drawing = Drawing::default();
        debug::draw_openings(map, &view_of(question), &question.settings, |door| question.doors[door], &mut drawing);
        let ours = solid_boxes(&drawing);
        count += theirs.len();
        less += missing(&theirs, &ours);
        more += missing(&ours, &theirs);
        true
    });
    println!("{count} openings, {less} only the game's, {more} only ours");
    // The game draws an opening only when something new is seen through it, which depends on the order of its work.
    assert!(count > 1000 && less == 0 && more * 3 <= count);
}

#[test]
#[ignore = "needs the game and its files"]
fn the_cell_of_the_camera_and_its_view_are_drawn() {
    let renderer = Renderer::new();
    let mut count = 0;
    look_around(5, 100, |original, map, question| {
        let mut question = Question { settings: question.settings, doors: question.doors.clone(), ..*question };
        question.settings.from_near_side = false;
        renderer.watch(original);
        let result = original.look_in_part(&question, flags::CELLS | flags::VIEW, [0, 1]);
        let drawn = taken();
        let view = view_of(&question);
        let mut drawing = Drawing::default();
        debug::draw_view(&view, &mut drawing);
        assert_eq!(drawing.lines.len(), drawn.lines.len());
        for &([from, to], color) in &drawn.lines {
            // The inverse of a matrix with so near and so far things has few digits.
            let is_it = |line: &Line| {
                let [a, b] = line.ends;
                let distance = |ours, theirs| off(ours, from).max(off(theirs, to));
                parts(line.color) == color && distance(a, b).min(distance(b, a)) < 2e-2
            };
            assert!(drawing.lines.iter().any(is_it), "{from} {to} {drawing:?}");
        }
        let Some(cell) = debug::cell_at(map, view.position) else {
            assert!(result.is_err(), "only the game finds a cell");
            return false;
        };
        let mut drawing = Drawing::default();
        debug::draw_cell(map, cell, &mut drawing);
        let (theirs, ours) = (drawn.boxes, [solid_boxes(&drawing), empty_boxes(&drawing)].concat());
        count += ours.len();
        assert!(result.is_ok() && ours.len() == theirs.len(), "{} {}", ours.len(), theirs.len());
        assert_eq!((missing(&ours, &theirs), missing(&theirs, &ours)), (0, 0));
        true
    });
    assert!(count > 1000, "{count}");
}

#[test]
#[ignore = "needs the game and its files"]
fn depths_and_objects_are_drawn() {
    const DRAW_DEPTHS: usize = 0x1_4290_19d0;
    /// Where a buffer of depths has the address of its 16 x 16 blocks.
    const DEPTHS: usize = 0x590;
    let renderer = Renderer::new();
    let (mut pieces, mut objects) = (0, 0);
    look_around(6, 40, |original, map, question| {
        renderer.watch(original);
        for part in 0..4 {
            if original.look_in_part(question, flags::OBJECTS, [part, 4]).is_err() {
                taken();
                return false;
            }
        }
        // Nothing can be bluer than blue.
        let theirs = taken().boxes.into_iter().map(|(corners, color)| (corners, color.map(|part| part.min(1.0))));
        let theirs: Vec<_> = theirs.collect();
        let view = view_of(question);
        let visible = Visible::new(map, &view, &question.settings, |door| question.doors[door]).unwrap();
        let mut drawing = Drawing::default();
        visible.draw_objects(map, &mut drawing);
        let ours = empty_boxes(&drawing);
        assert_eq!(missing(&theirs, &ours), 0);
        assert!(missing(&ours, &theirs) * 20 <= theirs.len() + 100);
        objects += theirs.len();

        original.look(question);
        taken();
        let depths = original.depths[0].start() as usize;
        let context = [original.query.start() as usize];
        call!(DRAW_DEPTHS, depths, context.as_ptr() => ());
        let drawn = taken();
        let blocks: usize = get(depths, DEPTHS);
        let depth_at = |column: usize, row: usize| {
            get::<f32>(blocks, ((row / 4 * 16 + column / 4) * 16 + row % 4 * 4 + column % 4) * size_of::<f32>())
        };
        let mut drawing = Drawing::default();
        debug::draw_depths(&view, depth_at, &mut drawing);
        assert_eq!(drawing.triangles.len(), drawn.quads.len() * 2);
        for ([one, other], (corners, color)) in drawing.triangles.as_chunks().0.iter().zip(&drawn.quads) {
            pieces += 1;
            let ours = [one.corners[0], one.corners[1], one.corners[2], other.corners[2]];
            let eye = view.position;
            assert!(ours.iter().zip(corners).all(|(&a, &b)| off(a - eye, b - eye) < 5e-2), "{ours:?} {corners:?}");
            assert!(parts(one.color).iter().zip(color).all(|(a, b)| (a - b).abs() < 5e-2), "{:?} {color:?}", one.color);
        }
        true
    });
    assert!(pieces > 10_000 && objects > 1000, "{pieces} {objects}");
}

#[test]
#[ignore = "needs the game"]
fn boxes_have_the_same_grids() {
    const DRAW_BOX: usize = 0x1_4290_2da0;
    let _game = game();
    let renderer = Renderer::new();
    let mut random = Random::new(7);
    for _ in 0..200 {
        let mut place = || Vec3::from_array([(); 3].map(|()| random.between(-500.0, 500.0)));
        let (low, high) = (place(), place());
        let color = [0.25, 0.5, 0.75, 1.0];
        let state = [0, 0, 0, 0, 0, 0, 0, 0, (&raw const renderer.methods) as usize];
        let context = [state.as_ptr() as usize];
        call!(DRAW_BOX, context.as_ptr(), low.to_array().as_ptr(), high.to_array().as_ptr(), color.as_ptr(), 1 => ());
        let [red, green, blue, opacity] = color;
        let mut drawing = Drawing::default();
        drawing.box_of_grids(low, high, Color { red, green, blue, opacity });
        let theirs = taken().lines;
        assert_eq!(drawing.lines.len(), theirs.len());
        for (line, (ends, their_color)) in drawing.lines.iter().zip(theirs) {
            assert_eq!(parts(line.color), their_color);
            assert!(line.ends.iter().zip(ends).all(|(ours, theirs)| ours.distance(theirs) < 1e-3), "{line:?} {ends:?}");
        }
    }
}

#[test]
#[ignore = "needs the game"]
fn text_looks_the_same() {
    /// Where the game has the value of `sDebugTextFont`.
    const FONT: usize = 0x1_4386_6bb0;
    let game = game();
    assert_eq!(game.settings::<DebugTextLook>(0).size, 13.0);
    // SAFETY: a setting with text has the address of that, which is there from the start.
    let font = unsafe { CStr::from_ptr(get::<*const c_char>(FONT, 0)) };
    assert_eq!(font.to_str(), Ok(DebugTextLook::FONT));
}

#[test]
#[ignore = "needs the game and its files"]
fn places_are_in_the_same_cell() {
    const NEW_CONTEXT: usize = 0x1_4290_2930;
    const CELL_AT: usize = 0x1_4290_3990;
    let (mut known, mut cut) = (0, 0);
    let mut random = Random::new(8);
    look_around(9, 100, |original, map, _| {
        let context = Box::new([0_u128; 0x40]);
        let address = context.as_ptr() as usize;
        call!(NEW_CONTEXT, address, original.query.start(), 0 => usize);
        let tiles = map.tiles.iter().zip(&map.tree.nodes).filter(|(_, node)| matches!(node, TreeNode::Leaf(_)));
        let tiles: Vec<_> = tiles.filter_map(|(tile, _)| tile.as_ref()).filter(|tile| !tile.cells.is_empty()).collect();
        for _ in 0..200 {
            let tile = tiles[random.below(tiles.len() as u32) as usize];
            let Some((bounds, place)) = any_leaf(tile, &mut random) else { continue };
            let part = Vec3::from_array([(); 3].map(|()| random.between(0.001, 0.999)));
            let position = bounds.low + (bounds.high - bounds.low) * part;
            let theirs = [u32::MAX; 2];
            call!(CELL_AT, address, theirs.as_ptr(), position.to_array().as_ptr() => usize);
            let theirs: [i32; 2] = get(theirs.as_ptr() as usize, 0);
            let ours = debug::cell_at(map, position);
            // The game says which tile it is also for a wall.
            let theirs = (theirs[1] >= 0).then(|| Target { tile: theirs[0] as usize, cell: theirs[1] as usize });
            assert_eq!(ours, theirs, "{position}");
            known += usize::from(ours.is_some());
            cut += usize::from(matches!(place, Place::Cut(_)));
        }
        true
    });
    assert!(known > 1000 && cut > 200, "{known} {cut}");
}

/// A leaf of the tree of a tile. Every other time it is one that planes cut, if there is any.
fn any_leaf(tile: &Tile, random: &mut Random) -> Option<(Bounds, Place)> {
    let mut waiting = vec![(0, tile.bounds)];
    let mut leaves = Vec::new();
    while let Some((node, bounds)) = waiting.pop() {
        match tile.tree.nodes[node] {
            TreeNode::Split { axis, at, children } => waiting.extend((children..).zip(bounds.split(axis, at))),
            TreeNode::Leaf(leaf) => leaves.push((bounds, tile.places[leaf])),
        }
    }
    let cut: Vec<_> = leaves.iter().copied().filter(|(_, place)| matches!(place, Place::Cut(_))).collect();
    let chosen = if random.below(2) == 0 && !cut.is_empty() { cut } else { leaves };
    chosen.get(random.below(chosen.len() as u32) as usize).copied()
}
