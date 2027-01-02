//! What goes on with something at the moment: who talks to it, who sits on it, and what works on it.

use f4_forms::{
    FormId, Link,
    activator::{Furniture, TalkingActivator},
    keyword,
};
use f4_save::ReferenceChanges;
use f4_script::{Call, Natives, Object};
use f4_world::{ActorKey, ReferenceKey};

use super::{
    ObjectReference, Reference, Things,
    classes::{Keyword, Scene, VoiceType},
    details, find,
    keywords::is_furniture,
    link, object,
};

/// What the functions need to know about what goes on.
pub trait Activity: Things {
    /// Who is at a place of furniture, or on the way there.
    fn place(&self, furniture: ReferenceKey, place: u32) -> PlaceUse;

    /// Whether somebody talks to the player.
    fn is_in_dialogue(&self, who: ActorKey) -> bool;

    /// The thing with which the player talks, if it is one.
    fn speaker(&self) -> Option<ReferenceKey>;

    /// The scene in which something plays a part.
    fn scene(&self, thing: ReferenceKey) -> Option<FormId>;

    /// The voice that a quest gives something, or else one that it has itself and not from its base.
    fn own_voice(&self, thing: ReferenceKey) -> Option<FormId>;

    /// The voice of somebody by who they are, or else by their race and sex.
    fn voice_of_person(&self, who: ActorKey) -> Option<FormId>;

    /// Whether an effect of magic with this keyword works on something.
    fn has_effect(&self, thing: ReferenceKey, keyword: Link<keyword::Keyword>) -> bool;

    /// How many things and people are in a trigger.
    fn count_inside(&self, trigger: ReferenceKey) -> u32;

    /// What something weighs by its model, in kilograms.
    fn mass(&self, thing: ReferenceKey) -> f32;
}

/// What goes on at a place of furniture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PlaceUse {
    /// Nobody is there.
    #[default]
    Free,
    /// Somebody is on the way there, and their time is not over.
    Expected,
    /// The same, but they are not in the world any more.
    ExpectedGone,
    /// Somebody is there.
    Taken,
}

/// Adds the functions of this file.
pub(super) fn add_to<W: Activity>(natives: &mut Natives<W>) {
    natives
        .class::<ObjectReference>()
        .method("GetCurrentScene", current_scene)
        .method("GetMass", mass)
        .method("GetTriggerObjectCount", trigger_object_count)
        .method("GetVoiceType", voice_type)
        .method("HasEffectKeyword", has_effect_keyword)
        .method("IgnoreFriendlyHits", ignore_friendly_hits)
        .method("IsFurnitureInUse", is_furniture_in_use)
        .method("IsFurnitureMarkerInUse", is_furniture_marker_in_use)
        .method("IsIgnoringFriendlyHits", is_ignoring_friendly_hits)
        .method("IsInDialogueWithPlayer", is_in_dialogue_with_player);
}

/// `Scene Function GetCurrentScene() native`
fn current_scene(_: &mut Call<'_>, world: &mut impl Activity, thing: Reference) -> Option<Object<Scene>> {
    world.scene(find(world, thing)?).map(object)
}

/// `float Function GetMass() native`
fn mass(_: &mut Call<'_>, world: &mut impl Activity, thing: Reference) -> f32 {
    find(world, thing).map_or(0.0, |key| world.mass(key))
}

/// `int Function GetTriggerObjectCount() native`
fn trigger_object_count(_: &mut Call<'_>, world: &mut impl Activity, thing: Reference) -> u32 {
    find(world, thing).map_or(0, |key| world.count_inside(key))
}

/// `VoiceType Function GetVoiceType() native`
fn voice_type(_: &mut Call<'_>, world: &mut impl Activity, thing: Reference) -> Option<Object<VoiceType>> {
    let key = find(world, thing)?;
    if let Some(voice) = world.own_voice(key) {
        return Some(object(voice));
    }
    let voice = match world.references().actor(key) {
        Some(who) => world.voice_of_person(who)?,
        None => talker(world, thing)?.voice?.id,
    };
    Some(object(voice))
}

/// What something is that talks and is no person, such as an intercom.
fn talker(world: &impl Things, thing: Reference) -> Option<&TalkingActivator> {
    let base = details(world, thing)?.base?;
    world.forms().talking_activators.get(base.id).map(|form| &form.data)
}

/// `bool Function HasEffectKeyword(Keyword akKeyword) native`
fn has_effect_keyword(
    _: &mut Call<'_>,
    world: &mut impl Activity,
    thing: Reference,
    keyword: Option<Object<Keyword>>,
) -> bool {
    find(world, thing).zip(link(keyword)).is_some_and(|(key, keyword)| world.has_effect(key, keyword))
}

/// The flag of somebody who does not mind being hit by friends.
const IGNORES_FRIENDLY_HITS: u32 = 1 << 20;

/// `Function IgnoreFriendlyHits(bool abIgnore = true) native`
fn ignore_friendly_hits(_: &mut Call<'_>, world: &mut impl Activity, thing: Reference, ignores: bool) {
    let Some(key) = find(world, thing) else { return };
    let Some(thing) = world.parts().references.get_mut(key) else { return };
    thing.flags = if ignores { thing.flags | IGNORES_FRIENDLY_HITS } else { thing.flags & !IGNORES_FRIENDLY_HITS };
    thing.changes |= ReferenceChanges::FORM_FLAGS;
}

/// `bool Function IsIgnoringFriendlyHits() native`
fn is_ignoring_friendly_hits(_: &mut Call<'_>, world: &mut impl Activity, thing: Reference) -> bool {
    details(world, thing).is_some_and(|thing| thing.flags & IGNORES_FRIENDLY_HITS != 0)
}

/// `bool Function IsFurnitureInUse(bool abIgnoreReserved = false) native`
fn is_furniture_in_use(_: &mut Call<'_>, world: &mut impl Activity, thing: Reference, ignores_expected: bool) -> bool {
    /// As many places as furniture can have.
    const PLACES: u32 = 22;

    let Some(key) = find(world, thing).filter(|&key| is_furniture(world, key)) else { return false };
    let Some(furniture) = furniture(world, thing) else { return false };
    let mut places = (0..PLACES).filter(|&place| furniture.is_marker_enabled(place as usize));
    places.any(|place| match world.place(key, place) {
        PlaceUse::Taken => true,
        PlaceUse::Expected => !ignores_expected,
        PlaceUse::Free | PlaceUse::ExpectedGone => false,
    })
}

/// What furniture or a terminal is like.
fn furniture(world: &impl Things, thing: Reference) -> Option<&Furniture> {
    let forms = world.forms();
    let base = details(world, thing)?.base?.id;
    let of_terminal = || forms.terminals.get(base).map(|form| &form.data.furniture);
    forms.furniture.get(base).map(|form| &form.data).or_else(of_terminal)
}

/// `bool Function IsFurnitureMarkerInUse(int aiMarker, bool abIgnoreReserved = false) native`
///
/// Also answers for places that the furniture does not have.
fn is_furniture_marker_in_use(
    _: &mut Call<'_>,
    world: &mut impl Activity,
    thing: Reference,
    place: u32,
    ignores_expected: bool,
) -> bool {
    let Some(key) = find(world, thing).filter(|&key| is_furniture(world, key)) else { return false };
    match world.place(key, place) {
        PlaceUse::Taken => true,
        PlaceUse::Expected | PlaceUse::ExpectedGone => !ignores_expected,
        PlaceUse::Free => false,
    }
}

/// `bool Function IsInDialogueWithPlayer() native`
fn is_in_dialogue_with_player(_: &mut Call<'_>, world: &mut impl Activity, thing: Reference) -> bool {
    let Some(key) = find(world, thing) else { return false };
    match world.references().actor(key) {
        Some(who) => world.is_in_dialogue(who),
        None => talker(world, thing).is_some() && world.speaker() == Some(key),
    }
}
