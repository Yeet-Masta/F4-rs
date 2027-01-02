//! What the running game knows for commands that ask what no condition asks.

use f4_core::name::Name;
use f4_formats::plugin::Tag;
use f4_forms::{FormId, Link, draw::ChallengeSettings, faction::Faction, image::ImageModifier, quest::Quest};
use f4_script::console::Answer;
use f4_world::{ActorKey, Reference, ReferenceKey, cells::CellRecords, ownership::Who};

use super::{Running, unknown};
use crate::{
    commands::answers::{Crime, GameSetting, Knowledge},
    factions,
    quests::ObjectiveState,
};

impl Running<'_> {
    /// The number of the single actor to whom something belongs, as it says itself.
    pub(super) fn single_owner(&self, reference: ReferenceKey) -> Option<FormId> {
        match self.engine.references.extra.ownerships.get(reference)?.owner?.who {
            Who::Actor(owner) => Some(owner),
            Who::Base(_) => None,
        }
    }
}

impl Knowledge for Running<'_> {
    fn id(&self, reference: ReferenceKey) -> Option<FormId> {
        self.thing(reference).map(Reference::id)
    }

    fn name(&self, form: FormId) -> String {
        let forms = &self.engine.forms;
        let base = || self.engine.references.get(self.engine.references.key(form)?)?.base;
        let name = forms.name_of(form).or_else(|| forms.name_of(base()?.id));
        name.map_or_else(String::new, |name| name.to_string())
    }

    fn base(&self, reference: ReferenceKey) -> Option<FormId> {
        self.thing(reference)?.base.map(|base| base.id)
    }

    fn type_of_base(&self, reference: ReferenceKey) -> Option<Tag> {
        Running::type_of_base(self, reference)
    }

    fn is_always_there(&self, reference: ReferenceKey) -> bool {
        self.thing(reference).is_some_and(|thing| thing.flags & CellRecords::IS_ALWAYS_THERE != 0)
    }

    fn enable_parent(&self, reference: ReferenceKey) -> Option<ReferenceKey> {
        let references = &self.engine.references;
        references.key(references.extra.enabling.parent(reference)?.parent.id)
    }

    fn owner_in_world(&self, reference: ReferenceKey) -> Option<ReferenceKey> {
        self.engine.references.key(self.single_owner(reference)?)
    }

    fn has_single_owner(&self, reference: ReferenceKey) -> bool {
        self.single_owner(reference).is_some()
    }

    fn challenge(&self, difficulty: u32) -> f32 {
        let settings: ChallengeSettings = self.engine.forms.settings.group();
        match difficulty {
            0 => settings.easy,
            1 => settings.medium,
            2 => settings.hard,
            3 => settings.very_hard,
            _ => 1.0,
        }
    }

    fn liking(&self, faction: Link<Faction>, other: Link<Faction>) -> i32 {
        factions::liking(faction, other, &self.engine.forms)
    }

    fn take_pressed_button(&mut self, _: Option<FormId>) -> Option<u8> {
        // No command shows a box with buttons yet.
        None
    }

    fn game_setting(&self, name: &str) -> Option<GameSetting> {
        let settings = &self.engine.forms.settings;
        let name = Name::new(name);
        if let Some(text) = settings.text(name) {
            return Some(GameSetting::Text(text.to_owned()));
        }
        // What no plugin changes has the value that the code begins with. Nobody has a list of those.
        let Some(bits) = settings.bits(name) else { return self.unknown() };
        Some(match name.bytes().next() {
            Some(b'i' | b'I') => GameSetting::Whole(bits.cast_signed()),
            Some(b'f' | b'F') => GameSetting::Number(f32::from_bits(bits)),
            _ => GameSetting::Other,
        })
    }

    fn ini_setting(&self, name: &str) -> Answer {
        self.files.ini_setting(name)
    }

    unknown! {
        user(ReferenceKey) -> Option<ReferenceKey>;
        level_of_reference(ReferenceKey) -> u16;
        is_crime_known(u32, Crime) -> bool;
        seconds_of_sleep() -> u32;
        grabbed() -> Option<ReferenceKey>;
        has_to_run(ActorKey) -> bool;
        has_to_sneak(ActorKey) -> bool;
        is_processed(ActorKey) -> bool;
        package_target(ActorKey) -> Option<ReferenceKey>;
        bribe(ActorKey) -> u32;
        is_animated(ReferenceKey, Option<i32>) -> bool;
        objective(Link<Quest>, u32) -> Option<ObjectiveState>;
        is_picture_changed_by(Link<ImageModifier>) -> bool;
    }
}
