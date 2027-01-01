//! Which triangles of a body are drawn.

use std::{
    sync::atomic::{AtomicUsize, Ordering},
};

use f4_core::random::Random;
use f4_oracle::game::Game;
use f4_scene::limbs::{
    segments::{ShownSegments, Slot},
    swap,
};

use crate::shapes::{Object, Shape, WHOLE, each_mesh, load, same, shown};

type Change = unsafe extern "win64" fn(Object, u32, u32, bool);
type ShowGore = unsafe extern "win64" fn(Object, u32, u32, bool, bool);

/// Something that changes what is shown of a shape.
#[derive(Clone, Copy, Debug)]
enum Step {
    Show(usize),
    Hide(usize),
    ShowPart(usize, usize),
    HidePart(usize, usize),
    ShowGore(usize, Slot),
    ShowOnly(usize, Slot),
    Heal(usize),
}

impl Step {
    fn random(shape: &ShownSegments, random: &mut Random) -> Self {
        let segment = random.below(shape.len() as u32) as usize;
        let slots: Vec<_> = shape.slots(segment).collect();
        let part = random.below(slots.len() as u32 + 1) as usize;
        let slot = match random.below(5) {
            0 => Slot::LIMB_CAP,
            1 => Slot::BODY_CAP,
            2 => Slot::WOUND,
            _ => slots.get(part).copied().unwrap_or(Slot(0)),
        };
        match random.below(9) {
            0 => Self::Show(segment),
            1 => Self::Hide(segment),
            2 | 3 => Self::ShowPart(segment, part),
            4 | 5 => Self::HidePart(segment, part),
            6 => Self::ShowGore(segment, slot),
            7 => Self::ShowOnly(segment, slot),
            _ => Self::Heal(segment),
        }
    }

    fn change_ours(self, shape: &mut ShownSegments) {
        match self {
            Self::Show(segment) => shape.show(segment),
            Self::Hide(segment) => shape.hide(segment),
            Self::ShowPart(segment, part) => shape.show_part(segment, part),
            Self::HidePart(segment, part) => shape.hide_part(segment, part),
            Self::ShowGore(segment, slot) => swap::show_gore(shape, segment, slot),
            Self::ShowOnly(segment, slot) => swap::show_only(shape, segment, slot),
            Self::Heal(segment) => swap::heal(shape, segment),
        }
    }

    fn change_theirs(self, game: &Game, shape: Shape) {
        // SAFETY: the signatures of `BSGeometrySegmentData::EnableSegment` and `DisableSegment`, and of
        // `BGSBodyPart::HideShowMeatcap` and `HideOnCrippleGeometry`, which take any object of a scene.
        unsafe {
            let show: Change = game.function(0x1_41b9_d370);
            let hide: Change = game.function(0x1_41b9_d510);
            let show_gore: ShowGore = game.function(0x1_4055_d120);
            match self {
                Self::Show(segment) => show(shape.data(), segment as u32, WHOLE, true),
                Self::Hide(segment) => hide(shape.data(), segment as u32, WHOLE, true),
                Self::ShowPart(segment, part) => show(shape.data(), segment as u32, part as u32, false),
                Self::HidePart(segment, part) => hide(shape.data(), segment as u32, part as u32, false),
                Self::ShowGore(segment, Slot(slot)) => show_gore(shape.0, segment as u32, slot, false, true),
                Self::ShowOnly(segment, Slot(slot)) => show_gore(shape.0, segment as u32, slot, true, true),
                Self::Heal(segment) => {
                    game.function::<unsafe extern "win64" fn(u32, Object)>(0x1_4055_d0a0)(segment as u32, shape.0);
                }
            }
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_triangles_are_drawn() {
    const STEPS: usize = 30;
    let (shapes, hidden) = (AtomicUsize::new(0), AtomicUsize::new(0));
    each_mesh(4, |mesh, file| {
        let Some((game, pairs)) = load(mesh, file) else { return Ok(()) };
        for (number, (file, theirs)) in pairs.into_iter().enumerate() {
            let mut ours = shown(file);
            same(&game, &ours, theirs)?;
            let mut random = Random::new(number as u32);
            for _ in 0..STEPS {
                let step = Step::random(&ours, &mut random);
                step.change_ours(&mut ours);
                step.change_theirs(&game, theirs);
                same(&game, &ours, theirs).map_err(|error| format!("{step:?}: {error}"))?;
                hidden.fetch_add(usize::from(ours.ranges().len() > 1), Ordering::Relaxed);
            }
            shapes.fetch_add(1, Ordering::Relaxed);
        }
        Ok(())
    });
    let (shapes, hidden) = (shapes.into_inner(), hidden.into_inner());
    println!("{shapes} shapes, {hidden} times with a gap");
    assert!(shapes > 1000 && hidden > 1000, "only {shapes} shapes, {hidden} times with a gap");
}
