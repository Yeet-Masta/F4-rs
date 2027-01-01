//! `f4_gameplay::magic` against the game, with the owner's plugins and with magic that is made up.

mod made_up;
mod world;

use std::{
    ffi::c_void,
    sync::{Mutex, PoisonError},
};

use f4_core::formulas::{
    damage::Resistances,
    difficulty::{Difficulty, DifficultyFactors},
    magic::{CastingCost, EffectCost},
};
use f4_formats::plugin::Tag;
use f4_forms::{
    Form, FormId, Link,
    actor_value::ActorValue,
    keyword::Keyword,
    magic::{Archetype, Delivery, SpellKind},
};
use f4_gameplay::magic::{
    Caster, Costs, Effect, EffectFlags, Enchantable, MagicItem, Nature, Source, Strength, Traits, abilities,
};
use f4_oracle::{
    game::{Game, game},
    numbers::same,
    records::GameForm,
};

use world::{GameText, World, virtual_function};

/// What the game calls no particular delivery.
const ANY_DELIVERY: u32 = 5;

/// Where forms of the original have what the tests read.
mod place {
    pub const ID: usize = 0x14;
    /// The labels of an effect, as the functions for labels want them.
    pub const LABELS_OF_EFFECT: usize = 0x48;
    /// The same for magic.
    pub const LABELS_OF_ITEM: usize = 0x80;
    pub const EFFECTS: usize = 0x98;
    /// The main effect, once the game has looked for it.
    pub const MAIN_EFFECT: usize = 0xb8;
    /// What an effect of some magic refers to.
    pub const BASE: usize = 0x10;
}

/// One effect here and in the game.
struct EffectPair<'a, 'b> {
    ours: &'b Effect<'a>,
    theirs: usize,
}

/// Magic here and in the game.
struct Pair<'a> {
    id: FormId,
    ours: MagicItem<'a>,
    theirs: usize,
    effects: Vec<usize>,
}

impl<'a> Pair<'a> {
    fn new<T>(world: &'a World, form: &'a Form<T>) -> Self
    where
        &'a T: Into<Source<'a>>,
    {
        let theirs = world.theirs(form);
        // SAFETY: all magic has a list of pointers to effects there.
        let effects = unsafe { GameForm { address: theirs }.array(place::EFFECTS) };
        let pair = Self { id: form.id, ours: MagicItem::new(&form.data, &world.forms), theirs, effects };
        let their_ids: Vec<_> = pair
            .effects
            .iter()
            // SAFETY: the same is true for each effect and its base.
            .map(|&effect| id_of(unsafe { GameForm { address: effect }.get(place::BASE) }))
            .collect();
        let our_ids: Vec<_> = pair.ours.effects.iter().map(|effect| Some(effect.base.id)).collect();
        assert_eq!(our_ids, their_ids, "effects of {}", form.id);
        pair
    }

    fn effects(&self) -> impl Iterator<Item = EffectPair<'a, '_>> {
        self.ours.effects.iter().zip(&self.effects).map(|(ours, &theirs)| EffectPair { ours, theirs })
    }

    /// The place of one of our effects in the list.
    fn place_of_ours(&self, effect: Option<&Effect<'_>>) -> Option<usize> {
        effect.map(|effect| self.ours.effects.iter().position(|other| std::ptr::eq(other, effect)).unwrap())
    }

    /// Asks the function at this offset of the magic's table.
    unsafe fn ask<T>(&self, game: &Game, offset: usize) -> T {
        // SAFETY: the caller vouches for the function.
        unsafe {
            game.function::<unsafe extern "win64" fn(usize) -> T>(virtual_function(self.theirs, offset))(self.theirs)
        }
    }
}

/// The number of a form at this address, if there is one.
fn id_of(address: usize) -> Option<FormId> {
    // SAFETY: the callers pass forms, which have their number there.
    (address != 0).then(|| FormId(unsafe { GameForm { address }.get(place::ID) }))
}

/// All magic of a world.
fn pairs(world: &World) -> Vec<Pair<'_>> {
    let forms = &world.forms;
    let spells = forms.spells.iter().map(|form| Pair::new(world, form));
    let enchantments = forms.enchantments.iter().map(|form| Pair::new(world, form));
    let ingestibles = forms.ingestibles.iter().map(|form| Pair::new(world, form));
    let ingredients = forms.ingredients.iter().map(|form| Pair::new(world, form));
    spells.chain(enchantments).chain(ingestibles).chain(ingredients).collect()
}

/// The owner's magic, and that which is made up.
fn worlds() -> [&'static World; 2] {
    [World::real(), World::made_up()]
}

/// Gives both the same settings for costs, and lets the game calculate anew what it keeps of them.
fn costs(game: &Game, pairs: &[Pair<'_>], seed: u32) -> Costs {
    const CALCULATE: usize = 0x1_4006_d570;
    let costs = Costs { effects: game.settings::<EffectCost>(seed), casting: game.settings::<CastingCost>(seed) };
    for &effect in pairs.iter().flat_map(|pair| &pair.effects) {
        // SAFETY: the signature of `EffectItem::RecalculateRawCost`.
        unsafe { game.function::<unsafe extern "win64" fn(usize)>(CALCULATE)(effect) };
    }
    costs
}

fn assert_same(ours: f32, theirs: f32, about: impl std::fmt::Display) {
    assert!(same(ours, theirs), "{about}: {ours} here, {theirs} in the game");
}

/// Somebody with actor values that follow from a seed.
#[derive(Clone, Copy)]
struct Somebody {
    seed: u32,
    is_player: bool,
    /// What their perk does to costs: a factor, and what is added then.
    perk: (f32, f32),
}

/// Who the game's functions work with.
static SOMEBODY: Mutex<Somebody> = Mutex::new(Somebody { seed: 0, is_player: false, perk: (1.0, 0.0) });

fn somebody() -> Somebody {
    *SOMEBODY.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Somebody {
    /// Their actor value with this number, without limits: from -20 to 180.
    fn value(self, id: FormId) -> f32 {
        let mixed = (id.0 ^ self.seed.wrapping_mul(0x9e37_79b9)).wrapping_mul(0x85eb_ca6b);
        (mixed >> 16) as f32 / f32::from(u16::MAX) * 200.0 - 20.0
    }

    /// An object that the game takes for them. It is never freed.
    fn in_game(self) -> usize {
        const SIZE: usize = 0x800;
        const VALUES: usize = 0x58;
        const TARGET: usize = 0x110;
        extern "win64" fn nothing() -> usize {
            0
        }
        extern "win64" fn yes() -> bool {
            true
        }
        extern "win64" fn value(_: usize, value: usize) -> f32 {
            somebody().value(id_of(value).unwrap())
        }
        extern "win64" fn is_player() -> bool {
            somebody().is_player
        }
        let table = |special: &[(usize, *const c_void)]| {
            let mut functions = vec![nothing as *const c_void; 0x200];
            special.iter().for_each(|&(place, function)| functions[place] = function);
            functions.leak().as_ptr().expose_provenance()
        };
        *SOMEBODY.lock().unwrap_or_else(PoisonError::into_inner) = self;
        let mut object = vec![0_usize; SIZE / 8];
        object[0] = table(&[]);
        object[VALUES / 8] = table(&[(1, value as *const c_void), (10, is_player as *const c_void)]);
        object[TARGET / 8] = table(&[(3, yes as *const c_void)]);
        object.leak().as_ptr().expose_provenance()
    }
}

/// Where somebody has what magic works on.
const TARGET: usize = 0x110;

/// A caster here, whose skills have the limits that the game sets.
struct OurCaster<'a> {
    somebody: Somebody,
    game: &'a Game,
    world: &'a World,
}

impl Caster for OurCaster<'_> {
    fn skill(&self, skill: Link<ActorValue>) -> f32 {
        const LIMIT: usize = 0x1_4069_f6a0;
        let info = self.world.theirs(self.world.forms.get(skill).unwrap());
        // SAFETY: the signature of `ActorValueInfo::ClampActorValue`.
        unsafe {
            let limit: unsafe extern "win64" fn(usize, f32) -> f32 = self.game.function(LIMIT);
            limit(info, self.somebody.value(skill.id))
        }
    }

    fn is_player(&self) -> bool {
        self.somebody.is_player
    }

    fn change_cost(&self, _: &MagicItem<'_>, cost: f32) -> f32 {
        cost * self.somebody.perk.0 + self.somebody.perk.1
    }
}

/// Lets the game ask the perk of [`SOMEBODY`] about costs, and no perk about anything else.
fn replace_perks(game: &mut Game) {
    const HANDLE: usize = 0x1_4056_0d00;
    /// The place in the game that asks about costs.
    const COST: u32 = 0x26;
    unsafe extern "win64" fn handle(asking: u32, _owner: usize, _item: usize, cost: *mut f32) {
        if asking == COST {
            let (factor, bonus) = somebody().perk;
            // SAFETY: for costs, the game passes the magic and then the number that may change.
            unsafe { *cost = *cost * factor + bonus };
        }
    }
    // SAFETY: the function takes the arguments that matter here. No test of this program needs the original.
    unsafe { game.replace(HANDLE, handle as *const c_void) };
}

#[test]
#[ignore = "needs the game's executable"]
fn archetypes_need_the_same() {
    /// The game's list: name, flags, two kinds of flags for the editor, a number without a use, actor value, type.
    const LIST: usize = 0x1_436c_f0b0;
    const MAKE_VALUES: usize = 0x1_4006_c430;
    const TYPE_OF_TAG: usize = 0x1_4015_37f0;
    const TRAITS: [(u32, Traits); 5] = [
        (2, Traits::CHANGES_VALUE),
        (0x10, Traits::STACKS),
        (0x80, Traits::TEACHES_ITS_OWN_WAY),
        (0x100, Traits::TEACHES_WITHOUT_TARGET),
        (0x200, Traits::WORKS_ON_CASTER),
    ];
    const ARCHETYPES: [Archetype; 50] = {
        use Archetype::*;
        [
            ValueModifier,
            Script,
            Dispel,
            CureDisease,
            Absorb,
            DualValueModifier,
            Calm,
            Demoralize,
            Frenzy,
            Disarm,
            CommandSummoned,
            Invisibility,
            Light,
            Darkness,
            NightEye,
            Lock,
            Open,
            BoundWeapon,
            SummonCreature,
            DetectLife,
            Telekinesis,
            Paralyze,
            Reanimate,
            SoulTrap,
            TurnUndead,
            Guide,
            Unused1,
            CureParalysis,
            CureAddiction,
            CurePoison,
            Concussion,
            Stimpak,
            AccumulatingMagnitude,
            Stagger,
            PeakValueModifier,
            Cloak,
            Unused2,
            SlowTime,
            Rally,
            EnhanceWeapon,
            SpawnHazard,
            Etherealize,
            Banish,
            SpawnScriptedReference,
            Disguise,
            Damage,
            Immunity,
            PermanentReanimate,
            Jetpack,
            Chameleon,
        ]
    };
    let game = game();
    // SAFETY: the signature is that of the original, which puts the game's own actor values into the list.
    unsafe { game.function::<unsafe extern "win64" fn()>(MAKE_VALUES)() };
    for (number, archetype) in ARCHETYPES.into_iter().enumerate() {
        assert_eq!(archetype as usize, number);
        let theirs = GameForm { address: LIST + 40 * number };
        // SAFETY: the places and types are those of the original, and so is the signature.
        unsafe {
            let [flags, _, _, _] = theirs.get::<[u32; 4]>(8);
            let nature = Nature::of(archetype);
            for (bit, its_trait) in TRAITS {
                assert_eq!(nature.traits.contains(its_trait), flags & bit != 0, "{archetype:?} {its_trait:?}");
            }
            assert_eq!(nature.fixed_value, id_of(theirs.get(0x18)), "{archetype:?}");
            let kind = game.function::<unsafe extern "win64" fn(Tag) -> u32>(TYPE_OF_TAG);
            let associated = nature.associated.map_or(0, |associated| kind(associated.tag()));
            assert_eq!(associated, theirs.get::<u32>(0x20), "{archetype:?}");
            assert_eq!(nature.associated.is_some(), flags & 4 != 0, "{archetype:?}");
        }
    }
}

/// Which conditions are true now: those whose function has this bit in its number.
static TRUE_BIT: Mutex<u32> = Mutex::new(0);

fn is_true_now(function: u16) -> bool {
    function >> *TRUE_BIT.lock().unwrap_or_else(PoisonError::into_inner) & 1 == 1
}

/// Lets the game decide by [`TRUE_BIT`] whether a condition is true.
fn replace_conditions(game: &mut Game) {
    const IS_TRUE: usize = 0x1_4072_c530;
    const FUNCTION: usize = 0x18;
    extern "win64" fn is_true(condition: usize) -> bool {
        // SAFETY: the original passes a condition, which has the number of its function here.
        is_true_now(unsafe { GameForm { address: condition }.get(FUNCTION) })
    }
    // SAFETY: the function takes the argument that matters here. No test of this program needs the original.
    unsafe { game.replace(IS_TRUE, is_true as *const c_void) };
}

/// Compares whether an effect works. The game asks for the conditions of the magic and for those of the effect.
fn same_conditions(game: &Game, EffectPair { ours, theirs }: &EffectPair<'_, '_>) {
    const OF_APPLIED: usize = 0x20;
    for bit in 0..4 {
        *TRUE_BIT.lock().unwrap_or_else(PoisonError::into_inner) = bit;
        // SAFETY: the signatures are those of the original. The two references are what the conditions are about, and
        // the stand-in does not look at them.
        let original = unsafe {
            let hold: unsafe extern "win64" fn(usize, usize, usize) -> bool = game.function(0x1_4072_af80);
            let hold_for_base: unsafe extern "win64" fn(usize, usize, usize) -> bool = game.function(0x1_4007_0090);
            let base = GameForm { address: *theirs }.get(place::BASE);
            hold(theirs + OF_APPLIED, 0, 0) && hold_for_base(base, 0, 0)
        };
        assert_eq!(ours.works(|condition| is_true_now(condition.function)), original, "{}", ours.base.id);
    }
}

/// Compares what follows from a single effect.
fn same_effect(game: &Game, world: &World, EffectPair { ours, theirs }: EffectPair<'_, '_>) {
    let about = ours.base.id;
    // SAFETY: the signatures and places are those of the original.
    unsafe {
        let whole = |address| game.function::<unsafe extern "win64" fn(usize) -> i32>(address)(theirs);
        let magnitude = game.function::<unsafe extern "win64" fn(usize) -> f32>(0x1_4006_d1d0)(theirs);
        assert_same(ours.magnitude(), magnitude, about);
        assert_eq!([ours.area(), ours.duration()], [0x1_4006_d230, 0x1_4006_d290].map(whole), "{about}");

        let base = GameForm { address: theirs }.get::<usize>(place::BASE);
        let form = |address| id_of(game.function::<unsafe extern "win64" fn(usize) -> usize>(address)(base));
        assert_eq!(ours.resistance.map(|value| value.id), form(0x1_4006_fad0), "{about}");
        let values = [0xd8, 0x80, 0xf8].map(|place| id_of(GameForm { address: base }.get(place)));
        let our_values = [ours.value, ours.skill, ours.second_value];
        assert_eq!(our_values.map(|value| value.map(|value| value.id)), values, "{about}");
        for keyword in some_keywords(world, ours) {
            let has: unsafe extern "win64" fn(usize, usize, usize) -> bool = game.function(0x1_4006_fd50);
            let theirs = has(base + place::LABELS_OF_EFFECT, world.theirs(keyword), 0);
            assert_eq!(ours.has_keyword(Link::new(keyword.id)), theirs, "{about} {}", keyword.id);
        }
        if let Some(value) = ours.value {
            let subtracts: unsafe extern "win64" fn(usize, usize) -> bool = game.function(0x1_4006_f8c0);
            assert_eq!(ours.subtracts(&value.data), subtracts(base, world.theirs(value)), "{about}");
        }
    }
}

/// Labels that an effect has, and a few others.
fn some_keywords<'a>(world: &'a World, effect: &Effect<'_>) -> Vec<&'a Form<Keyword>> {
    let data = &effect.base.data;
    let works_with = data.associated.map(|form| Link::<Keyword>::new(form.id));
    let its_own = data.keywords.0.iter().copied().chain(works_with).filter_map(|link| world.forms.get(link));
    its_own.chain(world.forms.keywords.iter().take(3)).collect()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn effects_are_the_same() {
    for world in worlds() {
        let pairs = pairs(world);
        let mut game = world.game();
        replace_conditions(&mut game);
        let mut count = 0;
        for effect in pairs.iter().flat_map(Pair::effects) {
            same_conditions(&game, &effect);
            same_effect(&game, world, effect);
            count += 1;
        }
        println!("{} with {count} effects", pairs.len());
        assert!(count > 1000);
    }
}

/// Compares what follows from the magic without any settings.
fn same_item(game: &Game, world: &World, pair: &Pair<'_>) {
    let Pair { id, ours, theirs, .. } = pair;
    // SAFETY: the signatures and places are those of the original.
    unsafe {
        let choices = [
            (ours.kind().map(|kind| kind as u32), 0x338),
            (ours.casting().map(|casting| casting as u32), 0x348),
            (ours.delivery().map(|delivery| delivery as u32), 0x358),
        ];
        for (ours, offset) in choices {
            assert_eq!(ours, Some(pair.ask::<u32>(game, offset)), "{id} {offset:x}");
        }
        let answers = [
            (ours.ignores_resistance(), 0x378),
            (ours.ignores_walls(), 0x380),
            (ours.is_food(), 0x388),
            (ours.cannot_be_absorbed(), 0x390),
            (ours.ignores_dual_casting(), 0x398),
            (ours.is_poison(), 0x3a8),
            (ours.is_medicine(), 0x3b0),
            (ours.fixed_cost().is_none(), 0x260),
        ];
        for (ours, offset) in answers {
            // The original leaves other bits of the register as they were.
            assert_eq!(ours, pair.ask::<u8>(game, offset) != 0, "{id} {offset:x}");
        }
        let seconds = [(ours.seconds_held(), 0x368), (ours.range(), 0x370), (ours.charge_seconds(), 0x3c0)];
        for (ours, offset) in seconds {
            assert_same(ours, pair.ask(game, offset), format_args!("{id} {offset:x}"));
        }
        let is = |address| game.function::<unsafe extern "win64" fn(usize) -> u8>(address)(*theirs) != 0;
        assert_eq!(ours.is_permanent(), is(0x1_4007_79a0), "{id}");
        assert_eq!(ours.strength_varies(), is(0x1_4007_9470), "{id}");
        assert_eq!(ours.can_be_trap(), is(0x1_4007_7870), "{id}");
        assert_eq!(ours.has_area(), is(0x1_4007_8b20), "{id}");
        assert_eq!(ours.is_disabled(), is(0x1_4007_8870), "{id}");
        assert_eq!(ours.summons_somebody(), is(0x1_4007_8c70), "{id}");
        for flag in EffectFlags::all().iter() {
            let has_flag: unsafe extern "win64" fn(usize, u32) -> bool = game.function(0x1_4007_89e0);
            assert_eq!(ours.has_any_flag(flag), has_flag(*theirs, flag.bits()), "{id} {flag:?}");
        }
        let all = &world.forms.magic_effects;
        for effect in ours.effects.iter().map(|effect| effect.base).chain(all.iter().take(3)) {
            let has_effect: unsafe extern "win64" fn(usize, usize) -> bool = game.function(0x1_4007_8970);
            let original = has_effect(*theirs, world.theirs(effect));
            assert_eq!(ours.has_effect(Link::new(effect.id)), original, "{id} {}", effect.id);
        }
        let most = |address| game.function::<unsafe extern "win64" fn(usize) -> i32>(address)(*theirs);
        assert_eq!([ours.longest_duration(), ours.largest_area()], [0x1_4007_91e0, 0x1_4007_9270].map(most), "{id}");
    }
    for archetype in ours.effects.iter().filter_map(|effect| effect.base.data.archetype).chain([Archetype::Cloak]) {
        // SAFETY: the signature is that of the original.
        let has = unsafe {
            game.function::<unsafe extern "win64" fn(usize, u32) -> bool>(0x1_4007_8a30)(*theirs, archetype as u32)
        };
        assert_eq!(ours.has_archetype(archetype), has, "{id} {archetype:?}");
    }
    for keyword in ours.effects.iter().flat_map(|effect| some_keywords(world, effect)) {
        // SAFETY: the signature is that of the original.
        let has = unsafe {
            let has: unsafe extern "win64" fn(usize, usize, usize) -> bool = game.function(0x1_4007_9130);
            has(theirs + place::LABELS_OF_ITEM, world.theirs(keyword), 0)
        };
        assert_eq!(ours.has_keyword(Link::new(keyword.id)), has, "{id} {}", keyword.id);
    }
    for value in world.forms.actor_values.iter().filter(|value| value.data.flags & ActorValue::DISABLED == 0).step_by(3)
    {
        // SAFETY: the signature is that of the original.
        let changes = unsafe {
            let changes: unsafe extern "win64" fn(usize, usize) -> bool = game.function(0x1_4007_8bb0);
            changes(*theirs, world.theirs(value))
        };
        let ours = ours.effects.iter().any(|effect| effect.changes(Link::new(value.id)));
        assert_eq!(ours, changes, "{id} {}", value.id);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn magic_is_the_same() {
    for world in worlds() {
        let pairs = pairs(world);
        let game = world.game();
        pairs.iter().for_each(|pair| same_item(&game, world, pair));
    }
}

/// What the game says about learning. It wants to know the effect, or looks for one itself.
#[repr(C)]
#[derive(Default)]
struct TheirSkillUse {
    effect: usize,
    skill: usize,
    amount: f32,
    in_its_own_way: bool,
}

/// Compares what magic costs without a caster, and which effects count.
fn same_costs(game: &Game, costs: &Costs, pair: &Pair<'_>) {
    const DELIVERIES: [Option<Delivery>; 6] = [
        None,
        Some(Delivery::Caster),
        Some(Delivery::Touched),
        Some(Delivery::Aimed),
        Some(Delivery::TargetActor),
        Some(Delivery::TargetLocation),
    ];
    let Pair { id, ours, theirs, effects } = pair;
    let place_of = |address: usize| effects.iter().position(|&effect| effect == address);
    // SAFETY: the signatures and places are those of the original.
    unsafe {
        let cost: unsafe extern "win64" fn(usize, usize) -> f32 = game.function(0x1_4007_8da0);
        assert_same(ours.cost(costs, None), cost(*theirs, 0), id);
        for EffectPair { ours, theirs } in pair.effects() {
            let cost: unsafe extern "win64" fn(usize, usize) -> f32 = game.function(0x1_4006_d3b0);
            assert_same(ours.cost(costs, None), cost(theirs, 0), id);
        }
        for (delivery, with_area) in DELIVERIES.into_iter().flat_map(|delivery| [(delivery, false), (delivery, true)]) {
            let costliest: unsafe extern "win64" fn(usize, u32, bool) -> usize = game.function(0x1_4007_9080);
            let number = delivery.map_or(ANY_DELIVERY, |delivery| delivery as u32);
            let rust = pair.place_of_ours(ours.costliest(costs, delivery, with_area));
            assert_eq!(rust, place_of(costliest(*theirs, number, with_area)), "{id} {delivery:?} {with_area}");
        }
        // The game keeps the answer until the effects change.
        ((theirs + place::MAIN_EFFECT) as *mut usize).write(0);
        let main = game.function::<unsafe extern "win64" fn(usize) -> usize>(0x1_4007_8040)(*theirs);
        assert_eq!(ours.main_effect(costs).map(|effect| effect.base.id), id_of(main), "{id}");

        if let Source::Spell(_) = ours.source {
            assert_eq!(ours.skill(costs).map(|skill| skill.id), id_of(pair.ask(game, 0x3d0)), "{id}");
        }
        if matches!(ours.source, Source::Ingredient(_)) {
            return;
        }
        let learn: unsafe extern "win64" fn(usize, &mut TheirSkillUse) -> bool =
            game.function(virtual_function(*theirs, 0x3a0));
        let chosen = ours.effects.iter().zip(effects).next_back();
        for chosen in [None, chosen] {
            let mut use_in_game = TheirSkillUse { effect: chosen.map_or(0, |chosen| *chosen.1), ..Default::default() };
            let has_use = learn(*theirs, &mut use_in_game);
            let rust = ours.skill_use(costs, chosen.map(|chosen| chosen.0));
            assert_eq!(rust.is_some(), has_use, "{id}");
            if let Some(rust) = rust {
                assert_eq!(Some(rust.skill.id), id_of(use_in_game.skill), "{id}");
                assert_same(rust.amount, use_in_game.amount, id);
                assert_eq!(rust.in_its_own_way, use_in_game.in_its_own_way, "{id}");
            }
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn costs_are_the_same() {
    for world in worlds() {
        let pairs = pairs(world);
        let game = world.game();
        for seed in 0..4 {
            let costs = costs(&game, &pairs, seed);
            pairs.iter().for_each(|pair| same_costs(&game, &costs, pair));
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn casters_pay_the_same() {
    for world in worlds() {
        let pairs = pairs(world);
        let mut game = world.game();
        replace_perks(&mut game);
        let mut cheaper = 0;
        for seed in 0..8 {
            let costs = costs(&game, &pairs, seed);
            let perk = [(1.0, 0.0), (0.5, 0.0), (1.0, 30.0), (-1.0, 10.0)][seed as usize / 2];
            let somebody = Somebody { seed, is_player: seed % 2 == 0, perk };
            let caster = OurCaster { somebody, game: &game, world };
            let in_game = somebody.in_game();
            for pair in &pairs {
                // SAFETY: the signatures are those of the original.
                unsafe {
                    let cost: unsafe extern "win64" fn(usize, usize) -> f32 = game.function(0x1_4007_8da0);
                    assert_same(pair.ours.cost(&costs, Some(&caster)), cost(pair.theirs, in_game), pair.id);
                    for EffectPair { ours, theirs } in pair.effects() {
                        let cost: unsafe extern "win64" fn(usize, usize) -> f32 = game.function(0x1_4006_d3b0);
                        let rust = ours.cost(&costs, Some(&caster));
                        assert_same(rust, cost(theirs, in_game), pair.id);
                        cheaper += u32::from(rust != ours.cost(&costs, None));
                    }
                }
            }
        }
        println!("skill changed {cheaper} costs");
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn resistances_let_the_same_through() {
    const CHECK: usize = 0x1_40e1_1940;
    for world in worlds() {
        let pairs = pairs(world);
        let game = world.game();
        let mut weakened = 0;
        for seed in 0..4 {
            let settings: Resistances = game.settings(seed);
            let somebody = Somebody { seed, is_player: false, perk: (1.0, 0.0) };
            let target = somebody.in_game() + TARGET;
            for pair in &pairs {
                for EffectPair { ours, theirs } in pair.effects() {
                    let values = |value: Link<ActorValue>| somebody.value(value.id);
                    let part = pair.ours.part_let_through(ours, &settings, values);
                    // SAFETY: the signature of `Actor::CheckResistance`. The object that it comes from may be missing.
                    let original = unsafe {
                        let check: unsafe extern "win64" fn(usize, usize, usize, usize) -> f32 = game.function(CHECK);
                        check(target, pair.theirs, theirs, 0)
                    };
                    assert_same(part, original, format_args!("{} {}", pair.id, ours.base.id));
                    weakened += u32::from(part != 1.0);
                }
            }
        }
        println!("{weakened} weakened");
        assert_ne!(weakened, 0);
    }
}

/// An effect that works on somebody, as far as its strength depends on it.
struct ActiveEffect {
    object: Vec<u64>,
}

impl ActiveEffect {
    const MAGIC: usize = 0x48;
    const EFFECT: usize = 0x50;
    const DURATION: usize = 0x7c;
    const MAGNITUDE: usize = 0x80;
    const FLAGS: usize = 0x84;
    const WITH_BOTH_HANDS: u32 = 1 << 12;

    fn new(pair: &Pair<'_>, effect: usize, strength: Strength, with_both_hands: bool) -> Self {
        let mut object = Self { object: vec![0; 0x40] };
        object.object[Self::MAGIC / 8] = pair.theirs as u64;
        object.object[Self::EFFECT / 8] = effect as u64;
        let flags = if with_both_hands { Self::WITH_BOTH_HANDS } else { 0 };
        for (place, bits) in [
            (Self::DURATION, strength.duration.to_bits()),
            (Self::MAGNITUDE, strength.magnitude.to_bits()),
            (Self::FLAGS, flags),
        ] {
            // SAFETY: the places lie within the object.
            unsafe { object.address().wrapping_add(place).cast::<u32>().write(bits) };
        }
        object
    }

    fn address(&mut self) -> *mut u8 {
        self.object.as_mut_ptr().cast()
    }

    fn strength(&self) -> Strength {
        let object = GameForm { address: self.object.as_ptr().expose_provenance() };
        // SAFETY: the places lie within the object.
        unsafe { Strength { magnitude: object.get(Self::MAGNITUDE), duration: object.get(Self::DURATION) } }
    }
}

fn same_strength(ours: Strength, theirs: Strength, about: FormId) {
    assert_same(ours.magnitude, theirs.magnitude, about);
    assert_same(ours.duration, theirs.duration, about);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn strength_changes_the_same_way() {
    const ADJUST: usize = 0x1_40c4_e780;
    for world in worlds() {
        let pairs = pairs(world);
        let game = world.game();
        for pair in &pairs {
            for EffectPair { ours, theirs } in pair.effects() {
                let strength = Strength::of(ours);
                for (factor, hands) in [0.0, 0.25, 1.0, 3.0, -1.0].into_iter().flat_map(|it| [(it, false), (it, true)])
                {
                    let mut active = ActiveEffect::new(pair, theirs, strength, hands);
                    // SAFETY: the signature of `ActiveEffect::Adjust`.
                    unsafe {
                        let adjust: unsafe extern "win64" fn(*mut u8, f32, bool) = game.function(ADJUST);
                        adjust(active.address(), factor, false);
                    }
                    same_strength(strength.scaled(&pair.ours, ours, factor, hands), active.strength(), pair.id);
                }
            }
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn difficulty_changes_the_same_effects() {
    const ADJUST: usize = 0x1_40c4_e860;
    const PLAYER: usize = 0x1_459d_6fd0;
    const DIFFICULTY: usize = 0x1_40eb_06b0;
    const DIFFICULTIES: [Difficulty; 7] = [
        Difficulty::VeryEasy,
        Difficulty::Easy,
        Difficulty::Normal,
        Difficulty::Hard,
        Difficulty::VeryHard,
        Difficulty::Survival,
        Difficulty::TrueSurvival,
    ];
    static CHOSEN: Mutex<u32> = Mutex::new(0);
    extern "win64" fn chosen() -> u32 {
        *CHOSEN.lock().unwrap_or_else(PoisonError::into_inner)
    }
    for world in worlds() {
        let pairs = pairs(world);
        let mut game = world.game();
        replace_perks(&mut game);
        // SAFETY: it has no arguments that matter here. No test of this program needs the original.
        unsafe { game.replace(DIFFICULTY, chosen as *const c_void) };
        let player = Somebody { seed: 0, is_player: true, perk: (1.0, 0.0) }.in_game();
        // SAFETY: a pointer to the player.
        unsafe { *game.global::<usize>(PLAYER) = player };
        let mut changed = 0;
        for (seed, difficulty) in (0..).zip(DIFFICULTIES) {
            let factors: DifficultyFactors = game.settings(seed);
            *CHOSEN.lock().unwrap_or_else(PoisonError::into_inner) = difficulty as u32;
            for pair in &pairs {
                for EffectPair { ours, theirs } in pair.effects() {
                    let strength = Strength::of(ours);
                    let mut active = ActiveEffect::new(pair, theirs, strength, false);
                    // SAFETY: the signature of `ActiveEffect::AdjustForPerks`, here without a caster.
                    unsafe {
                        let adjust: unsafe extern "win64" fn(*mut u8, usize, usize) = game.function(ADJUST);
                        adjust(active.address(), 0, player + TARGET);
                    }
                    let rust = strength.for_player(ours, &factors, difficulty);
                    same_strength(rust, active.strength(), pair.id);
                    changed += u32::from(rust != strength);
                }
            }
        }
        // SAFETY: as above. Other tests have no player.
        unsafe { *game.global::<usize>(PLAYER) = 0 };
        println!("{changed} changed");
        assert_ne!(changed, 0);
    }
}

/// Compares the texts of all magic.
fn same_texts(world: &World) {
    const OF_ITEM: usize = 0x1_4007_bd50;
    const OF_EFFECT: usize = 0x1_4006_d480;
    let pairs = pairs(world);
    let game = world.game();
    let mut texts = std::collections::BTreeSet::new();
    for pair in &pairs {
        let mut theirs = GameText::new();
        // SAFETY: the signature of `MagicSystem::GetMagicItemDescription`, which puts two texts around each number.
        unsafe {
            let describe: unsafe extern "win64" fn(&mut GameText, usize, *const u8, *const u8) = game.function(OF_ITEM);
            describe(&mut theirs, pair.theirs, c"".as_ptr().cast(), c"".as_ptr().cast());
        }
        let ours = pair.ours.description(&world.forms);
        assert_eq!(ours, theirs.read(), "{}", pair.id);
        texts.insert(ours);
        for EffectPair { ours, theirs } in pair.effects() {
            for strength in [
                Strength { magnitude: 12.9, duration: 7.5 },
                Strength { magnitude: -2.0, duration: -1.0 },
                Strength { magnitude: 1e19, duration: f32::INFINITY },
            ] {
                let mut text = GameText::new();
                // SAFETY: the signature of `EffectItem::GetDescription`.
                unsafe {
                    let describe: unsafe extern "win64" fn(usize, &mut GameText, *const u8, *const u8, f32, f32) =
                        game.function(OF_EFFECT);
                    let none = c"".as_ptr().cast();
                    describe(theirs, &mut text, none, none, strength.magnitude, strength.duration);
                }
                assert_eq!(ours.description(Some(strength), &world.forms), text.read(), "{}", pair.id);
            }
        }
    }
    println!("{} different texts", texts.len());
    assert!(texts.len() > 100);
}

#[test]
#[ignore = "needs the game's executable"]
fn made_up_texts_are_the_same() {
    same_texts(World::made_up());
}

#[test]
#[ignore = "needs the game's executable, Fallout4.esm and the archive with its texts"]
fn real_texts_are_the_same() {
    same_texts(&World::with_texts());
}

#[test]
#[ignore = "needs the game's executable and files"]
fn enchantments_fit_the_same_objects() {
    const FITS: usize = 0x1_4007_36c0;
    const KIND_OF_WEAPON: usize = 0x2cf;
    const STAFF: u8 = 8;
    for world in worlds() {
        let pairs = pairs(world);
        let game = world.game();
        let object = |tag: &[u8; 4]| game.create_form(Tag(*tag)).unwrap();
        let staff = object(b"WEAP");
        // SAFETY: weapons have their kind there.
        unsafe { ((staff.address + KIND_OF_WEAPON) as *mut u8).write(STAFF) };
        let objects = [
            (Enchantable::Armor, object(b"ARMO")),
            (Enchantable::Staff, staff),
            (Enchantable::Weapon, object(b"WEAP")),
            (Enchantable::Ammo, object(b"AMMO")),
            (Enchantable::Person, object(b"NPC_")),
            (Enchantable::Explosion, object(b"EXPL")),
        ];
        let mut fitting = [0; 6];
        for pair in pairs.iter().filter(|pair| matches!(pair.ours.source, Source::Enchantment(_))) {
            for ((enchantable, object), count) in objects.iter().zip(&mut fitting) {
                // SAFETY: the signature of `EnchantmentItem::IsValidEnchantForObject`.
                let original = unsafe {
                    game.function::<unsafe extern "win64" fn(usize, usize) -> bool>(FITS)(pair.theirs, object.address)
                };
                assert_eq!(pair.ours.fits(*enchantable), original, "{} {enchantable:?}", pair.id);
                *count += u32::from(original);
            }
        }
        println!("{fitting:?} fit");
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_effects_are_equal() {
    const COMPARE: usize = 0x1_4006_cfe0;
    let world = World::real();
    let pairs = pairs(world);
    let game = world.game();
    let mut by_base: std::collections::BTreeMap<FormId, Vec<EffectPair<'_, '_>>> = Default::default();
    pairs.iter().flat_map(Pair::effects).for_each(|pair| by_base.entry(pair.ours.base.id).or_default().push(pair));
    let mut counts = [0; 2];
    for effects in by_base.values() {
        for (first, second) in
            effects.iter().take(30).flat_map(|first| effects.iter().take(30).map(move |it| (first, it)))
        {
            // SAFETY: the signature of `EffectItem::Compare`, which says whether they differ.
            let differ = unsafe {
                game.function::<unsafe extern "win64" fn(usize, usize) -> bool>(COMPARE)(first.theirs, second.theirs)
            };
            assert_eq!(
                first.ours.is_same_as(second.ours),
                !differ,
                "{:?} {:?}",
                first.ours.applied,
                second.ours.applied
            );
            counts[usize::from(differ)] += 1;
        }
    }
    println!("{counts:?} equal and different");
    assert!(counts.iter().all(|&count| count > 0));
}

#[test]
#[ignore = "needs the game's executable and files"]
fn perks_cast_the_same_spells() {
    const VISIT: usize = 0x1_4057_2ee0;
    const ENTRIES: usize = 0x68;
    /// What perks do when one gets and loses them: for quests, for abilities and for everything else.
    const ENTRY_POINTS: [usize; 6] =
        [0x1_4056_f7b0, 0x1_4056_f830, 0x1_4056_fa50, 0x1_4057_0280, 0x1_4057_0300, 0x1_4056_f9f0];

    /// Somebody who goes from one rank of a perk to another.
    #[repr(C)]
    struct Visitor {
        somebody: usize,
        old_rank: u8,
        new_rank: u8,
    }

    static SPELLS: Mutex<Vec<FormId>> = Mutex::new(Vec::new());
    extern "win64" fn nothing() {}
    extern "win64" fn get_ability(entry: usize, _somebody: usize) {
        const SPELL: usize = 0x10;
        // SAFETY: the game passes the entry, which has its spell there.
        let spell = id_of(unsafe { GameForm { address: entry }.get(SPELL) });
        SPELLS.lock().unwrap_or_else(PoisonError::into_inner).extend(spell);
    }

    let world = World::real();
    let mut game = world.game();
    let [others @ .., abilities_of_perk] = ENTRY_POINTS;
    // SAFETY: the stand-ins take what matters here. No test of this program needs the originals.
    unsafe {
        others.into_iter().for_each(|address| game.replace(address, nothing as *const c_void));
        game.replace(abilities_of_perk, get_ability as *const c_void);
    }
    let mut count = 0;
    for perk in &world.forms.perks {
        // SAFETY: perks have a list of pointers to their entries there.
        let entries = unsafe { GameForm { address: world.theirs(perk) }.array::<usize>(ENTRIES) };
        for rank in 0..=perk.data.ranks.saturating_add(1) {
            let mut visitor = Visitor { somebody: 0, old_rank: 0, new_rank: rank };
            for &entry in &entries {
                // SAFETY: the signature of the original.
                unsafe {
                    game.function::<unsafe extern "win64" fn(&mut Visitor, usize) -> u32>(VISIT)(&mut visitor, entry)
                };
            }
            let theirs = std::mem::take(&mut *SPELLS.lock().unwrap_or_else(PoisonError::into_inner));
            let ours = abilities(&perk.data, rank).map(|spell| spell.id).collect::<Vec<_>>();
            assert_eq!(ours, theirs, "{} {rank}", perk.id);
            count += ours.len();
        }
    }
    println!("{count} abilities");
    assert_ne!(count, 0);
}

/// Made-up magic has all kinds, or the tests above would say too little.
#[test]
#[ignore = "needs the game's executable"]
fn made_up_magic_has_all_kinds() {
    let pairs = pairs(World::made_up());
    for kind in [SpellKind::Spell, SpellKind::Power, SpellKind::Addiction, SpellKind::StaffEnchantment] {
        assert!(pairs.iter().any(|pair| pair.ours.kind() == Some(kind)), "{kind:?}");
    }
    assert!(pairs.iter().any(|pair| pair.ours.can_be_trap() && !pair.ours.effects.is_empty()));
}
