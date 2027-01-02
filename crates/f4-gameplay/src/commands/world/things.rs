//! Where something is, how it is turned, how large it is, and whether it is there at all.

use std::f32::consts::TAU;

use f4_core::random::fixed_unit;
use f4_forms::{
    FormId, FormType, Forms,
    form::flags::FormFlags,
    material::TextureSet,
    person::{Person, PersonStats},
};
use f4_save::ReferenceChanges;
use f4_script::console::Call;
use f4_world::{
    Reference, ReferenceKey, Scale,
    cells::{self, Clock, Place, square_at},
};
use glam::Vec3;

use super::{DONE, Given, Running, Wish, axis, subject};
use crate::{Engine, commands::answers::Knowledge};

/// As the original has it. The last bit differs from what Rust has.
const DEGREES_IN_RADIAN: f32 = 57.295_776;

/// Whether two places or angles are not the same. What is no number is the same as any, so nobody can type it.
fn differs(one: Vec3, other: Vec3) -> bool {
    (one.cmplt(other) | one.cmpgt(other)).any()
}

/// Puts something at a place. Something that stays where it is did not change.
fn put(thing: &mut Reference, position: Vec3) {
    if differs(thing.position, position) {
        thing.position = position;
        thing.changes |= ReferenceChanges::MOVED;
    }
}

/// Turns something to these angles, in radians. Only people always look somewhere between no turn and a full one.
fn face(thing: &mut Reference, mut angle: Vec3, is_person: bool) {
    if differs(thing.angle, angle) {
        if is_person {
            angle.z = within_turn(angle.z);
        }
        thing.angle = angle;
        thing.changes |= ReferenceChanges::MOVED;
    }
}

fn within_turn(angle: f32) -> f32 {
    let rest = angle % TAU;
    if rest < 0.0 { rest + TAU } else { rest }
}

/// Changes one coordinate of something.
///
/// As in the original, it still belongs to the cell that it was in.
fn change_position(game: &mut Running<'_>, call: &Call<'_>, change: impl FnOnce(f32, f32) -> f32) -> Option<f32> {
    let (key, axis) = (subject(game, call)?, axis(game, call)?);
    let thing = game.engine.references.get_mut(key)?;
    let mut position = thing.position;
    position[axis] = change(position[axis], Given::to(call).number(1, 0.0));
    put(thing, position);
    DONE
}

/// `SetPos axis position`
pub fn set_position(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    change_position(game, call, |_, typed| typed)
}

/// `ModPos axis distance`
pub fn move_along(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    change_position(game, call, |now, typed| typed + now)
}

/// Changes one angle of something, in degrees.
fn change_angle(game: &mut Running<'_>, call: &Call<'_>, change: impl FnOnce(f32, f32) -> f32) -> Option<f32> {
    let (key, axis) = (subject(game, call)?, axis(game, call)?);
    let is_person = game.engine.references.actor(key).is_some();
    let thing = game.engine.references.get_mut(key)?;
    let mut angle = thing.angle;
    angle[axis] = change(angle[axis] * DEGREES_IN_RADIAN, Given::to(call).number(1, 0.0)).to_radians();
    face(thing, angle, is_person && axis == 2);
    DONE
}

/// `SetAngle axis degrees`
pub fn set_angle(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    change_angle(game, call, |_, typed| typed)
}

/// `ModAngle axis degrees`
pub fn turn(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    change_angle(game, call, |now, typed| typed + now)
}

/// Makes something so many times as large as its model. Most markers keep their size.
fn resize(engine: &mut Engine, key: ReferenceKey, factor: f32) -> Option<()> {
    let thing = engine.references.get_mut(key)?;
    if thing.base.is_none_or(|base| can_be_resized(base.id, &engine.forms)) {
        thing.set_scale(Scale::from_factor(factor));
    }
    Some(())
}

/// Whether things with this base can have another size. Of markers, only decals and currents of water can.
fn can_be_resized(base: FormId, forms: &Forms) -> bool {
    const CURRENTS: [FormId; 2] = [FormId(0x61), FormId(0x62)];
    !forms.is_marker(base) || forms.type_of(base) == Some(TextureSet::TAG) || CURRENTS.contains(&base)
}

/// `SetScale factor`
pub fn set_scale(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    let key = subject(game, call)?;
    resize(game.engine, key, Given::to(call).number(0, 0.0))?;
    DONE
}

/// `ModScale factor`, which makes nothing larger than twice its model or smaller than half of it.
pub fn change_scale(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    const LEAST: f32 = 0.5;
    const MOST: f32 = 2.0;
    let key = subject(game, call)?;
    let size = size(game, key)? + Given::to(call).number(0, 0.0);
    // What is no number becomes the least, as in the original.
    let size = if size.is_nan() { LEAST } else { size.clamp(LEAST, MOST) };
    resize(game.engine, key, size)?;
    DONE
}

/// How large something is. People also have a height of their own.
fn size(game: &Running<'_>, key: ReferenceKey) -> Option<f32> {
    let thing = game.engine.references.get(key)?;
    let person = thing.base.and_then(|base| game.engine.forms.people.get(base.id));
    Some(thing.scale.factor() * person.map_or(1.0, |person| height(game, person.id, &person.data, thing.id())))
}

fn height(game: &Running<'_>, base: FormId, person: &Person, who: FormId) -> f32 {
    /// Their race does not matter.
    const PLAYER: FormId = FormId(7);
    let [least, most] = person.looks.height;
    let own = if most == least { least } else { fixed_unit(who.0 as usize) * (most - least) + least };
    let race = person.race.filter(|_| base != PLAYER).and_then(|race| game.engine.forms.get(race));
    let is_female = person.stats.flags & PersonStats::IS_FEMALE != 0;
    own * race.map_or(1.0, |race| race.data.numbers.heights[usize::from(is_female)])
}

/// Whether something has to come and go with something else, which the console says then.
fn follows_other(game: &mut Running<'_>, key: ReferenceKey, command: &str) -> bool {
    let Some(parent) = Knowledge::enable_parent(game, key) else { return false };
    let [thing, parent] = [key, parent].map(|key| {
        let id = Knowledge::id(game, key).unwrap_or_default();
        format!("'{}' ({id})", game.engine.forms.name_of(id).map_or_else(String::new, |name| name.to_string()))
    });
    game.lines.push(format!(
        "{command} is being called on reference {thing} even though it has enable state parent {parent}.  This is not \
         valid behavior and will be ignored."
    ));
    true
}

/// Brings something back or takes it away, with all that is only there with it.
fn set_disabled(engine: &mut Engine, key: ReferenceKey, is_disabled: bool) {
    let Some(thing) = engine.references.get_mut(key) else { return };
    if thing.is_disabled() != is_disabled {
        thing.set_disabled(is_disabled);
        engine.references.update_enabled_with(key);
    }
}

/// `Enable fades`
pub fn enable(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    let key = subject(game, call)?;
    if !follows_other(game, key, "Enable") {
        set_disabled(game.engine, key, false);
    }
    DONE
}

/// `Disable fades`. Nothing fades yet: it is gone at once.
pub fn disable(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    const STAYS_AS_IT_IS: FormFlags = FormFlags::IS_DISABLED.union(FormFlags::IS_TEMPORARY);
    let key = subject(game, call)?;
    let flags = FormFlags::from_bits_retain(game.engine.references.get(key)?.flags);
    if !flags.intersects(STAYS_AS_IT_IS) && !follows_other(game, key, "Disable") {
        set_disabled(game.engine, key, true);
    }
    DONE
}

/// `MarkForDelete`. Nobody can delete the player.
pub fn delete(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    let key = subject(game, call)?;
    if call.about != Some(Running::PLAYER) {
        let Engine { cells, references, .. } = &mut *game.engine;
        cells.delete(key, references);
    }
    DONE
}

/// `MoveToMarker target x y z`, where the numbers are how far from the target it comes to be.
pub fn move_to(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    let (key, given) = (subject(game, call)?, Given::to(call));
    let Some(target) = given.form(0) else { return DONE };
    let Some(target) = game.engine.references.key(target) else {
        game.lines.push("Nobody can go to something that is not in the world now.".to_owned());
        return None;
    };
    let offset = Vec3::from_array([1, 2, 3].map(|place| given.number(place, 0.0)));
    let (goal, place) = (game.engine.references.get(target)?, game.engine.cells.place(target));
    let (position, angle) = (goal.position + offset, goal.angle);
    let place = match place {
        Some(Place::Square(world, _)) => Some(Place::Square(world, square_at(position.truncate()))),
        other => other,
    };
    if call.about == Some(Running::PLAYER) {
        // They look as far up or down as the other one is turned that way.
        let wish = place.map(|place| Wish::Stand { place, position, angle: Vec3 { y: 0.0, ..angle } });
        return super::elsewhere::ask(game, call, wish?);
    }
    let is_person = game.engine.references.actor(key).is_some();
    let thing = game.engine.references.get_mut(key)?;
    put(thing, position);
    // People stand upright, whatever they are moved to.
    face(thing, if is_person { Vec3::ZERO.with_z(angle.z) } else { angle }, is_person);
    if let Some(place) = place {
        let Engine { cells, references, forms, calendar, .. } = &mut *game.engine;
        let clock = Clock { hours: calendar.whole_hours_passed(), is_cleared: &|_| false, factors: None };
        // Pictures and bodies only follow whole cells yet, so there is nobody to tell that it is gone from here.
        _ = cells.move_to(key, place, &mut cells::Game { references, forms, clock });
    }
    DONE
}

/// `SetLinkedRef target keyword`. Without a target, the link is gone.
pub fn link(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    let (key, given) = (subject(game, call)?, Given::to(call));
    game.engine.references.set_linked(key, given.link(1), given.link(0));
    DONE
}

/// `SetDestroyed is_destroyed`
pub fn set_destroyed(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    let key = subject(game, call)?;
    let thing = game.engine.references.get_mut(key)?;
    let mut flags = FormFlags::from_bits_retain(thing.flags);
    if flags.switch(FormFlags::IS_DESTROYED, Given::to(call).whole(0, 0) != 0, true) {
        thing.changes |= ReferenceChanges::FORM_FLAGS;
    }
    thing.flags = flags.bits();
    DONE
}

/// `SetIgnoreFriendlyHits ignores`. For -1, nothing happens.
pub fn ignore_friendly_hits(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    const NOTHING: i32 = -1;
    let key = subject(game, call)?;
    let ignores = Given::to(call).whole(0, NOTHING);
    if ignores != NOTHING {
        let thing = game.engine.references.get_mut(key)?;
        let mut flags = FormFlags::from_bits_retain(thing.flags);
        flags.set(FormFlags::IGNORES_FRIENDLY_HITS, ignores != 0);
        thing.flags = flags.bits();
        thing.changes |= ReferenceChanges::FORM_FLAGS;
    }
    DONE
}
