//! Magic effects, and what has them: spells, enchantments, food and ingredients.

use f4_core::random::Random;
use f4_formats::plugin::{Fields, Tag};
use f4_forms::{
    Form, FormType,
    magic::{Enchantment, Ingestible, Ingredient, Magic, MagicEffect, Spell},
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special, compare,
    conditions::{conditions, same_conditions},
    each_record, field, found,
    labels::{OTHERS, make_labels, same_keywords},
    linked,
    models::{same_destructible, same_swapped_model},
    number_at,
    parts::same_object,
    raw, read, shown, text,
};

pub const SPECIAL: Special = Special { least_version, ..Special::NONE };

fn least_version(tag: Tag) -> u16 {
    match &tag.0 {
        b"MGEF" => 0x4e,
        b"SPEL" | b"ENCH" | b"ALCH" | b"INGR" => 22,
        _ => 0,
    }
}

/// Lets the game find effects of magic for the numbers that magic has as effects.
fn make_effects() {
    make_labels();
    let effect = game().load_form(MagicEffect::TAG, 131, &[]);
    let types = [MagicEffect::TAG, Spell::TAG, Enchantment::TAG, Ingestible::TAG, Ingredient::TAG];
    each_record(
        |tag| types.contains(&tag),
        |record| {
            let data = record.data().unwrap();
            let fields = Fields::new(&data).map(Result::unwrap);
            let effects = fields.filter(|part| [Tag(*b"EFID"), Tag(*b"ESCE")].contains(&part.tag));
            let numbers = effects.map(|part| u32::from_le_bytes(part.data.try_into().unwrap()) & 0xff_ffff);
            let numbers = numbers.map(|number| (number, GameForm { address: effect.address }));
            OTHERS.with_borrow_mut(|others| others.extend(numbers));
        },
    );
}

/// The number of a choice, or nothing if it has no meaning.
pub fn choice(number: u32, count: u32) -> Option<u32> {
    Some(number).filter(|&number| number < count)
}

/// Compares an effect of magic.
fn same_magic_effect(ours: &Form<MagicEffect>, theirs: &GameForm) {
    let data = &ours.data;
    assert_eq!([shown(&data.title), shown(&data.description)], [text(theirs, 0x28), text(theirs, 0x198)]);
    same_keywords(&data.keywords, theirs, 0x40);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!([raw(data.menu_object)], theirs.get::<[u64; 1]>(0x38));
        same_conditions(&data.conditions, &conditions(theirs, 0x1a8));
        let sounds = theirs.array::<[u64; 2]>(0x180).into_iter().map(|[event, sound]| (event as u32, sound));
        let our_sounds = data.sounds.iter().map(|&(event, sound)| (event, raw(sound)));
        assert_eq!(our_sounds.collect::<Vec<_>>(), sounds.collect::<Vec<_>>());
        let next = |node: &(usize, usize)| (node.1 != 0).then(|| GameForm { address: node.1 }.get(0));
        let counters = std::iter::successors(Some(theirs.get::<(usize, usize)>(0x170)), next);
        let counters: Vec<_> = counters.filter(|node| node.0 != 0).map(|node| number_at(node.0)).collect();
        assert_eq!(data.counters.iter().map(|link| found(*link)).collect::<Vec<_>>(), counters);

        let theirs = GameForm { address: theirs.address + 0x70 };
        // The game may take this flag away when all plugins are read. `f4_gameplay::magic` has more about that.
        let changed = if linked::is_linked() { 1 << 18 } else { 0 };
        assert_eq!(data.flags & !changed, theirs.get::<u32>(0) & !changed);
        assert_eq!(data.base_cost.to_bits(), theirs.get::<u32>(4));
        let links = [raw(data.associated), raw(data.skill), raw(data.resistance)];
        assert_eq!(links, theirs.get::<[u64; 3]>(8));
        assert_eq!((raw(data.light), data.taper_weight.to_bits()), (theirs.get(0x28), theirs.get(0x30)));
        assert_eq!([raw(data.hit_shader), raw(data.enchantment_shader)], theirs.get::<[u64; 2]>(0x38));
        assert_eq!([data.least_skill, data.spellmaking_area], theirs.get::<[u32; 2]>(0x48));
        let numbers = [data.spellmaking_seconds, data.taper_curve, data.taper_seconds, data.second_value_weight];
        assert_eq!(numbers.map(f32::to_bits), theirs.get::<[u32; 4]>(0x50));
        assert_eq!(data.archetype.map(|kind| kind as u32), choice(theirs.get(0x60), 50));
        let [value, projectile, explosion] = theirs.get::<[u64; 3]>(0x68);
        assert_eq!([raw(data.projectile), raw(data.explosion)], [projectile, explosion]);
        // For some archetypes the game now chooses a value if there is none, which `f4_gameplay::magic` does.
        if !linked::is_linked() || data.value.is_some() {
            assert_eq!(raw(data.value), value);
        }
        assert_eq!(data.casting.map(|casting| casting as u32), choice(theirs.get(0x80), 3));
        assert_eq!(data.delivery.map(|delivery| delivery as u32), choice(theirs.get(0x84), 5));
        let links = [raw(data.second_value), raw(data.casting_art), raw(data.hit_art), raw(data.impacts)];
        assert_eq!(links, theirs.get::<[u64; 4]>(0x88));
        assert_eq!((data.skill_factor.to_bits(), raw(data.dual_cast)), (theirs.get(0xa8), theirs.get(0xb0)));
        assert_eq!(data.dual_cast_scale.to_bits(), theirs.get::<u32>(0xb8));
        let links = [raw(data.enchantment_art), raw(data.hit_visuals), raw(data.enchantment_visuals)];
        assert_eq!(links, theirs.get::<[u64; 3]>(0xc0));
        assert_eq!([raw(data.equip_ability), raw(data.image), raw(data.perk)], theirs.get::<[u64; 3]>(0xd8));
        let numbers = [data.loudness, data.ai_score.to_bits(), data.ai_delay.to_bits()];
        assert_eq!(numbers, theirs.get::<[u32; 3]>(0xf0));
    }
}

/// Compares what all kinds of magic have.
fn same_magic(ours: &Magic, theirs: &GameForm) {
    assert_eq!(shown(&ours.title), text(theirs, 0x70));
    same_keywords(&ours.keywords, theirs, 0x78);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let effects = theirs.array::<usize>(0x98);
        assert_eq!(ours.effects.len(), effects.len());
        for (ours, address) in ours.effects.iter().zip(effects) {
            let theirs = GameForm { address };
            assert_eq!([ours.magnitude.to_bits(), ours.area, ours.duration], theirs.get::<[u32; 3]>(0));
            assert_eq!(found(ours.effect), number_at(theirs.get(0x10)));
            same_conditions(&ours.conditions, &conditions(&theirs, 0x20));
        }
    }
}

/// Compares a spell.
fn same_spell(ours: &Form<Spell>, theirs: &GameForm) {
    let data = &ours.data;
    same_object(ours, theirs);
    same_magic(&data.magic, theirs);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!([raw(data.slot)], theirs.get::<[u64; 1]>(0xd8));
        assert_eq!([raw(data.menu_object)], theirs.get::<[u64; 1]>(0xe8));
        assert_eq!(data.description.is_some(), theirs.get::<u32>(0xf0 + 0xc) != 0);
        assert_eq!((data.cost, data.flags), (theirs.get(0x108), theirs.get(0x10c)));
        assert_eq!(data.kind.map(|kind| kind as u32), choice(theirs.get(0x110), 14));
        assert_eq!(data.charge_seconds.to_bits(), theirs.get::<u32>(0x114));
        assert_eq!(data.casting.map(|casting| casting as u32), choice(theirs.get(0x118), 3));
        assert_eq!(data.delivery.map(|delivery| delivery as u32), choice(theirs.get(0x11c), 5));
        assert_eq!([data.cast_seconds, data.range].map(f32::to_bits), theirs.get::<[u32; 2]>(0x120));
        assert_eq!([raw(data.perk)], theirs.get::<[u64; 1]>(0x128));
    }
}

/// Compares an enchantment.
fn same_enchantment(ours: &Form<Enchantment>, theirs: &GameForm) {
    let data = &ours.data;
    same_object(ours, theirs);
    same_magic(&data.magic, theirs);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!((data.cost, data.flags), (theirs.get(0xd0), theirs.get(0xd4)));
        assert_eq!(data.casting.map(|casting| casting as u32), choice(theirs.get(0xd8), 3));
        assert_eq!(data.amount, theirs.get::<i32>(0xdc));
        assert_eq!(data.delivery.map(|delivery| delivery as u32), choice(theirs.get(0xe0), 5));
        assert_eq!(data.kind.map(|kind| kind as u32), choice(theirs.get(0xe4), 14));
        assert_eq!(data.charge_seconds.to_bits(), theirs.get::<u32>(0xe8));
        assert_eq!([raw(data.base), raw(data.fits)], theirs.get::<[u64; 2]>(0xf0));
    }
}

/// Compares food or a drug.
fn same_ingestible(ours: &Form<Ingestible>, theirs: &GameForm) {
    let data = &ours.data;
    same_object(ours, theirs);
    same_magic(&data.magic, theirs);
    same_swapped_model(&data.model, theirs, 0xd0);
    same_destructible(&data.destructible, theirs, 0x158);
    assert_eq!(shown(&data.addiction_title), text(theirs, 0x1c8));
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!(data.weight.to_bits(), theirs.get::<u32>(0x140));
        assert_eq!([raw(data.slot)], theirs.get::<[u64; 1]>(0x150));
        assert_eq!([raw(data.sounds.pick_up), raw(data.sounds.put_down)], theirs.get::<[u64; 2]>(0x170));
        assert_eq!([raw(data.crafting_sound)], theirs.get::<[u64; 1]>(0x188));
        assert_eq!(data.description.is_some(), theirs.get::<u32>(0x190 + 0xc) != 0);
        assert_eq!((data.price, data.flags), (theirs.get(0x1a8), theirs.get(0x1ac)));
        assert_eq!([raw(data.addiction)], theirs.get::<[u64; 1]>(0x1b0));
        assert_eq!(data.addiction_chance.to_bits(), theirs.get::<u32>(0x1b8));
        assert_eq!([raw(data.use_sound)], theirs.get::<[u64; 1]>(0x1c0));
    }
}

/// Compares an ingredient.
fn same_ingredient(ours: &Form<Ingredient>, theirs: &GameForm) {
    let data = &ours.data;
    same_object(ours, theirs);
    same_magic(&data.magic, theirs);
    same_swapped_model(&data.model, theirs, 0xd0);
    same_destructible(&data.destructible, theirs, 0x140);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!((data.worth.price, data.worth.weight.to_bits()), (theirs.get(0x170), theirs.get(0x128)));
        assert_eq!([raw(data.slot)], theirs.get::<[u64; 1]>(0x138));
        assert_eq!([raw(data.sounds.pick_up), raw(data.sounds.put_down)], theirs.get::<[u64; 2]>(0x158));
        assert_eq!((data.cost, data.flags), (theirs.get(0x178), theirs.get(0x17c)));
    }
}

/// Fields of magic in which not every value is allowed.
const MAGIC_TEXTS: [&[u8; 4]; 12] =
    [b"FULL", b"DESC", b"DNAM", b"KSIZ", b"KWDA", b"EFID", b"CTDA", b"CIS1", b"CIS2", b"ESCE", b"MODL", b"MODT"];

#[test]
#[ignore = "needs the game's executable and files"]
fn magic_means_the_same() {
    make_effects();
    compare(&MAGIC_TEXTS, &[b"MDOB"], false, same_magic_effect);
    compare(&MAGIC_TEXTS, &[b"MDOB", b"STCP"], false, same_spell);
    compare(&MAGIC_TEXTS, &[b"STCP"], false, same_enchantment);
    compare(&MAGIC_TEXTS, &[b"ETYP", b"MODC", b"STCP"], false, same_ingestible);
    compare(&MAGIC_TEXTS, &[b"ETYP", b"MODC", b"MODS", b"STCP"], false, same_ingredient);

    // Sounds for the same event, some of them missing, and several effects that end.
    let effects = OTHERS.with_borrow(|effects| effects.keys().copied().collect::<Vec<_>>());
    let mut random = Random::new(1);
    for round in 0..200 {
        let sounds = (0..round % 7).flat_map(|_| [random.below(3), random.below(3)]).flat_map(u32::to_le_bytes);
        let mut data = field(Tag(*b"SNDD"), &sounds.collect::<Vec<_>>());
        for effect in &effects[round..][..round % 5] {
            data.extend(field(Tag(*b"ESCE"), &effect.to_le_bytes()));
        }
        let theirs = game().load_form(MagicEffect::TAG, 131, &data);
        same_magic_effect(&read(131, &data, None), &theirs);
    }
    // Nothing but the defaults.
    let theirs = [Enchantment::TAG, Ingestible::TAG, Ingredient::TAG].map(|tag| game().load_form(tag, 131, &[]));
    same_enchantment(&read(131, &[], None), &theirs[0]);
    same_ingestible(&read(131, &[], None), &theirs[1]);
    same_ingredient(&read(131, &[], None), &theirs[2]);
    // More effects than there is room for, and conditions before the first and after the last one.
    let condition = field(Tag(*b"CTDA"), &[0; 32]);
    let effect = |effect: &u32| [field(Tag(*b"EFID"), &effect.to_le_bytes()), field(Tag(*b"EFIT"), &[1; 12])].concat();
    for count in [0, 1, 254, 255, 256, 300] {
        let effects: Vec<_> = effects.iter().cycle().take(count).flat_map(effect).collect();
        let data = [&condition[..], &effects, &condition].concat();
        let theirs = game().load_form(Spell::TAG, 131, &data);
        same_spell(&read(131, &data, None), &theirs);
    }
}
