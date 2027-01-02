//! Functions of `Keyword`. Scripts tell the story with them, so that quests begin.

use f4_forms::{FormId, Link, keyword, world_location::WorldLocation};
use f4_script::{Call, Natives, Object, Waiting, native::Severity};

use super::{
    Basics,
    classes::{Keyword, Location, ObjectReference},
    link, number,
};

/// What begins quests when something happens.
pub trait StoryTeller: Basics {
    /// Whether the quests have begun that begin with the game. Before that, nothing can be told.
    fn has_begun(&self) -> bool;

    /// Tells that something happened, which quests can begin with. `waiting` is a script that wants to know whether one
    /// did.
    fn tell(&mut self, event: ScriptEvent, waiting: Option<Waiting<bool>>);
}

/// Something that a script tells. Quests know it as an event of the kind `SCPT`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScriptEvent {
    /// What kind of thing happened.
    pub keyword: Link<keyword::Keyword>,
    /// Where.
    pub place: Option<Link<WorldLocation>>,
    /// Who and what has to do with it.
    pub references: [Option<FormId>; 2],
    /// Numbers that mean what the script and the quest agree on.
    pub values: [u32; 2],
}

/// Adds the functions of this class.
pub fn add_to<W: StoryTeller>(natives: &mut Natives<W>) {
    natives
        .class::<Keyword>()
        .method("SendStoryEvent", send_story_event)
        .method("SendStoryEventAndWait", send_story_event_and_wait);
}

type Place = Option<Object<Location>>;
type Reference = Option<Object<ObjectReference>>;

/// `Function SendStoryEvent(Location akLoc = None, ObjectReference akRef1 = None, ObjectReference akRef2 = None, int
/// aiValue1 = 0, int aiValue2 = 0) native`
#[expect(clippy::too_many_arguments, reason = "scripts give all of them")]
fn send_story_event<W: StoryTeller>(
    call: &mut Call<'_>,
    world: &mut W,
    keyword: Object<Keyword>,
    place: Place,
    first: Reference,
    second: Reference,
    first_value: u32,
    second_value: u32,
) {
    if can_tell(call, world)
        && let Some(event) = event(keyword, place, [first, second], [first_value, second_value])
    {
        world.tell(event, None);
    }
}

/// `bool Function SendStoryEventAndWait(Location akLoc = None, ObjectReference akRef1 = None, ObjectReference akRef2 =
/// None, int aiValue1 = 0, int aiValue2 = 0) native`. It gives whether a quest began.
#[expect(clippy::too_many_arguments, reason = "scripts give all of them")]
fn send_story_event_and_wait<W: StoryTeller>(
    call: &mut Call<'_>,
    world: &mut W,
    keyword: Object<Keyword>,
    place: Place,
    first: Reference,
    second: Reference,
    first_value: u32,
    second_value: u32,
) -> Option<Waiting<bool>> {
    let waiting = call.waiting();
    if can_tell(call, world) {
        world.tell(event(keyword, place, [first, second], [first_value, second_value])?, Some(waiting));
    } else {
        world.requests().push(waiting.done(false));
    }
    Some(waiting)
}

fn can_tell(call: &mut Call<'_>, world: &impl StoryTeller) -> bool {
    let has_begun = world.has_begun();
    if !has_begun {
        call.complain(Severity::Error, "Cannot SendStoryEvent before start up quests have been initialized.");
    }
    has_begun
}

fn event(keyword: Object<Keyword>, place: Place, references: [Reference; 2], values: [u32; 2]) -> Option<ScriptEvent> {
    let references = references.map(|reference| reference.and_then(number));
    Some(ScriptEvent { keyword: link(Some(keyword))?, place: link(place), references, values })
}
