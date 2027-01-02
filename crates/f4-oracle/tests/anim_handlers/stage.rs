//! Made-up people, and what both sides did with them.

use std::{cell::RefCell, collections::HashMap};

use f4_ai::{
    combat::attacks::{AttackState, EquipIndex},
    life::{Flight, Gun, Interacting, KnockedDown, Posture, Recoil, Weapon as Place},
    packages::tree::use_object::activation::Rest,
};
use f4_core::{name::Name, random::Random};
use f4_forms::{FormId, Link, furnishing::AnimationObject};
use f4_gameplay::triggers::{
    Animated, Animation, Body, Casting, Channel, Deed, Fetched, Furniture, Landing, Mover, Opponent, Others, Player,
    Prey, Rules, Shout, Trigger, View, VoiceStep, Weapon,
};
use f4_save::actor::Attention;
use f4_world::{ActorKey, ReferenceKey};
use glam::Vec3;
use slotmap::{Key, KeyData};

/// One thing that somebody had to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Note {
    Did(Deed),
    Played(Animation),
    Released(Channel),
    Hid(ReferenceKey, Name, bool),
    HidWeapons(bool),
    Healed,
}

/// Who and what there is. Each has a number, which is also its handle in the game.
pub mod who {
    pub const ACTOR: u32 = 1;
    pub const MOUNT: u32 = 2;
    pub const PARTNER: u32 = 3;
    pub const SCENE: u32 = 4;
    pub const OPPONENT: u32 = 5;
    pub const AIMED_AT: u32 = 6;
    pub const PREY: u32 = 7;
    pub const HELPER: u32 = 8;
    pub const PLAYER: u32 = 9;
    pub const SITTER: u32 = 10;
    pub const RESERVED: u32 = 11;
    pub const OCCUPIED: u32 = 12;
    pub const MARKER: u32 = 13;
    pub const DOOR: u32 = 14;
    pub const FETCHED: u32 = 15;
    pub const COUNT: u32 = 16;
}

pub fn actor(number: u32) -> ActorKey {
    KeyData::from_ffi(1 << 32 | u64::from(number)).into()
}

pub fn reference(number: u32) -> ReferenceKey {
    actor(number).into()
}

/// The number of somebody.
pub fn number(key: ActorKey) -> u32 {
    key.data().as_ffi() as u32
}

/// Everything that one case needs to know. The stand-ins of the game answer from it, and our side is told the same.
#[derive(Clone, Debug)]
pub struct Stage {
    pub body: Body,
    pub posture: Posture,
    /// What is in which slot. The others are empty.
    pub weapons: Vec<(u32, Weapon)>,
    /// How far a blow has come, for slots without a weapon.
    pub blow: AttackState,
    pub casting: [Option<Casting>; 3],
    /// Whether charging fails, so that there is no spell any more.
    pub loses_spell: bool,
    /// Whether what is asked next works, as bits that are used up one by one.
    pub answers: u32,
    pub zoom: f32,
    pub reserved: Option<Furniture>,
    pub occupied: Option<Furniture>,
    pub interacts_with: Option<ReferenceKey>,
    pub has_node: bool,
    pub prey: Option<Prey>,
    pub objects: HashMap<Name, u32>,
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
    stage(|stage| stage.act(deed));
}

pub fn chance(random: &mut Random, of: u32) -> bool {
    random.below(of) == 0
}

fn maybe<T>(random: &mut Random, value: T) -> Option<T> {
    chance(random, 2).then_some(value)
}

fn attention(random: &mut Random) -> Option<Attention> {
    let levels = [Attention::High, Attention::High, Attention::MiddleHigh, Attention::MiddleLow, Attention::Low];
    levels.get(random.below(6) as usize).copied()
}

pub const ATTACKS: [AttackState; 17] = [
    AttackState::None,
    AttackState::Draw,
    AttackState::Swing,
    AttackState::Hit,
    AttackState::NextAttack,
    AttackState::FollowThrough,
    AttackState::Bash,
    AttackState::BowDraw,
    AttackState::BowAttached,
    AttackState::BowDrawn,
    AttackState::BowReleasing,
    AttackState::BowReleased,
    AttackState::BowNextAttack,
    AttackState::BowFollowThrough,
    AttackState::Fire,
    AttackState::Firing,
    AttackState::Fired,
];

pub const RESTS: [Rest; 9] = [
    Rest::Up,
    Rest::WantsToSit,
    Rest::WaitsToSit,
    Rest::Sits,
    Rest::WantsToStand,
    Rest::WantsToSleep,
    Rest::WaitsToSleep,
    Rest::Sleeps,
    Rest::WantsToWake,
];

pub const MOVER_COUNT: usize = 3;

const MOVERS: [Mover; MOVER_COUNT] = [Mover::Steps, Mover::Animation, Mover::AnimationWithTurning];

fn weapon(random: &mut Random, slot: u32) -> Weapon {
    let mut sound = |kind| maybe(random, Link::new(FormId(0x100 * (slot + 1) + kind)));
    let (attack_sound, equip_sound) = (sound(1), sound(2));
    let (unequip_sound, fast_equip_sound) = (sound(3), sound(4));
    // People mostly attack.
    let attack = ATTACKS[if chance(random, 2) { 14 + random.below(3) } else { random.below(17) } as usize];
    Weapon { attack, is_automatic: chance(random, 2), attack_sound, equip_sound, unequip_sound, fast_equip_sound }
}

fn furniture(random: &mut Random, number: u32) -> Furniture {
    let users = [who::ACTOR, who::SITTER].map(|user| maybe(random, actor(user)));
    Furniture {
        key: reference(number),
        is_power_armor: chance(random, 3),
        is_terminal: chance(random, 3),
        view: [View::Any, View::FirstPerson, View::ThirdPerson][random.below(3) as usize],
        allows_other_view: chance(random, 2),
        limits_controls: chance(random, 2),
        allows_combat: chance(random, 2),
        waits_until_full: !chance(random, 3),
        has_free_place: chance(random, 3),
        users: users.into_iter().chain([None]).collect(),
    }
}

impl Stage {
    pub fn random(random: &mut Random) -> Self {
        let mut flag = || chance(random, 2);
        let player = Player {
            is_switching_view: flag(),
            is_in_combat: flag(),
            is_first_person: flag(),
            aimed_at: flag().then(|| actor(who::AIMED_AT)),
            bow_time_factor: if flag() { 0.5 } else { 0.75 },
            is_time_taken: flag(),
            is_bow_zoomed: flag(),
            is_pipboy_starting: flag(),
            orders_healing: flag(),
            helper: flag().then(|| actor(who::HELPER)),
            helper_has_stealth_boy: flag(),
            has_chosen_stimpak: flag(),
        };
        let body = Body {
            key: actor(who::ACTOR),
            is_player: flag(),
            is_dead: flag() && flag(),
            is_dead_for_good: flag(),
            is_death_held: flag(),
            is_watched: flag(),
            is_on_mount: flag() && flag(),
            mount: flag().then(|| actor(who::MOUNT)),
            has_model: flag() || flag(),
            has_physics: flag() || flag(),
            has_walker: flag() || flag(),
            is_supported: flag(),
            is_swimming: flag(),
            is_mount: flag(),
            scale: 1.0,
            is_walker_in_physics: flag() || flag(),
            has_ragdoll: flag(),
            is_ragdoll_in_physics: flag(),
            knows_physics: flag(),
            graph_runs: flag(),
            get_up_type: 0,
            should_aim: flag().then(&mut flag),
            mover: None,
            is_in_combat: flag(),
            wears_power_armor: flag() && flag(),
            has_own_power_armor: flag(),
            only_swims: flag() && flag(),
            floats: flag(),
            stays_in_furniture: flag(),
            is_loading: flag() && flag() && flag(),
            can_fall: flag(),
            partner: flag().then(|| actor(who::PARTNER)),
            scene_partner: flag().then(|| actor(who::SCENE)),
            door: flag().then(|| reference(who::DOOR)),
            fetched: flag().then(|| Fetched {
                key: reference(who::FETCHED),
                is_with_player: flag() && flag(),
                resists: flag() && flag(),
            }),
            is_uninterruptible: flag(),
            is_to_be_interrupted: flag(),
            has_idle: flag(),
            has_stimpak: flag(),
            has_stealth_boy: flag(),
            player,
            ..Body::default()
        };
        let loses_spell = flag() && flag();
        let has_node = flag();
        let landing = Landing {
            place: Vec3::from_array(std::array::from_fn(|_| random.between(-9000.0, 9000.0))),
            heading: random.between(-3.0, 3.0),
            marker: maybe(random, reference(who::MARKER)),
        };
        let shout = Shout {
            variation: random.below(4).checked_sub(1),
            recovery: std::array::from_fn(|_| random.between(1.0, 90.0)),
            recovery_factor: random.between(0.1, 2.0),
        };
        let opponent =
            Opponent { key: actor(who::OPPONENT), can_fall: !chance(random, 3), attention: attention(random) };
        let body = Body {
            attention: attention(random),
            get_up_type: random.below(4) as i32,
            scale: random.between(0.1, 3.0),
            mover: MOVERS.get(random.below(4) as usize).copied(),
            rest: RESTS[random.below(9) as usize],
            weapon_slot: random.below(3),
            striking_slot: random.below(10).checked_sub(5),
            opponent: maybe(random, opponent),
            landing: maybe(random, landing),
            voice: if chance(random, 3) { VoiceStep::Charging } else { VoiceStep::Ready },
            shout: Some(shout),
            ..body
        };
        let posture = Posture {
            flight: Flight::from_number(random.below(4) as u8),
            knocked: KnockedDown::from_number(random.below(9) as u8),
            tracks_with_head: chance(random, 2),
            is_reanimating: chance(random, 4),
            weapon: Place::from_number(random.below(6) as u8),
            gun: Gun::from_number(random.below(9) as u8),
            recoil: Recoil::from_number(random.below(3) as u8),
            is_staggered: chance(random, 2),
            // The game tells from this whether somebody sits, and the rest from their furniture.
            interacting: match body.rest {
                Rest::Up => Interacting::No,
                Rest::Sits | Rest::Sleeps => Interacting::Yes,
                Rest::WantsToStand | Rest::WantsToWake => Interacting::Ending,
                _ => Interacting::Beginning,
            },
            turns_to_look: chance(random, 2),
            ..Posture::default()
        };
        let weapons = (0..5).filter(|_| !chance(random, 3)).collect::<Vec<_>>();
        let weapons = weapons.into_iter().map(|slot| (slot, weapon(random, slot))).collect();
        let casting = std::array::from_fn(|_| {
            let casting = Casting { has_spell: !chance(random, 3), is_requested: chance(random, 2) };
            (!chance(random, 4)).then_some(casting)
        });
        let reserved = furniture(random, who::RESERVED);
        let occupied = furniture(random, who::OCCUPIED);
        let prey = Prey { actor: maybe(random, actor(who::PREY)), is_death_held: chance(random, 2) };
        let occupied = (!chance(random, 3)).then_some(occupied);
        let interacts_with = match random.below(4) {
            0 => None,
            1 => Some(reference(who::RESERVED)),
            _ => occupied.as_ref().map(|furniture| furniture.key),
        };
        Self {
            // Nobody has anything of this without thinking.
            reserved: (!chance(random, 4) && body.attention.is_some()).then_some(reserved),
            occupied: occupied.filter(|_| body.attention.is_some()),
            body,
            posture,
            weapons,
            blow: ATTACKS[random.below(7) as usize],
            casting,
            loses_spell,
            answers: random.number(),
            zoom: if chance(random, 2) { 0.0 } else { random.between(0.1, 20.0) },
            interacts_with,
            has_node,
            // Nobody is tied without physics, or with a model that is not there.
            prey: (!chance(random, 4) && body.has_physics).then_some(prey),
            objects: HashMap::from([(Name::new("AnimObjectCup"), 0xc0), (Name::new("AnimObjectPipe"), 0xc1)]),
            notes: Vec::new(),
        }
    }

    /// Lets our side answer an event.
    pub fn trigger(&mut self, rules: &Rules, trigger: Trigger, payload: &str) -> bool {
        let (body, mut posture) = (self.body, self.posture);
        let result = Animated { rules, body: &body, posture: &mut posture, others: self }.trigger(trigger, payload);
        self.posture = posture;
        result
    }

    /// Whether the next thing works.
    pub fn answer(&mut self) -> bool {
        let works = self.answers & 1 != 0;
        self.answers >>= 1;
        works
    }

    pub fn note(&mut self, note: Note) -> bool {
        self.notes.push(note);
        self.answer()
    }
}

impl Others for Stage {
    /// Notes it, and lets happen what the game asks for afterwards.
    fn act(&mut self, deed: Deed) {
        self.notes.push(Note::Did(deed));
        match deed {
            Deed::SetAttack(slot, state) => match self.weapons.iter_mut().find(|(other, _)| *other == slot.0) {
                Some((_, weapon)) => weapon.attack = state,
                None => self.blow = state,
            },
            // A blow can end at once.
            Deed::Strike(_) if self.answer() => self.blow = AttackState::None,
            Deed::Charge(channel) if self.loses_spell => {
                if let Some(casting) = &mut self.casting[channel as usize] {
                    casting.has_spell = false;
                }
            }
            Deed::Rest { rest: Rest::Sits, .. } => self.occupied = self.reserved.clone(),
            _ => {}
        }
    }

    fn animate(&mut self, animation: Animation) -> bool {
        self.note(Note::Played(animation))
    }

    fn weapon(&self, slot: EquipIndex) -> Option<Weapon> {
        self.weapons.iter().find(|(other, _)| *other == slot.0).map(|(_, weapon)| *weapon)
    }

    fn weapons(&self) -> Vec<Weapon> {
        self.weapons.iter().map(|(_, weapon)| *weapon).collect()
    }

    fn attack_state(&self, slot: EquipIndex) -> AttackState {
        self.weapon(slot).map_or(self.blow, |weapon| weapon.attack)
    }

    fn bow_zoom(&mut self, _: EquipIndex) -> f32 {
        self.zoom
    }

    fn casting(&self, channel: Channel) -> Option<Casting> {
        self.casting[channel as usize]
    }

    fn release(&mut self, channel: Channel) -> bool {
        self.note(Note::Released(channel))
    }

    fn reserved(&self) -> Option<Furniture> {
        self.reserved.clone()
    }

    fn occupied(&self) -> Option<Furniture> {
        self.occupied.clone()
    }

    fn interacts_with(&self) -> Option<ReferenceKey> {
        self.interacts_with
    }

    fn hide_bone(&mut self, of: ReferenceKey, bone: Name, hides: bool) -> bool {
        self.note(Note::Hid(of, bone, hides))
    }

    fn has_node(&self, _: ReferenceKey, _: Name) -> bool {
        self.has_node
    }

    fn hide_weapons(&mut self, hides: bool) -> bool {
        self.note(Note::HidWeapons(hides))
    }

    fn prey(&self, _: Name) -> Option<Prey> {
        self.prey
    }

    fn object(&self, name: Name) -> Option<Link<AnimationObject>> {
        self.objects.get(&name).map(|id| Link::new(FormId(*id)))
    }

    fn heal_target(&mut self) -> bool {
        self.note(Note::Healed)
    }
}
