//! Functions of `ObjectReference`: everything that has a place in the world.
//!
//! The functions work on any part of the game that says what they need, each file with a trait for that:
//!
//! | File | Functions | Trait |
//! |---|---|---|
//! | [`activity`] | What goes on with something: talking, scenes, places of furniture, mass | [`Activity`](activity::Activity) |
//! | [`keywords`] | What something is: its base, keywords, and what it is for in its location | [`Labels`](keywords::Labels) |
//! | [`links`] | What belongs to something, and what is near it | [`Links`](links::Links) |
//! | [`usage`] | Using, opening and locking | [`Usage`](usage::Usage) |
//! | [`values`] | Actor values | [`Values`](values::Values) |
//!
//! All of them build on [`Things`], which lends out what is stored about things.
//!
//! A thing whose cell is not loaded has no place here. Functions do nothing with it, and give what they give where
//! there is nothing.

pub mod activity;
pub mod keywords;
pub mod links;
pub mod usage;
pub mod values;

use f4_forms::{FormId, Forms, Link, keyword::Keyword, message::Message};
use f4_save::ReferenceChanges;
use f4_script::{Call, Class, Handle, Natives, Object, Surroundings, native::Severity};
use f4_world::{Reference as Thing, ReferenceKey, References, cells::Cells, places::locations::Locations};
use slotmap::SecondaryMap;

use self::{
    activity::Activity,
    keywords::{KeywordChanges, Labels},
    links::Links,
    usage::Usage,
    values::Values,
};

/// `Scriptname ObjectReference extends Form Native Hidden`
pub enum ObjectReference {}

impl Class for ObjectReference {
    const NAME: &'static str = "ObjectReference";
}

/// Classes that functions here take or give. What each can do stands in the file of the class.
mod classes {
    use f4_script::Class;

    macro_rules! classes {
        ($($name:ident)*) => {$(
            pub enum $name {}

            impl Class for $name {
                const NAME: &'static str = stringify!($name);
            }
        )*};
    }
    classes! { Actor ActorValue Form FormList Keyword Location LocationRefType Message Scene VoiceType }
}

/// Something in the world, as scripts name it.
type Reference = Object<ObjectReference>;

/// What scripts changed about things, as far as nothing else knows of it.
#[derive(Clone, Debug, Default)]
pub struct Marks {
    /// Keywords that things have or lack other than their base says.
    pub keywords: SecondaryMap<ReferenceKey, KeywordChanges>,
    /// Keywords for which nobody comes to something, although it attracts people with them.
    pub ignored_attractions: SecondaryMap<ReferenceKey, Vec<Link<Keyword>>>,
    /// Messages whose titles the crosshair shows in the place of what one usually does with something.
    pub use_texts: SecondaryMap<ReferenceKey, Link<Message>>,
}

impl Marks {
    /// Forgets everything about something that is not in the world any more.
    pub fn remove(&mut self, key: ReferenceKey) {
        // All of them, so that a new one cannot be forgotten.
        let Self { keywords, ignored_attractions, use_texts } = self;
        keywords.remove(key);
        ignored_attractions.remove(key);
        use_texts.remove(key);
    }
}

/// What is stored about things, to change it.
#[derive(Debug)]
pub struct Parts<'a> {
    /// What the plugins say.
    pub forms: &'a Forms,
    /// What is in the world.
    pub references: &'a mut References,
    /// The cells that it is in.
    pub cells: &'a mut Cells,
    /// What is different about locations than their records say.
    pub locations: &'a mut Locations,
    /// What scripts changed.
    pub marks: &'a mut Marks,
}

/// A part of the game that has things in it.
pub trait Things: Surroundings + 'static {
    /// What the plugins say.
    fn forms(&self) -> &Forms;

    /// What is in the world.
    fn references(&self) -> &References;

    /// The cells that it is in.
    fn cells(&self) -> &Cells;

    /// What scripts changed.
    fn marks(&self) -> &Marks;

    /// All of these, to change them.
    fn parts(&mut self) -> Parts<'_>;
}

/// Adds the functions of this class that say or change what something is like.
pub fn add_to<W: Activity + Labels + Links + Usage + Values>(natives: &mut Natives<W>) {
    activity::add_to(natives);
    keywords::add_to(natives);
    links::add_to(natives);
    usage::add_to(natives);
    values::add_to(natives);
}

/// The flag of something that is deleted, and only still there until nobody needs it.
const IS_DELETED: u32 = 1 << 5;

/// The number of a form or a reference.
fn number<K>(object: Object<K>) -> Option<FormId> {
    match object.handle {
        Handle::Form(form) => Some(form),
        Handle::Alias { .. } | Handle::Item { .. } | Handle::Effect { .. } | Handle::InputLayer(_) => None,
    }
}

/// The form that a script gave, if it gave one.
fn link<K, T>(object: Option<Object<K>>) -> Option<Link<T>> {
    number(object?).map(Link::new)
}

/// What scripts get for a form or a reference.
fn object<K>(form: FormId) -> Object<K> {
    Object::new(Handle::Form(form))
}

/// Where something is in the world.
fn find(world: &impl Things, thing: Reference) -> Option<ReferenceKey> {
    world.references().key(number(thing)?)
}

/// What scripts get for something in the world.
fn known<K>(world: &impl Things, key: ReferenceKey) -> Option<Object<K>> {
    world.references().get(key).map(|thing| object(thing.id()))
}

/// What is known about something in the world.
fn details(world: &impl Things, thing: Reference) -> Option<&Thing> {
    world.references().get(find(world, thing)?)
}

/// Notes that something has to be saved that only scripts change.
fn note_change(world: &mut impl Things, key: ReferenceKey) {
    if let Some(thing) = world.parts().references.get_mut(key) {
        thing.changes |= ReferenceChanges::GAME_ONLY;
    }
}

/// Writes into the log that something is wrong with a thing.
fn complain_about(call: &mut Call<'_>, world: &impl Things, handle: Handle, text: &str) {
    call.complain(Severity::Error, format!("{}: {text}.", world.describe(Some(handle))));
}
