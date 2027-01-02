//! What can be worked out by hand, without the game.

use f4_core::random::Random;
use f4_formats::Result;
use f4_forms::{
    Any, FormId, Link,
    actor_value::ActorValue,
    combat::EquipSlot,
    magic::{Archetype, Casting, Delivery, MagicEffect},
    projectile::Projectile,
};
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::{ActorKey, ReferenceKey, time::Clock};
use glam::Vec3;
use slotmap::{Key, SlotMap};

use super::{
    Charm, KnownEffect, KnownMagic, Mage, Moment, Plan, Plans, Progress, Rules, Source, Spell, Task, Turn, With,
    appraise, lasts_for_good,
};
use crate::{
    combat::{
        aim::{Aim, AimSettings, Shot},
        controller::{
            AimKey, Class, Entry, FightSettings, Fighter, GroupId, KeptKey, Loaded, Saved, Stance, Thing, Things,
        },
        formulas::{Range, Temper},
        magic::{Arms, Memory},
        state::ThreatId,
        tree::Next,
        weapons::{
            Category, Item, Object, Purse, Use,
            magic::{Caster, Magic, Vessel},
            slots::Place,
        },
    },
    life::LifeState,
    packages::places::Space,
    values::Known,
};

/// The form of the only magic.
const MAGIC: u32 = 0x801;

/// Somebody with one spell or potion.
struct Somebody {
    keys: SlotMap<KeptKey, ()>,
    key: KeptKey,
    aims: SlotMap<AimKey, Aim>,
    effects: Vec<(MagicEffect, f32)>,
    casting: Casting,
    delivery: Delivery,
    duration: i32,
    item: Item,
    purse: Option<Purse>,
    is_paid_while_held: bool,
    /// The part of every actor value that they have.
    part: f32,
    progress: Progress,
    log: Vec<&'static str>,
}

impl Somebody {
    fn new(caster: Caster, casting: Casting, delivery: Delivery, effect: MagicEffect, magnitude: f32) -> Self {
        let mut keys = SlotMap::with_key();
        let magic = Magic {
            vessel: Vessel::Spell,
            caster,
            effect: Some(0),
            duration: 0.0,
            magnitude,
            cost: 10.0,
            range: Range::default(),
        };
        let item = Item {
            object: Some(Object::plain(Link::<Any>::new(FormId(MAGIC)))),
            score: 1.0,
            place: Place::default(),
            usage: Use::Magic(magic),
            category: Category::Restore,
            roles: [None; 2],
        };
        Self {
            key: keys.insert(()),
            keys,
            aims: SlotMap::with_key(),
            effects: vec![(effect, magnitude)],
            casting,
            delivery,
            duration: 0,
            item,
            purse: None,
            is_paid_while_held: false,
            part: 1.0,
            progress: Progress::Idle,
            log: Vec::new(),
        }
    }

    /// Somebody who can heal themselves.
    fn with_healing(casting: Casting) -> Self {
        let effect = MagicEffect { value: Some(Known::Health.link()), ..MagicEffect::default() };
        Self::new(Caster::Restore, casting, Delivery::Caster, effect, 20.0)
    }

    fn object(&self) -> Object {
        self.item.object.unwrap()
    }
}

/// A fight against nobody in particular.
struct Fight {
    somebody: Somebody,
    fighter: Fighter,
    plans: Plans,
    rules: Rules,
    aim_settings: AimSettings,
    random: Random,
    clock: Clock,
}

impl Fight {
    fn new(somebody: Somebody) -> Self {
        let entry = Entry { stance: Stance::Normal, is_ignoring_combat: false, can_tunnel: false };
        let (mut random, clock, settings) = (Random::new(1), Clock::default(), FightSettings::default());
        let fighter = Fighter::new(ActorKey::null(), GroupId(1), entry, &settings, &mut random, clock);
        Self {
            somebody,
            fighter,
            plans: Plans::new(),
            rules: Rules::default(),
            aim_settings: AimSettings::default(),
            random,
            clock,
        }
    }

    fn moment(&mut self) -> Moment<'_, Somebody> {
        self.turn().moment
    }

    fn turn(&mut self) -> Turn<'_, Somebody> {
        let moment = Moment {
            fighter: &mut self.fighter,
            arms: Arms::default(),
            mage: &mut self.somebody,
            rules: &self.rules,
            random: &mut self.random,
            clock: self.clock,
        };
        Turn { plans: &mut self.plans, moment, aim_settings: &self.aim_settings }
    }

    fn take_log(&mut self) -> Vec<&'static str> {
        std::mem::take(&mut self.somebody.log)
    }
}

impl Mage for Somebody {
    fn new_key(&mut self) -> KeptKey {
        self.keys.insert(())
    }
    fn drop_key(&mut self, key: KeptKey) {
        self.keys.remove(key);
    }
    fn item(&self, key: KeptKey) -> Option<Item> {
        (key == self.key).then_some(self.item)
    }

    fn magic(&self, object: Object) -> Option<KnownMagic<'_>> {
        let effects = self.effects.iter().map(|(base, magnitude)| KnownEffect {
            base,
            changes_value: base.value.is_some(),
            value: base.value,
            second_value: base.second_value,
            resistance: base.resistance,
            magnitude: *magnitude,
            area: 0,
            duration: self.duration,
            cost: 7.0,
        });
        (object.form.id == FormId(MAGIC)).then(|| KnownMagic {
            form: object.form,
            casting: Some(self.casting),
            delivery: Some(self.delivery),
            charge_seconds: 0.0,
            is_instant: false,
            ignores_walls: false,
            projectile: None,
            effects: effects.collect(),
        })
    }
    fn cost(&self, _: Object) -> f32 {
        10.0
    }
    fn cost_for_both(&self, cost: f32) -> f32 {
        cost * 2.0
    }
    fn purse(&self, _: Object, _: Source) -> Option<Purse> {
        self.purse
    }
    fn is_paid_while_held(&self, _: Object) -> bool {
        self.is_paid_while_held
    }
    fn suits(&self, _: Object, _: u32, _: Option<ActorKey>) -> bool {
        true
    }
    fn is_under(&self, _: ActorKey, _: Link<Any>) -> bool {
        false
    }
    fn part_let_through(&self, _: ActorKey, _: Object, _: u32) -> f32 {
        0.25
    }

    fn value(&self, _: ActorKey, _: Link<ActorValue>) -> f32 {
        100.0 * self.part
    }
    fn part(&self, _: ActorKey, _: Link<ActorValue>) -> f32 {
        self.part
    }
    fn base_value(&self, _: ActorKey, _: Link<ActorValue>) -> f32 {
        100.0
    }
    fn permanent_value(&self, _: Link<ActorValue>) -> f32 {
        25.0
    }
    fn temper(&self) -> Temper {
        Temper { offensive: 1.0, defensive: 1.0, restraint: 1.0 }
    }

    fn is_player(&self, _: ActorKey) -> bool {
        false
    }
    fn opponents(&self) -> Vec<ActorKey> {
        Vec::new()
    }
    fn target_of(&self, _: ActorKey) -> Option<ActorKey> {
        None
    }
    fn neighbors(&self) -> Vec<ActorKey> {
        Vec::new()
    }
    fn player(&self) -> Option<ActorKey> {
        None
    }
    fn is_searching(&self) -> bool {
        false
    }
    fn is_in_cover(&self) -> bool {
        false
    }
    fn can_reach_target(&self, _: f32) -> bool {
        true
    }
    fn is_dark(&self) -> bool {
        false
    }
    fn flies(&self, _: ThreatId) -> bool {
        false
    }

    fn life(&self, _: ActorKey) -> LifeState {
        LifeState::Alive
    }
    fn is_present(&self, _: ActorKey) -> bool {
        true
    }
    fn level(&self, _: ActorKey) -> u16 {
        1
    }
    fn is_staggering(&self, _: ActorKey) -> bool {
        false
    }
    fn is_crippled(&self, _: ActorKey) -> bool {
        false
    }
    fn can_be_woken(&self, _: ActorKey) -> bool {
        false
    }
    fn can_be_disarmed(&self, _: ActorKey) -> bool {
        false
    }
    fn height(&self, _: ActorKey) -> f32 {
        128.0
    }

    fn place(&self, _: ActorKey) -> Vec3 {
        Vec3::ZERO
    }
    fn distance_squared(&self, _: ActorKey, _: ActorKey) -> f32 {
        0.0
    }
    fn distance_squared_to(&self, _: ActorKey, _: Vec3) -> f32 {
        0.0
    }
    fn extents(&self, _: ActorKey, _: ActorKey) -> f32 {
        0.0
    }
    fn blast_reaches(&self, _: Vec3, _: ActorKey) -> bool {
        false
    }
    fn faces(&self, _: ActorKey, _: Vec3, _: f32) -> bool {
        true
    }
    fn aims_at(&self, _: ActorKey, _: ActorKey, _: f32) -> bool {
        true
    }

    fn range(&self, _: ActorKey, _: ActorKey, _: With) -> f32 {
        0.0
    }
    fn wanted_range(&self, _: ActorKey, _: ActorKey) -> f32 {
        0.0
    }
    fn is_in_range(&self, _: ActorKey, _: ActorKey, _: f32) -> bool {
        false
    }
    fn flight_range(&self, _: Link<Projectile>) -> f32 {
        0.0
    }
    fn fights_hand_to_hand(&self, _: ActorKey) -> bool {
        false
    }
    fn is_attacking(&self, _: ActorKey) -> bool {
        false
    }
    fn is_striking(&self, _: ActorKey) -> bool {
        false
    }
    fn begins_to_strike(&self, _: ActorKey) -> bool {
        false
    }
    fn strikes_at(&self, _: ActorKey, _: ActorKey) -> bool {
        false
    }
    fn is_shooting(&self, _: ActorKey) -> bool {
        false
    }
    fn attack_stages(&self, _: ActorKey) -> Vec<u32> {
        Vec::new()
    }
    fn is_blocking(&self, _: ActorKey) -> bool {
        false
    }
    fn is_casting(&self, _: ActorKey) -> bool {
        false
    }
    fn casts(&self, _: ActorKey, _: Source) -> (Option<KnownMagic<'_>>, Progress) {
        (None, Progress::Idle)
    }

    fn score(&self, _: Link<Any>) -> f32 {
        0.0
    }
    fn weapon_range(&self, _: Link<Any>) -> f32 {
        0.0
    }
    fn explosion_height(&self, _: &MagicEffect) -> Option<f32> {
        None
    }

    fn source_of(&self, _: Option<Link<EquipSlot>>) -> Source {
        Source::Left
    }
    fn has_in_right_hand(&self, _: Link<Any>) -> bool {
        false
    }
    fn cast_now(&self, _: Source) -> Option<Link<Any>> {
        None
    }
    fn progress(&self, _: Source) -> Progress {
        self.progress
    }
    fn held_seconds(&self, _: Source) -> f32 {
        0.0
    }
    fn cost_now(&self, _: Source) -> f32 {
        0.0
    }
    fn can_cast(&self, _: Source) -> bool {
        true
    }
    fn casts_with_both(&self) -> bool {
        false
    }
    fn release_seconds(&self, _: Source) -> Option<f32> {
        None
    }
    fn begin_cast(&mut self, _: Source, _: Link<Any>, _: Option<ActorKey>) -> bool {
        self.log.push("cast");
        self.progress = Progress::Charging;
        true
    }
    fn begin_cast_with_both(&mut self, _: Option<ActorKey>) -> bool {
        false
    }
    fn cast_at_once(&mut self, _: Link<Any>, _: Option<ActorKey>) {
        self.log.push("cast at once");
    }
    fn release(&mut self, _: Source) {
        self.log.push("release");
        self.progress = Progress::Releasing;
    }
    fn interrupt(&mut self, _: Source) {
        self.log.push("interrupt");
        self.progress = Progress::Idle;
    }

    fn shot(&self, projectile: Option<Link<Projectile>>, _: Link<Any>, _: Source, range: f32) -> Shot {
        Shot { projectile, speed: 1_000.0, blast_radius: 0.0, range, node: None }
    }
    fn add_aim(&mut self, aim: Aim) -> AimKey {
        self.aims.insert(aim)
    }
    fn update_aim(&mut self, _: AimKey) {}
    fn remove_aim(&mut self, aim: AimKey) {
        self.aims.remove(aim);
    }
    fn aim_mut(&mut self, aim: AimKey) -> Option<&mut Aim> {
        self.aims.get_mut(aim)
    }
    fn is_aim_in_range(&mut self, _: AimKey) -> bool {
        true
    }
    fn can_aim_hit(&mut self, _: AimKey, _: f32) -> bool {
        true
    }

    fn is_busy(&self) -> bool {
        false
    }
    fn take_with_animation(&mut self, _: Object) -> bool {
        false
    }
    fn take(&mut self, _: Object) -> bool {
        self.log.push("drink");
        true
    }
}

/// Knows nothing but the one item.
impl Things for Somebody {
    fn id(&self, _: ReferenceKey) -> FormId {
        FormId(0)
    }
    fn reference(&self, _: FormId) -> Option<ReferenceKey> {
        None
    }
    fn actor(&self, _: FormId) -> Option<ActorKey> {
        None
    }
    fn space(&self, _: FormId) -> Option<Space> {
        None
    }
    fn class(&self, _: Thing) -> Class {
        Class(1)
    }
    fn save(&self, _: Thing, _: &mut Saved, _: Clock, _: &mut Writer<'_>) {}
    fn create(&mut self, _: Class) -> Option<Thing> {
        Some(Thing::Kept(self.key))
    }
    fn load(&mut self, _: Thing, _: &mut Loaded, _: Clock, _: &mut Reader<'_>) -> Result<()> {
        Ok(())
    }
}

#[test]
fn magic_is_worth_its_strength_for_as_long_as_it_works() {
    let fire = MagicEffect {
        flags: MagicEffect::IS_HOSTILE,
        value: Some(Known::Health.link()),
        resistance: Some(Link::new(FormId(0x2e5))),
        ..MagicEffect::default()
    };
    let mut mage = Somebody::new(Caster::Offensive, Casting::OnceStarted, Delivery::Aimed, fire, 20.0);
    mage.duration = 5;
    let appraise = |mage: &Somebody, target| appraise(mage.object(), target, mage, &Rules::default());

    let found = appraise(&mage, None).unwrap();
    assert_eq!((found.caster, found.effect, found.worth), (Caster::Offensive, 0, 100.0));
    assert_eq!((found.duration, found.magnitude, found.cost), (5.0, 100.0, 0.0));
    // A quarter gets through to the target.
    assert_eq!(appraise(&mage, Some(ActorKey::null())).unwrap().worth, 25.0);

    // While it is held, three seconds count. Somebody needs to be able to pay for as long, which is more than they
    // ever have. The charge of a weapon can be filled up again.
    mage.casting = Casting::WhileHeld;
    mage.is_paid_while_held = true;
    mage.purse = Some(Purse::Value(Known::ActionPoints.link()));
    let found = appraise(&mage, None).unwrap();
    assert_eq!((found.worth, found.duration, found.cost, found.is_affordable), (60.0, 0.0, 30.0, false));
    mage.purse = Some(Purse::Charge(Known::ActionPoints.link()));
    assert!(appraise(&mage, None).unwrap().is_affordable);

    // Nobody knows what to do with telekinesis.
    mage.effects[0].0.archetype = Some(Archetype::Telekinesis);
    assert_eq!(appraise(&mage, None), None);
}

#[test]
fn only_one_effect_has_no_end() {
    let wake = |archetype| MagicEffect { archetype: Some(archetype), ..MagicEffect::default() };
    for (archetype, lasts) in [(Archetype::Reanimate, false), (Archetype::PermanentReanimate, true)] {
        let mage = Somebody::new(Caster::Reanimate, Casting::OnceStarted, Delivery::Caster, wake(archetype), 1.0);
        let Use::Magic(magic) = mage.item.usage else { panic!("it is magic") };
        assert_eq!(lasts_for_good(mage.object(), &magic, &mage), lasts);
    }
}

#[test]
fn people_heal_themselves_until_they_have_enough() {
    let mut fight = Fight::new(Somebody::with_healing(Casting::WhileHeld));
    let (key, item) = (fight.somebody.key, fight.somebody.item);
    let mut plan = Plan::new(key, &item, &fight.somebody).unwrap();
    // The most careful people heal below half of their health, and go on up to three quarters.
    assert!(!plan.can_begin(&mut fight.moment()));
    fight.somebody.part = 0.25;
    assert!(fight.moment().view().calls_for(&item));
    assert!(plan.can_begin(&mut fight.moment()));
    plan.begin(&mut fight.moment());
    fight.somebody.part = 0.5;
    assert!(!plan.must_stop(&mut fight.moment()));
    fight.somebody.part = 0.75;
    assert!(plan.must_stop(&mut fight.moment()));

    // In four seconds they heal 80, and 75 are enough. Then they wait for 15 seconds.
    fight.somebody.part = 0.25;
    fight.clock.advance(4.0);
    assert!(plan.must_stop(&mut fight.moment()));
    plan.stop(&mut fight.moment());
    assert!(!plan.can_begin(&mut fight.moment()));
    fight.clock.advance(15.0);
    assert!(plan.can_begin(&mut fight.moment()));
}

#[test]
fn nobody_begins_what_they_cannot_pay() {
    let mut mage = Somebody::with_healing(Casting::OnceStarted);
    mage.part = 0.25;
    let mut fight = Fight::new(mage);
    let charm = Charm::of(&fight.somebody.item).unwrap();
    assert_eq!(fight.moment().view().price(&charm), None);
    fight.somebody.purse = Some(Purse::Value(Known::ActionPoints.link()));
    assert_eq!(fight.moment().view().price(&charm).unwrap().amount, 10.0);
    let item = fight.somebody.item;
    assert!(fight.moment().view().calls_for(&item));
    fight.somebody.part = 0.1;
    assert!(!fight.moment().view().calls_for(&item));
}

#[test]
fn a_spell_is_charged_held_and_released() {
    let mut mage = Somebody::with_healing(Casting::OnceStarted);
    mage.part = 0.25;
    let mut fight = Fight::new(mage);
    let key = fight.somebody.key;
    let context = Task::Prepare.enter_context(key, &mut fight.turn()).unwrap();
    let task = Task::CastOnce { with_both_hands: false };
    let (mut memory, next) = task.enter(&context, &mut fight.turn());
    assert_eq!((next, fight.take_log()), (Next::Stay, vec!["cast"]));
    assert_eq!(task.update(&mut memory, &context, false, &mut fight.turn()), Next::Stay);

    fight.somebody.progress = Progress::Ready;
    assert_eq!(task.update(&mut memory, &context, false, &mut fight.turn()), Next::Stay);
    assert_eq!(task.update(&mut memory, &context, false, &mut fight.turn()), Next::Stay);
    assert!(fight.take_log().is_empty(), "it is held for a moment");
    fight.clock.advance(0.1);
    assert_eq!(task.update(&mut memory, &context, false, &mut fight.turn()), Next::Stay);
    assert_eq!(fight.take_log(), ["release"]);

    fight.somebody.progress = Progress::Idle;
    assert_eq!(task.update(&mut memory, &context, false, &mut fight.turn()), Next::Ascend);
    task.exit(&context, &mut fight.turn());
    assert_eq!(fight.take_log(), ["interrupt"]);
    Task::exit_context(context, &mut fight.turn());
    assert!(fight.plans.is_empty() && fight.somebody.keys.len() == 1);
}

#[test]
fn a_spell_that_is_broken_off_is_interrupted() {
    let mut mage = Somebody::with_healing(Casting::WhileHeld);
    mage.part = 0.25;
    let mut fight = Fight::new(mage);
    let key = fight.somebody.key;
    let context = Task::Prepare.enter_context(key, &mut fight.turn()).unwrap();
    let task = Task::CastHeld { with_both_hands: false };
    let (mut memory, next) = task.enter(&context, &mut fight.turn());
    assert_eq!((next, fight.take_log()), (Next::Stay, vec!["cast"]));
    fight.clock.advance(1.0);
    assert_eq!(task.update(&mut memory, &context, false, &mut fight.turn()), Next::Stay);
    task.exit(&context, &mut fight.turn());
    assert_eq!(fight.take_log(), ["interrupt"]);
}

#[test]
fn a_potion_is_drunk_at_once() {
    let mut fight = Fight::new(Somebody::with_healing(Casting::OnceStarted));
    let key = fight.somebody.key;
    let context = Task::PrepareToDrink.enter_context(key, &mut fight.turn()).unwrap();
    assert_eq!(Task::Drink.enter(&context, &mut fight.turn()), (Memory::Nothing, Next::Succeed));
    assert_eq!(fight.take_log(), ["drink"]);
}

#[test]
fn saves_with_broken_spells_are_refused() {
    let mut fight = Fight::new(Somebody::with_healing(Casting::OnceStarted));
    let key = fight.somebody.key;
    let spell = Spell::new(key, &mut fight.turn()).unwrap();
    let (mut forms, clock) = (FormNumbers::default(), fight.clock);
    let mut writer = Writer::new(&mut forms);
    spell.save(&mut Saved::default(), &fight.somebody, clock, &mut writer);
    let mut data = writer.finish();
    let mut load = |data: &[u8]| {
        let mut reader = Reader::new(data, &forms, 68);
        Spell::load(&mut Loaded::default(), &mut fight.somebody, clock, &mut reader)
    };
    let loaded = load(&data).unwrap();
    assert_eq!((loaded.source(), loaded.aim()), (spell.source(), None));
    // The first byte counts the timers of the context, of which there are none. Then comes the source.
    data[1] = 4;
    assert!(load(&data).is_err());
}
