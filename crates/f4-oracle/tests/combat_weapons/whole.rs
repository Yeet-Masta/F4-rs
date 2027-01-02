//! Whole fights of somebody with many things: what they have changes, they hide and fall, and both sides choose.

use std::ffi::c_void;

use f4_ai::combat::{
    controller::KeptKey,
    weapons::{Category, Object, Rules, Weapons, slots::Slots},
};
use f4_core::random::Random;
use f4_forms::{
    Any, FormId, Link,
    combat::{CombatChoices, EquipSlot},
    equipment::{Weapon, WeaponKind},
};
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
};
use f4_world::time::Clock;
use proptest::prelude::*;

use super::{
    buffers::NEWEST,
    forms::{At, EFFECTS, Loaded, loaded},
    original::{Theirs, stand_ins},
    saved::{self, Seen},
    scene::{self, IS_FIXED, MOST_SLOTS, Moment, Pile, Scene, Tweak, scene},
    stage::{Shared, replaced, set_time},
    wielder::Ours,
};

/// Runs as many cases, or as many as `PROPTEST_CASES` says.
pub fn cases(count: u32) -> ProptestConfig {
    let cases = std::env::var("PROPTEST_CASES").ok().and_then(|cases| cases.parse().ok()).unwrap_or(count);
    ProptestConfig { failure_persistence: None, cases, ..ProptestConfig::default() }
}

/// Settings that both sides have.
pub fn rules(game: &Game, seed: u32) -> Rules {
    /// Where the game has how fast things fall, which it works out when it starts.
    const GRAVITY: usize = 0x1_45ad_87c0;
    // SAFETY: a number in the image.
    unsafe { *game.global::<f32>(GRAVITY) = 686.378_66 };
    /// Whether the game has worked out already how much slower arrows from faster bows are. It does so once.
    const KNOWS_LOSS: usize = 0x1_459d_c2d4;
    // SAFETY: as above.
    unsafe { *game.global::<u32>(KNOWS_LOSS) = 0 };
    let mut shared = Shared::default();
    let vary = |place: u32| if seed == 0 { 0 } else { seed.wrapping_add(place) | 1 };
    let mut rules = Rules {
        choosing: shared.vary(game, vary(0)),
        rating: shared.vary(game, vary(2)),
        rates: shared.vary(game, vary(4)),
        ranges: shared.vary(game, vary(6)),
        optimal: shared.vary(game, vary(8)),
        equip_ranges: shared.vary(game, vary(10)),
        equip_times: shared.vary(game, vary(12)),
        durations: shared.vary(game, vary(14)),
        // Made-up ones can make the speed of arrows no number. They have a test of their own.
        bow: shared.vary(game, 0),
        arms: shared.vary(game, vary(18)),
    };
    shared.adjust(&mut rules.choosing);
    shared.adjust(&mut rules.rating);
    shared.adjust(&mut rules.rates);
    shared.adjust(&mut rules.ranges);
    rules
}

pub fn pick<T: Copy>(random: &mut Random, all: &[T]) -> T {
    all[random.below(all.len() as u32) as usize]
}

/// Memory of the game's low addresses, where parts are. With these, both sides decide the same between equals.
pub struct Parts {
    next: usize,
    end: usize,
}

impl Parts {
    fn new() -> Self {
        const SIZE: usize = 0x4_0000;
        static START: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        let start = *START.get_or_init(|| {
            let access = libc::PROT_READ | libc::PROT_WRITE;
            let kind = libc::MAP_PRIVATE | libc::MAP_ANONYMOUS | libc::MAP_32BIT;
            // SAFETY: new memory that nobody else has.
            let block = unsafe { libc::mmap(std::ptr::null_mut(), SIZE, access, kind, -1, 0) };
            assert_ne!(block, libc::MAP_FAILED);
            block.expose_provenance()
        });
        Self { next: start, end: start + SIZE }
    }

    /// A copy of a piece of a form, which is never freed.
    fn copy(&mut self, from: usize, size: usize) -> usize {
        let place = self.next;
        self.next += size.next_multiple_of(16);
        assert!(self.next <= self.end);
        // SAFETY: both pieces are there, and this one belongs to nobody else.
        unsafe {
            (place as *mut u8).copy_from_nonoverlapping(from as *const u8, size);
            ((place + 8) as *mut u32).write(0x1_0000);
        }
        place
    }

    /// Parts for a weapon or a shield, and what they change.
    pub fn make(&mut self, form: FormId, loaded: &Loaded, random: &mut Random) -> Option<(u64, Tweak)> {
        fn set<T>(address: usize, offset: usize, value: T) {
            // SAFETY: the offset is that of a number in the copy.
            unsafe { ((address + offset) as *mut T).write_unaligned(value) };
        }
        let address = loaded.address(form);
        if let Some(weapon) = loaded.forms.weapons.get(form) {
            const DATA: usize = 0x198;
            let made =
                f4_forms::instance::MadeWeapon::new(weapon, &f4_forms::instance::Assembly::default(), &loaded.forms);
            let (mut stats, mut shooting) = (made.stats, made.shooting);
            let copy = self.copy(address + DATA, 0x138);
            // As the game does when it makes parts, which begin with the labels of the weapon.
            const KEYWORDS: usize = 0x150;
            set(copy, 0x80, address + KEYWORDS);
            let mut change = |number: &mut f32, offset: usize, range: [f32; 2]| {
                if random.below(2) == 0 {
                    *number = random.between(range[0], range[1]);
                    set(copy, offset, *number);
                }
            };
            change(&mut stats.attack_seconds, 0xc0, [0.0, 2.0]);
            change(&mut stats.reload_speed, 0xc4, [0.5, 2.0]);
            change(&mut stats.speed, 0xc8, [0.3, 2.0]);
            change(&mut stats.reach, 0xcc, [0.5, 2.0]);
            change(&mut stats.range[0], 0xd0, [0.0, 2_000.0]);
            change(&mut stats.range[1], 0xd4, [500.0, 6_000.0]);
            change(&mut stats.attack_delay, 0xd8, [0.0, 2.0]);
            change(&mut stats.out_of_range_factor, 0xe0, [0.0, 1.2]);
            if random.below(2) == 0 {
                const LOADS_EACH_SHOT: u32 = 1 << 3;
                let bits = [LOADS_EACH_SHOT, Weapon::IS_AUTOMATIC, Weapon::HAS_BOLT, Weapon::HAS_SCOPE, 1 << 23];
                stats.flags ^= pick(random, &bits);
                set(copy, 0x110, stats.flags);
            }
            if random.below(2) == 0 {
                stats.capacity = random.below(4) as u16 * 7 / 3;
                set(copy, 0x130, stats.capacity);
            }
            if let Some(shooting) = shooting.as_mut().filter(|_| random.below(2) == 0) {
                const SHOOTING: usize = 0x98;
                let other = self.copy(GameForm { address: copy }.at(SHOOTING), 0x30);
                // The first numbers are no count here.
                set(other, 0, GameForm { address: GameForm { address: copy }.at(SHOOTING) }.at::<[usize; 2]>(0));
                let projectile = loaded.forms.projectiles.iter().nth(random.below(400) as usize);
                if let Some(projectile) = projectile.filter(|_| random.below(2) == 0) {
                    shooting.projectile = Some(Link::new(projectile.id));
                    set(other, 0, loaded.address(projectile.id));
                }
                shooting.shot_seconds = random.between(0.0, 1.0);
                shooting.reload_seconds = random.between(0.0, 4.0);
                shooting.bolt_seconds = random.between(0.0, 1.0);
                set(other, 8, shooting.shot_seconds);
                set(other, 0x18, [shooting.reload_seconds, shooting.bolt_seconds]);
                set(copy, SHOOTING, other);
            }
            return Some((copy as u64, Tweak { stats, shooting, rating: 0 }));
        }
        loaded.forms.armor.get(form)?;
        let copy = self.copy(address + 0x250, 0x58);
        let rating = random.below(5) as u16 * 10;
        set(copy, 0x54, rating);
        Some((copy as u64, Tweak { stats: Default::default(), shooting: None, rating }))
    }
}

/// Everything that somebody here can have.
struct Pool {
    weapons: Vec<FormId>,
    rare: Vec<FormId>,
    armor: Vec<FormId>,
    lights: Vec<FormId>,
    staffs: Vec<FormId>,
    potions: Vec<FormId>,
    spells: Vec<FormId>,
}

impl Pool {
    fn new(loaded: &Loaded) -> Self {
        let forms = &loaded.forms;
        let has_slot = |slot: Option<Link<EquipSlot>>| slot.is_some_and(|slot| forms.get(slot).is_some());
        let of = |kinds: &[WeaponKind]| -> Vec<_> {
            let weapons = forms.weapons.iter().filter(|it| has_slot(it.data.equipment.slot));
            weapons.filter(|it| it.data.stats.kind.is_some_and(|kind| kinds.contains(&kind))).map(|it| it.id).collect()
        };
        Self {
            weapons: forms.weapons.iter().filter(|it| has_slot(it.data.equipment.slot)).map(|it| it.id).collect(),
            rare: of(&[WeaponKind::Staff, WeaponKind::Bow, WeaponKind::Grenade, WeaponKind::HandToHand]),
            staffs: of(&[WeaponKind::Staff]),
            armor: forms.armor.iter().filter(|it| has_slot(it.data.equipment.slot)).map(|it| it.id).collect(),
            lights: forms.lights.iter().map(|it| it.id).collect(),
            potions: forms.ingestibles.iter().map(|it| it.id).collect(),
            spells: forms.spells.iter().map(|it| it.id).collect(),
        }
    }
}

/// Things for somebody. Those of one kind follow each other.
fn piles(
    count: u32,
    pool: &Pool,
    loaded: &Loaded,
    parts: &mut Parts,
    tweaks: &mut std::collections::HashMap<u64, Tweak>,
    random: &mut Random,
) -> Vec<Pile> {
    let mut piles: Vec<Pile> = Vec::new();
    for _ in 0..count {
        let form = match random.below(12) {
            0..5 => pick(random, &pool.weapons),
            5..8 => pick(random, &pool.rare),
            8 => pick(random, &pool.armor),
            9 => pick(random, &pool.lights),
            10 => pick(random, &pool.staffs),
            _ => pick(random, &pool.potions),
        };
        let ammo = loaded.forms.weapons.get(form).and_then(|weapon| weapon.data.stats.ammo);
        let ammo = ammo.filter(|ammo| loaded.forms.get(*ammo).is_some() && random.below(4) != 0);
        let mut all = vec![form];
        // Bullets can come before the gun.
        all.insert(random.below(2) as usize, ammo.map_or(form, |ammo| ammo.id));
        all.dedup();
        for form in all {
            if piles.iter().any(|pile| pile.object.form.id == form) {
                continue;
            }
            // Parts of a staff do not count, so two of a kind would be the same, and which comes first follows from nothing.
            let is_staff =
                loaded.forms.weapons.get(form).is_some_and(|it| it.data.stats.kind == Some(WeaponKind::Staff));
            for place in 0..if is_staff { 1 } else { 1 + random.below(3) } {
                let made = (place > 0 || random.below(2) == 0).then(|| parts.make(form, loaded, random)).flatten();
                if place > 0 && made.is_none() && random.below(2) == 0 {
                    continue;
                }
                let number = made.map(|(number, tweak)| {
                    tweaks.insert(number, tweak);
                    number
                });
                piles.push(Pile {
                    object: Object { form: Link::new(form), parts: number },
                    count: 1 + random.below(3) / 2,
                    flags: if random.below(20) == 0 { IS_FIXED } else { random.below(8) as u16 },
                    charge: if random.below(3) == 0 { 0.0 } else { random.between(0.0, 60.0) },
                });
            }
        }
    }
    piles
}

/// What a scene was made with, and what makes it change.
pub struct Case {
    pub random: Random,
    pool: Pool,
    pub parts: Parts,
}

impl Case {
    /// Puts up a new scene.
    pub fn new(seed: u32, loaded: &'static Loaded) -> Self {
        let mut random = Random::new(seed);
        let random = &mut random;
        let pool = Pool::new(loaded);
        let mut parts = Parts::new();
        let forms = &loaded.forms;
        let all: Vec<Link<EquipSlot>> = forms.equip_slots.iter().map(|slot| Link::new(slot.id)).collect();
        let base: Vec<_> =
            all.iter().copied().filter(|slot| forms.get(*slot).unwrap().data.parents.is_empty()).collect();
        // Most races have nearly all places.
        let mut slots: Vec<_> = base.iter().copied().filter(|_| random.below(6) != 0).collect();
        let turn = random.below(slots.len().max(1) as u32) as usize;
        slots.rotate_left(turn);
        slots.truncate(MOST_SLOTS);
        let is_optional = |slot: &Link<EquipSlot>| {
            const FLAGS: usize = 0x38;
            GameForm { address: loaded.address(slot.id) }.at::<u32>(FLAGS) & 2 != 0
        };
        let optional = all.iter().copied().filter(is_optional).collect();
        let mut tweaks = Default::default();
        let count = random.below(14);
        let mut piles = piles(count, &pool, loaded, &mut parts, &mut tweaks, random);
        let spells = (0..random.below(12)).map(|_| Link::new(pick(random, &pool.spells)));
        let mut spells: Vec<Link<Any>> = spells.collect();
        spells.sort_by_key(|spell| spell.id);
        spells.dedup();
        let weapons: Vec<_> = forms.weapons.iter().collect();
        let fists: Vec<_> = weapons.iter().filter(|it| it.data.stats.kind == Some(WeaponKind::HandToHand)).collect();
        // What they fight with without weapons is not among their things. Otherwise, it would be there twice, and which
        // of two that are the same comes first follows from nothing.
        let unarmed = Link::new(pick(random, &fists).id);
        piles.retain(|pile| pile.object.form != unarmed);
        // A label that some fists have, and some have not.
        let label = *fists.iter().flat_map(|it| &*it.data.equipment.keywords.0).nth(random.below(3) as usize).unwrap();
        let some_slot = |random: &mut Random| (random.below(6) != 0).then(|| pick(random, &all));
        let mut part = || if random.below(4) == 0 { 1.0 } else { random.between(0.0, 3.0) };
        let style = CombatChoices {
            melee: part(),
            magic: part(),
            ranged: part(),
            unarmed: part(),
            staff: part(),
            ..CombatChoices::default()
        };
        scene::set(Scene {
            loaded,
            seed,
            // The original needs this one.
            main_slot: Some(pick(random, &all)),
            block_slot: some_slot(random),
            potion_slot: some_slot(random),
            light_slot: some_slot(random),
            can_hold_weapons: random.below(4) != 0,
            unarmed,
            label,
            scale: random.between(0.5, 2.0),
            style,
            piles,
            spells,
            tweaks,
            moment: Moment::new(0, random, slots.len()),
            slots,
            optional,
            log: Vec::new(),
            lost: None,
            effects: EFFECTS as u32,
        });
        Self { random: random.clone(), pool, parts }
    }

    /// Changes what somebody has.
    fn change_piles(&mut self, loaded: &Loaded) {
        let mut tweaks = Default::default();
        let count = self.random.below(4);
        let new = piles(count, &self.pool, loaded, &mut self.parts, &mut tweaks, &mut self.random);
        scene(|scene| {
            scene.piles.retain(|_| self.random.below(4) != 0);
            for pile in new {
                let is_new = scene.piles.iter().all(|other| other.object.form != pile.object.form);
                if is_new && pile.object.form != scene.unarmed {
                    scene.piles.push(pile);
                }
            }
            // Those of one kind still have to follow each other.
            let mut forms: Vec<FormId> = Vec::new();
            for pile in &scene.piles {
                if !forms.contains(&pile.object.form.id) {
                    forms.push(pile.object.form.id);
                }
            }
            let place = |pile: &Pile| forms.iter().position(|form| *form == pile.object.form.id);
            scene.piles.sort_by_key(place);
            scene.tweaks.extend(tweaks);
            if self.random.below(3) == 0 {
                scene.spells.pop();
            }
        });
    }

    /// The next moment: what is in the hands of somebody is mostly what both sides put there.
    fn change_moment(&mut self, number: u32, weapons: &Weapons) {
        let held: Vec<_> = weapons
            .equipped()
            .iter()
            .filter(|_| self.random.below(4) != 0)
            .filter_map(|equipped| {
                let item = weapons.item(equipped.item)?;
                let unarmed = scene(|scene| Object::plain(scene.unarmed));
                Some((item.place.slot?, item.object.filter(|object| *object != unarmed)?))
            })
            .collect();
        scene(|scene| {
            scene.moment = Moment { held, ..Moment::new(number, &mut self.random, scene.slots.len()) };
        });
    }
}

type Ask = unsafe extern "win64" fn(usize, u32, usize) -> bool;

/// Both sides, and what both have.
struct Both<'a> {
    game: &'a Game,
    rules: Rules,
    theirs: Theirs,
    weapons: Weapons,
    ours: Ours,
}

impl Both<'_> {
    /// Compares everything that a save has.
    fn compare(&mut self, clock: Clock) -> Result<(), TestCaseError> {
        let theirs = Seen::new(&self.theirs.save(self.game), NEWEST);
        let ours = Seen::new(&saved::save(&mut self.weapons, &mut self.ours.keys, clock), NEWEST);
        for (ours, theirs) in ours.items.iter().zip(&theirs.items) {
            prop_assert_eq!(ours, theirs);
        }
        prop_assert_eq!(ours, theirs);
        Ok(())
    }

    /// Both read a save of an old version, which has no places of what is fixed.
    fn load_old(&mut self, save: &[u8], clock: Clock) -> Result<(), TestCaseError> {
        const OLD: u8 = 0x32;
        const FIXED_SLOTS: usize = 54;
        let mut save = save.to_vec();
        save.drain(FIXED_SLOTS..FIXED_SLOTS + 2);
        self.theirs.load(self.game, &save, OLD);
        self.weapons = saved::load(&save, OLD, &mut self.ours.keys, &self.rules, clock);
        self.compare(clock)
    }

    /// Both read a save with something in it that does not exist any more, or has fewer effects.
    fn load_without_something(&mut self, save: &[u8], random: &mut Random, clock: Clock) -> Result<(), TestCaseError> {
        let seen = Seen::new(save, NEWEST);
        let objects = seen.items.iter().flat_map(|item| [Some(item.object.0), item.ammo, Some(item.slot.0)]).flatten();
        let all: Vec<_> = objects.chain(seen.ammo.iter().copied()).filter(|id| *id != FormId(0)).collect();
        if all.is_empty() {
            return Ok(());
        }
        let lost = pick(random, &all);
        let effects = random.below(2) * EFFECTS as u32;
        scene(|scene| (scene.lost, scene.effects) = (Some(lost), effects));
        self.theirs.load(self.game, save, NEWEST);
        self.weapons = saved::load(save, NEWEST, &mut self.ours.keys, &self.rules, clock);
        scene(|scene| (scene.lost, scene.effects) = (None, EFFECTS as u32));
        let is_whole = |key| self.weapons.item(key).is_some_and(|item| item.is_whole());
        if !self.weapons.equipped().iter().all(|equipped| is_whole(equipped.item)) {
            // The original cannot save magic in their hands that does not exist any more.
            return Ok(());
        }
        let theirs = Seen::new(&self.theirs.save(self.game), NEWEST);
        let ours = Seen::new(&saved::save(&mut self.weapons, &mut self.ours.keys, clock), NEWEST);
        prop_assert_eq!(ours, theirs.without_nothing());
        Ok(())
    }

    /// The same item on both sides.
    fn item(&self, category: Category, place: usize) -> Option<(KeptKey, usize)> {
        let key = *self.weapons.of_category(category).get(place)?;
        Some((key, self.theirs.list(8 + category as usize * 0x18, 8)[place]))
    }

    fn change_hands(&mut self, random: &mut Random, clock: Clock) -> Result<(), TestCaseError> {
        const CAN_EQUIP: usize = 0x1_4103_e860;
        const EQUIP: usize = 0x1_4103_ea30;

        let place = random.below(MOST_SLOTS as u32);
        let chosen = self.weapons.current().items.clone();
        // Mostly that is what was chosen.
        let item = if random.below(5) != 0 && !chosen.is_empty() {
            let index = random.below(chosen.len() as u32) as usize;
            Some((chosen[index], self.theirs.list(0x160, 8)[index]))
        } else {
            let category = Category::ALL[random.below(7) as usize];
            self.item(category, random.below(3) as usize)
        };
        let (ours, theirs) = item.unzip();
        let inventory = self.theirs.inventory.address();
        // SAFETY: the signature of `CombatInventory::CanEquip`. `Equip` is the same but for the result.
        unsafe {
            let can_equip = self.game.function::<Ask>(CAN_EQUIP)(inventory, place, theirs.unwrap_or(0));
            let answer = self.weapons.can_equip(ours, place as usize, &self.ours, &self.rules, clock);
            prop_assert_eq!(answer, can_equip, "can equip {:?}", ours);
            if can_equip || random.below(3) == 0 {
                self.game.function::<Ask>(EQUIP)(inventory, place, theirs.unwrap_or(0));
                self.weapons.equip(ours, place as usize, &mut self.ours, clock);
            }
        }
        Ok(())
    }

    /// Asks both for everything that one can ask.
    fn ask(&self, random: &mut Random, clock: Clock) -> Result<(), TestCaseError> {
        let (game, inventory, rules) = (self.game, self.theirs.inventory.address(), &self.rules);
        prop_assert_eq!(self.weapons.can_change(rules, clock), self.theirs.call(game, 0x1_4103_fb50));
        // SAFETY: the signatures of the functions that the names say.
        unsafe {
            for category in Category::ALL {
                let score = game.function::<unsafe extern "win64" fn(usize, u32) -> f32>(0x1_4103_f730);
                let ours = self.weapons.best_score(category, &self.ours);
                prop_assert_eq!(ours, score(inventory, category as u32), "{:?}", category);
            }
            let damage = game.function::<unsafe extern "win64" fn(usize, usize) -> f32>(0x1_4103_efd0);
            prop_assert_eq!(self.weapons.damage_per_second(None, &self.ours), damage(inventory, 0));
            let reach = game.function::<unsafe extern "win64" fn(usize) -> f32>(0x1_408c_3f30)(inventory);
            prop_assert_eq!(self.weapons.ranges().reach(), reach);
            let count = game.function::<unsafe extern "win64" fn(usize) -> u32>(0x1_410d_f330)(inventory);
            prop_assert_eq!(Weapons::place_count(Some(&self.ours)), count as usize);
            for place in 0..count {
                let slot = game.function::<unsafe extern "win64" fn(usize, u32) -> usize>(0x1_4103_e730);
                let slot = scene(|scene| scene.loaded.id(slot(inventory, place)));
                prop_assert_eq!(Weapons::slot_at(place as usize, &self.ours).map(|slot| slot.id), Some(slot));
            }

            // Each item, and whether it is busy or in their hands.
            let busy = 11 * 8;
            for category in Category::ALL {
                for place in 0..self.weapons.of_category(category).len() {
                    let (key, item) = self.item(category, place).unwrap();
                    let ours = self.weapons.item(key).unwrap();
                    let functions = GameForm { address: GameForm { address: item }.at(0) };
                    let ask = |place: usize| {
                        let function =
                            game.function::<unsafe extern "win64" fn(usize, usize) -> u8>(functions.at(place));
                        function(item, self.theirs.controller.address()) & 1 != 0
                    };
                    prop_assert_eq!(ours.is_busy(&self.ours), ask(busy), "busy {:?}", ours);
                    let kept = game.function::<unsafe extern "win64" fn(usize) -> f32>(functions.at(8 * 8))(item);
                    prop_assert_eq!(ours.equip_range(&rules.equip_ranges).to_bits(), kept.to_bits(), "{:?}", ours);
                    let optimal = game.function::<unsafe extern "win64" fn(usize) -> f32>(functions.at(7 * 8))(item);
                    prop_assert_eq!(ours.optimal_range(&rules.optimal).to_bits(), optimal.to_bits(), "{:?}", ours);
                    let whole = game.function::<unsafe extern "win64" fn(usize) -> u8>(functions.at(16 * 8))(item);
                    prop_assert_eq!(ours.is_whole(), whole & 1 != 0, "{:?}", ours);
                    let role = game.function::<unsafe extern "win64" fn(usize, usize) -> u32>(0x1_4104_d8d0);
                    for &slot in &scene(|scene| scene.slots.clone()) {
                        let place = role(item + 0x28, scene(|scene| scene.loaded.address(slot.id)));
                        let theirs = ours.roles.get(place as usize).copied().flatten();
                        prop_assert_eq!(
                            ours.role_in(slot, scene(|scene| scene.forms())),
                            theirs,
                            "{} {:?}",
                            place,
                            ours
                        );
                    }
                    let is_equipped = game.function::<unsafe extern "win64" fn(usize, usize) -> bool>(0x1_4103_eb80);
                    prop_assert_eq!(self.weapons.is_equipped(key), is_equipped(inventory, item));
                }
            }

            // Things, whether they have them or not.
            let objects = scene(|scene| {
                let others =
                    [scene.unarmed.id, scene.forms().weapons.iter().nth(random.below(300) as usize).unwrap().id];
                let others = others.map(|form| Object::plain(Link::<Any>::new(form)));
                scene.piles.iter().map(|pile| pile.object).chain(others).collect::<Vec<_>>()
            });
            for object in objects {
                let form = scene(|scene| scene.loaded.address(object.form.id));
                let pair = [form, object.parts.unwrap_or(0) as usize];
                type About = unsafe extern "win64" fn(usize, *const usize) -> bool;
                let about = |address| game.function::<About>(address)(inventory, pair.as_ptr());
                prop_assert_eq!(self.weapons.has(object), about(0x1_4103_e7a0), "has {:?}", object);
                prop_assert_eq!(self.weapons.holds(object), about(0x1_4103_ebe0), "holds {:?}", object);
                let could_hold = self.weapons.could_hold(object, &self.ours);
                prop_assert_eq!(could_hold, about(0x1_4103_ed30), "could hold {:?}", object);
                let score = game.function::<unsafe extern "win64" fn(usize, *const usize, usize) -> f32>(0x1_4103_f760);
                let score = score(inventory, pair.as_ptr(), 0);
                let ours = Weapons::score_of(object, None, &self.ours, rules);
                prop_assert_eq!(ours.to_bits(), score.to_bits(), "{} {} {:?}", ours, score, object);
            }
            let slots = Slots::from_bits_retain(random.below(1 << 9) as u16);
            for (set, offset) in [(self.weapons.wanted(), 0x130), (self.weapons.current(), 0x160)] {
                let find = game.function::<unsafe extern "win64" fn(usize, u16) -> usize>(0x1_4103_d950);
                let found = find(inventory + offset, slots.bits());
                let ours = self.weapons.in_slots(set, slots);
                let ours = ours.and_then(|key| set.items.iter().position(|other| *other == key));
                let theirs = self.theirs.list(offset, 8).iter().position(|&other| other == found);
                prop_assert_eq!(ours, theirs);
            }
        }
        Ok(())
    }
}

/// What was unlocked or laid down since the last time.
fn take_log() -> Vec<String> {
    scene(|scene| std::mem::take(&mut scene.log))
}

fn whole_run(game: &mut Game, seed: u32, steps: u32, default_settings: bool) -> Result<(), TestCaseError> {
    let loaded = loaded(game);
    let pointer = std::ptr::from_ref(game);
    let functions: Vec<(usize, *const c_void)> = stand_ins();
    // SAFETY: the signatures of the stand-ins are those of the originals. The game stays where it is.
    unsafe {
        replaced(game, &functions, || {
            let game = &*pointer;
            let mut case = Case::new(seed, loaded);
            let rules = rules(game, if default_settings { 0 } else { seed | 1 });
            let mut now = 50.0;
            let clock = set_time(game, now);
            let mut both = Both {
                game,
                theirs: Theirs::new(game),
                weapons: Weapons::new(&rules, clock),
                ours: Ours::new(),
                rules,
            };
            both.compare(clock)?;
            both.theirs.call(game, 0x1_4103_e3e0);
            let of_game = take_log();
            both.weapons.prepare(&mut both.ours, &rules);
            prop_assert_eq!(take_log(), of_game);
            both.compare(clock)?;
            for step in 1..steps {
                now += pick(&mut case.random, &[0.1, 0.4, 1.0, 3.0, 6.0]);
                let clock = set_time(game, now);
                case.change_moment(step, &both.weapons);
                match case.random.below(8) {
                    0 | 1 => {
                        case.change_piles(loaded);
                        both.weapons.take_stock_soon();
                        let marks: u16 = both.theirs.inventory.get(0x1e8);
                        both.theirs.inventory.set(0x1e8, marks | 1);
                    }
                    2 => {
                        // The cost of taking everything out of their hands.
                        both.theirs.call(game, 0x1_4103_f8d0);
                        both.weapons.start_over(&rules, clock);
                    }
                    3 => {
                        both.theirs.inventory.set(0x1ac, -1.0_f32);
                        both.weapons.choose_soon(clock);
                    }
                    _ => {}
                }
                both.theirs.look_around();
                both.compare(clock)?;
                both.theirs.call(game, 0x1_4103_e680);
                let of_game = take_log();
                both.weapons.update(&mut both.ours, &rules, clock);
                prop_assert_eq!(take_log(), of_game);
                both.compare(clock)?;
                both.change_hands(&mut case.random, clock)?;
                scene(|scene| scene.log.clear());
                both.compare(clock)?;
                both.ask(&mut case.random, clock)?;
                if case.random.below(6) == 0 {
                    // Each side goes on with what the other one wrote.
                    let theirs = both.theirs.save(game);
                    let ours = saved::save(&mut both.weapons, &mut both.ours.keys, clock);
                    both.load_without_something(&theirs, &mut case.random, clock)?;
                    both.load_old(&theirs, clock)?;
                    both.theirs.load(game, &ours, NEWEST);
                    both.weapons = saved::load(&theirs, NEWEST, &mut both.ours.keys, &rules, clock);
                    both.compare(clock)?;
                }
            }
            Ok(())
        })
    }
}

/// How many fights are compared. Some rules only count in one of some thousand.
const FIGHTS: u32 = if cfg!(debug_assertions) { 1_000 } else { 5_000 };

proptest! {
    #![proptest_config(cases(FIGHTS))]

    /// After each step, both sides have the same items with the same scores in the same order, want and use the same,
    /// and want to be at the same distance.
    #[test]
    #[ignore = "needs the game's executable and plugins"]
    fn both_choose_the_same_at_the_same_moment(seed: u32, steps in 1_u32..16, default_settings: bool) {
        whole_run(&mut game(), seed, steps, default_settings)?;
    }
}
