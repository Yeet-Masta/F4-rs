//! Two people, of whom one may hit the other. What the game asks about them is answered here, and ours gets the same
//! answers. What is asked of perks, and what is cast, is written down in its order.

use std::{cell::RefCell, ffi::c_void};

use f4_formats::plugin::Tag;
use f4_forms::{
    Any, FormId, Link,
    actor_value::ActorValue,
    combat::DamageType,
    perk::place::{PerkPlace, Subject},
    person::Attack,
};
use f4_gameplay::hit::{Aggressor, Fighters, PerkQuestion, Reach, Side, Target};
use f4_oracle::game::Game;
use f4_physics::BodyKey;
use f4_world::ReferenceKey;
use glam::Vec3;
use slotmap::KeyData;

use super::{Address, Changes, mixed, one_of, read, weapons::Weapon, write, zeros};

/// The numbers of the two and of what flies between them, as forms and for references that hold on to them.
pub const AGGRESSOR: u32 = 1;
pub const TARGET: u32 = 2;
pub const SOURCE: u32 = 3;

/// The key of ours for one of these numbers.
pub fn key(number: u32) -> ReferenceKey {
    KeyData::from_ffi(1 << 32 | u64::from(number)).into()
}

/// The key of ours for the body of a limb.
pub fn body_key(number: u32) -> BodyKey {
    KeyData::from_ffi(1 << 32 | u64::from(number)).into()
}

/// Something that both did.
#[derive(Clone, Debug, PartialEq)]
pub enum Seen {
    /// Perks were asked. About whom and what is sorted, as the original has the wrong order at one place.
    Perks { place: u8, whose: u32, about: Vec<u32>, number: u32 },
    /// Whether the target sees the aggressor was asked.
    Detection { urgent: bool },
    /// A spell of a kind of damage was cast.
    Cast(u32),
}

/// The situation.
#[derive(Default)]
pub struct Scene {
    pub seed: u32,
    pub aggressor: Option<Aggressor<'static>>,
    pub target: Option<Target<'static>>,
    pub unarmed: Option<Weapon>,
    /// The weapon that the target has, with its stagger.
    pub held: Option<Weapon>,
    /// The one that the aggressor has.
    pub weapon: Option<Weapon>,
    pub ammo: Address,
    pub objects: [Address; 4],
    pub attack: Address,
    pub body: Address,
    /// Whether both have a model.
    pub stands: bool,
    /// Whether nobody is to blame for what happens.
    pub is_nobodys: bool,
    /// Whether the original does not know from where an attack comes.
    pub has_no_way: bool,
    pub is_menu_open: bool,
    /// What touches the target.
    pub impact: Address,
    /// How far the projectile flew.
    pub distance: f32,
    /// The bone that is near something that falls.
    pub bone: Option<(Vec3, Option<u8>)>,
    pub thrown_by_mind: Option<f32>,
    pub is_own: bool,
    pub difficulty: i32,
    pub seen: Vec<Seen>,
}

thread_local! {
    pub static SCENE: RefCell<Scene> = RefCell::default();
}

fn scene<R>(action: impl FnOnce(&mut Scene) -> R) -> R {
    SCENE.with_borrow_mut(action)
}

impl Scene {
    fn roll(&self, about: &[u32]) -> u32 {
        mixed(&[&[self.seed][..], about].concat())
    }

    fn is(&self, question: u32) -> bool {
        self.roll(&[question]).is_multiple_of(2)
    }

    fn value(&self, whose: u32, value: u32) -> f32 {
        const HEALTH: u32 = 724;
        let roll = self.roll(&[100, whose, value]);
        if value == HEALTH {
            one_of(roll, &[0.0, 1.0, 20.0, 100.0, 300.0, 1000.0])
        } else {
            one_of(roll, &[0.0, 0.0, 1.0, 1.0, 5.0, 20.0, 50.0, 100.0, 150.0, 800.0, -10.0, 33.5])
        }
    }

    fn perks(&mut self, place: u8, whose: u32, about: Vec<u32>, number: f32) -> f32 {
        self.seen.push(Seen::Perks { place, whose, about, number: number.to_bits() });
        let roll = self.roll(&[200, place.into(), whose]);
        number * one_of(roll, &[1.0, 1.0, 1.0, 0.0, 0.5, 1.5, 2.0])
            + one_of(roll / 7, &[0.0, 0.0, 0.0, 1.0, 7.25, -3.0])
    }

    fn sees(&mut self, urgent: bool) -> i32 {
        self.seen.push(Seen::Detection { urgent });
        one_of(self.roll(&[300, urgent.into()]), &[-5, 0, 1, 30])
    }

    fn vector(&self, about: u32) -> Vec3 {
        Vec3::from_array([0, 1, 2].map(|axis| (self.roll(&[about, axis]) % 2001) as f32 * 0.25 - 250.0))
    }

    /// A limb, or none.
    fn limb(&self, about: u32) -> Option<u8> {
        (self.roll(&[about]) % 28).checked_sub(2).map(|limb| limb as u8)
    }

    fn sight(&self) -> Option<f32> {
        self.is(401).then(|| (self.roll(&[402]) % 512) as f32)
    }
}

/// A value of one of the two, in the situation that `seed` makes.
pub fn value(seed: u32, whose: u32, value: Link<ActorValue>) -> f32 {
    Scene { seed, ..Scene::default() }.value(whose, value.id.0)
}

/// Ours asks here.
pub struct Ours;

impl Fighters for Ours {
    fn value(&self, whose: Side, value: Link<ActorValue>) -> f32 {
        scene(|scene| scene.value(number_of(whose), value.id.0))
    }

    fn limited_value(&self, whose: Side, value: Link<ActorValue>) -> f32 {
        scene(|scene| scene.value(number_of(whose) + 10, value.id.0))
    }

    fn full_health(&self) -> f32 {
        scene(|scene| scene.value(TARGET + 20, 724))
    }

    fn ask_perks(&mut self, question: &PerkQuestion<'_>, number: f32) -> f32 {
        let whose = number_of(question.whose);
        scene(|scene| {
            let subjects = PerkPlace::new(question.place.0).unwrap().subjects;
            let about = subjects.iter().filter_map(|subject| match subject {
                Subject::Target | Subject::Attacker => match question.whose {
                    Side::Aggressor => scene.target.as_ref().map(|_| TARGET),
                    Side::Target => scene.aggressor_for_perks().filter(|_| question.knows_other),
                },
                Subject::Weapon | Subject::AttackerWeapon => question.weapon.map(|weapon| weapon.form.id.0),
                Subject::DamageType => question.kind.map(|kind| kind.id.0),
                _ => None,
            });
            let mut about: Vec<_> = about.collect();
            about.sort_unstable();
            scene.perks(question.place.0, whose, about, number)
        })
    }

    fn sees_aggressor(&mut self, urgent: bool) -> i32 {
        scene(|scene| scene.sees(urgent))
    }

    fn is_immune(&self, kind: Link<DamageType>) -> bool {
        scene(|scene| scene.roll(&[500, kind.id.0]).is_multiple_of(5))
    }

    fn armor_over(&self, condition: Option<Link<ActorValue>>) -> f32 {
        scene(|scene| scene.value(30, condition.map_or(0, |value| value.id.0)))
    }

    fn cast(&mut self, spell: Link<Any>) {
        scene(|scene| scene.seen.push(Seen::Cast(spell.id.0)));
    }

    fn faces_danger(&mut self) -> bool {
        scene(|scene| scene.is(600))
    }

    fn is_faced(&mut self) -> bool {
        scene(|scene| scene.is(601))
    }

    fn node_of_limb(&self, limb: Option<u8>) -> Option<(Vec3, Option<BodyKey>)> {
        let limb = limb.map_or(99, u32::from);
        scene(|scene| {
            let is_there = !scene.roll(&[700, limb]).is_multiple_of(4);
            is_there.then(|| (scene.vector(710 + limb), Some(body_key(1))))
        })
    }

    fn reach(&mut self) -> Option<Reach> {
        scene(|scene| {
            let is_player = scene.aggressor.as_ref().is_some_and(|aggressor| aggressor.is_player);
            let seen = scene.sight().filter(|_| is_player);
            scene.stands.then(|| Reach {
                aggressor: scene.vector(800),
                target: scene.vector(801),
                seen: seen.map(|length| (scene.vector(802) + scene.vector(803) * length, scene.limb(804))),
                swing: scene.is(805).then(|| scene.vector(806)),
                nearest: if scene.is(807) { scene.limb(808) } else { None },
            })
        })
    }
}

impl Scene {
    /// Who attacks, unless nobody is to blame.
    fn aggressor_for_perks(&self) -> Option<u32> {
        self.aggressor.as_ref().filter(|_| !self.is_nobodys).map(|_| AGGRESSOR)
    }
}

fn number_of(side: Side) -> u32 {
    match side {
        Side::Aggressor => AGGRESSOR,
        Side::Target => TARGET,
    }
}

/// The functions that answer the game.
mod answers {
    use super::*;

    const ID: usize = 0x14;

    /// Which of the two an object is.
    fn who(object: Address) -> u32 {
        read(object, ID)
    }

    fn write_thing(place: Address, weapon: Option<Weapon>) {
        write(place, 0, weapon.map_or([0, 0], |weapon| [weapon.form, weapon.instance]));
        if let Some(instance) = weapon.map(|weapon| weapon.instance).filter(|&instance| instance != 0) {
            write(instance, 8, read::<u32>(instance, 8) + 1);
        }
    }

    pub extern "win64" fn nothing() -> usize {
        0
    }

    pub extern "win64" fn object_of(handle: &u32, place: &mut Address) {
        *place = scene(|scene| scene.objects[*handle as usize]);
        if *place != 0 {
            write(*place, 0x28, read::<u32>(*place, 0x28) + 1);
        }
    }

    pub extern "win64" fn handle_of(object: Address, place: &mut u32) -> &mut u32 {
        *place = who(object);
        place
    }

    pub extern "win64" fn is_bashing(_: Address) -> bool {
        scene(|scene| scene.aggressor.as_ref().unwrap().is_bashing)
    }

    pub extern "win64" fn unarmed(actor: Address, place: Address) -> Address {
        let is_target = who(actor) == TARGET;
        // What the target has in its fists only counts for stagger.
        let weapon = scene(|scene| if is_target { scene.held } else { scene.unarmed });
        write_thing(place, weapon);
        place
    }

    pub extern "win64" fn attack(_: Address) -> Address {
        scene(|scene| &raw const scene.attack).expose_provenance()
    }

    pub extern "win64" fn ammo() -> Address {
        scene(|scene| scene.ammo)
    }

    pub extern "win64" fn condition() -> f32 {
        scene(|scene| scene.aggressor.as_ref().unwrap().weapon_condition)
    }

    /// A shield is a form of armor without an instance, in which only two numbers count.
    pub extern "win64" fn shield(actor: Address, place: Address) -> Address {
        const RATING: usize = 0x2a4;
        const STAGGER: usize = 0x2a0;
        const TYPE: usize = 0x1a;
        const ARMOR: u8 = 0x1d;
        thread_local!(static SHIELDS: [Address; 3] = [(); 3].map(|()| zeros(0x400)));
        let who = who(actor);
        let shield = scene(|scene| match who {
            AGGRESSOR => scene.aggressor.as_ref().unwrap().shield,
            _ => scene.target.as_ref().unwrap().shield,
        });
        let form = SHIELDS.with(|shields| shields[who as usize]);
        let shield = shield.map_or(0, |shield| {
            write(form, TYPE, ARMOR);
            write(form, RATING, shield.rating);
            write(form, STAGGER, shield.stagger);
            form
        });
        write(place, 0, [shield, 0]);
        place
    }

    pub extern "win64" fn is_blocking(_: Address) -> bool {
        scene(|scene| scene.target.as_ref().unwrap().is_blocking)
    }

    pub extern "win64" fn place_of_weapon(_: Address, place: &mut i32, _: Address) -> &mut i32 {
        *place = scene(|scene| if scene.target.as_ref().unwrap().has_weapon { 0 } else { -1 });
        place
    }

    pub extern "win64" fn current_weapon(actor: Address, place: Address, _: u32) -> Address {
        let is_target = who(actor) == TARGET;
        let weapon = scene(|scene| if is_target { scene.held.filter(|_| scene.is(900)) } else { scene.weapon });
        write_thing(place, weapon);
        place
    }

    pub extern "win64" fn is_within_angle(first: Address, _second: Address) -> bool {
        let question = if who(first) == TARGET { 600 } else { 601 };
        scene(|scene| scene.is(question))
    }

    pub extern "win64" fn is_harmless(_: Address) -> bool {
        scene(|scene| scene.aggressor.as_ref().unwrap().is_harmless)
    }

    pub extern "win64" fn is_sneaking(_: Address) -> bool {
        scene(|scene| scene.aggressor.as_ref().unwrap().is_sneaking)
    }

    pub extern "win64" fn fights() -> bool {
        scene(|scene| scene.target.as_ref().unwrap().awareness.seconds_in_fight.is_some())
    }

    pub extern "win64" fn sees(_: Address, _: Address, priority: u32) -> i32 {
        const NORMAL: u32 = 3;
        scene(|scene| scene.sees(priority == NORMAL))
    }

    pub extern "win64" fn is_in_kill_move(_: Address) -> bool {
        scene(|scene| scene.target.as_ref().unwrap().is_in_kill_move)
    }

    pub extern "win64" fn is_immune(_: Address, kind: Address) -> bool {
        let kind: u32 = read(kind, ID);
        scene(|scene| scene.roll(&[500, kind]).is_multiple_of(5))
    }

    pub extern "win64" fn body(_: Address) -> Address {
        scene(|scene| scene.body)
    }

    /// The node of a limb, whose body is an object that counts who uses it.
    pub extern "win64" fn node(_process: Address, limb: i32) -> Address {
        const PLACE: usize = 0xa0;
        thread_local!(static NODE: Address = zeros(0x200));
        let limb = u32::try_from(limb).unwrap_or(99);
        let node = NODE.with(|&node| node);
        scene(|scene| {
            if scene.roll(&[700, limb]).is_multiple_of(4) {
                return 0;
            }
            write(node, PLACE, scene.vector(710 + limb).to_array());
            node
        })
    }

    pub extern "win64" fn collision_object() -> Address {
        thread_local!(static OBJECT: Address = counted());
        OBJECT.with(|&object| object)
    }

    pub extern "win64" fn height() -> f32 {
        scene(|scene| scene.target.as_ref().unwrap().height)
    }

    /// The model of one of the two: its middle.
    pub extern "win64" fn model(actor: Address) -> Address {
        const MIDDLE: usize = 0xb0;
        thread_local!(static MODELS: [Address; 2] = [(); 2].map(|()| zeros(0x200)));
        let index = usize::from(who(actor) == TARGET);
        let model = MODELS.with(|models| models[index]);
        scene(|scene| {
            write(model, MIDDLE, scene.vector(800 + index as u32).to_array());
            if scene.stands { model } else { 0 }
        })
    }

    pub extern "win64" fn eyes(_: Address, place: &mut [f32; 3], direction: &mut [f32; 3]) {
        scene(|scene| (*place, *direction) = (scene.vector(802).to_array(), scene.vector(803).to_array()));
    }

    /// Something with a parent whose number says which limb it is.
    fn part(limb: Option<u8>) -> Address {
        const PARENT: usize = 0x28;
        const FUNCTIONS: usize = 0x200;
        thread_local!(static PART: [Address; 2] = {
            let functions = zeros(FUNCTIONS);
            (0..FUNCTIONS).step_by(8).for_each(|place| write(functions, place, nothing as *const c_void));
            let part = zeros(0x200);
            let parent = zeros(0x200);
            write(part, 0, functions);
            write(part, PARENT, parent);
            [part, parent]
        });
        let [part, parent] = PART.with(|&part| part);
        write(parent, 0x100, limb.map_or(-1, i32::from));
        part
    }

    pub extern "win64" fn limb_of_node(_: Address, node: Address) -> i32 {
        read(node, 0x100)
    }

    pub extern "win64" fn look(_: Address, _: Address, _: Address, length: &mut f32) -> Address {
        let (sight, limb) = scene(|scene| (scene.sight(), scene.limb(804)));
        sight.map_or(0, |sight| {
            *length = sight;
            part(limb)
        })
    }

    pub extern "win64" fn swing(_: Address, _: u32, way: &mut [f32; 3]) -> bool {
        scene(|scene| {
            *way = scene.vector(806).to_array();
            scene.is(805)
        })
    }

    pub extern "win64" fn weapon_position(_: Address, place: Address, _: u32) -> Address {
        write(place, 0, [0.0_f32; 3]);
        place
    }

    pub extern "win64" fn nearest() -> Address {
        let limb = scene(|scene| scene.is(807).then(|| scene.limb(808)));
        limb.map_or(0, part)
    }

    pub extern "win64" fn armor_over(_: Address, condition: Address) -> f32 {
        let condition = if condition == 0 { 0 } else { read(condition, ID) };
        scene(|scene| scene.value(30, condition))
    }

    pub extern "win64" fn impact(_: Address, _: Address) -> Address {
        scene(|scene| scene.impact)
    }

    /// Only how far it flew is decided here. What that means is up to the original.
    pub extern "win64" fn part_at_distance(projectile: Address, _: Address) -> f32 {
        const WEAPON: usize = 0x238;
        const PART: usize = 0x1_4066_1ac0;
        let (shooter, distance) = scene(|scene| (scene.objects[AGGRESSOR as usize], scene.distance));
        // SAFETY: the game is where it was built for, as it calls this.
        let part = unsafe { std::mem::transmute::<usize, extern "win64" fn(Address, Address, f32) -> f32>(PART) };
        part(shooter, projectile + WEAPON, distance)
    }

    pub extern "win64" fn is_menu_open() -> bool {
        scene(|scene| scene.is_menu_open)
    }

    pub extern "win64" fn difficulty() -> i32 {
        scene(|scene| scene.difficulty)
    }

    pub extern "win64" fn is_thrown_by_mind() -> bool {
        scene(|scene| scene.thrown_by_mind.is_some())
    }

    pub extern "win64" fn strength_of_mind() -> f32 {
        scene(|scene| scene.thrown_by_mind.unwrap())
    }

    pub extern "win64" fn is_thrown() -> bool {
        scene(|scene| scene.is_own)
    }

    pub extern "win64" fn thrower() -> u32 {
        TARGET
    }

    pub extern "win64" fn bone(_: Address, place: &mut [f32; 3]) -> Address {
        scene(|scene| scene.bone).map_or(0, |(bone, limb)| {
            *place = bone.to_array();
            read(part(limb), 0x28)
        })
    }

    /// Stands in for `BGSEntryPoint::HandleEntryPoint`, whose last argument is the number.
    pub extern "win64" fn perks(
        place: u32,
        owner: Address,
        a: Address,
        b: Address,
        c: Address,
        d: Address,
        e: Address,
    ) -> bool {
        if owner == 0 {
            return false;
        }
        let others = PerkPlace::new(place as u8).unwrap().subjects.len() - 1;
        let arguments = [a, b, c, d, e];
        let forms = arguments[..others].iter().map(|&thing| read::<Address>(thing, 0)).filter(|&form| form != 0);
        let mut about: Vec<u32> = forms.map(|form| read(form, ID)).collect();
        about.sort_unstable();
        let number: f32 = read(arguments[others], 0);
        let number = scene(|scene| scene.perks(place as u8, who(owner), about, number));
        write(arguments[others], 0, number);
        true
    }

    // The functions of the objects themselves.

    /// `ActorValueOwner` is a part of the actor.
    const VALUES: usize = 0x58;

    pub extern "win64" fn value(owner: Address, value: Address) -> f32 {
        scene(|scene| scene.value(who(owner - VALUES), read(value, ID)))
    }

    pub extern "win64" fn limited_value(owner: Address, value: Address) -> f32 {
        scene(|scene| scene.value(who(owner - VALUES) + 10, read(value, ID)))
    }

    pub extern "win64" fn full_value(owner: Address, value: Address) -> f32 {
        scene(|scene| scene.value(who(owner - VALUES) + 20, read(value, ID)))
    }

    pub extern "win64" fn is_player(owner: Address) -> bool {
        who(owner - VALUES) == AGGRESSOR && scene(|scene| scene.aggressor.as_ref().unwrap().is_player)
    }

    pub extern "win64" fn is_invulnerable(_: Address) -> bool {
        scene(|scene| scene.target.as_ref().unwrap().is_invulnerable)
    }

    pub extern "win64" fn record(actor: Address) -> Address {
        const LEVEL: usize = 0x1ac;
        thread_local!(static RECORD: Address = zeros(0x400));
        let record = RECORD.with(|&record| record);
        let who = who(actor);
        write(
            record,
            LEVEL,
            scene(|scene| match who {
                AGGRESSOR => scene.aggressor.as_ref().unwrap().level,
                _ => scene.target.as_ref().unwrap().level,
            }),
        );
        record
    }

    pub extern "win64" fn is_dead(_: Address) -> bool {
        scene(|scene| scene.target.as_ref().unwrap().is_dead)
    }

    pub extern "win64" fn group(_: Address) -> Address {
        const TARGETS: usize = 0x98;
        const SEEN: usize = 0x110;
        thread_local!(static GROUP: Address = zeros(0x200));
        let group = GROUP.with(|&group| group);
        scene(|scene| scene.target.as_ref().unwrap().awareness.group).map_or(0, |known| {
            write(group, TARGETS, u32::from(known.has_targets));
            write(group, SEEN, u32::from(known.has_seen_any));
            group
        })
    }

    /// Something that casts spells at once.
    pub extern "win64" fn caster(_: Address) -> Address {
        thread_local!(static CASTER: Address = {
            let (caster, functions) = (zeros(0x100), zeros(0x100));
            write(functions, 0x10, cast as *const c_void);
            write(caster, 0, functions);
            caster
        });
        CASTER.with(|&caster| caster)
    }

    extern "win64" fn cast(_: Address, spell: Address) {
        let spell = read(spell, ID);
        scene(|scene| scene.seen.push(Seen::Cast(spell)));
    }

    pub extern "win64" fn this(object: Address) -> Address {
        object
    }
}

/// An object that counts who uses it, and is never freed.
pub fn counted() -> Address {
    let object = zeros(0x200);
    write(object, 8, 1_000_000_u32);
    object
}

/// What the game asks here instead of itself.
const ANSWERED: [(usize, *const c_void); 47] = [
    (0x1_4002_3870, answers::object_of as *const c_void),
    (0x1_4002_3740, answers::object_of as *const c_void),
    (0x1_4000_ac90, answers::object_of as *const c_void),
    (0x1_4000_ab60, answers::object_of as *const c_void),
    (0x1_40d8_9690, answers::handle_of as *const c_void),
    (0x1_4041_1410, answers::handle_of as *const c_void),
    (0x1_40e0_0d10, answers::is_bashing as *const c_void),
    (0x1_40df_fd80, answers::unarmed as *const c_void),
    (0x1_40e0_0290, answers::attack as *const c_void),
    (0x1_40db_4ea0, answers::ammo as *const c_void),
    (0x1_40e0_0170, answers::condition as *const c_void),
    (0x1_40e0_0200, answers::shield as *const c_void),
    (0x1_40db_86a0, answers::is_blocking as *const c_void),
    (0x1_40df_fdd0, answers::place_of_weapon as *const c_void),
    (0x1_40df_fd00, answers::current_weapon as *const c_void),
    (0x1_410b_04d0, answers::is_within_angle as *const c_void),
    (0x1_40e7_93a0, answers::is_harmless as *const c_void),
    (0x1_4002_43e0, answers::is_sneaking as *const c_void),
    (0x1_40df_f960, answers::fights as *const c_void),
    (0x1_40da_a580, answers::sees as *const c_void),
    (0x1_40e0_3e20, answers::is_in_kill_move as *const c_void),
    (0x1_40e1_3fa0, answers::is_immune as *const c_void),
    (0x1_40d6_fdc0, answers::body as *const c_void),
    (0x1_40e7_8500, answers::node as *const c_void),
    (0x1_41d8_ce70, answers::collision_object as *const c_void),
    (0x1_40d8_66a0, answers::height as *const c_void),
    (0x1_40fc_ef60, answers::look as *const c_void),
    (0x1_40df_fc20, answers::swing as *const c_void),
    (0x1_40df_fad0, answers::weapon_position as *const c_void),
    (0x1_4063_be50, answers::nearest as *const c_void),
    (0x1_40d9_cab0, answers::limb_of_node as *const c_void),
    (0x1_40ca_6300, answers::armor_over as *const c_void),
    (0x1_40fc_e8f0, answers::impact as *const c_void),
    (0x1_40fc_e320, answers::part_at_distance as *const c_void),
    (0x1_40eb_06b0, answers::difficulty as *const c_void),
    (0x1_4063_c0b0, answers::is_thrown_by_mind as *const c_void),
    (0x1_4063_c0e0, answers::strength_of_mind as *const c_void),
    (0x1_4063_c220, answers::nothing as *const c_void), // the mass that it had for a time
    (0x1_4063_c070, answers::nothing as *const c_void), // that it was thrown
    (0x1_4063_c360, answers::is_thrown as *const c_void),
    (0x1_4063_c390, answers::thrower as *const c_void),
    (0x1_40d9_c8e0, answers::bone as *const c_void),
    (0x1_4056_0d00, answers::perks as *const c_void),
    (CLAMPED_VALUE, answers::limited_value as *const c_void),
    (MENU_IS_OPEN, answers::is_menu_open as *const c_void),
    (MENU_NAME, answers::nothing as *const c_void),
    (0x1_402b_fcd0, answers::nothing as *const c_void), // a command that nobody needs anymore
];

/// `ActorValueOwner::GetClampedActorValue`, and whether the menu of V.A.T.S. is open, for which its name is needed.
const CLAMPED_VALUE: usize = 0x1_406a_1f70;
const MENU_IS_OPEN: usize = 0x1_4204_2160;
const MENU_NAME: usize = 0x1_4204_c870;

/// Where the game keeps the player, and the object of V.A.T.S.
const PLAYER: [usize; 2] = [0x1_45aa_4388, 0x1_459d_6fd0];
pub const PLAYER_HANDLE: usize = 0x1_45aa_4390;
pub const VATS: usize = 0x1_458e_2a30;
/// How long the game has been running, for the AI.
pub const TIME: usize = 0x1_45ac_7a08;
/// The factors between units of physics and of the game.
pub const TO_GAME: usize = 0x1_45ad_6e30;

/// Says who the player is. There always is one.
pub fn set_player(game: &Game, player: Address) {
    for place in PLAYER {
        // SAFETY: pointers of the game.
        unsafe { *game.global(place) = player };
    }
}

/// The player, if it is none of the two.
pub fn somebody_else() -> Address {
    thread_local!(static SOMEBODY: Address = zeros(0x1000));
    SOMEBODY.with(|&somebody| somebody)
}

/// Lets the game ask here, and makes the two.
pub fn prepare(game: &mut Game) -> ([Address; 2], Changes) {
    thread_local!(static MADE: RefCell<Option<[Address; 2]>> = const { RefCell::new(None) });
    let mut changes = Changes::default();
    // SAFETY: each has as many arguments as it looks at, in the places of the original's.
    unsafe { changes.replace(game, &ANSWERED) };
    changes.set(VATS, zeros(0x200));
    for place in [TO_GAME, TO_GAME + 8] {
        changes.set(place, u64::from_le_bytes([[0, 0, 0x80, 0x3f]; 2].concat().try_into().unwrap()) as usize);
    }
    changes.set(PLAYER_HANDLE, AGGRESSOR as usize);
    let made = MADE.with_borrow(Clone::clone);
    let made = made.unwrap_or_else(|| [AGGRESSOR, TARGET].map(|number| make_person(game, number)));
    MADE.set(Some(made));
    (made, changes)
}

/// An actor of the game with functions that answer here.
fn make_person(game: &Game, number: u32) -> Address {
    const FUNCTIONS: usize = 0xa00;
    let actor = game.create_form(Tag(*b"ACHR")).unwrap().address;
    let copy = |place: usize, size: usize, others: &[(usize, *const c_void)]| {
        let functions = zeros(size);
        for offset in (0..size).step_by(8) {
            write(functions, offset, read::<usize>(read(actor, place), offset));
        }
        others.iter().for_each(|&(offset, function)| write(functions, offset, function));
        write(actor, place, functions);
    };
    copy(
        0,
        FUNCTIONS,
        &[
            (0x3e0, answers::caster as *const c_void),
            (0x458, answers::model as *const c_void),
            (0x488, answers::record as *const c_void),
            (0x600, answers::is_dead as *const c_void),
            (0x738, answers::eyes as *const c_void),
            (0x790, answers::group as *const c_void),
        ],
    );
    copy(
        0x58,
        0x80,
        &[
            (0x8, answers::value as *const c_void),
            (0x10, answers::full_value as *const c_void),
            (0x50, answers::is_player as *const c_void),
        ],
    );
    copy(0x110, 0x40, &[(0x20, answers::is_invulnerable as *const c_void)]);
    write(actor, 0x14, number);
    write(actor, 0x28, 0x200_u32);
    actor
}

/// A projectile, as far as hits look at it.
pub fn make_projectile() -> Address {
    const FUNCTIONS: usize = 0xa00;
    let (projectile, functions) = (zeros(0x400), zeros(FUNCTIONS));
    write(functions, 0x5b0, answers::this as *const c_void);
    write(projectile, 0, functions);
    write(projectile, 0x14, SOURCE);
    write(projectile, 0x28, 0x200_u32);
    projectile
}

/// Writes an attack as the game has it.
pub fn write_attack(attack: &Attack, spell: Address) -> Address {
    thread_local!(static ATTACK: Address = counted());
    let place = ATTACK.with(|&attack| attack);
    write(place, 0x18, attack.damage_factor);
    write(place, 0x20, spell);
    write(place, 0x28, attack.flags);
    write(place, 0x34, attack.stagger);
    place
}

/// The number of a form at an address, or nothing.
pub fn id(form: Address) -> Option<FormId> {
    (form != 0).then(|| FormId(read(form, 0x14)))
}

/// A body that something can hit, which counts who uses it.
pub fn counted_body() -> Address {
    thread_local!(static BODY: Address = counted());
    BODY.with(|&body| body)
}
