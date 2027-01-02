//! What the menus give to the renderer: the areas that are colored, and those that are darkened.

use std::ptr;

use f4_ui::{
    menus::{credits::CreditsMenu, main::MainMenu, pause::PauseMenu},
    movie::screen::{Rect, Stage, View},
    objects::color::{Area, Colored, Frame},
};

use super::{
    player::Running,
    world::{Address, call},
};

/// A menu that says what of it is colored.
pub trait Shown: Default + Send + 'static {
    fn colored(&self) -> Vec<Colored>;
}

impl Shown for PauseMenu {
    fn colored(&self) -> Vec<Colored> {
        self.pages().colored().cloned().collect()
    }
}

impl Shown for MainMenu {
    fn colored(&self) -> Vec<Colored> {
        self.pages().colored().cloned().collect()
    }
}

impl Shown for CreditsMenu {
    fn colored(&self) -> Vec<Colored> {
        self.colored().cloned().collect()
    }
}

/// An area, a `UIShaderFXInfo`.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C, align(16))]
pub struct Info {
    /// Left, right, top, bottom.
    place: [f32; 4],
    part: [f32; 4],
    /// The last one is how little transparent it is.
    backdrop: [f32; 4],
    /// The same.
    color: [f32; 4],
    brightness: f32,
    flags: u32,
    unused: [u32; 2],
}

/// A `BSTArray`.
#[derive(Clone, Copy)]
#[repr(C)]
struct List {
    items: *mut Info,
    capacity: u32,
    unused: u32,
    count: u32,
}

/// Colors, and then backdrops.
pub type Areas = [Vec<Info>; 2];

/// What a menu of the game gives.
pub fn of_game(menu: Address) -> Areas {
    let mut lists = [List { items: ptr::null_mut(), capacity: 0, unused: 0, count: 0 }; 2];
    let [colors, backdrops] = &mut lists;
    // `GameMenuBase::AppendShaderFXInfos`
    call!(0x1_40b3_29c0, (Address, *mut List, *mut List), menu, colors, backdrops);
    // SAFETY: the game has added so many.
    lists.map(|list| (0..list.count as usize).map(|index| unsafe { list.items.add(index).read() }).collect())
}

/// What ours gives.
pub fn of_ours(colored: &[Colored], movie: &mut Running, view: View) -> Areas {
    let frame = Frame { visible: movie.visible_frame(), view };
    let colors = colored.iter().flat_map(|one| one.colored_areas(movie, &frame)).collect::<Vec<_>>();
    let backdrops = colored.iter().flat_map(|one| one.shaded_areas(movie, &frame)).collect::<Vec<_>>();
    [
        colors.iter().map(|area| info(area, |info| &mut info.color[3])).collect(),
        backdrops.iter().map(|area| info(area, |info| &mut info.backdrop[3])).collect(),
    ]
}

fn info(area: &Area, alpha: impl FnOnce(&mut Info) -> &mut f32) -> Info {
    let order = |Rect { left, top, right, bottom }| [left, right, top, bottom];
    let color = |color: Option<[f32; 3]>| {
        let [red, green, blue] = color.unwrap_or_default();
        [red, green, blue, 0.0]
    };
    let flags = [area.shade.is_some(), area.paint.is_some(), area.has_gradient, area.shadow_has_alpha];
    let mut info = Info {
        place: order(area.place),
        part: area.shade.map_or([0.0; 4], |shade| order(shade.part)),
        backdrop: color(area.shade.map(|shade| shade.color)),
        color: color(area.paint.map(|paint| paint.color)),
        brightness: area.paint.map_or(1.0, |paint| paint.brightness),
        flags: flags.iter().enumerate().map(|(bit, is_set)| u32::from(*is_set) << bit).sum(),
        unused: [0; 2],
    };
    *alpha(&mut info) = area.alpha;
    info
}

/// Whether two are the same. Places can be a 20th of a pixel apart as in the movie, and what is not used is anything.
fn is_same(ours: &Info, theirs: &Info, is_backdrop: bool) -> bool {
    const HAS_SHADE: u32 = 1;
    const TWO_TWIPS: f32 = 0.1001 / 720.0;
    const ALPHA_TOLERANCE: f32 = 2e-7;

    let near = |ours: [f32; 4], theirs: [f32; 4], by: f32| {
        ours.iter().zip(theirs).all(|(one, other)| (one - other).abs() <= by)
    };
    let alpha = |info: &Info| if is_backdrop { info.backdrop[3] } else { info.color[3] };
    near(ours.place, theirs.place, TWO_TWIPS)
        && (alpha(ours) - alpha(theirs)).abs() <= ALPHA_TOLERANCE
        && ours.color[..3] == theirs.color[..3]
        && ours.brightness == theirs.brightness
        && ours.flags == theirs.flags
        && (ours.flags & HAS_SHADE == 0 || ours.part == theirs.part && ours.backdrop[..3] == theirs.backdrop[..3])
}

/// What only one side has. The order is compared, too, as later areas lie over the others.
pub fn differences(ours: &Areas, theirs: &Areas) -> Vec<String> {
    let mut found = Vec::new();
    for (ours, theirs, is_backdrop) in [(&ours[0], &theirs[0], false), (&ours[1], &theirs[1], true)] {
        if ours.len() != theirs.len() {
            found.push(format!("{} areas, not {} (backdrops: {is_backdrop})", ours.len(), theirs.len()));
        }
        let pairs = ours.iter().zip(theirs).enumerate().filter(|(_, (one, other))| !is_same(one, other, is_backdrop));
        found
            .extend(pairs.map(|(index, (one, other))| {
                format!("area {index} (backdrop: {is_backdrop}): {one:?}, not {other:?}")
            }));
    }
    found
}
