//! The running game as the console sees it.

mod knowledge;
mod people;
mod world;

use std::cell::Cell;

use f4_ai::{
    conditions::{Question, Scope, Signature, Surroundings},
    packages::inputs::Inputs,
};
use f4_core::name::Name;
use f4_formats::plugin::Tag;
use f4_forms::{
    FormId, FormType, Link,
    condition::Condition,
    furnishing::Container,
    global::Global,
    keyword::Keyword,
    leveled::LeveledCharacter,
    person::Person,
    placed::{PlacedObject, PlacedPerson},
    quest::Quest,
};
use f4_script::console::{self, Answer, Call, Forms, Found};
use f4_world::{ActorKey, Reference, ReferenceKey, cells::Place};
use glam::Vec3;

use super::{answers, object_types, state::Lent};
use crate::{
    Engine,
    conditions::{
        Function,
        people::{self as about_people, Player},
        world::{self as about_world, positions::Reach},
    },
    statistics::Statistics,
};

/// The running game, lent to the console for a line.
///
/// It answers everything that conditions and commands ask. Much of that is not known yet, as the part of the game is
/// missing that would know it. Then the command says so and fails, rather than to answer with something made up.
pub struct Running<'g> {
    /// Everything that scripts and menus can work on.
    pub engine: &'g mut Engine,
    /// What is outside of the world.
    pub files: &'g mut dyn Files,
    /// Parts of the game that only commands about people need, as far as they are there.
    pub people_parts: super::people::Parts<'g>,
    /// Whether a menu is open that stops the game. The console itself does not count.
    pub is_in_menu: bool,
    /// Parts of the game that [`Engine`] does not have yet, as far as somebody has them.
    pub lent: Lent<'g>,
    /// What else commands about the world work on.
    pub world_parts: super::world::Parts<'g>,
    /// What was printed, line by line.
    pub lines: Vec<String>,
    /// Whether somebody asked for what nobody knows yet.
    is_unknown: Cell<bool>,
}

/// The settings of the player, and the files in the folder of the game.
pub trait Files {
    /// The command `GetINISetting`.
    fn ini_setting(&self, name: &str) -> Answer;

    /// The command `SetINISetting`. Gives back what the console prints.
    fn set_ini_setting(&mut self, name: &str, value: &str) -> Vec<String>;

    /// The text of a batch file with this path from the folder of the game, if there is one.
    fn batch_file(&mut self, path: &str) -> Option<String>;

    /// Adds lines to the end of a file with this name that is for the player to read. Gives whether it is written: without
    /// a folder for such files, it is not.
    fn add_to_file(&mut self, _name: &str, _lines: &str) -> bool {
        false
    }

    /// The command `RefreshINI`: reads the files with settings again. Gives back why that did not work, or nothing at all
    /// if nobody can do it yet.
    fn refresh_settings(&mut self) -> Option<Result<(), String>> {
        None
    }

    /// The command `SaveIniFiles`: writes the settings into their files. Gives back the same.
    fn save_settings(&mut self) -> Option<Result<(), String>> {
        None
    }
}

/// Methods for what nobody knows yet, by their name, what they are asked with, and the type of their answer.
macro_rules! unknown {
    ($($fact:ident($($asked:ty),*) -> $answer:ty;)*) => {
        $(fn $fact(&self, $(_: $asked),*) -> $answer {
            self.unknown()
        })*
    };
}
use unknown;

impl<'g> Running<'g> {
    /// The number of the player in the world.
    pub(super) const PLAYER: FormId = FormId(0x14);

    /// Lends the game to the console.
    pub fn new(engine: &'g mut Engine, files: &'g mut dyn Files) -> Self {
        Self {
            engine,
            files,
            people_parts: super::people::Parts::default(),
            world_parts: super::world::Parts::default(),
            is_in_menu: false,
            lent: Lent::default(),
            lines: Vec::new(),
            is_unknown: Cell::new(false),
        }
    }

    /// Says that a command does nothing yet, and fails.
    pub fn not_there_yet(&mut self, call: &Call<'_>) -> Option<f32> {
        self.lines.push(format!("{} is not there yet.", call.command.name));
        None
    }

    /// An answer that means nothing, and a note that nobody knows the real one.
    fn unknown<T: Default>(&self) -> T {
        self.is_unknown.set(true);
        T::default()
    }

    fn thing(&self, reference: ReferenceKey) -> Option<&Reference> {
        self.engine.references.get(reference)
    }

    /// The type of what something is one of.
    fn type_of_base(&self, reference: ReferenceKey) -> Option<Tag> {
        self.engine.forms.type_of(self.thing(reference)?.base?.id)
    }

    /// The cell that something is in.
    fn place(&self, reference: ReferenceKey) -> Option<Place> {
        self.engine.cells.place(reference).or_else(|| self.unknown())
    }

    /// Something about a person from their record. What is no person has nothing of it.
    ///
    /// Who has parts of other people, or is one of a list, is somebody that is not chosen yet.
    fn of_person<T>(&self, whose: ReferenceKey, part: impl FnOnce(&Person) -> Option<T>) -> Option<T> {
        let base = self.thing(whose)?.base?;
        match self.engine.forms.people.get(base.id) {
            Some(person) if person.data.stats.from_templates == 0 => part(&person.data),
            Some(_) => self.unknown(),
            None if self.engine.forms.type_of(base.id) == Some(LeveledCharacter::TAG) => self.unknown(),
            None => None,
        }
    }

    /// The way from something to something else, if that can be reached.
    fn way(&self, from: ReferenceKey, to: ReferenceKey, reach: Reach) -> Option<Vec3> {
        let (one, other) = (self.thing(from)?, self.thing(to)?);
        if !reach.counts_disabled && (one.is_disabled() || other.is_disabled()) {
            return None;
        }
        let are_together = about_world::locations::Places::are_in_same_space(self, from, to);
        (reach.counts_other_spaces || are_together).then(|| other.position - one.position)
    }

    pub(super) fn function(id: u16) -> Option<Function<Self>> {
        about_people::function(id).or_else(|| about_world::function(id))
    }
}

impl Surroundings for Running<'_> {
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        self.engine.references.key(id)
    }

    fn actor(&self, reference: ReferenceKey) -> Option<ActorKey> {
        self.engine.references.actor(reference)
    }

    fn linked(&self, reference: ReferenceKey, label: Option<Link<Keyword>>) -> Option<ReferenceKey> {
        self.reference(self.engine.references.linked(reference, label)?.id)
    }

    fn global(&self, global: Link<Global>) -> f32 {
        let Engine { globals, calendar, forms, .. } = &*self.engine;
        globals.get(global, calendar, forms).unwrap_or_default()
    }

    fn signature(&self, condition: &Condition) -> Option<Signature> {
        let about_people = about_people::function::<Self>(condition.function).map(|function| function.signature);
        about_people.or_else(|| about_world::signature::<Self>(condition))
    }

    fn ask(&mut self, function: u16, question: &Question<'_>) -> Option<f32> {
        Self::function(function)?.ask(self, question)
    }

    unknown! {
        combat_target(ActorKey) -> Option<ReferenceKey>;
        killer(ActorKey) -> Option<ReferenceKey>;
        command_target() -> Option<ReferenceKey>;
        camera_subject() -> Option<ReferenceKey>;
        alias(Link<Quest>, u32) -> Option<ReferenceKey>;
        event_member(&Scope<'_>, u32) -> Option<ReferenceKey>;
        target_of_input(&Inputs, u8, Option<ReferenceKey>, Option<Link<Quest>>) -> Option<ReferenceKey>;
    }
}

impl Player for Running<'_> {
    fn player(&self) -> ActorKey {
        let player = self.reference(Self::PLAYER).and_then(|player| self.actor(player));
        player.unwrap_or_else(|| self.unknown())
    }
}

impl Forms for Running<'_> {
    fn named(&self, name: &str) -> Option<Found> {
        self.numbered(self.engine.forms.named(Name::new(name))?)
    }

    fn numbered(&self, id: FormId) -> Option<Found> {
        let in_world = self.reference(id).map(|reference| match self.actor(reference) {
            Some(_) => PlacedPerson::TAG,
            None => PlacedObject::TAG,
        });
        Some(Found { id, kind: in_world.or_else(|| self.engine.forms.type_of(id))? })
    }

    fn player(&self) -> Option<FormId> {
        self.reference(Self::PLAYER).map(|_| Self::PLAYER)
    }

    fn name_of(&self, form: FormId) -> String {
        self.engine.forms.name_of(form).map_or_else(String::new, |name| name.to_string())
    }

    fn is_interior(&self, cell: FormId) -> bool {
        self.engine.forms.cells.get(cell).is_some_and(|cell| cell.data.is_room())
    }

    fn is_map_marker(&self, reference: FormId) -> bool {
        self.reference(reference).is_some_and(|key| self.engine.references.extra.map_markers.contains_key(key))
    }

    fn has_container(&self, reference: FormId) -> bool {
        let base = self.reference(reference).and_then(|reference| self.type_of_base(reference));
        base.is_some_and(|base| [Container::TAG, Person::TAG, LeveledCharacter::TAG].contains(&base))
    }

    fn message(&self, message: FormId) -> String {
        let message = self.engine.forms.messages.get(message);
        message.and_then(|message| message.data.text.clone()).unwrap_or_default()
    }

    fn statistic(&self, name: &str) -> Option<String> {
        let all = Statistics::default();
        let found = all.numbers().iter().find(|number| number.name.eq_ignore_ascii_case(name));
        found.map(|number| number.name.to_string())
    }

    fn object_type(&self, name: &str) -> Option<u8> {
        object_types::number(name)
    }
}

impl console::World for Running<'_> {
    fn print(&mut self, line: &str) {
        self.lines.push(line.to_owned());
    }

    fn global(&self, global: FormId) -> f32 {
        Surroundings::global(self, Link::new(global))
    }

    fn set_global(&mut self, global: FormId, value: f32) {
        self.engine.globals.set(Link::new(global), value, &mut self.engine.calendar);
    }

    fn answer(&mut self, call: &Call<'_>) -> Option<Answer> {
        self.is_unknown.set(false);
        let answer = answers::answer(self, call);
        if self.is_unknown.take() {
            self.not_there_yet(call);
            return None;
        }
        answer
    }

    fn change_people(&mut self, call: &Call<'_>) -> Option<f32> {
        super::people::carry_out(self, call)
    }

    fn change_world(&mut self, call: &Call<'_>) -> Option<f32> {
        super::world::carry_out(self, call)
    }

    fn change_scripts(&mut self, call: &Call<'_>) -> Option<f32> {
        super::scripts::carry_out(self, call)
    }

    fn change_state(&mut self, call: &Call<'_>) -> Option<f32> {
        super::state::carry_out(self, call)
    }

    fn change_display(&mut self, call: &Call<'_>) -> Option<f32> {
        super::display::carry_out(self, call)
    }

    fn carry_out_empty(&mut self, call: &Call<'_>) -> Option<f32> {
        super::anew::carry_out(self, call)
    }

    fn references_around(&self) -> Vec<FormId> {
        let Engine { references, cells, .. } = &*self.engine;
        let is_loaded = |key| cells.place(key).is_some_and(|place| cells.nearby().is_loaded(place));
        let around = references.iter().filter(|&(key, _)| is_loaded(key)).map(|(_, reference)| reference.id());
        let mut around: Vec<_> = around.filter(|&id| id != Self::PLAYER).collect();
        around.sort_unstable();
        around
    }

    fn batch_file(&mut self, path: &str) -> Option<String> {
        self.files.batch_file(path)
    }

    fn is_time_for(&mut self, block: &Call<'_>) -> bool {
        match &*block.command.name {
            "GameMode" => !self.is_in_menu,
            _ => false,
        }
    }
}
