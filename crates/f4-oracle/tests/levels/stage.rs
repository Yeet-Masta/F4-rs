//! The crowd as both sides see it, and what they wrote down.

use f4_ai::{
    levels::{
        Body, CellNow, Deed, Errand, Interrupting, LookAway, Mover, Package, Parts, People, Person, Rest, Whereabouts,
    },
    life::{Fading, Flight, LifeState},
    packages::{
        choose::Posture,
        rules::{flags::Flags, kind::Kind},
    },
};
use f4_core::random::Random;
use f4_save::actor::Attention;
use f4_world::ActorKey;
use glam::Vec3;
use slotmap::SlotMap;

/// How many people there are.
pub const CROWD: usize = 24;

/// One thing that happened to somebody, by their place in the crowd.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Note {
    Did(usize, Deed),
    Thought(usize, f32),
}

/// What the target of somebody's package is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Nobody,
    Player,
    /// Somebody else, by how closely the game looks at them.
    Other {
        attention: Option<Attention>,
        trespasses: bool,
    },
}

/// Flags of the original, as far as a [`Deed`] is only a change of them.
pub mod mark {
    /// In `m_uFlags`.
    pub const DEAD: u32 = 1 << 11;
    pub const UPDATES_QUEST_TARGETS: u32 = 1 << 13;
    /// In `uiFlags`.
    pub const IN_RANDOM_SCENE: u32 = 1 << 4;
    pub const IS_DOWN: u32 = 1 << 6;
    pub const UPDATES_ANIMATIONS: u32 = 1 << 8;
    pub const IS_ANGRY: u32 = 1 << 11;
}

/// Somebody, mostly by what the original asks for.
#[derive(Clone, Debug)]
pub struct Somebody {
    pub exists: bool,
    pub state: LifeState,
    pub is_placed_dead: bool,
    pub has_model: bool,
    pub is_model_read: bool,
    /// Nothing for somebody without a cell.
    pub cell: Option<u8>,
    pub is_in_sky: bool,
    pub is_far_in_sky: bool,
    pub keeps_attention: bool,
    pub is_in_elevator: bool,
    pub owns_cell: bool,
    pub has_ai: bool,
    pub is_held_back: bool,
    pub is_disabled: bool,
    pub is_deleted: bool,
    pub is_being_read: bool,
    pub is_model_leaving: bool,
    pub is_from_plugin: bool,
    pub is_persistent: bool,
    pub is_temporary: bool,
    pub rest: Rest,
    pub package: Option<Package>,
    pub next_package: Option<Package>,
    pub interruption: Option<Interrupting>,
    pub is_escort: bool,
    pub target: Target,
    pub has_graph: bool,
    pub has_mover: bool,
    pub has_kept_ragdoll: bool,
    pub has_kept_physics: bool,
    pub is_in_power_armor: bool,
    pub is_fighting: bool,
    pub is_alert: bool,
    pub is_arrested: bool,
    pub talks_to_player: bool,
    pub goes_on_for_player: bool,
    pub has_voice_timer: bool,
    pub health: f32,
    pub position: Vec3,
    pub is_place_bad: bool,
    pub is_walking: bool,
    pub flight: u8,
    pub crashes: bool,
    pub follows_player: bool,
    pub follows_player_now: bool,
    pub keeps_up_with_player: bool,
    pub escorts_player: bool,
    pub is_for_quest: bool,
    pub is_guard: bool,
    pub is_alarmed: bool,
    pub seat: u8,
    pub has_furniture: bool,
    pub matters_in_location: bool,
    pub grows_with_player: bool,
    pub has_values: bool,
    pub fading: u8,
    pub is_summoned: bool,
    pub fetches: bool,
    pub is_past_first_step: bool,
    pub has_to_think: bool,
    pub is_hidden: bool,
    /// Whether thinking counts as thinking.
    pub thinks: bool,
    pub followers: Vec<usize>,
    pub parts: Parts,
    pub flags: u32,
    pub more_flags: u32,
    /// The hour when they were seen last.
    pub seen: u32,
}

/// What is true for all.
#[derive(Clone, Copy, Debug, Default)]
pub struct World {
    pub is_loading_save: bool,
    pub is_ending: bool,
    pub wakes_placed_dead: bool,
    pub is_player_inside: bool,
    pub is_resting: bool,
}

#[derive(Clone, Debug)]
pub struct Stage {
    pub keys: Vec<ActorKey>,
    pub crowd: Vec<Somebody>,
    pub world: World,
    pub notes: Vec<Note>,
}

pub fn chance(random: &mut Random, one_in: u32) -> bool {
    random.below(one_in) == 0
}

const KINDS: [Kind; 11] = [
    Kind::Follow,
    Kind::Escort,
    Kind::Wander,
    Kind::Travel,
    Kind::Custom,
    Kind::Alarm,
    Kind::Trespass,
    Kind::GetUp,
    Kind::InGameDialogue,
    Kind::BumpReaction,
    Kind::DoNothing,
];

fn kind(random: &mut Random) -> Kind {
    KINDS[random.below(KINDS.len() as u32) as usize]
}

fn package(random: &mut Random) -> Option<Package> {
    let flags = Flags::from_bits_retain(if chance(random, 3) { 1 | 1 << 9 } else { random.number() & (1 | 1 << 9) })
        | if chance(random, 3) { Flags::WEAPON_DRAWN } else { Flags::empty() };
    (!chance(random, 6)).then(|| Package { kind: kind(random), flags })
}

impl Somebody {
    pub fn random(random: &mut Random) -> Self {
        let interruption = chance(random, 3).then(|| Interrupting { kind: kind(random), is_made: chance(random, 2) });
        let target = match random.below(4) {
            0 => Target::Nobody,
            1 => Target::Player,
            _ => Target::Other {
                attention: [None, Some(Attention::High), Some(Attention::MiddleHigh), Some(Attention::Low)]
                    [random.below(4) as usize],
                trespasses: chance(random, 2),
            },
        };
        let (package, next_package) = (package(random), package(random));
        let state = if chance(random, 2) { LifeState::ALL[random.below(9) as usize] } else { LifeState::Alive };
        let (flags, more_flags) = (random.number(), random.number());
        let position = if chance(random, 5) { Vec3::ZERO } else { Vec3::new(0.0, random.between(1.0, 9.0), 0.0) };
        let mut is = |one_in: u32| chance(random, one_in);
        let mut somebody = Self {
            exists: true,
            state,
            is_placed_dead: is(12),
            has_model: is(2),
            is_model_read: is(6),
            cell: None,
            is_in_sky: is(6),
            is_far_in_sky: is(2),
            keeps_attention: is(5),
            is_in_elevator: is(6),
            owns_cell: is(2),
            has_ai: !is(10),
            is_held_back: is(10),
            is_disabled: is(25),
            is_deleted: is(25),
            is_being_read: is(20),
            is_model_leaving: is(20),
            is_from_plugin: is(2),
            is_persistent: is(2),
            is_temporary: is(5),
            rest: Rest { respawns: !is(3), is_essential: is(4), is_over: !is(3), is_forbidden: is(4) },
            package,
            next_package,
            interruption,
            is_escort: is(3),
            target,
            has_graph: is(2),
            has_mover: is(2),
            has_kept_ragdoll: is(3),
            has_kept_physics: is(3),
            is_in_power_armor: is(4),
            is_fighting: is(3),
            is_alert: is(3),
            is_arrested: is(3),
            talks_to_player: is(2),
            goes_on_for_player: is(3),
            has_voice_timer: is(2),
            health: if is(3) { 0.0 } else { 5.0 },
            position,
            is_place_bad: is(5),
            is_walking: is(3),
            flight: 0,
            crashes: is(2),
            follows_player: is(4),
            follows_player_now: is(3),
            keeps_up_with_player: is(3),
            escorts_player: is(6),
            is_for_quest: is(2),
            is_guard: is(3),
            is_alarmed: is(2),
            seat: 0,
            has_furniture: is(2),
            matters_in_location: is(2),
            grows_with_player: is(2),
            has_values: is(2),
            fading: 0,
            is_summoned: is(4),
            fetches: is(5),
            is_past_first_step: is(2),
            has_to_think: is(4),
            is_hidden: is(2),
            thinks: !is(5),
            followers: Vec::new(),
            parts: Parts::empty(),
            flags: flags & (mark::DEAD | mark::UPDATES_QUEST_TARGETS),
            more_flags: more_flags
                & (mark::IN_RANDOM_SCENE | mark::IS_DOWN | mark::UPDATES_ANIMATIONS | mark::IS_ANGRY),
            seen: 77,
        };
        if chance(random, 3) {
            somebody.seat = random.below(9) as u8;
        }
        if chance(random, 3) {
            somebody.flight = random.below(7) as u8;
        }
        if chance(random, 4) {
            somebody.fading = random.below(7) as u8;
        }
        if chance(random, 3) {
            somebody.followers = (0..random.below(4)).map(|_| random.below(CROWD as u32) as usize).collect();
        }
        somebody.cell = random_cell(random);
        somebody
    }

    fn place(&self, world: &World) -> Whereabouts {
        Whereabouts {
            is_placed_dead: self.is_placed_dead,
            has_model: self.has_model || self.is_model_read,
            is_loading_save: world.is_loading_save,
            cell: match self.cell {
                Some(3..=5) => CellNow::Loaded,
                Some(6..=8) => CellNow::Attached,
                _ => CellNow::Missing,
            },
            is_in_sky: self.cell.is_some() && self.is_in_sky,
            is_far_in_sky: self.is_far_in_sky,
            keeps_attention: self.cell.is_some() && self.keeps_attention,
        }
    }

    fn mover(&self, world: &World) -> Mover {
        let errand = Errand { package: self.package, interruption: self.interruption };
        let targets_player = self.target == Target::Player;
        let is_trespasser_gone =
            self.is_alarmed && matches!(self.target, Target::Other { trespasses: false, .. } | Target::Player);
        Mover {
            state: self.state,
            place: self.place(world),
            errand,
            body: Body {
                has_model: self.has_model,
                has_graph: self.has_graph,
                has_mover: self.has_mover,
                is_kept: self.has_kept_ragdoll || self.has_kept_physics,
                is_marked_dead: self.flags & mark::DEAD != 0,
            },
            is_in_power_armor: self.is_in_power_armor,
            wakes_placed_dead: world.wakes_placed_dead,
            is_being_read: self.is_being_read,
            is_world_ending: world.is_ending,
            is_fighting: self.is_fighting,
            is_alert: self.is_alert,
            is_arrested: self.is_arrested,
            talks_to_player: self.talks_to_player,
            goes_on_for_player: self.goes_on_for_player,
            has_voice_timer: self.has_voice_timer,
            has_health: self.health > 0.0,
            position: self.position,
            is_place_bad: self.is_place_bad,
            is_temporary: self.is_temporary,
            is_walking: self.is_walking,
            flight: FLIGHTS[usize::from(self.flight)],
            crashes: self.crashes,
            follows_player: self.follows_player,
            follows_player_now: self.follows_player_now,
            keeps_up_with_player: self.keeps_up_with_player,
            is_for_quest: self.is_for_quest,
            updates_quest_targets: self.flags & mark::UPDATES_QUEST_TARGETS != 0,
            is_in_elevator: self.cell.is_some() && self.is_in_elevator,
            owns_cell: self.cell.is_some() && self.owns_cell,
            is_player_inside: world.is_player_inside,
            is_guard: self.is_guard,
            posture: match self.seat {
                0 => Posture::Free,
                3 => Posture::Sits,
                7 => Posture::Sleeps,
                _ => Posture::Changes,
            },
            has_furniture: self.has_furniture,
            matters_in_location: self.matters_in_location,
            respawns: self.rest.respawns && !self.rest.is_forbidden,
            needs_values: self.grows_with_player && !self.has_values,
            is_leader_away: matches!(
                self.target,
                Target::Other {
                    attention: None | Some(Attention::MiddleHigh | Attention::MiddleLow | Attention::Low),
                    ..
                }
            ),
            is_trespasser_gone,
            is_angry: self.more_flags & mark::IS_ANGRY != 0,
            fading: FADINGS[usize::from(self.fading)],
            is_persistent: self.is_persistent,
            is_cell_being_read: self.cell == Some(2),
            has_cell: self.cell.is_some(),
            is_summoned: self.is_summoned,
            fetches: self.fetches,
            escorts_player: self.is_escort && errand.running().is_some() && targets_player,
            targets_player,
        }
    }
}

const FLIGHTS: [Flight; 7] = [
    Flight::None,
    Flight::TakingOff,
    Flight::Cruising,
    Flight::Hovering,
    Flight::Landing,
    Flight::Perching,
    Flight::Acting,
];

const FADINGS: [Fading; 7] = [
    Fading::None,
    Fading::In,
    Fading::Out,
    Fading::Arriving,
    Fading::Leaving,
    Fading::OutAndDisable,
    Fading::OutAndDelete,
];

/// How much of a cell there is, as the original counts it.
pub fn random_cell(random: &mut Random) -> Option<u8> {
    match random.below(12) {
        0 => None,
        1 => Some(2),
        2..=5 => Some(random.below(2) as u8),
        6..=8 => Some(3 + random.below(3) as u8),
        _ => Some(6 + random.below(3) as u8),
    }
}

impl Stage {
    pub fn random(random: &mut Random) -> Self {
        let mut made = SlotMap::<ActorKey, ()>::with_key();
        Self {
            keys: (0..CROWD).map(|_| made.insert(())).collect(),
            // Nobody thinks yet, and only who is close can have furniture.
            crowd: (0..CROWD).map(|_| Somebody { has_furniture: false, ..Somebody::random(random) }).collect(),
            world: World::default(),
            notes: Vec::new(),
        }
    }

    pub fn place_of(&self, actor: ActorKey) -> usize {
        self.keys.iter().position(|key| *key == actor).expect("somebody from here")
    }

    /// What follows from a deed, as far as it is asked for later.
    ///
    /// What it is does not matter, only that it is the same on both sides.
    pub fn did(&mut self, who: usize, deed: Deed) {
        let somebody = &mut self.crowd[who];
        match deed {
            Deed::EndInterruption => {
                somebody.interruption = None;
                if somebody.package.is_some_and(|package| package.kind.is_interruption()) {
                    somebody.package = somebody.next_package;
                }
            }
            Deed::ChoosePackage { .. } | Deed::CheckPackage => {
                std::mem::swap(&mut somebody.package, &mut somebody.next_package);
            }
            Deed::FinishDying => somebody.state = LifeState::Dead,
            Deed::GetUp | Deed::GetUpHealthy | Deed::Resurrect => {
                somebody.state = LifeState::Alive;
                if deed == Deed::GetUpHealthy {
                    somebody.more_flags &= !mark::IS_DOWN;
                }
            }
            Deed::CountAsStanding => somebody.seat = 0,
            Deed::LeaveFurniture => somebody.has_furniture = false,
            Deed::FinishGettingUp => {
                somebody.has_furniture = false;
                somebody.interruption = None;
            }
            Deed::RemoveModel => (somebody.has_model, somebody.is_model_read) = (false, false),
            Deed::ForgetBadPlace => somebody.is_place_bad = false,
            Deed::EndVoiceTimer => somebody.has_voice_timer = false,
            Deed::MarkDeleted => somebody.is_deleted = true,
            Deed::Disable { .. } => somebody.is_disabled = true,
            Deed::WorkOutValues => somebody.has_values = true,
            // These are no calls in the original, but only numbers that it writes.
            Deed::MarkDead => somebody.flags |= mark::DEAD,
            Deed::UpdateQuestTargets => somebody.flags |= mark::UPDATES_QUEST_TARGETS,
            Deed::MarkDown(true) => somebody.more_flags |= mark::IS_DOWN,
            Deed::UpdateAnimations => somebody.more_flags |= mark::UPDATES_ANIMATIONS,
            Deed::LeaveRandomScene => somebody.more_flags &= !mark::IN_RANDOM_SCENE,
            Deed::ForgetAnger => somebody.more_flags &= !mark::IS_ANGRY,
            Deed::NoteSeen { hour } => somebody.seen = hour,
            Deed::Make(parts) => {
                assert!(!somebody.parts.intersects(parts), "{parts:?} are there already");
                somebody.parts |= parts;
            }
            Deed::Forget(parts) => {
                assert!(somebody.parts.contains(parts), "{parts:?} are not there");
                somebody.parts -= parts;
                somebody.has_furniture &= !parts.contains(Parts::MUCH);
            }
            Deed::StopThinking => (somebody.parts, somebody.has_furniture) = (Parts::empty(), false),
            _ => {}
        }
        let is_call = !matches!(
            deed,
            Deed::MarkDead
                | Deed::UpdateQuestTargets
                | Deed::MarkDown(_)
                | Deed::UpdateAnimations
                | Deed::LeaveRandomScene
                | Deed::NoteSeen { .. }
                | Deed::Make(_)
                | Deed::Forget(_)
        );
        if is_call {
            self.notes.push(Note::Did(who, deed));
        }
    }
}

impl People for Stage {
    fn person(&self, actor: ActorKey) -> Option<Person> {
        let somebody = &self.crowd[self.place_of(actor)];
        somebody.exists.then(|| Person {
            state: somebody.state,
            place: somebody.place(&self.world),
            has_ai: somebody.has_ai,
            is_held_back: somebody.is_held_back,
            is_disabled: somebody.is_disabled,
            is_deleted: somebody.is_deleted,
            is_being_read: somebody.is_being_read,
            is_place_changing: somebody.is_model_leaving || somebody.cell == Some(2),
            is_from_plugin: somebody.is_from_plugin,
            is_persistent: somebody.is_persistent,
            keeps_company: somebody.package.is_some_and(|package| matches!(package.kind, Kind::Follow | Kind::Escort)),
            rest: somebody.rest,
        })
    }

    fn mover(&self, actor: ActorKey) -> Mover {
        self.crowd[self.place_of(actor)].mover(&self.world)
    }

    fn think(&mut self, actor: ActorKey, seconds: f32) -> bool {
        let who = self.place_of(actor);
        self.notes.push(Note::Thought(who, seconds));
        self.crowd[who].thinks
    }

    fn act(&mut self, actor: ActorKey, deed: Deed) {
        self.did(self.place_of(actor), deed);
    }

    fn look_away(&mut self, actor: ActorKey) -> LookAway {
        let who = self.place_of(actor);
        let somebody = &mut self.crowd[who];
        let asked = LookAway {
            is_for_quest: somebody.is_for_quest,
            package: somebody.package.map(|package| (package.kind, somebody.is_past_first_step)),
            has_to_think: somebody.has_to_think,
            is_out_of_sight: somebody.has_model && somebody.is_hidden,
        };
        if (LookAway { has_to_think: false, is_out_of_sight: true, ..asked }).skips_turn() {
            somebody.has_to_think = false;
        }
        asked
    }

    fn followers(&self, actor: ActorKey) -> Vec<ActorKey> {
        let followers = &self.crowd[self.place_of(actor)].followers;
        followers.iter().filter(|who| self.crowd[**who].exists).map(|who| self.keys[*who]).collect()
    }
}
