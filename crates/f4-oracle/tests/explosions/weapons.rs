//! Weapons of the owner with and without parts, and bodies that can be hit.

use std::sync::OnceLock;

use f4_ai::values::Known;
use f4_core::random::Random;
use f4_forms::{
    Forms, Link,
    body::BodyParts,
    instance::{Assembly, Attached, Buildable, MadeWeapon},
};
use f4_oracle::{game::Game, records::GameForm};

use super::{
    Address, bodies, call,
    loaded::{Loaded, form_of_number},
    one_of, people, read, write, zeros,
};

/// A weapon, as ours and as the game's.
#[derive(Clone, Copy, Debug)]
pub struct Weapon {
    pub ours: &'static MadeWeapon<'static>,
    pub form: Address,
    /// What its parts make of it. Without parts, the game uses the form.
    pub instance: Address,
}

/// A body, as ours and as the game's.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub ours: &'static BodyParts,
    pub theirs: Address,
}

/// Everything that a hit can be about.
pub struct Arsenal {
    pub loaded: &'static Loaded,
    pub weapons: Vec<Weapon>,
    pub bodies: Vec<Body>,
}

impl Arsenal {
    /// Makes all of it when this is first asked for.
    pub fn of(game: &mut Game) -> &'static Self {
        static ARSENAL: OnceLock<Arsenal> = OnceLock::new();
        let loaded = Loaded::of(game);
        ARSENAL.get_or_init(|| {
            people::set_player(game, people::somebody_else());
            let random = &mut Random::new(54);
            let forms: &'static Forms = &loaded.forms;
            let plain = Assembly::default();
            let weapons = forms.weapons.iter().flat_map(|form| {
                let address = loaded.address(form.id);
                let ours = Box::leak(Box::new(MadeWeapon::new(form, &plain, forms)));
                let with_parts = some_parts(Buildable::find(forms, form.id).unwrap(), random, forms);
                let with_parts = (!with_parts.parts.is_empty()).then(|| {
                    let mut ours = MadeWeapon::new(form, &with_parts, forms);
                    let instance = instance(game, address, &with_parts);
                    // Hardly any weapon of the owner has a value that protects from it.
                    if random.below(3) == 0 {
                        const RESISTANCE: usize = 0x128;
                        let value = Known::Rads.link();
                        ours.stats.resistance = Some(value);
                        write(instance, RESISTANCE, loaded.address(value.id));
                    }
                    Weapon { ours: Box::leak(Box::new(ours)), form: address, instance }
                });
                [Some(Weapon { ours, form: address, instance: 0 }), with_parts]
            });
            let weapons = weapons.flatten().collect();
            Self { loaded, weapons, bodies: make_bodies(game, loaded, random) }
        })
    }
}

/// Parts that fit, at most five.
fn some_parts(object: Buildable<'_>, random: &mut Random, forms: &Forms) -> Assembly {
    const TRIES: usize = 400;
    let parts: Vec<_> = forms.parts.iter().filter(|part| part.data.target == Some(object.tag)).collect();
    let mut assembly = Assembly::default();
    for _ in 0..TRIES {
        let part = parts[random.below(parts.len() as u32) as usize];
        if assembly.parts.len() < 5 {
            let new = Attached { part: Link::new(part.id), index: 0, rank: 1, is_disabled: false };
            assembly.attach(new, object, forms);
        }
    }
    assembly
}

/// What the game makes of a weapon with parts.
fn instance(game: &Game, form: Address, assembly: &Assembly) -> Address {
    let extra = call!(game, 0x1_4004_2480, fn(Address) -> Address, zeros(0x28));
    for &Attached { part, index, rank, .. } in &assembly.parts {
        let part = form_of_number(part.id.0);
        call!(game, 0x1_4003_bf70, fn(Address, Address, u8, u8, bool), extra, part, index, rank, false);
    }
    let mut made: Address = 0;
    // `TESBoundObject::ApplyMods`
    call!(game, 0x1_4032_4450, fn(Address, &mut Address, Address), form, &mut made, extra);
    made
}

/// The bodies of the owner's plugins, and again with other numbers.
fn make_bodies(game: &Game, loaded: &Loaded, random: &mut Random) -> Vec<Body> {
    const CONDITION: usize = 0x100;
    let conditions = |ours: &BodyParts, theirs: &GameForm| {
        for part in &ours.parts {
            let condition = part.numbers.actor_value.map_or(0, |value| loaded.address(value.id));
            write(bodies::part_in_game(theirs, part.numbers.kind), CONDITION, condition);
        }
    };
    let mut made = Vec::new();
    for (ours, theirs) in bodies::forms::<BodyParts>(game) {
        conditions(ours, &theirs);
        made.push(Body { ours, theirs: theirs.address });
    }
    for (ours, theirs) in bodies::forms::<BodyParts>(game) {
        conditions(ours, &theirs);
        let mut ours = ours.clone();
        for part in &mut ours.parts {
            let address = bodies::part_in_game(&theirs, part.numbers.kind);
            let numbers = &mut part.numbers;
            assert_eq!(read::<u8>(address, 0x115), numbers.kind);
            numbers.damage = one_of(random.number(), &[0.0, 0.5, 1.0, 2.5]);
            numbers.flags = random.number() as u8;
            numbers.health = one_of(random.number(), &[0, 1, 30, 100, 255]);
            numbers.hit_chance = one_of(random.number(), &[0, 1, 2, 50, 100]);
            numbers.explosion_chance = one_of(random.number(), &[0, 50, 99, 100, 200]);
            write(address, 0x80, numbers.damage);
            write(address, 0x114, numbers.flags);
            write(address, 0x116, [numbers.health, numbers.hit_chance, numbers.explosion_chance]);
        }
        made.push(Body { ours: Box::leak(Box::new(ours)), theirs: theirs.address });
    }
    made
}
