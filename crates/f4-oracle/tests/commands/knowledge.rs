//! Our side of what commands ask that no condition asks. Each answer is looked up under the same key as in the
//! [stand-ins](super::own) for the game.

use f4_ai::{
    conditions::{Question, Scope, Signature, Surroundings},
    packages::inputs::Inputs,
};
use f4_formats::plugin::Tag;
use f4_forms::{
    FormId, Link, condition::Condition, faction::Faction, global::Global, image::ImageModifier, keyword::Keyword,
    quest::Quest,
};
use f4_gameplay::{
    commands::answers::{Crime, GameSetting, Knowledge},
    conditions::people::Player,
    quests::ObjectiveState,
};
use f4_script::console::Answer;
use f4_world::{ActorKey, ReferenceKey};

use super::keys as key;
use crate::conditions_people::facts::{self, actor, below, reference, whether};

/// A made-up world that knows all this too.
pub struct Asking<W> {
    /// The world that conditions ask.
    pub world: W,
    /// The types of forms, by the game's own table.
    pub type_of: fn(u32) -> Option<Tag>,
    /// What something is one of.
    pub base_of: fn(u32) -> u32,
    /// The button that the player pressed and nobody asked about yet.
    pub pressed: Option<(u32, u8)>,
}

impl<W: Player> Asking<W> {
    fn number(&self, key: impl Into<ReferenceKey>) -> u32 {
        let key = key.into();
        facts::references().find(|&number| self.world.reference(FormId(number)) == Some(key)).unwrap()
    }

    fn optional(&self, key: Option<ActorKey>) -> u32 {
        key.map_or(0, |key| self.number(key))
    }

    fn key(&self, number: u32) -> Option<ReferenceKey> {
        self.world.reference(FormId(number))
    }

    fn whether(&self, key: usize, about: impl Into<ReferenceKey>) -> bool {
        whether(key, self.number(about), 0)
    }
}

impl<W: Player> Surroundings for Asking<W> {
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        self.world.reference(id)
    }

    fn actor(&self, reference: ReferenceKey) -> Option<ActorKey> {
        self.world.actor(reference)
    }

    fn linked(&self, whose: ReferenceKey, label: Option<Link<Keyword>>) -> Option<ReferenceKey> {
        self.key(reference(key::LINK, self.number(whose), label.map_or(0, |label| label.id.0)))
    }

    fn combat_target(&self, actor: ActorKey) -> Option<ReferenceKey> {
        self.world.combat_target(actor)
    }

    fn killer(&self, actor: ActorKey) -> Option<ReferenceKey> {
        self.world.killer(actor)
    }

    fn command_target(&self) -> Option<ReferenceKey> {
        self.world.command_target()
    }

    fn camera_subject(&self) -> Option<ReferenceKey> {
        self.world.camera_subject()
    }

    fn alias(&self, quest: Link<Quest>, alias: u32) -> Option<ReferenceKey> {
        self.world.alias(quest, alias)
    }

    fn event_member(&self, scope: &Scope<'_>, member: u32) -> Option<ReferenceKey> {
        self.world.event_member(scope, member)
    }

    fn target_of_input(
        &self,
        inputs: &Inputs,
        number: u8,
        person: Option<ReferenceKey>,
        quest: Option<Link<Quest>>,
    ) -> Option<ReferenceKey> {
        self.world.target_of_input(inputs, number, person, quest)
    }

    fn global(&self, global: Link<Global>) -> f32 {
        self.world.global(global)
    }

    fn signature(&self, condition: &Condition) -> Option<Signature> {
        self.world.signature(condition)
    }

    fn ask(&mut self, function: u16, question: &Question<'_>) -> Option<f32> {
        self.world.ask(function, question)
    }
}

impl<W: Player> Player for Asking<W> {
    fn player(&self) -> ActorKey {
        self.world.player()
    }
}

/// How strong a challenge is, by its number. None is 1, which is that of no challenge.
pub const CHALLENGES: [f32; 4] = [0.25, 0.5, 0.75, 1.5];

/// What the player can press, by the number of a world. Most of the time it is nothing.
pub fn pressed_button() -> Option<(u32, u8)> {
    let asker = reference(key::BUTTON, 0, 0);
    (asker != 0).then(|| (asker, below(key::BUTTON, 1, 0, 4) as u8))
}

/// The state of an objective, as the number that the game has for it, if there is one.
pub fn objective(quest: u32, number: u32) -> Option<u8> {
    whether(key::OBJECTIVE, quest, number).then(|| below(key::OBJECTIVE, quest, number ^ 0x100, 6) as u8)
}

/// The states of the animations that the model of something has, by their places. One that does not play has 0.
pub fn animations(about: u32) -> Option<[u32; 3]> {
    let state = |place| below(key::ANIMATIONS, about, place, 3).saturating_sub(1);
    whether(key::ANIMATIONS, about, 9).then(|| [1, 2, 3].map(state))
}

/// Whether somebody knows of a crime that was done to somebody, by somebody. If it is the victim who knows of it, that is
/// what conditions ask, which the world of people knows under its own key.
pub fn is_crime_known(crime: u32, [victim, criminal, witness]: [u32; 3]) -> bool {
    if witness == victim {
        return whether(key::CRIME, victim, criminal << 8 ^ crime);
    }
    whether(key::CRIME, crime << 16 | criminal, victim << 16 | witness)
}

impl<W: Player> Knowledge for Asking<W> {
    fn id(&self, reference: ReferenceKey) -> Option<FormId> {
        Some(FormId(self.number(reference)))
    }

    fn name(&self, form: FormId) -> String {
        form.to_string()
    }

    fn base(&self, reference: ReferenceKey) -> Option<FormId> {
        Some(FormId((self.base_of)(self.number(reference))))
    }

    fn type_of_base(&self, reference: ReferenceKey) -> Option<Tag> {
        (self.type_of)(self.number(reference))
    }

    fn is_always_there(&self, reference: ReferenceKey) -> bool {
        const IS_ALWAYS_THERE: u32 = 1 << 10;
        facts::bits(key::FLAGS, self.number(reference), 0) & IS_ALWAYS_THERE != 0
    }

    fn user(&self, about: ReferenceKey) -> Option<ReferenceKey> {
        self.key(reference(key::USER, self.number(about), 0))
    }

    fn enable_parent(&self, about: ReferenceKey) -> Option<ReferenceKey> {
        self.key(reference(key::ENABLE_PARENT, self.number(about), 0))
    }

    fn owner_in_world(&self, about: ReferenceKey) -> Option<ReferenceKey> {
        self.key(actor(key::OWNER, self.number(about), 0))
    }

    fn has_single_owner(&self, reference: ReferenceKey) -> bool {
        self.whether(key::HAS_OWNER, reference)
    }

    fn level_of_reference(&self, reference: ReferenceKey) -> u16 {
        below(key::LEVEL, self.number(reference), 0, 60) as u16
    }

    fn challenge(&self, difficulty: u32) -> f32 {
        CHALLENGES.get(difficulty as usize).copied().unwrap_or(1.0)
    }

    fn is_crime_known(&self, crime: u32, asked: Crime) -> bool {
        let [criminal, victim, witness] =
            [asked.criminal, asked.victim, asked.witness].map(|actor| self.optional(actor));
        is_crime_known(crime, [victim, criminal, witness])
    }

    fn liking(&self, faction: Link<Faction>, other: Link<Faction>) -> i32 {
        below(key::LIKING, faction.id.0, other.id.0, 100) as i32 - 50
    }

    fn seconds_of_sleep(&self) -> u32 {
        // Often exactly some hours, or a second more or less.
        below(key::SECONDS_OF_SLEEP, 0, 0, 9) * 3600 + below(key::SECONDS_OF_SLEEP, 1, 0, 3)
    }

    fn grabbed(&self) -> Option<ReferenceKey> {
        self.key(reference(key::GRABBED, facts::PLAYER, 0))
    }

    fn has_to_run(&self, actor: ActorKey) -> bool {
        facts::bits(key::STATE, self.number(actor), 77) >> 29 & 1 != 0
    }

    fn has_to_sneak(&self, actor: ActorKey) -> bool {
        facts::bits(key::STATE, self.number(actor), 77) >> 30 & 1 != 0
    }

    fn is_processed(&self, actor: ActorKey) -> bool {
        facts::bits(key::ACTOR_FLAGS, self.number(actor), 0) >> 1 & 1 != 0
    }

    fn package_target(&self, actor: ActorKey) -> Option<ReferenceKey> {
        self.key(reference(key::PACKAGE_TARGET, self.number(actor), 0))
    }

    fn bribe(&self, actor: ActorKey) -> u32 {
        below(key::BRIBE, self.number(actor), 0, 500)
    }

    fn is_animated(&self, reference: ReferenceKey, animation: Option<i32>) -> bool {
        let states = animations(self.number(reference)).unwrap_or_default();
        match animation {
            Some(place) => states[place as usize] != 0,
            None => states.iter().any(|&state| state != 0),
        }
    }

    fn objective(&self, quest: Link<Quest>, number: u32) -> Option<ObjectiveState> {
        use ObjectiveState as S;
        let states = [S::Dormant, S::Displayed, S::Completed, S::CompletedDisplayed, S::Failed, S::FailedDisplayed];
        objective(quest.id.0, number).map(|state| states[usize::from(state)])
    }

    fn is_picture_changed_by(&self, modifier: Link<ImageModifier>) -> bool {
        whether(key::MODIFIER, modifier.id.0, 0)
    }

    fn take_pressed_button(&mut self, about: Option<FormId>) -> Option<u8> {
        // For what is never saved, the original remembers the script and not the thing.
        const IS_TEMPORARY: u32 = 1 << 14;
        let is_saved = |asker| facts::bits(key::FLAGS, asker, 0) & IS_TEMPORARY == 0;
        let (_, button) = self.pressed.take_if(|(asker, _)| about == Some(FormId(*asker)) && is_saved(*asker))?;
        Some(button)
    }

    fn game_setting(&self, _: &str) -> Option<GameSetting> {
        unreachable!("settings have a test of their own")
    }

    fn ini_setting(&self, _: &str) -> Answer {
        unreachable!("settings have a test of their own")
    }
}
