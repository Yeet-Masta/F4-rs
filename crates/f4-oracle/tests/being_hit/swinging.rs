//! Swings of all weapons, and shots that arrive: what they cost, whom they meet, and what comes with a hit.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
};

use f4_ai::{perks::Place, values::Known};
use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    Any, Link,
    actor_value::ActorValue,
    instance::MadeWeapon,
    magic::{Enchantment, Ingestible},
    person,
};
use f4_gameplay::hit::{
    Hit, Marks,
    striking::{Attack, Charge, Deed, Fighting, Forced, Goal, Missile, Rules, Striker, Vats},
};
use f4_oracle::game::{Game, game};
use f4_world::ReferenceKey;

use super::{
    Address, Changes, Dice, call, mixed, one_of,
    people::{counted, key, somebody_else},
    read, rounds,
    stage::{Note, note},
    struck::{at, own_functions, variable},
    weapons::{Arsenal, Weapon},
    write, zeros,
};

/// Who strikes, and the others. The last one is a thing.
const STRIKER: u32 = 1;
const PEOPLE: std::ops::RangeInclusive<u32> = 1..=5;
const THING: u32 = 6;

/// The value that attacks cost here.
const COST: Known = Known::ActionPoints;

#[derive(Clone, Debug, Default)]
struct Yard {
    seed: u32,
    spells: Vec<Link<Any>>,
    enchantments: Vec<Link<Enchantment>>,
    poisons: Vec<Link<Ingestible>>,
    /// Who is how.
    goals: [Goal; 7],
    paid: f32,
    /// What the combat controller knows.
    notes: Vec<Note>,
}

thread_local!(static YARD: RefCell<Yard> = RefCell::default());

fn yard<R>(action: impl FnOnce(&mut Yard) -> R) -> R {
    YARD.with_borrow_mut(action)
}

impl Yard {
    fn roll(&self, about: &[u32]) -> u32 {
        mixed(&[&[self.seed][..], about].concat())
    }

    fn is(&self, about: &[u32], one_in: u32) -> bool {
        self.roll(about).is_multiple_of(one_in)
    }

    fn did(&mut self, what: impl Into<String>, numbers: &[f32]) {
        self.notes.push(note(what, numbers));
    }

    fn value_of(&self, value: u32) -> f32 {
        let paid = if value == COST.link().id.0 { self.paid } else { 0.0 };
        one_of(self.roll(&[1, value]), &[0.0, 5.0, 10.0, 40.0, 100.0]) - paid
    }

    fn rate(&self) -> f32 {
        one_of(self.roll(&[2]), &[0.5, 1.0, 6.0])
    }

    fn perks(&mut self, place: u32, mut about: Vec<u32>, number: f32) -> f32 {
        about.sort_unstable();
        self.did(format!("perks {place} about {about:?}"), &[number]);
        let roll = self.roll(&[3, place]);
        number * one_of(roll, &[1.0, 0.5, 2.0]) + one_of(roll / 3, &[0.0, 0.0, 1.0])
    }

    fn spell_of_perks(&mut self, is_bash: bool, mut about: Vec<u32>) -> Option<Link<Any>> {
        about.sort_unstable();
        self.did(format!("spell of perks {is_bash} {about:?}"), &[]);
        let roll = self.roll(&[4, is_bash.into()]);
        roll.is_multiple_of(2).then(|| one_of(roll / 2, &self.spells))
    }

    /// Somebody, or nobody.
    fn somebody(&self, about: u32, of: u32) -> Option<u32> {
        let roll = self.roll(&[about]) % (of * 2);
        (1..=of).contains(&roll).then_some(roll)
    }

    fn ahead(&mut self) -> Option<u32> {
        self.did("strike ahead", &[]);
        self.somebody(5, 5)
    }

    fn sweeps(&self, who: u32) -> bool {
        self.is(&[6, who], 2)
    }

    /// Health, what comes back, and whether it was thrown back.
    fn numbers_of_hit(&self, target: u32) -> (f32, f32, bool) {
        let roll = self.roll(&[7, target]);
        let (health, reflected) = (one_of(roll, &[0.0, 12.0, 80.0]), one_of(roll / 3, &[0.0, 0.0, 4.5]));
        (health, reflected, (roll / 9).is_multiple_of(2))
    }

    fn charge(&self, enchantment: u32) -> Option<(u32, f32)> {
        const CHARGES: [u32; 2] = [64, 82];
        let roll = self.roll(&[8, enchantment]);
        (!roll.is_multiple_of(4))
            .then(|| (700 + one_of(roll / 4, &CHARGES), one_of(roll / 8, &[0.0, 5.0, 5.5, 39.9, -0.5, 100.0])))
    }

    fn own_magic(&self) -> (Option<Link<Enchantment>>, Option<Link<Ingestible>>) {
        let roll = self.roll(&[9]);
        (
            roll.is_multiple_of(2).then(|| one_of(roll / 2, &self.enchantments)),
            (roll / 2).is_multiple_of(3).then(|| one_of(roll / 6, &self.poisons)),
        )
    }

    fn forced(&self) -> Option<u32> {
        self.somebody(10, 6)
    }

    fn partner_of(&self) -> Option<u32> {
        self.somebody(11, 5)
    }

    fn faced_one(&self) -> Option<u32> {
        self.somebody(12, 5)
    }

    fn fights_goal(&self, who: u32) -> bool {
        self.is(&[13, who], 2)
    }

    fn is_in_active_combat(&self) -> bool {
        self.is(&[14], 2)
    }

    fn is_in_any_combat(&self) -> bool {
        self.is(&[15], 2)
    }

    fn is_ready(&self, who: u32) -> bool {
        self.is(&[17, who], 2)
    }

    fn group_hunts_player(&self, who: u32) -> bool {
        self.is(&[16, who], 2)
    }
}

fn number_of(whose: ReferenceKey) -> u32 {
    (0..=THING).find(|&number| key(number) == whose).unwrap()
}

struct Ours {
    weapon_without_parts: Option<&'static MadeWeapon<'static>>,
}

impl Fighting<'static> for Ours {
    fn act(&mut self, deed: Deed<'_>) {
        let (what, numbers) = match deed {
            Deed::RestFromPowerAttack => ("rest".into(), vec![]),
            Deed::Pay(price) => {
                yard(|yard| yard.paid += price);
                ("pay".into(), vec![price])
            }
            Deed::DelayRecovery(seconds) => ("delay".into(), vec![seconds]),
            Deed::BeExhausted => ("exhausted".into(), vec![]),
            Deed::FlashMeter => ("flash".into(), vec![]),
            Deed::DrainCore(power) => ("drain".into(), vec![power]),
            Deed::MakeNoise => ("noise".into(), vec![]),
            Deed::Begin { is_bash } => (format!("begin {is_bash}"), vec![]),
            Deed::Threaten => ("threaten".into(), vec![]),
            Deed::KeepWeaponPosition => ("keep position".into(), vec![]),
            Deed::LetExpect(who) => (format!("expect {}", number_of(who)), vec![]),
            Deed::Miss => ("miss".into(), vec![]),
            Deed::NoteBlow(who) => (format!("note blow {:?}", who.map(number_of)), vec![]),
            Deed::AnnounceUse => ("announce use".into(), vec![]),
            Deed::ShowImpact(hit) => ("impact".into(), vec![hit.health]),
            Deed::Land { target, hit } => (format!("land {}", number_of(target)), vec![hit.health]),
            Deed::SufferReflection { damage, from } => (format!("suffer {}", number_of(from)), vec![damage]),
            Deed::BeginPlayersFight(who) => (format!("player fights {}", number_of(who)), vec![]),
            Deed::FillCriticalMeter(amount) => ("fill meter".into(), vec![amount.max(METER)]),
            Deed::CountRicochet => ("ricochet".into(), vec![]),
            Deed::ShowGunButt => ("gun butt".into(), vec![]),
            Deed::Cast { magic, target } => (format!("cast {} on {}", magic.id.0, number_of(target)), vec![]),
            Deed::CastEffect(effect) => (format!("effect {}", effect.id.0), vec![]),
            Deed::SayNoCharge => ("no charge".into(), vec![]),
            Deed::EndAlteredStates => ("end states".into(), vec![]),
        };
        yard(|yard| yard.did(what, &numbers));
    }

    fn value(&self, value: Link<ActorValue>) -> f32 {
        yard(|yard| yard.value_of(value.id.0))
    }

    fn recovery(&self, value: Link<ActorValue>) -> f32 {
        assert_eq!(value, COST.link());
        yard(|yard| yard.rate())
    }

    fn ask_perks(
        &mut self,
        place: Place,
        target: Option<ReferenceKey>,
        weapon: Option<&MadeWeapon<'_>>,
        number: f32,
    ) -> f32 {
        let about = target.map(number_of).into_iter().chain(weapon.map(|weapon| weapon.form.id.0)).collect();
        yard(|yard| yard.perks(place.0.into(), about, number))
    }

    fn perk_spell(&mut self, is_bash: bool, target: ReferenceKey, weapon: &MadeWeapon<'_>) -> Option<Link<Any>> {
        let weapon = (!is_bash).then_some(weapon.form.id.0);
        let about = weapon.into_iter().chain([number_of(target)]).collect();
        yard(|yard| yard.spell_of_perks(is_bash, about))
    }

    fn goal(&self, who: ReferenceKey) -> Goal {
        yard(|yard| yard.goals[number_of(who) as usize])
    }

    fn is_in_combat(&self) -> bool {
        yard(|yard| yard.is_in_any_combat())
    }

    fn is_in_fight(&self) -> bool {
        yard(|yard| yard.is_in_active_combat())
    }

    fn fights(&self, who: ReferenceKey) -> bool {
        yard(|yard| yard.fights_goal(number_of(who)))
    }

    fn is_group_after_player(&self, who: ReferenceKey) -> bool {
        yard(|yard| yard.group_hunts_player(number_of(who)))
    }

    fn forced_target(&self) -> Option<Forced> {
        let forced = yard(|yard| yard.forced());
        forced.map(|who| if who == THING { Forced::Thing } else { Forced::Person(key(who)) })
    }

    fn partner(&self) -> Option<ReferenceKey> {
        yard(|yard| yard.partner_of()).map(key)
    }

    fn faced(&self) -> Option<ReferenceKey> {
        yard(|yard| yard.faced_one()).map(key)
    }

    fn holds_off(&self, who: ReferenceKey) -> bool {
        yard(|yard| yard.is_ready(number_of(who)))
    }

    fn strike_ahead(&mut self) -> Option<ReferenceKey> {
        yard(Yard::ahead).map(key)
    }

    fn swept(&self, width: f32) -> Vec<ReferenceKey> {
        WIDTH.set(width);
        PEOPLE.filter(|&who| yard(|yard| yard.sweeps(who))).map(key).collect()
    }

    fn hit(&mut self, target: ReferenceKey, missile: Option<Missile>, is_commanded: bool) -> Hit<'static> {
        let target = number_of(target);
        yard(|yard| {
            yard.did(format!("hit {target} {} {is_commanded}", missile.is_some()), &[]);
            let (health, reflected, is_ricochet) = yard.numbers_of_hit(target);
            let marks = if is_ricochet { Marks::RICOCHET } else { Marks::empty() };
            Hit { health, reflected, weapon: self.weapon_without_parts, ..Hit::marked(marks) }
        })
    }

    fn use_up(&mut self) -> (Option<Link<Enchantment>>, Option<Link<Ingestible>>) {
        yard(|yard| yard.own_magic())
    }

    fn charge_for(&self, enchantment: Link<Enchantment>) -> Option<Charge> {
        let charge = yard(|yard| yard.charge(enchantment.id.0));
        charge.map(|(value, cost)| Charge { value: Link::new(f4_forms::FormId(value)), cost })
    }
}

/// What the stand-ins need beside the yard.
#[derive(Clone, Copy, Debug, Default)]
struct Set {
    /// By their numbers.
    objects: [Address; 7],
    weapon: Option<Weapon>,
    fists: Address,
    race: Address,
    attack: Address,
    command: Address,
    controller: Address,
    group: Address,
    is_invulnerable: bool,
    is_in_power_armor: bool,
    is_in_shared_animation: bool,
}

thread_local! {
    static SET: Cell<Set> = Cell::default();
    static PERFORMED: Cell<u32> = const { Cell::new(0) };
}

/// How much the player has in the meter for critical hits.
const METER: f32 = 30.0;

/// The action of a blow that hit nobody.
const MISS: usize = 0xb1_0000;

mod answers {
    use super::{super::loaded::form_of_number, *};

    const HEALTH: usize = 0x90;

    fn set() -> Set {
        SET.get()
    }

    fn id(object: Address) -> u32 {
        read(object, at::ID)
    }

    fn who(object: Address) -> Option<u32> {
        (object != 0).then(|| id(object))
    }

    pub extern "win64" fn nothing() -> usize {
        0
    }

    pub extern "win64" fn object_of(handle: &u32, place: &mut Address) {
        *place = set().objects[*handle as usize];
        if *place != 0 {
            write(*place, at::COUNT, read::<u32>(*place, at::COUNT) + 1);
        }
    }

    pub extern "win64" fn handle_of(object: Address, place: &mut u32) -> &mut u32 {
        *place = id(object);
        place
    }

    pub extern "win64" fn attack(_: Address) -> Address {
        thread_local!(static PLACE: Address = zeros(0x10));
        let place = PLACE.with(|&place| place);
        write(place, 0, set().attack);
        place
    }

    fn give(place: Address, weapon: Option<[Address; 2]>) -> Address {
        write(place, 0, weapon.unwrap_or_default());
        if let Some([_, instance]) = weapon.filter(|weapon| weapon[1] != 0) {
            write(instance, 8, read::<u32>(instance, 8) + 1);
        }
        place
    }

    pub extern "win64" fn current_weapon(_: Address, place: Address, _: u32) -> Address {
        give(place, set().weapon.map(|weapon| [weapon.form, weapon.instance]))
    }

    pub extern "win64" fn fists(_: Address, place: Address) -> Address {
        give(place, Some([set().fists, 0]))
    }

    pub extern "win64" fn race(_: Address) -> Address {
        set().race
    }

    pub extern "win64" fn is_invulnerable(_: Address) -> bool {
        set().is_invulnerable
    }

    pub extern "win64" fn rest(_: Address) {
        yard(|yard| yard.did("rest", &[]));
    }

    pub extern "win64" fn cost_of_attacks(_: Address) -> Address {
        form_of_number(COST.link().id.0)
    }

    pub extern "win64" fn value(_: Address, value: Address) -> f32 {
        yard(|yard| yard.value_of(id(value)))
    }

    pub extern "win64" fn pay(_: Address, layer: u32, value: Address, amount: f32) {
        assert_eq!((layer, id(value)), (2, COST.link().id.0));
        yard(|yard| {
            yard.paid -= amount;
            yard.did("pay", &[-amount]);
        });
    }

    pub extern "win64" fn rate(_: Address, _: Address) -> f32 {
        yard(|yard| yard.rate())
    }

    pub extern "win64" fn delay(_: Address, _: Address, seconds: f32) {
        yard(|yard| yard.did("delay", &[seconds]));
    }

    /// Only the third of the three actions of who is exhausted is written down.
    pub extern "win64" fn perform(_: Address, action: Address, _: Address) -> bool {
        if action == MISS {
            yard(|yard| yard.did("miss", &[]));
            return true;
        }
        PERFORMED.set(PERFORMED.get() + 1);
        if PERFORMED.get().is_multiple_of(3) {
            yard(|yard| yard.did("exhausted", &[]));
        }
        true
    }

    pub extern "win64" fn flash(value: Address) {
        assert_eq!(id(value), COST.link().id.0);
        yard(|yard| yard.did("flash", &[]));
    }

    pub extern "win64" fn is_in_power_armor(_: Address) -> bool {
        set().is_in_power_armor
    }

    pub extern "win64" fn drain(power: f32) {
        yard(|yard| yard.did("drain", &[power]));
    }

    pub extern "win64" fn noise(_: Address, _: u32) {
        yard(|yard| yard.did("noise", &[]));
    }

    pub extern "win64" fn command(_: Address, place: &mut Address) -> bool {
        *place = set().command;
        *place != 0
    }

    pub extern "win64" fn forced(_: Address, place: &mut u32) -> &mut u32 {
        *place = yard(|yard| yard.forced()).unwrap_or(0);
        place
    }

    pub extern "win64" fn is_in_combat(_: Address) -> bool {
        yard(|yard| yard.is_in_any_combat())
    }

    fn object(number: Option<u32>) -> Address {
        number.map_or(0, |number| set().objects[number as usize])
    }

    pub extern "win64" fn partner(_: Address) -> Address {
        object(yard(|yard| yard.partner_of()))
    }

    pub extern "win64" fn number() -> f32 {
        0.0
    }

    pub extern "win64" fn faced(_: Address, _: f32, _: Address) -> Address {
        object(yard(|yard| yard.faced_one()))
    }

    pub extern "win64" fn is_ghost(actor: Address) -> bool {
        yard(|yard| yard.goals[id(actor) as usize].is_ghost)
    }

    pub extern "win64" fn strike_ahead(_: Address, _: u32) -> Address {
        object(yard(Yard::ahead))
    }

    pub extern "win64" fn is_child(actor: Address) -> bool {
        yard(|yard| yard.goals[id(actor) as usize].is_child)
    }

    /// Stands in for `BGSEntryPoint::HandleEntryPoint`, whose last argument is the number or the spell.
    pub extern "win64" fn perks(place: u32, owner: Address, a: Address, b: Address, c: Address) -> bool {
        const BASH_SPELL: u32 = 52;
        const HIT_SPELL: u32 = 51;
        assert_eq!(who(owner), Some(STRIKER));
        let about = |things: &[Address]| -> Vec<u32> {
            things.iter().map(|&thing| read::<Address>(thing, 0)).filter_map(who).collect()
        };
        match place {
            HIT_SPELL | BASH_SPELL => {
                let (things, to) = if place == HIT_SPELL { (vec![a, b], c) } else { (vec![a], b) };
                let spell = yard(|yard| yard.spell_of_perks(place == BASH_SPELL, about(&things)));
                write(to, 0, spell.map_or(0, |spell| form_of_number(spell.id.0)));
            }
            _ => {
                let number = yard(|yard| yard.perks(place, about(&[a]), read(b, 0)));
                write(b, 0, number);
            }
        }
        true
    }

    pub extern "win64" fn is_within_angle(
        _: Address,
        target: Address,
        _: Address,
        factor: f32,
        _: Address,
        _: bool,
    ) -> bool {
        if factor == 1.0 {
            // Whether somebody who blocks sees the blow coming, which `blocks` has said already.
            return true;
        }
        // The setting, which the test reads for ours too.
        assert_eq!(factor, WIDTH.get());
        yard(|yard| yard.sweeps(id(target)))
    }

    pub extern "win64" fn end_states(_: Address) {
        yard(|yard| yard.did("end states", &[]));
    }

    pub extern "win64" fn effect(_: Address, spell: Address, target: Address) {
        assert_eq!(target, 0);
        yard(|yard| yard.did(format!("effect {}", id(spell)), &[]));
    }

    pub extern "win64" fn note_blow(_: Address, target: Address) {
        yard(|yard| yard.did(format!("note blow {:?}", who(target)), &[]));
    }

    pub extern "win64" fn announce_use(_: Address) {
        yard(|yard| yard.did("announce use", &[]));
    }

    pub extern "win64" fn set_command(hit: Address, _: Address) {
        const COMMAND: usize = 0x78;
        write(hit, COMMAND, COMMANDED);
    }

    /// Something in the place of the command, which is gone before the game could look at it.
    const COMMANDED: usize = 1;

    fn make_hit(hit: Address, target: Address, is_shot: bool) {
        const COMMAND: usize = 0x78;
        const REFLECTED: usize = 0xbc;
        const MARKS: usize = 0xc4;
        let is_commanded = read::<usize>(hit, COMMAND) == COMMANDED;
        write(hit, COMMAND, 0_usize);
        let target = id(target);
        yard(|yard| {
            yard.did(format!("hit {target} {is_shot} {is_commanded}"), &[]);
            let (health, reflected, is_ricochet) = yard.numbers_of_hit(target);
            write(hit, HEALTH, health);
            write(hit, REFLECTED, reflected);
            write(hit, MARKS, if is_ricochet { Marks::RICOCHET.bits() } else { 0 });
        });
    }

    pub extern "win64" fn hit_by_shot(hit: Address, _: Address, target: Address, _: Address) {
        make_hit(hit, target, true);
    }

    pub extern "win64" fn hit_by_blow(hit: Address, _: Address, target: Address, _: Address, _: u32, _: bool) {
        make_hit(hit, target, false);
    }

    pub extern "win64" fn is_in_fight(_: Address) -> bool {
        yard(|yard| yard.is_in_active_combat())
    }

    pub extern "win64" fn fill_meter(_: Address, amount: f32) {
        yard(|yard| yard.did("fill meter", &[amount]));
    }

    pub extern "win64" fn ricochet() {
        yard(|yard| yard.did("ricochet", &[]));
    }

    pub extern "win64" fn impact(_: Address, event: &Address, _: Address) -> u32 {
        yard(|yard| yard.did("impact", &[read(*event, HEALTH)]));
        0
    }

    pub extern "win64" fn fights(_: Address, target: Address) -> bool {
        yard(|yard| yard.fights_goal(id(target)))
    }

    pub extern "win64" fn land(_: Address, target: Address, hit: Address) {
        yard(|yard| yard.did(format!("land {}", id(target)), &[read(hit, HEALTH)]));
    }

    pub extern "win64" fn suffer(actor: Address, damage: f32, from: Address) -> bool {
        assert_eq!(id(actor), STRIKER);
        yard(|yard| yard.did(format!("suffer {}", id(from)), &[damage]));
        false
    }

    /// The group of somebody is a place that says whose it is.
    pub extern "win64" fn group(actor: Address) -> Address {
        write(set().group, 0, id(actor));
        set().group
    }

    pub extern "win64" fn hunts_player(group: Address, _: Address) -> bool {
        let who = read(group, 0);
        yard(|yard| yard.group_hunts_player(who))
    }

    pub extern "win64" fn player_fights(_: Address, target: Address) {
        yard(|yard| yard.did(format!("player fights {}", id(target)), &[]));
    }

    pub extern "win64" fn cast(_: Address, spell: Address, target: Address, _: Address) {
        yard(|yard| yard.did(format!("cast {} on {}", id(spell), id(target)), &[]));
    }

    pub extern "win64" fn strike_magic(_: Address, _: Address, enchantment: &mut Address, poison: &mut Address) {
        let (own, drug) = yard(|yard| yard.own_magic());
        *enchantment = own.map_or(0, |own| form_of_number(own.id.0));
        *poison = drug.map_or(0, |drug| form_of_number(drug.id.0));
    }

    pub extern "win64" fn resource(magic: Address, _: u32) -> Address {
        let charge = yard(|yard| yard.charge(id(magic)));
        charge.map_or(0, |(value, _)| form_of_number(value))
    }

    pub extern "win64" fn cost(magic: Address, _: Address) -> f32 {
        yard(|yard| yard.charge(id(magic))).unwrap().1
    }

    pub extern "win64" fn no_charge(_: Address, _: u32) {
        yard(|yard| yard.did("no charge", &[]));
    }

    pub extern "win64" fn is_in_shared_animation(_: Address, _: Address) -> bool {
        set().is_in_shared_animation
    }

    pub extern "win64" fn gun_butt(_: Address, _: f32, _: Address) -> Address {
        yard(|yard| yard.did("gun butt", &[]));
        0
    }

    pub extern "win64" fn begin(_: Address, _: u32, state: u32) {
        const BASHING: u32 = 6;
        yard(|yard| yard.did(format!("begin {}", state == BASHING), &[]));
    }

    pub extern "win64" fn threaten(_: Address) {
        yard(|yard| yard.did("threaten", &[]));
    }

    pub extern "win64" fn keep_position(_: Address, _: u32, _: Address) {
        yard(|yard| yard.did("keep position", &[]));
    }

    pub extern "win64" fn weapon_position(_: Address, place: Address, _: u32) -> Address {
        place
    }

    pub extern "win64" fn blocks(target: Address) -> bool {
        yard(|yard| yard.is_ready(id(target)))
    }

    thread_local!(static EXPECTS: Cell<u32> = const { Cell::new(0) });

    pub extern "win64" fn begin_action(to: Address, _: u32, actor: Address, _: Address) -> Address {
        EXPECTS.set(id(actor));
        to
    }

    pub extern "win64" fn expect(_: Address) -> bool {
        yard(|yard| yard.did(format!("expect {}", EXPECTS.get()), &[]));
        true
    }

    pub extern "win64" fn default_objects() -> Address {
        thread_local!(static OBJECTS: Address = zeros(0x1000));
        OBJECTS.with(|&objects| objects)
    }
}

thread_local!(static WIDTH: Cell<f32> = const { Cell::new(0.0) });

const ANSWERED: [(usize, *const c_void); 65] = [
    (0x1_4002_3870, answers::object_of as *const c_void),
    (0x1_4002_3740, answers::object_of as *const c_void),
    (0x1_4000_ac90, answers::object_of as *const c_void),
    (0x1_4000_ab60, answers::object_of as *const c_void),
    (0x1_4041_1410, answers::handle_of as *const c_void),
    (0x1_40e4_7320, answers::attack as *const c_void),
    (0x1_40e0_c880, answers::current_weapon as *const c_void),
    (0x1_40df_fd80, answers::fists as *const c_void),
    (0x1_40df_7770, answers::cost_of_attacks as *const c_void),
    (0x1_40df_66c0, answers::rate as *const c_void),
    (0x1_40e4_7140, answers::delay as *const c_void),
    (0x1_40e0_4fb0, answers::perform as *const c_void),
    (0x1_40ae_21d0, answers::flash as *const c_void),
    (0x1_409c_c980, answers::is_in_power_armor as *const c_void),
    (0x1_409c_b800, answers::drain as *const c_void),
    (0x1_4034_cdd0, answers::nothing as *const c_void), // how loud the weapon is
    (0x1_405b_a140, answers::nothing as *const c_void), // how loud somebody is
    (0x1_40da_4320, answers::nothing as *const c_void), // their record
    (0x1_40da_6df0, answers::noise as *const c_void),
    (0x1_40fe_2290, answers::command as *const c_void),
    (0x1_402b_fcd0, answers::nothing as *const c_void), // a command that nobody needs any more
    (0x1_4009_8100, answers::forced as *const c_void),
    (0x1_40ca_6be0, answers::partner as *const c_void),
    (0x1_40df_cc00, answers::number as *const c_void), // how far they reach
    (0x1_410a_e1c0, answers::faced as *const c_void),
    (0x1_40d7_3f50, answers::is_ghost as *const c_void),
    (0x1_40e0_60a0, answers::strike_ahead as *const c_void),
    (0x1_4056_0d00, answers::perks as *const c_void),
    (0x1_410a_ea20, answers::number as *const c_void), // the room that two people take
    (0x1_410b_6b70, answers::number as *const c_void), // how far away they are
    (0x1_410b_04d0, answers::is_within_angle as *const c_void),
    (0x1_40e1_55b0, answers::end_states as *const c_void),
    (0x1_40e0_3ec0, answers::effect as *const c_void),
    (0x1_4089_dcd0, answers::note_blow as *const c_void),
    (0x1_4034_e010, answers::nothing as *const c_void), // makes the news of a weapon that was used
    (0x1_4034_a9b0, answers::announce_use as *const c_void),
    (0x1_4034_e040, answers::nothing as *const c_void),
    (0x1_40fb_fdb0, answers::set_command as *const c_void),
    (0x1_40fb_ea70, answers::hit_by_shot as *const c_void),
    (0x1_40fb_e300, answers::hit_by_blow as *const c_void),
    (0x1_40df_f2b0, answers::is_in_fight as *const c_void),
    (0x1_40eb_a310, answers::fill_meter as *const c_void),
    (0x1_40e9_6b50, answers::ricochet as *const c_void),
    (0x1_4089_df50, answers::fights as *const c_void),
    (0x1_40d5_8e50, answers::land as *const c_void),
    (0x1_40d7_9eb0, answers::suffer as *const c_void),
    (0x1_4102_5f90, answers::hunts_player as *const c_void),
    (0x1_40ef_bc40, answers::player_fights as *const c_void),
    (0x1_4040_2290, answers::cast as *const c_void),
    (0x1_401a_c510, answers::strike_magic as *const c_void),
    (0x1_40e1_1740, answers::nothing as *const c_void), // the hand that casts
    (0x1_40c7_3650, answers::resource as *const c_void),
    (0x1_4007_8da0, answers::cost as *const c_void),
    (0x1_40eb_19c0, answers::no_charge as *const c_void),
    (0x1_4081_1870, answers::is_in_shared_animation as *const c_void),
    (0x1_4039_6840, answers::gun_butt as *const c_void),
    (0x1_4006_b2a0, answers::default_objects as *const c_void),
    (0x1_40e0_0870, answers::begin as *const c_void),
    (0x1_410a_84d0, answers::threaten as *const c_void),
    (0x1_40df_fad0, answers::weapon_position as *const c_void),
    (0x1_40e3_c930, answers::keep_position as *const c_void),
    (0x1_40db_86a0, answers::blocks as *const c_void),
    (0x1_4016_a990, answers::begin_action as *const c_void),
    (0x1_4016_a880, answers::nothing as *const c_void), // the end of an action
    (0x1_40f1_e880, answers::expect as *const c_void),
];

/// The actors of the game, and a thing.
fn make_people(game: &Game) -> [Address; 7] {
    let mut objects = [0; 7];
    for number in PEOPLE {
        // The player is larger than others.
        const OF_ACTOR: usize = 0x490;
        const METER_OF_PLAYER: usize = 0xd48;
        let (actor, made) = (zeros(0x1000), game.create_form(Tag(*b"ACHR")).unwrap().address);
        write(actor, 0, read::<[u8; OF_ACTOR]>(made, 0));
        write(actor, METER_OF_PLAYER, METER);
        own_functions(
            actor,
            0,
            0xa00,
            &[
                (0x3f0, answers::is_child as *const c_void),
                (0x488, answers::race as *const c_void),
                (0x790, answers::group as *const c_void),
                (0x7f0, answers::is_in_combat as *const c_void),
                (0x870, answers::rest as *const c_void),
            ],
        );
        own_functions(
            actor,
            0x58,
            0x80,
            &[(0x8, answers::value as *const c_void), (0x30, answers::pay as *const c_void)],
        );
        own_functions(actor, 0x110, 0x40, &[(0x20, answers::is_invulnerable as *const c_void)]);
        write(actor, at::ID, number);
        write(actor, at::COUNT, 0x200_u32);
        objects[number as usize] = actor;
    }
    let (thing, functions) = (zeros(0x400), zeros(0x400));
    (0..0x400).step_by(8).for_each(|offset| write(functions, offset, answers::nothing as *const c_void));
    write(thing, 0, functions);
    write(thing, at::ID, THING);
    write(thing, at::TYPE, 0x40_u8);
    write(thing, at::COUNT, 0x200_u32);
    objects[THING as usize] = thing;
    objects
}

/// What both sides begin with.
struct Situation {
    arsenal: &'static Arsenal,
    set: Set,
    process: Address,
    place_of_attack: Address,
    striker: Striker<'static>,
    rules: Rules,
    goals: [Goal; 7],
    _changes: Changes,
}

/// Lists of the game that stand for the process lists, and for what gets news of impacts.
const PROCESS_LISTS: usize = 0x1_458c_ee98;
const IMPACTS: usize = 0x1_459d_a120;
const MISS_ACTION: usize = 0x1_459d_bf80;
const THREATS: usize = 0x1_458d_3478;

impl Situation {
    fn new(game: &mut Game) -> Self {
        let arsenal = Arsenal::of(game);
        let mut changes = Changes::default();
        // SAFETY: each has as many arguments as it looks at, in the places of the original's.
        unsafe { changes.replace(game, &ANSWERED) };
        let objects = make_people(game);
        let (lists, handles) = (zeros(0x100), zeros(0x40));
        PEOPLE.for_each(|number| write(handles, (number as usize - 1) * 4, number));
        write(lists, 0x40, handles);
        write(lists, 0x50, 5_u32);
        let (impacts, functions) = (zeros(0x40), zeros(0x40));
        write(functions, 8, answers::impact as *const c_void);
        write(impacts, 8, functions);
        for (place, value) in [
            (PROCESS_LISTS, lists),
            (IMPACTS, impacts),
            (MISS_ACTION, MISS),
            (THREATS, zeros(0x40)),
            (variable::VATS, zeros(0x200)),
            (variable::PASSED_ON[0], zeros(0x40)),
            (variable::PASSED_ON[1], zeros(0x40)),
            (variable::USUAL_FISTS, 0),
        ] {
            changes.set(place, value);
        }
        for place in variable::PLAYERS {
            changes.set(place, 0);
        }
        let fists = arsenal.weapons[0];
        let set = Set {
            objects,
            fists: fists.form,
            race: zeros(0x800),
            controller: counted(),
            group: zeros(0x40),
            ..Set::default()
        };
        let striker = Striker {
            key: key(STRIKER),
            is_player: false,
            is_processed: true,
            attack: None,
            weapon: None,
            equip_index: 0,
            fists: fists.ours,
            cost: COST.link(),
            is_bashing: false,
            is_invulnerable: false,
            is_in_power_armor: false,
            is_in_kill_move: false,
            is_in_shared_animation: false,
            combat_target: None,
            vats: Vats::Off,
            command: None,
        };
        let process = zeros(0x200);
        let rules = Rules::default();
        Self {
            arsenal,
            set,
            process,
            place_of_attack: counted(),
            striker,
            rules,
            goals: Default::default(),
            _changes: changes,
        }
    }

    fn change(&mut self, game: &Game, dice: &mut Dice) {
        let forms = &self.arsenal.loaded.forms;
        let spells: Vec<_> = forms.spells.iter().map(|form| form.id).collect();
        self.rules = game.settings(if dice.is(4) { 0 } else { dice.0.number() });
        WIDTH.set(0.0);
        let weapon = (!dice.is(6)).then(|| dice.of(&self.arsenal.weapons));
        // The fists of a race have no parts.
        let plain: Vec<_> = self.arsenal.weapons.iter().filter(|weapon| weapon.instance == 0).collect();
        let fists = dice.of(&plain);
        let somebody = |dice: &mut Dice| Some(dice.0.below(7)).filter(|who| PEOPLE.contains(who));
        let attack = (!dice.is(6)).then(|| person::Attack {
            spell: (!dice.is(3)).then(|| Link::new(dice.of(&spells))),
            flags: dice.0.number(),
            action_points_factor: dice.of(&[0.0, 1.0, 1.5]),
            ..person::Attack::default()
        });
        let vats = match dice.0.below(6) {
            0 => Vats::OfOthers,
            1 => Vats::Theirs(somebody(dice).map(key)),
            _ => Vats::Off,
        };
        let commanded = (!dice.is(3)).then(|| [1, 1, 2].map(|_| 1 + dice.0.below(2))).map(|[who, whom, _]| [who, whom]);
        // Only while V.A.T.S. runs, which is not so if it is off.
        let is_running = vats != Vats::Off && dice.is(2);
        self.striker = Striker {
            is_player: dice.is(2),
            is_processed: !dice.is(20),
            attack,
            weapon: weapon.map(|weapon| weapon.ours),
            equip_index: dice.0.below(3),
            fists: fists.ours,
            is_bashing: dice.is(4),
            is_invulnerable: dice.is(6),
            is_in_power_armor: dice.is(2),
            is_in_kill_move: dice.is(5),
            is_in_shared_animation: dice.is(3),
            combat_target: somebody(dice).map(key),
            vats,
            command: commanded.filter(|_| is_running).map(|both| both.map(key)),
            ..self.striker
        };
        self.goals = std::array::from_fn(|_| Goal { is_ghost: dice.is(8), is_gone: dice.is(10), is_child: dice.is(6) });
        self.set.weapon = weapon;
        self.set.fists = fists.form;
        self.write(attack.as_ref(), is_running, commanded);
    }

    fn write(&mut self, attack: Option<&person::Attack>, is_running: bool, commanded: Option<[u32; 2]>) {
        const DELETED: u32 = 1 << 5;
        const DISABLED: u32 = 1 << 11;
        const BASHING: u32 = 6 << 25;
        const IN_KILL_MOVE: u32 = 1 << 14;
        thread_local!(static COMMAND: Address = zeros(0x200));
        let command = COMMAND.with(|&command| command);
        let Self { striker, set, process, .. } = self;
        let actor = set.objects[STRIKER as usize];
        for (number, goal) in self.goals.iter().enumerate().filter(|&(number, _)| number != 0) {
            // Either of the two counts.
            let gone = if number % 2 == 0 { DELETED } else { DISABLED };
            write(set.objects[number], 0x10, if goal.is_gone { gone } else { 0 });
        }
        write(actor, at::PROCESS, if striker.is_processed { *process } else { 0 });
        write(actor, 0x130, if striker.is_bashing { BASHING } else { 1 << 25 });
        write(actor, at::FLAGS, if striker.is_in_kill_move { IN_KILL_MOVE } else { 0 });
        write(actor, 0x380, striker.combat_target.map_or(0, number_of));
        write(actor, at::CONTROLLER, set.controller);
        write(actor, 0xf8, zeros_for_list());
        write(set.race, 0x5f8, set.fists);
        let place = self.place_of_attack;
        if let Some(attack) = attack {
            let spell = attack.spell.map_or(0, |spell| self.arsenal.loaded.address(spell.id));
            write(place, 0x20, spell);
            write(place, 0x28, attack.flags);
            write(place, 0x48, attack.action_points_factor);
        }
        set.attack = if attack.is_some() { place } else { 0 };
        set.is_invulnerable = striker.is_invulnerable;
        set.is_in_power_armor = striker.is_in_power_armor;
        set.is_in_shared_animation = striker.is_in_shared_animation;

        let vats: Address = read(variable::VATS, 0);
        let mode = match striker.vats {
            Vats::Off => 0,
            _ if is_running => 1,
            _ => 2_u32,
        };
        write(vats, 0x40, mode);
        let (attacker, target) = match striker.vats {
            Vats::Theirs(target) => (actor, target.map_or(0, number_of)),
            Vats::Off | Vats::OfOthers => (set.objects[2], 0),
        };
        write(vats, 0x98, attacker);
        write(command, 0x8, target);
        write(command, 0x60, commanded.unwrap_or([0, 0]));
        set.command = command;
        let player = if striker.is_player { actor } else { somebody_else() };
        variable::PLAYERS.iter().for_each(|&place| write(place, 0, player));
        SET.set(*set);
    }

    /// The yard as it is before either side acts.
    fn yard(&self, dice: &mut Dice) -> Yard {
        let forms = &self.arsenal.loaded.forms;
        Yard {
            seed: dice.0.number(),
            spells: forms.spells.iter().map(|form| Link::new(form.id)).collect(),
            enchantments: forms.enchantments.iter().map(|form| Link::new(form.id)).collect(),
            poisons: forms.ingestibles.iter().map(|form| Link::new(form.id)).collect(),
            goals: self.goals,
            ..Yard::default()
        }
    }

    fn ours(&self, action: impl FnOnce(&mut Attack<'static, '_, Ours>)) {
        action(&mut Attack {
            forms: &self.arsenal.loaded.forms,
            rules: &self.rules,
            striker: &self.striker,
            world: &mut Ours { weapon_without_parts: None },
        });
    }

    fn actor(&self) -> Address {
        self.set.objects[STRIKER as usize]
    }
}

/// Things that somebody has, which the stand-in does not look at.
fn zeros_for_list() -> Address {
    thread_local!(static LIST: Address = zeros(0x40));
    LIST.with(|&list| list)
}

/// Runs both sides over many situations, and compares what they did.
fn compare(
    seed: u32,
    ours: impl Fn(&mut Attack<'static, '_, Ours>, u32),
    theirs: impl Fn(&Game, &Situation, u32),
    wanted: &[&str],
) {
    let mut game = game();
    let mut situation = Situation::new(&mut game);
    let mut dice = Dice(Random::new(seed));
    let mut seen = std::collections::BTreeMap::<String, u32>::new();
    for round in 0..rounds(40_000) {
        situation.change(&game, &mut dice);
        let start = situation.yard(&mut dice);
        let choice = dice.0.number();
        yard(|yard| *yard = start.clone());
        WIDTH.set(0.0);
        situation.ours(|attack| ours(attack, choice));
        let notes = yard(|yard| std::mem::take(&mut yard.notes));
        yard(|yard| *yard = start);
        theirs(&game, &situation, choice);
        let others = yard(|yard| std::mem::take(&mut yard.notes));
        let is_same = notes.len() == others.len() && notes.iter().zip(&others).all(|(a, b)| a.same(b));
        let striker = Striker { weapon: None, ..situation.striker };
        assert!(
            is_same,
            "case {round}\n{notes:?} here,\n{others:?} in the game\n{:?} {:?} {:?} {:?}\n{:?}",
            striker.attack, striker.vats, striker.command, striker.combat_target, situation.goals
        );
        for note in notes {
            *seen.entry(note.what.split(' ').next().unwrap().to_owned()).or_default() += 1;
        }
    }
    for kind in wanted {
        let count = seen.get(*kind).copied().unwrap_or(0);
        assert!(count >= 20, "only {count} cases with {kind}: {seen:?}");
    }
}

/// The moment in which a blow hits, with all that comes before and after it.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn swings_do_the_same() {
    compare(
        21,
        |attack, choice| attack.swing(!choice.is_multiple_of(8)),
        |game, situation, choice| {
            PERFORMED.set(0);
            let index = situation.striker.equip_index;
            let connects = !choice.is_multiple_of(8);
            call!(game, 0x1_40e0_3700, fn(Address, u32, bool), situation.actor(), index, connects);
        },
        &[
            "rest",
            "pay",
            "delay",
            "exhausted",
            "flash",
            "drain",
            "noise",
            "strike",
            "perks",
            "spell",
            "hit",
            "land",
            "suffer",
            "player",
            "fill",
            "ricochet",
            "gun",
            "cast",
            "no",
            "effect",
            "miss",
            "end",
            "note",
            "announce",
            "impact",
        ],
    );
}

/// What flew and arrived.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn shots_strike_the_same() {
    const FLAGS: usize = 0x260;
    let missile = |choice: u32| Missile { is_harmless: choice & 3 == 0, needs_fight: choice & 4 == 0 };
    let target = |choice: u32| 1 + (choice >> 8) % 5;
    let projectile = zeros(0x400);
    compare(
        22,
        |attack, choice| attack.strike(key(target(choice)), Some(missile(choice))),
        |game, situation, choice| {
            let missile = missile(choice);
            write(projectile, FLAGS, u64::from(missile.is_harmless) << 17 | u64::from(missile.needs_fight) << 33);
            call!(
                game,
                0x1_40e0_5a30,
                fn(Address, Address, u32, Address),
                situation.actor(),
                situation.set.objects[target(choice) as usize],
                situation.striker.equip_index,
                projectile
            );
        },
        &["hit", "land", "impact", "suffer", "player", "fill", "ricochet", "spell", "cast"],
    );
}

/// The beginning of a blow, and who expects it.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn blows_begin_the_same() {
    compare(
        23,
        |attack, choice| {
            if choice.is_multiple_of(2) && attack.striker.attack.is_some() { attack.begin() } else { attack.announce() }
        },
        |game, situation, choice| {
            let (actor, index) = (situation.actor(), situation.striker.equip_index);
            if choice.is_multiple_of(2) && situation.set.attack != 0 {
                call!(game, 0x1_40e0_12e0, fn(Address, u32, &Address), actor, index, &situation.set.attack);
            } else {
                call!(game, 0x1_40e0_1370, fn(Address, u32), actor, index);
            }
        },
        &["begin", "threaten", "keep", "expect"],
    );
}
