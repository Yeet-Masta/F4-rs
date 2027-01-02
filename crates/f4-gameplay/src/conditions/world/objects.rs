//! Questions about what something in the world is, and in what state.

use f4_ai::conditions::{
    ParameterKind::{Form, Number, Reference, Text},
    Question,
};
use f4_formats::plugin::Tag;
use f4_forms::{Any, Link, cell::Cell, keyword::Keyword, quest::Quest, voice::VoiceType};
use f4_world::{ActorKey, Reference as Thing, ReferenceKey, References, lock::Lock};

use super::{
    Function, actor, any, form, means, number, one, people::equipment::Equipment, reference, text, truth, two,
};

/// What these questions have to know.
pub trait Objects: Equipment {
    /// Everything that is in the world.
    fn references(&self) -> &References;

    /// The type of a form.
    fn type_of(&self, form: Link<Any>) -> Option<Tag>;

    /// What is in a list of forms.
    fn forms_in(&self, list: Link<Any>) -> Vec<Link<Any>>;

    /// What the game chose something from, such as a leveled list of people, if it did.
    fn chosen_from(&self, reference: ReferenceKey) -> Option<Link<Any>>;

    /// What a script wants to do with something in this frame, and has not done yet.
    fn pending(&self, reference: ReferenceKey) -> Pending;

    /// The voice of somebody, or of something that talks.
    fn voice(&self, reference: ReferenceKey) -> Option<Link<VoiceType>>;

    /// Whether something has a keyword, by its base, its mods or a script.
    fn is_labeled(&self, reference: ReferenceKey, keyword: Link<Keyword>) -> bool;

    /// Whether an alias of a quest has something, also together with others.
    fn is_in_alias(&self, quest: Link<Quest>, alias: u32, reference: ReferenceKey) -> bool;

    /// Whether something has a model now.
    fn has_model(&self, reference: ReferenceKey) -> bool;

    /// A whole number in the behavior graphs of something, if they have one with this name.
    fn graph_integer(&self, reference: ReferenceKey, name: &str) -> Option<i32>;

    /// The same for any number.
    fn graph_number(&self, reference: ReferenceKey, name: &str) -> Option<f32>;

    /// The [stage](f4_forms::destructible::DestructionStage) in which something is that one can destroy.
    fn destruction_stage(&self, reference: ReferenceKey) -> Option<u32>;

    /// How far something is open that can be.
    fn opening(&self, reference: ReferenceKey) -> Opening;

    /// Whether something is open at first.
    fn is_open_at_first(&self, reference: ReferenceKey) -> bool;

    /// Whether the model of something has places for flames.
    fn can_have_flames(&self, reference: ReferenceKey) -> bool;

    /// Whether there are flames at the model of something.
    fn has_flames(&self, reference: ReferenceKey) -> bool;

    /// Whether something of a kind is water, such as an activator with a kind of water.
    fn is_water(&self, base: Link<Any>) -> bool;

    /// What the map shows of something, if it is a marker of the map.
    fn map_marker(&self, reference: ReferenceKey) -> Option<MarkerOnMap>;

    /// Who or what has something in their inventory that the game can also name by itself.
    fn holder(&self, reference: ReferenceKey) -> Option<ReferenceKey>;

    /// Whether the player's perks let them pick a lock again that they broke.
    fn forgives_broken_locks(&self) -> bool;

    /// Whether somebody has at least one of something with them.
    fn carries(&self, actor: ActorKey, item: Link<Any>) -> bool;

    /// To whom something belongs by itself, a person or a faction. Where it is does not count.
    fn owner_of_itself(&self, reference: ReferenceKey) -> Option<Link<Any>>;

    /// Whether somebody may take something, as it is theirs, their faction's or nobody's.
    fn may_take(&self, actor: ActorKey, reference: ReferenceKey) -> bool;

    /// Whether something belongs to somebody or to their faction.
    fn owns(&self, actor: ActorKey, reference: ReferenceKey) -> bool;
}

/// What a script wants to do with something.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Pending {
    /// It comes back.
    pub will_be_enabled: bool,
    /// It is taken away.
    pub will_be_disabled: bool,
}

/// How far something is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Opening {
    /// It can be neither open nor closed.
    #[default]
    None,
    /// It is open.
    Open,
    /// It opens.
    Opening,
    /// It is closed.
    Closed,
    /// It closes.
    Closing,
}

/// A marker on the map of the Pip-Boy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct MarkerOnMap {
    /// Whether the player sees it.
    pub is_visible: bool,
    /// Whether they can travel there.
    pub can_travel: bool,
}

/// Something that was destroyed. Nobody can use it any more.
const DESTROYED: u32 = 1 << 23;
/// Somebody who does not mind when a friend hits them.
const IGNORES_FRIENDLY_HITS: u32 = 1 << 20;

/// The function with this number, if it is about these.
pub(super) fn function<W: Objects>(id: u16) -> Option<Function<W>> {
    about_identity(id).or_else(|| about_state(id)).or_else(|| about_owners(id))
}

fn about_identity<W: Objects>(id: u16) -> Option<Function<W>> {
    Some(match id {
        // These have always the same answer, in the original too.
        64 => Function::<W>::whether("GetIsCreature", |_, _| false),
        437 => Function::<W>::whether("GetIsCreatureType", |_, _| false).with(one(Number)),
        473 => Function::<W>::whether("GetIsAlignment", |_, _| false).with(one(Number)),
        72 => Function::<W>::whether_asked("GetIsID", |world, question| {
            question.subject.and_then(|whose| origin(world, whose)).is_some_and(|kind| form(question, 0) == Some(kind))
        })
        .with(one(Form)),
        136 => Function::<W>::whether_asked("GetIsReference", |_, question| {
            question.subject.is_some() && question.subject == reference(question, 0)
        })
        .with(one(Reference)),
        246 => Function::<W>::whether_asked("GetIsUsedItem", |world, question| {
            let item = question.subject.and_then(|item| world.references().get(item));
            form(question, 0).zip(item).is_some_and(|(named, item)| means(world, named, Link::new(item.id())))
        })
        .with(one(Form))
        .without_subject(),
        247 => Function::<W>::whether_asked("GetIsUsedItemType", is_of_type).with(one(Number)).without_subject(),
        372 => Function::<W>::whether_asked("IsInList", |world, question| {
            let kind = question.subject.and_then(|whose| origin(world, whose));
            kind.zip(form(question, 0)).is_some_and(|(kind, list)| world.is_in_list(kind, list))
        })
        .with(one(Form)),
        414 => Function::<W>::whether_asked("Exists", |_, question| {
            question.subject.is_some_and(|whose| reference(question, 0) != Some(whose))
        })
        .with(one(Reference)),
        426 => Function::<W>::whether_asked("GetIsVoiceType", |world, question| {
            let voice = question.subject.and_then(|whose| world.voice(whose));
            form(question, 0).zip(voice).is_some_and(|(named, voice)| means(world, named, any(voice)))
        })
        .with(one(Form)),
        432 => Function::<W>::whether_asked("GetIsObjectType", is_of_type).with(one(Number)),
        560 => Function::<W>::whether_asked("HasKeyword", |world, question| {
            let asked = question.subject.zip(form(question, 0));
            asked.is_some_and(|(whose, keyword)| world.is_labeled(whose, keyword))
        })
        .with(one(Form)),
        566 => Function::<W>::whether_asked("GetIsAliasRef", |world, question| {
            let asked = question.scope.quest.zip(question.subject);
            asked.is_some_and(|(quest, whose)| world.is_in_alias(quest, number(question, 0), whose))
        })
        .with(one(Number)),
        726 => Function::<W>::whether_asked("DoesNotExist", |_, question| question.subject.is_none()).without_subject(),
        _ => return None,
    })
}

fn about_state<W: Objects>(id: u16) -> Option<Function<W>> {
    Some(match id {
        24 => Function::<W>::asked("GetScale", |world, question| {
            thing(world, question.subject).map_or(0.0, |thing| thing.scale.factor())
        }),
        // A script that wants to take it away wins over one that wants it back.
        35 => Function::<W>::whether_asked("GetDisabled", |world, question| {
            question.subject.is_some_and(|whose| {
                let pending = world.pending(whose);
                pending.will_be_disabled
                    || !pending.will_be_enabled && thing(world, Some(whose)).is_some_and(Thing::is_disabled)
            })
        }),
        153 => Function::<W>::whether_asked("CanHaveFlames", |world, question| {
            question.subject.is_some_and(|whose| world.can_have_flames(whose))
        }),
        154 => Function::<W>::whether_asked("HasFlames", |world, question| {
            question.subject.is_some_and(|whose| world.has_flames(whose))
        }),
        157 => Function::<W>::asked("GetOpenState", |world, question| {
            question.subject.map_or(0.0, |whose| f32::from(world.opening(whose) as u8))
        }),
        203 => Function::<W>::whether_asked("GetDestroyed", |world, question| has_flag(world, question, DESTROYED)),
        215 => Function::<W>::whether_asked("GetDefaultOpen", |world, question| {
            question.subject.is_some_and(|whose| world.is_open_at_first(whose))
        }),
        304 => Function::<W>::whether_asked("IsWaterObject", |world, question| {
            base(world, question.subject).is_some_and(|base| world.is_water(base))
        }),
        338 => Function::<W>::whether_asked("GetIgnoreFriendlyHits", |world, question| {
            has_flag(world, question, IGNORES_FRIENDLY_HITS)
        }),
        362 => Function::<W>::whether_asked("HasLinkedRef", |world, question| {
            question.subject.and_then(|whose| world.linked(whose, form(question, 0))).is_some()
        })
        .with(one(Form)),
        // Of a graph that does not know the name, there is no answer.
        447 => Function::<W>::special("GetGraphVariableFloat", |world, question| {
            world.graph_number(question.subject?, text(question, 0)?)
        })
        .with(one(Text)),
        470 => Function::<W>::asked("GetDestructionStage", |world, question| {
            let stage = question.subject.and_then(|whose| world.destruction_stage(whose));
            stage.map_or(-1.0, |stage| stage as f32)
        }),
        491 => Function::<W>::asked("GetMapMarkerVisible", |world, question| {
            match question.subject.and_then(|whose| world.map_marker(whose)) {
                Some(MarkerOnMap { is_visible: true, can_travel }) => 1.0 + truth(can_travel),
                Some(MarkerOnMap { is_visible: false, .. }) | None => 0.0,
            }
        }),
        555 => Function::<W>::whether_asked("HasLoaded3D", |world, question| {
            question.subject.is_some_and(|whose| world.has_model(whose))
        })
        .without_subject(),
        650 => Function::<W>::whether_asked("IsLinkedTo", |world, question| {
            question.subject.is_some_and(|whose| world.linked(whose, form(question, 1)) == reference(question, 0))
        })
        .with(two(Reference, Form)),
        675 => Function::<W>::special("GetGraphVariableInt", |world, question| {
            world.graph_integer(question.subject?, text(question, 0)?).map(|number| number as f32)
        })
        .with(one(Text)),
        _ => return None,
    })
}

/// Functions about locks, and about whose something is.
fn about_owners<W: Objects>(id: u16) -> Option<Function<W>> {
    Some(match id {
        5 => Function::<W>::asked("GetLocked", |world, question| {
            lock(world, question.subject)
                .map_or(0.0, |lock| if is_broken(world, lock) { 2.0 } else { truth(lock.is_locked()) })
        }),
        79 => Function::<W>::whether_asked("WouldBeStealing", |world, question| {
            let thief = question.subject.and_then(|whose| world.actor(whose));
            thief.zip(reference(question, 0)).is_some_and(|(thief, item)| !world.may_take(thief, item))
        })
        .with(one(Reference)),
        // Without an owner in the condition, it is the player.
        278 => Function::<W>::whether_asked("IsOwner", |world, question| {
            let Some(whose) = question.subject else { return false };
            let player = base(world, Some(world.player().into()));
            match form(question, 0) {
                owner if owner.is_none() || owner == player => world.may_take(world.player(), whose),
                owner => world.owner_of_itself(whose) == owner,
            }
        })
        .with(one(Form)),
        378 => Function::<W>::whether_asked("IsOwnedBy", |world, question| {
            actor(world, question, 0).zip(question.subject).is_some_and(|(owner, whose)| world.owns(owner, whose))
        })
        .with(one(Reference)),
        438 => Function::<W>::whether_asked("HasKey", has_key).with(one(Reference)),
        519 => Function::<W>::whether_asked("GetIsLockBroken", |world, question| {
            lock(world, question.subject).is_some_and(|lock| is_broken(world, lock))
        }),
        624 => Function::<W>::whether_asked("GetInContainer", |world, question| {
            let container = reference(question, 0);
            container.is_some() && question.subject.and_then(|whose| world.holder(whose)) == container
        })
        .with(one(Reference)),
        718 => Function::<W>::whether_asked("IsUnlockedDoor", |world, question| {
            base_type(world, question.subject) == Some(Tag(*b"DOOR"))
                && !lock(world, question.subject).is_some_and(Lock::is_locked)
        }),
        _ => return None,
    })
}

/// What is known about something itself.
fn thing(world: &impl Objects, whose: Option<ReferenceKey>) -> Option<&Thing> {
    world.references().get(whose?)
}

/// The cell that something is in.
pub(super) fn cell_of(world: &impl Objects, whose: ReferenceKey) -> Option<Link<Cell>> {
    thing(world, Some(whose))?.cell
}

/// What something is one of.
pub(super) fn base(world: &impl Objects, whose: Option<ReferenceKey>) -> Option<Link<Any>> {
    thing(world, whose)?.base
}

/// The type of what something is one of.
pub(super) fn base_type(world: &impl Objects, whose: Option<ReferenceKey>) -> Option<Tag> {
    world.type_of(base(world, whose)?)
}

/// What something was before the game chose: a leveled list, or else what it is one of.
fn origin(world: &impl Objects, whose: ReferenceKey) -> Option<Link<Any>> {
    world.chosen_from(whose).or_else(|| base(world, Some(whose)))
}

fn has_flag(world: &impl Objects, question: &Question<'_>, flag: u32) -> bool {
    thing(world, question.subject).is_some_and(|thing| thing.flags & flag != 0)
}

fn lock(world: &impl Objects, whose: Option<ReferenceKey>) -> Option<&Lock> {
    world.references().lock(whose?)
}

fn is_broken(world: &impl Objects, lock: &Lock) -> bool {
    lock.is_broken(world.forgives_broken_locks())
}

/// Whether something is one of a kind of objects, by the number that the editor has for it.
fn is_of_type(world: &impl Objects, question: &Question<'_>) -> bool {
    let kind = base_type(world, question.subject).and_then(number_of_type);
    kind.is_some_and(|kind| kind == number(question, 0))
}

/// The number that the editor has for a type of objects, in the order of its list. Only what can be in the world has
/// one here.
fn number_of_type(tag: Tag) -> Option<u32> {
    Some(match &tag.0 {
        b"ACTI" => 0,
        b"ARMO" => 1,
        b"BOOK" => 2,
        b"CONT" => 3,
        b"DOOR" => 4,
        b"INGR" => 5,
        b"LIGH" => 6,
        b"MISC" => 7,
        b"STAT" => 8,
        b"GRAS" => 9,
        b"TREE" => 10,
        b"WEAP" => 12,
        b"NPC_" => 13,
        b"LVLN" => 14,
        b"SPEL" => 15,
        b"ENCH" => 16,
        b"ALCH" => 17,
        b"LVLI" => 18,
        b"KEYM" => 19,
        b"AMMO" => 20,
        b"FLOR" => 21,
        b"FURN" => 22,
        b"SOUN" => 23,
        b"IDLM" => 30,
        b"PROJ" => 32,
        b"TACT" => 33,
        b"TXST" => 35,
        b"MSTT" => 42,
        b"NOTE" => 54,
        b"ASPC" => 64,
        b"SCOL" => 69,
        b"HAZD" => 92,
        b"SLGM" => 97,
        b"SCRL" => 100,
        b"BNDS" => 105,
        b"TERM" => 116,
        _ => return None,
    })
}

/// Whether somebody has the key to the lock of a container, a door or a terminal.
fn has_key(world: &impl Objects, question: &Question<'_>) -> bool {
    let place = reference(question, 0);
    let can_have_lock =
        matches!(base_type(world, place), Some(Tag(tag)) if [b"CONT", b"DOOR", b"TERM"].contains(&&tag));
    let key = lock(world, place).and_then(|lock| lock.key);
    let somebody = question.subject.and_then(|whose| world.actor(whose));
    can_have_lock && somebody.zip(key).is_some_and(|(actor, key)| world.carries(actor, any(key)))
}
