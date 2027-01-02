//! Made-up people, and what both sides did with them.

use std::cell::RefCell;

use f4_ai::life::{Interacting, KnockedDown, LifeState, Posture, Recoil, Weapon};
use f4_core::random::Random;
use f4_gameplay::wounds::{Animation, Body, Close, Deed, Hurt, Near, Others, Rules, Scene, Wounds};
use f4_world::ActorKey;
use glam::Vec3;
use slotmap::SlotMap;

/// One thing that somebody had to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Note {
    Did(Deed),
    Played(Animation),
}

/// Everything that one case needs to know. The stand-ins of the game answer from it, and our side is told the same.
#[derive(Clone, Debug)]
pub struct Stage {
    /// Who it is about, and somebody else.
    pub keys: [ActorKey; 2],
    pub body: Body,
    pub posture: Posture,
    pub wounds: Wounds,
    pub scene: Scene,
    /// Which animations begin, as bits that are used up one by one.
    pub begins: u32,
    /// What a push counts for if it lets somebody stagger.
    pub strength: u8,
    pub walks_at: Vec3,
    pub keeps_out_of_walls: bool,
    pub is_ragdoll: bool,
    pub has_still_face: bool,
    pub notes: Vec<Note>,
}

thread_local! {
    static STAGE: RefCell<Option<Stage>> = const { RefCell::new(None) };
}

/// Looks at the stage of the game's side, or changes it.
pub fn stage<R>(action: impl FnOnce(&mut Stage) -> R) -> R {
    STAGE.with_borrow_mut(|stage| action(stage.as_mut().expect("a stage")))
}

pub fn set_stage(stage: Stage) {
    STAGE.set(Some(stage));
}

/// The game did something.
pub fn did(deed: Deed) {
    stage(|stage| stage.notes.push(Note::Did(deed)));
}

pub fn chance(random: &mut Random, of: u32) -> bool {
    random.below(of) == 0
}

const KNOCKED: [KnockedDown; 9] = [
    KnockedDown::No,
    KnockedDown::Thrown,
    KnockedDown::AboutToBeThrown,
    KnockedDown::Out,
    KnockedDown::AboutToBeOut,
    KnockedDown::Waiting,
    KnockedDown::GettingUp,
    KnockedDown::Down,
    KnockedDown::WaitingForGame,
];

pub fn vector(random: &mut Random, most: f32) -> Vec3 {
    Vec3::from_array(std::array::from_fn(|_| random.between(-most, most)))
}

impl Stage {
    pub fn random(random: &mut Random) -> Self {
        let mut people = SlotMap::<ActorKey, ()>::with_key();
        let keys = [people.insert(()), people.insert(())];
        let mut likely = |of| !chance(random, of);
        let body = Body {
            is_player: !likely(4),
            life: LifeState::Alive,
            thinks: likely(12),
            has_model: likely(10),
            is_in_physics: likely(6),
            has_ragdoll: likely(3),
            graph_wants_ragdoll: !likely(12),
            has_walker: likely(5),
            is_paralyzed: !likely(4),
            is_moved_by_animation: !likely(3),
            floats: !likely(8),
            is_immobile: !likely(12),
            is_never_knocked_down: !likely(6),
            uses_furniture: !likely(3),
            crippled_legs: 0,
            is_in_vats: !likely(3),
        };
        let is_near = body.thinks && likely(8);
        let body = Body { has_walker: body.has_walker && is_near, ..body };
        let scene = Scene {
            seconds: 0.0,
            is_at_rest: !likely(3),
            is_held_by_player: !likely(6),
            has_trunk: likely(3),
            has_living_face: likely(3),
            lying: None,
        };
        let (is_reanimating, is_staggered) = (!likely(10), !likely(8));
        let (keeps_out_of_walls, is_ragdoll, has_still_face) = (likely(2), likely(2), likely(2));
        let is_close = is_near && likely(4);
        let life = if chance(random, 2) { LifeState::Alive } else { LifeState::ALL[random.below(9) as usize] };
        let body = Body { life, crippled_legs: random.below(3) as u8, ..body };
        let posture = Posture {
            knocked: KNOCKED[random.below(9) as usize],
            weapon: Weapon::from_number(random.below(6) as u8),
            recoil: Recoil::from_number(random.below(3) as u8),
            interacting: Interacting::from_number(random.below(4) as u8),
            is_reanimating,
            is_staggered,
            ..Posture::default()
        };
        let near = is_near.then(|| Near {
            down_seconds: if chance(random, 3) { 0.0 } else { random.between(-1.0, 3.0) },
            stagger_seconds: if chance(random, 3) { 0.0 } else { random.between(0.0, 2.0) },
            kill_move_seconds: if chance(random, 3) { 0.0 } else { random.between(0.0, 2.0) },
            falls_limp: chance(random, 2),
            is_aiming: chance(random, 2),
            is_fleeing: chance(random, 2),
        });
        let close = is_close.then(|| Close {
            stagger_strength: random.between(0.0, 4.0),
            stagger_direction: random.between(-3.0, 3.0),
            reaction_seconds: random.between(-1.0, 2.0),
            voice_until: random.between(0.0, 6.0),
            ..Close::default()
        });
        Self {
            keys,
            body,
            posture,
            wounds: Wounds { near, close, ..Wounds::default() },
            scene: Scene { seconds: random.between(0.0, 1.5), ..scene },
            begins: random.number(),
            strength: random.below(5) as u8,
            walks_at: vector(random, 900.0),
            keeps_out_of_walls: keeps_out_of_walls && is_near,
            is_ragdoll,
            has_still_face,
            notes: Vec::new(),
        }
    }

    /// Lets our side act.
    pub fn hurt<R>(&mut self, rules: &Rules, action: impl FnOnce(&mut Hurt<'_, Notes<'_>>) -> R) -> R {
        let Self { body, posture, wounds, begins, strength, notes, .. } = self;
        let others = &mut Notes { begins, strength: *strength, notes };
        action(&mut Hurt { rules, body, wounds, posture, others })
    }

    /// Whether the next animation begins.
    pub fn play(&mut self, animation: Animation) -> bool {
        Notes { begins: &mut self.begins, strength: 0, notes: &mut self.notes }.animate(animation)
    }
}

/// What our side told others.
#[derive(Debug)]
pub struct Notes<'a> {
    begins: &'a mut u32,
    strength: u8,
    notes: &'a mut Vec<Note>,
}

impl Others for Notes<'_> {
    fn act(&mut self, deed: Deed) {
        self.notes.push(Note::Did(deed));
    }

    fn animate(&mut self, animation: Animation) -> bool {
        self.notes.push(Note::Played(animation));
        let begins = *self.begins & 1 != 0;
        *self.begins >>= 1;
        begins
    }

    fn stagger_strength(&mut self, _: i32) -> u8 {
        self.strength
    }
}
