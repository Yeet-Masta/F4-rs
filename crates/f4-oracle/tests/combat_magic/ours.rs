//! The scene as our code sees it.

use f4_ai::{
    combat::{
        aim::{Aim, Manner, Shot},
        controller::{AimKey, Fighter, KeptKey},
        formulas::Temper,
        magic::{Arms, KnownMagic, Mage, Moment, Plans, Progress, Rules, Source, With},
        state::{Report, ThreatId},
        weapons::{
            Category, Item, Object, Purse, Use,
            magic::{Caster, Durations, Magic, Vessel},
            slots::{Place, Slots},
        },
    },
    life::LifeState,
};
use f4_core::random::Random;
use f4_forms::{
    Any, FormId, Link, actor_value::ActorValue, combat::EquipSlot, magic::MagicEffect, projectile::Projectile,
};
use f4_world::{
    ActorKey, ReferenceKey,
    time::{Clock, TimeStamp},
};
use glam::Vec3;
use slotmap::SlotMap;

use super::{
    fighter,
    original::SeenAim,
    scene::{ME, PEOPLE, bits, note, person, place_of, scene},
};

/// What the staff of the scene is.
pub const STAFF: FormId = FormId(0xff_0009);

/// Somebody of ours who uses magic.
pub struct Ours {
    pub keys: SlotMap<KeptKey, ()>,
    pub aims: SlotMap<AimKey, Aim>,
    /// The plans, for saves. While somebody uses them, they stand elsewhere.
    pub plans: Plans,
    pub item: KeptKey,
    /// What the item is.
    pub thing: Item,
    /// The form of the magic in it.
    pub magic: FormId,
}

/// The number of some magic, also if it is in the staff.
fn number(object: Object, staff: FormId) -> FormId {
    if object.form.id == STAFF { staff } else { object.form.id }
}

/// What the item of a case is.
#[derive(Clone, Copy, Debug)]
pub struct Case {
    pub magic: FormId,
    pub vessel: Vessel,
    pub caster: Caster,
    /// Which effect counts.
    pub effect: usize,
    pub duration: f32,
    pub magnitude: f32,
    pub cost: f32,
    pub range: [f32; 2],
}

impl Ours {
    pub fn new(case: &Case, durations: &Durations) -> Self {
        let mut keys = SlotMap::with_key();
        let magic = Magic {
            vessel: case.vessel,
            caster: case.caster,
            effect: Some(case.effect as u32),
            duration: case.duration,
            magnitude: case.magnitude,
            cost: case.cost,
            range: f4_ai::combat::formulas::Range { min: case.range[0], max: case.range[1] },
        };
        let form = if case.vessel == Vessel::Staff { STAFF } else { case.magic };
        let thing = Item {
            object: Some(Object::plain(Link::<Any>::new(form))),
            score: 1.0,
            place: Place { slot: None, used: Slots::empty(), required: Slots::empty() },
            usage: Use::Magic(magic),
            category: Category::Misc,
            roles: [None; 2],
        };
        let mut this = Self {
            item: keys.insert(()),
            keys,
            aims: SlotMap::with_key(),
            plans: Plans::new(),
            thing,
            magic: case.magic,
        };
        let lasts = f4_ai::combat::magic::lasts_for_good(Object::plain(Link::<Any>::new(form)), &magic, &this);
        this.thing.category = magic.category(lasts, durations);
        this
    }

    /// Somebody who has a spell, and uses it in no particular way.
    pub fn with_magic(magic: FormId) -> Self {
        let (vessel, caster) = (Vessel::Spell, Caster::Armor);
        let case = Case { magic, vessel, caster, effect: 0, duration: 0.0, magnitude: 0.0, cost: 0.0, range: [0.0; 2] };
        Self::new(&case, &Durations::default())
    }

    fn known(&self, object: Object) -> KnownMagic<'static> {
        scene(|scene| scene.book.known(number(object, self.magic)))
    }

    fn effect(&self, object: Object, place: u32) -> FormId {
        scene(|scene| scene.book.effect(number(object, self.magic), place as usize))
    }
}

/// What the choice of weapons knows in the scene.
pub fn arms() -> Arms {
    use f4_ai::combat::weapons::Kind;
    let (nearest, farthest, best, best_score) = scene(|scene| scene.arms());
    let best = match best {
        0 => None,
        1 => Some(Kind::Melee),
        2 => Some(Kind::Ranged),
        _ => Some(Kind::Spell),
    };
    Arms { nearest, farthest, best, best_score }
}

/// Brings the fighter up to date with the scene.
pub fn look_around(fighter: &mut Fighter, clock: Clock) {
    let (target, is_fleeing, dangers) = scene(|scene| (scene.target, scene.is_fleeing, scene.dangers()));
    fighter::set_target(fighter, target.map(person), clock);
    fighter.state.is_fleeing = is_fleeing;
    fighter.state.dangers.near = dangers.into_iter().map(|person| ThreatId(person as u32)).collect();
    let [is_detected, is_known, is_engaged] =
        scene(|scene| ["detected", "known", "engaged"].map(|question| scene.is(question, ME)));
    let sight = &mut fighter.state.target;
    // How that is decided has tests of its own. Here the answer is whether the target is lost for somebody in cover.
    sight.report = Report { is_detected, is_known, is_lost: !is_engaged, ..Report::NOTHING };
    sight.is_obstructed = true;
    sight.seen_at = TimeStamp::NEVER;
}

/// A moment of ours.
pub fn moment<'a>(
    fighter: &'a mut Fighter,
    mage: &'a mut Ours,
    rules: &'a Rules,
    random: &'a mut Random,
    clock: Clock,
) -> Moment<'a, Ours> {
    Moment { fighter, arms: arms(), mage, rules, random, clock }
}

/// What the use of magic decides of an aim. See [`SeenAim`].
pub fn seen(aim: &Aim) -> SeenAim {
    let Manner::Shoot(shooting) = &aim.manner else { panic!("magic only shoots") };
    let whose = |key: ReferenceKey| (0..PEOPLE).find(|&place| ReferenceKey::from(person(place)) == key).unwrap();
    let numbers = [shooting.inaccuracy, shooting.range.max, shooting.fire_time].map(f32::to_bits);
    let purpose = u32::from(aim.purpose.slot());
    (aim.target.map(whose), aim.flags.bits(), purpose, numbers)
}

macro_rules! questions {
    ($($name:ident = $question:literal),* $(,)?) => {$(
        fn $name(&self, person: ActorKey) -> bool {
            scene(|scene| scene.is($question, place_of(person)))
        }
    )*};
}

impl Mage for Ours {
    fn new_key(&mut self) -> KeptKey {
        self.keys.insert(())
    }
    fn drop_key(&mut self, key: KeptKey) {
        self.keys.remove(key).expect("a key that was given");
    }
    fn item(&self, key: KeptKey) -> Option<Item> {
        (key == self.item).then_some(self.thing)
    }

    fn magic(&self, object: Object) -> Option<KnownMagic<'_>> {
        Some(self.known(object))
    }
    fn cost(&self, object: Object) -> f32 {
        scene(|scene| scene.cost(number(object, self.magic)))
    }
    fn cost_for_both(&self, cost: f32) -> f32 {
        cost * 2.5
    }
    fn purse(&self, object: Object, source: Source) -> Option<Purse> {
        let value = scene(|scene| scene.purse(number(object, self.magic), source as u32))?;
        Some(Purse::Value(Link::new(value)))
    }
    fn is_paid_while_held(&self, object: Object) -> bool {
        scene(|scene| scene.is_paid_while_held(number(object, self.magic)))
    }
    fn suits(&self, object: Object, effect: u32, target: Option<ActorKey>) -> bool {
        let effect = self.effect(object, effect);
        scene(|scene| (0..2).all(|part| scene.suits(effect, target.map(place_of), part)))
    }
    fn is_under(&self, person: ActorKey, magic: Link<Any>) -> bool {
        magic.id == self.magic && scene(|scene| scene.is_under(place_of(person)))
    }
    fn part_let_through(&self, target: ActorKey, object: Object, effect: u32) -> f32 {
        let effect = self.effect(object, effect);
        scene(|scene| scene.let_through(place_of(target), number(object, self.magic), effect))
    }

    fn value(&self, person: ActorKey, value: Link<ActorValue>) -> f32 {
        scene(|scene| scene.value(place_of(person), value.id))
    }
    fn part(&self, person: ActorKey, value: Link<ActorValue>) -> f32 {
        scene(|scene| scene.part(place_of(person), value.id))
    }
    fn base_value(&self, person: ActorKey, value: Link<ActorValue>) -> f32 {
        scene(|scene| scene.base_value(place_of(person), value.id))
    }
    fn permanent_value(&self, value: Link<ActorValue>) -> f32 {
        scene(|scene| scene.base_value(ME, value.id))
    }
    fn temper(&self) -> Temper {
        let [offensive, defensive] = scene(|scene| scene.temper());
        Temper { offensive, defensive, restraint: 1.0 }
    }

    fn is_player(&self, person: ActorKey) -> bool {
        scene(|scene| scene.player == place_of(person))
    }
    fn opponents(&self) -> Vec<ActorKey> {
        scene(|scene| scene.opponents()).into_iter().map(person).collect()
    }
    fn target_of(&self, other: ActorKey) -> Option<ActorKey> {
        scene(|scene| scene.target_of(place_of(other))).map(person)
    }
    fn neighbors(&self) -> Vec<ActorKey> {
        scene(|scene| scene.neighbors()).into_iter().map(person).collect()
    }
    fn player(&self) -> Option<ActorKey> {
        Some(person(scene(|scene| scene.player)))
    }
    fn is_searching(&self) -> bool {
        scene(|scene| scene.is("searching", ME))
    }
    fn is_in_cover(&self) -> bool {
        true
    }
    fn can_reach_target(&self, range: f32) -> bool {
        scene(|scene| scene.yes("reach", 0.8, range.to_bits()))
    }
    fn is_dark(&self) -> bool {
        scene(|scene| scene.is("dark", ME))
    }
    fn flies(&self, danger: ThreatId) -> bool {
        scene(|scene| scene.flies(danger.0 as usize))
    }

    fn life(&self, person: ActorKey) -> LifeState {
        let life = scene(|scene| scene.life(place_of(person)));
        LifeState::ALL[life as usize]
    }
    fn is_present(&self, person: ActorKey) -> bool {
        scene(|scene| !["disabled", "deleted"].iter().any(|question| scene.yes(question, 0.1, place_of(person))))
    }
    fn level(&self, person: ActorKey) -> u16 {
        scene(|scene| scene.level(place_of(person)))
    }
    fn height(&self, person: ActorKey) -> f32 {
        scene(|scene| scene.height(place_of(person)))
    }
    fn begins_to_strike(&self, person: ActorKey) -> bool {
        const DRAWING_BACK: u32 = 1;
        scene(|scene| scene.blow(place_of(person)) == DRAWING_BACK)
    }
    questions! {
        is_staggering = "staggers", is_crippled = "crippled", can_be_woken = "woken", can_be_disarmed = "disarmed",
        fights_hand_to_hand = "hands", is_attacking = "attacking", is_striking = "striking", is_shooting = "shooting",
        is_blocking = "blocking", is_casting = "casting",
    }

    fn place(&self, person: ActorKey) -> Vec3 {
        scene(|scene| scene.place(place_of(person)))
    }
    fn distance_squared(&self, one: ActorKey, other: ActorKey) -> f32 {
        scene(|scene| scene.distance_squared((place_of(one), place_of(other))))
    }
    fn distance_squared_to(&self, person: ActorKey, place: Vec3) -> f32 {
        scene(|scene| scene.distance_squared((place_of(person), bits(place))))
    }
    fn extents(&self, one: ActorKey, other: ActorKey) -> f32 {
        scene(|scene| scene.extents(place_of(one), place_of(other)))
    }
    fn blast_reaches(&self, place: Vec3, person: ActorKey) -> bool {
        scene(|scene| scene.yes("blast", 0.6, (bits(place), place_of(person))))
    }
    fn faces(&self, person: ActorKey, place: Vec3, cone: f32) -> bool {
        scene(|scene| scene.faces(place_of(person), place, cone))
    }
    fn aims_at(&self, person: ActorKey, other: ActorKey, arc: f32) -> bool {
        assert_eq!(place_of(other), ME);
        scene(|scene| scene.aims(place_of(person), arc))
    }

    fn range(&self, attacker: ActorKey, victim: ActorKey, with: With) -> f32 {
        scene(|scene| scene.range(place_of(attacker), place_of(victim), with))
    }
    fn wanted_range(&self, attacker: ActorKey, victim: ActorKey) -> f32 {
        scene(|scene| scene.wanted_range(place_of(attacker), place_of(victim)))
    }
    fn is_in_range(&self, attacker: ActorKey, victim: ActorKey, margin: f32) -> bool {
        scene(|scene| scene.is_in_range(place_of(attacker), place_of(victim), margin))
    }
    fn flight_range(&self, projectile: Link<Projectile>) -> f32 {
        scene(|scene| scene.flight_range(projectile.id))
    }
    fn strikes_at(&self, attacker: ActorKey, victim: ActorKey) -> bool {
        assert_eq!(place_of(victim), ME);
        scene(|scene| scene.is("strikes at", place_of(attacker)))
    }
    fn attack_stages(&self, person: ActorKey) -> Vec<u32> {
        scene(|scene| scene.attack_stages(place_of(person)))
    }
    fn casts(&self, person: ActorKey, source: Source) -> (Option<KnownMagic<'_>>, Progress) {
        scene(|scene| {
            let (magic, progress) = scene.casts(place_of(person), source as usize);
            (magic.map(|magic| scene.book.known(magic)), progress)
        })
    }

    fn score(&self, weapon: Link<Any>) -> f32 {
        scene(|scene| scene.number("score", [99_950.0, 100_200.0], weapon.id.0))
    }
    fn weapon_range(&self, weapon: Link<Any>) -> f32 {
        scene(|scene| scene.number("weapon", [0.0, 1500.0], weapon.id.0))
    }
    fn explosion_height(&self, effect: &MagicEffect) -> Option<f32> {
        effect.explosion.map(|explosion| super::scene::height_of(explosion.id))
    }

    fn source_of(&self, slot: Option<Link<EquipSlot>>) -> Source {
        assert!(slot.is_none(), "the item of a case has no slot");
        scene(|scene| scene.source())
    }
    fn has_in_right_hand(&self, magic: Link<Any>) -> bool {
        assert_eq!(magic.id, self.magic);
        scene(|scene| scene.yes("right hand", 0.7, ()))
    }
    fn cast_now(&self, source: Source) -> Option<Link<Any>> {
        scene(|scene| scene.casts(ME, source as usize)).0.map(Link::new)
    }
    fn progress(&self, source: Source) -> Progress {
        scene(|scene| scene.casts(ME, source as usize)).1
    }
    fn held_seconds(&self, source: Source) -> f32 {
        scene(|scene| scene.held_seconds(source as usize))
    }
    fn cost_now(&self, source: Source) -> f32 {
        scene(|scene| scene.number("cost now", [0.0, 50.0], source as usize))
    }
    fn can_cast(&self, source: Source) -> bool {
        scene(|scene| scene.yes("can cast", 0.9, source as usize))
    }
    fn casts_with_both(&self) -> bool {
        scene(|scene| scene.is("both", ME))
    }
    fn release_seconds(&self, _: Source) -> Option<f32> {
        scene(|scene| scene.yes("release time", 0.7, ()).then(|| scene.number("release after", [0.1, 1.0], ())))
    }
    fn begin_cast(&mut self, source: Source, magic: Link<Any>, target: Option<ActorKey>) -> bool {
        note(("cast", source as usize, magic.id, target.map(place_of)));
        scene(|scene| scene.begin_cast(source as usize))
    }
    fn begin_cast_with_both(&mut self, target: Option<ActorKey>) -> bool {
        note(("both", target.map(place_of)));
        scene(|scene| scene.begin_cast(Source::Left as usize))
    }
    fn cast_at_once(&mut self, magic: Link<Any>, target: Option<ActorKey>) {
        note(("at once", magic.id, target.map(place_of)));
    }
    fn release(&mut self, source: Source) {
        note(("release", source as usize));
    }
    fn interrupt(&mut self, source: Source) {
        note(("interrupt", source as usize));
    }

    fn shot(&self, projectile: Option<Link<Projectile>>, _: Link<Any>, _: Source, range: f32) -> Shot {
        Shot { projectile, speed: 1234.0, blast_radius: 0.0, range, node: None }
    }
    fn add_aim(&mut self, aim: Aim) -> AimKey {
        self.aims.insert(aim)
    }
    fn update_aim(&mut self, aim: AimKey) {
        note(("update aim", seen(&self.aims[aim])));
    }
    fn remove_aim(&mut self, aim: AimKey) {
        self.aims.remove(aim).expect("an aim that was given");
        note("remove aim");
    }
    fn aim_mut(&mut self, aim: AimKey) -> Option<&mut Aim> {
        self.aims.get_mut(aim)
    }
    fn is_aim_in_range(&mut self, _: AimKey) -> bool {
        scene(|scene| scene.yes("aim in range", 0.9, ()))
    }
    fn can_aim_hit(&mut self, _: AimKey, arc: f32) -> bool {
        scene(|scene| scene.yes("aim hits", 0.8, arc.to_bits()))
    }

    fn is_busy(&self) -> bool {
        scene(|scene| scene.is("starts", ME) || scene.is("moved", ME))
    }
    fn take_with_animation(&mut self, potion: Object) -> bool {
        if !scene(|scene| scene.yes("animated", 0.5, potion.form.id.0)) {
            return false;
        }
        note(("animation", potion.form.id));
        scene(|scene| scene.yes("plays", 0.5, ()))
    }
    fn take(&mut self, potion: Object) -> bool {
        note(("drink", potion.form.id));
        scene(|scene| scene.yes("drinks", 0.7, ()))
    }
}
