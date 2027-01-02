//! The made-up game around the controls.

use f4_ai::life::{Gun, Weapon};
use f4_core::random::Random;
use f4_gameplay::player::controls::{
    Caster, Casting, Deed, HeldWeapon, Hindrances, Hold, MagicHand, Now, Person, Picked, Play, Spell, Surroundings,
    Tape, Thrown,
};
use f4_world::ActorKey;
use slotmap::{Key, KeyData};

/// Whom a gamepad helps to aim at, if it is not who is looked at.
pub const SOMEBODY_ELSE: u64 = 7;
/// Who is looked at.
pub const PICKED: u64 = 5;

/// How things are, and what was asked for.
#[derive(Clone)]
pub struct Stage {
    pub now: Now,
    /// Whether the player wants to remember what they use for as long as the key is down.
    pub remembers_used: bool,
    deeds: Vec<Deed>,
    random: Random,
}

pub fn chance(random: &mut Random, part: f32) -> bool {
    random.between(0.0, 1.0) < part
}

pub fn actor(number: u64) -> ActorKey {
    KeyData::from_ffi(number | 1 << 32).into()
}

pub fn number(actor: ActorKey) -> u64 {
    actor.data().as_ffi() & 0xffff_ffff
}

fn spell(random: &mut Random) -> Spell {
    Spell {
        takes_both_hands: chance(random, 0.2),
        is_for_oneself: chance(random, 0.5),
        goes_on: chance(random, 0.5),
        charge: if chance(random, 0.5) { 0.0 } else { 0.5 },
    }
}

fn hand(random: &mut Random, has_magic: bool) -> MagicHand {
    let states =
        [Casting::Other, Casting::Charging, Casting::Ready, Casting::Released, Casting::Casting, Casting::GoingOn];
    let can_cast = has_magic && chance(random, 0.7);
    MagicHand {
        can_cast,
        spell: Some(spell(random)),
        // The original fails without somebody who casts a spell that one has.
        caster: (can_cast || chance(random, 0.9)).then(|| Caster {
            spell: chance(random, 0.6).then(|| spell(random)),
            state: states[random.below(6) as usize],
        }),
    }
}

fn weapon(random: &mut Random) -> Option<HeldWeapon> {
    chance(random, 0.85).then(|| HeldWeapon {
        is_gun: chance(random, 0.7),
        is_automatic: chance(random, 0.5),
        repeats: chance(random, 0.5),
        takes_any_thing: chance(random, 0.2),
        pause: chance(random, 0.7).then(|| if chance(random, 0.1) { 0.0 } else { random.between(0.02, 0.6) }),
    })
}

impl Stage {
    pub fn new(mut random: Random) -> Self {
        let mut now = Now { may_fight: true, may_use_things: true, can_run: true, ..Now::default() };
        now.weapon = Weapon::Out;
        now.held = weapon(&mut random);
        now.hands = [hand(&mut random, false), hand(&mut random, false)];
        Self { now, remembers_used: false, deeds: Vec::new(), random }
    }

    pub fn take_deeds(&mut self) -> Vec<Deed> {
        std::mem::take(&mut self.deeds)
    }

    /// Something else changes the state between two frames.
    pub fn drift(&mut self, seed: u32) {
        let mut random = Random::new(seed);
        let random = &mut random;
        let now = &mut self.now;
        // What is not wanted often keeps the rest from being tried.
        now.hindrances = if chance(random, 0.02) {
            Hindrances::from_bits_truncate(1 << random.below(Hindrances::all().bits().count_ones()))
        } else {
            Hindrances::empty()
        };
        for _ in 0..random.below(4) {
            let is_so = chance(random, 0.5);
            let is_mostly = chance(random, 0.9);
            let is_rarely = !is_mostly;
            match random.below(48) {
                0 => now.is_scope_open = is_rarely,
                1 => now.may_fight = is_mostly,
                2 => now.may_use_things = is_mostly,
                3 => now.may_carry = is_mostly,
                4 => now.may_open_pip_boy = is_so,
                5 => now.may_move = is_mostly,
                6 => now.has_bound_hands = is_so,
                7 => now.has_gamepad = is_so,
                8 => now.can_run = is_mostly,
                9 => now.wants_to_sprint = is_so,
                10 => now.is_sprinting = is_rarely,
                11 => now.is_moving = is_so,
                12 => now.is_crippled = is_rarely,
                13 => now.is_sneaking = is_so,
                14 => now.is_swimming = is_rarely,
                15 => now.is_in_air = is_rarely,
                16 => now.can_jump = is_so,
                17 => now.is_riding = is_rarely,
                18 => now.is_seated = is_rarely,
                19 => now.has_power_armor = is_so,
                20 => now.has_room_to_leave = is_so,
                21 => now.can_launch_core = is_so,
                22 => now.weapon = Weapon::from_number(random.below(6) as u8),
                23 => now.gun = Gun::from_number(random.below(9) as u8),
                24 | 25 => now.held = weapon(random),
                26 | 27 => {
                    now.kinds = [(); 2].map(|()| chance(random, 0.8).then(|| random.below(12) as u8));
                    if chance(random, 0.5) {
                        now.kinds[0] = Some(9);
                    }
                }
                28 => now.has_ammunition = is_so,
                29 => now.rounds = random.below(3),
                30 => now.attack = Play::ALL[random.below(Play::ALL.len() as u32) as usize],
                31 => now.blocks = is_so,
                32 => now.can_aim = is_mostly,
                33 => now.is_shooting = is_so,
                34 => now.is_striking = is_so,
                35 => now.holds_attack = is_rarely,
                36 => now.is_peaceful = is_so,
                37 => now.is_throwing = is_so,
                38 => now.thrown = is_so.then(|| Thrown { shows_way: chance(random, 0.5) }),
                39 => now.can_throw = is_so,
                40 => {
                    let has_magic = chance(random, 0.3);
                    now.hands = [hand(random, has_magic), hand(random, has_magic)];
                    now.casts_with_both = has_magic && chance(random, 0.3);
                    now.can_cast_with_both = has_magic && chance(random, 0.5);
                }
                41 | 42 => now.picked = is_mostly.then(|| picked(random)),
                43 => {
                    now.aimed_at = is_so.then(|| actor(if chance(random, 0.5) { PICKED } else { SOMEBODY_ELSE }));
                }
                44 => now.commands = is_rarely,
                45 => now.hold = [None, None, Some(Hold::Carried), Some(Hold::Telekinesis)][random.below(4) as usize],
                46 => {
                    now.is_talking = is_so;
                    now.is_turned_by_dialogue = chance(random, 0.5);
                }
                _ => {
                    now.is_in_vats = is_rarely;
                    now.is_in_shot = chance(random, 0.1);
                    now.is_building = chance(random, 0.1);
                    now.has_workshop = chance(random, 0.5);
                }
            }
        }
        // Who throws something has something to throw.
        now.is_throwing &= now.thrown.is_some();
    }
}

fn picked(random: &mut Random) -> Picked {
    let is_person = chance(random, 0.4);
    let tapes = [None, None, Some(Tape::Sound), Some(Tape::Screen)];
    Picked {
        person: is_person.then(|| Person {
            key: actor(PICKED),
            takes_commands: chance(random, 0.6),
            needs_healing: chance(random, 0.3),
            is_down: chance(random, 0.3),
        }),
        tape: if is_person { None } else { tapes[random.below(4) as usize] },
        is_held_for_use: chance(random, 0.15),
    }
}

impl Surroundings for Stage {
    fn now(&self) -> Now {
        self.now
    }

    fn act(&mut self, deed: Deed) -> bool {
        self.deeds.push(deed);
        if let Deed::RememberUsed(is_used) = deed {
            self.remembers_used = is_used && self.now.picked.is_some();
            return true;
        }
        let works = chance(&mut self.random, 0.6);
        let now = &mut self.now;
        match deed {
            Deed::Draw(is_out) if works => now.weapon = if is_out { Weapon::Drawing } else { Weapon::PuttingAway },
            Deed::Aim(aims) if works => now.gun = if aims { Gun::Aiming } else { Gun::Ready },
            Deed::TellOfShot { .. } => now.is_peaceful = false,
            Deed::ToggleSprint => now.wants_to_sprint = !now.wants_to_sprint,
            Deed::PickUp if works => now.hold = Some(Hold::Carried),
            Deed::PutDown | Deed::ThrowCarried(_) if works => now.hold = None,
            Deed::BeginCommand(_) => now.commands = works,
            Deed::StopTurning => now.is_turned_by_dialogue = false,
            Deed::UsePicked if works => now.picked = None,
            Deed::Play(_) => {
                now.is_shooting = chance(&mut self.random, 0.7);
                now.is_striking = chance(&mut self.random, 0.4);
                now.blocks = chance(&mut self.random, 0.3);
            }
            Deed::StopSneaking => now.is_sneaking = false,
            _ => {}
        }
        works
    }
}
