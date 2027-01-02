//! A scene as it is played.

use f4_forms::{
    Forms, Link,
    condition::Conditions,
    quest::Quest,
    scene::{Action, Phase, Scene, SceneActor},
};

/// A [`Scene`] with what it takes from its template.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// The scene.
    pub scene: Link<Scene>,
    /// The quest that it belongs to.
    pub quest: Option<Link<Quest>>,
    /// Who takes part. With a template, those of the template.
    pub actors: Vec<SceneActor>,
    /// Its own phases, and behind them some of the template.
    pub phases: Vec<Phase>,
    /// What the actors do in these.
    pub actions: Vec<Action>,
    /// When it can be repeated, if [`repeats`](Self::repeats).
    pub conditions: Conditions,
    /// Whether it begins anew when it is over.
    pub repeats: bool,
    /// Whether its quest ends with it.
    pub stops_quest: bool,
    /// Whether the player talks in it.
    pub is_with_player: bool,
    /// Whether it goes on if the player walks away.
    pub holds_player: bool,
    /// Whether it is a talk between two people that begins on its own, when both have time.
    pub is_small_talk: bool,
    /// Whether its actors can leave it for another scene, and its lines are left out if nobody hears them.
    pub is_interruptible: bool,
    /// Whether the camera can follow those who talk.
    pub has_camera: bool,
    /// How far the player can go away before it ends, or 0 for what is usual.
    pub max_distance: f32,
    /// The stages that the quest gets when it begins and when it ends.
    pub quest_stages: [Option<u16>; 2],
}

/// The event that begins quests with small talks.
const SMALL_TALK: [u8; 4] = *b"ADIA";

/// Flags of scenes.
const STOPS_QUEST: u32 = 0x2;
const REPEATS: u32 = 0x8;
const IS_WITH_PLAYER: u32 = 0x20;
const HOLDS_PLAYER: u32 = 0x40;
const IS_INTERRUPTIBLE: u32 = 0x10;
/// The camera does not follow in a scene with the player, or follows in another one.
const SWAPS_CAMERA: u32 = 0x800;

/// The phase is for when the player has walked away.
pub(super) const IS_FOR_WALK_AWAY: u16 = 0x1;
/// The scripts for its end do not run if another scene takes over.
pub(super) const KEEPS_QUIET: u16 = 0x2;
/// Scenes with this one as their template have the phase too.
const IS_INHERITED: u16 = 0x4;

/// A flag of actors, who need not be there for the scene to go on.
const IS_OPTIONAL: u32 = 0x2;

/// The number of a stage in a record, unless it stands for none.
pub(super) fn stage(number: u16) -> Option<u16> {
    Some(number).filter(|&number| number != u16::MAX)
}

impl Plan {
    /// The plan for a scene, or nothing if there is no such scene.
    pub fn new(forms: &Forms, scene: Link<Scene>) -> Option<Self> {
        let mut plan = Self::own(forms, scene)?;
        // A template can have a template itself. The original never ends if they lead back to each other.
        let mut seen = vec![scene];
        let mut templates = Vec::new();
        let mut next = forms.get(scene)?.data.template;
        while let Some(template) = next.filter(|next| !seen.contains(next)) {
            seen.push(template);
            let Some(form) = forms.get(template) else { break };
            templates.push(Self::own(forms, template)?);
            next = form.data.template;
        }
        if let Some(first) = templates.first() {
            plan.holds_player = first.holds_player;
            plan.max_distance = first.max_distance;
        }
        // What the last one gives to the others comes first.
        let root = templates.into_iter().rev().reduce(|template, mut heir| {
            heir.inherit(&template);
            heir
        });
        if let Some(template) = root {
            plan.inherit(&template);
        }
        Some(plan)
    }

    fn own(forms: &Forms, scene: Link<Scene>) -> Option<Self> {
        let Scene { quest, flags, actors, phases, actions, conditions, max_distance, quest_stages, .. } =
            forms.get(scene)?.data.clone();
        let event = quest.and_then(|quest| forms.get(quest)?.data.event);
        let is_small_talk = event == Some(SMALL_TALK);
        Some(Self {
            scene,
            quest,
            actors,
            phases,
            actions,
            conditions,
            repeats: flags & REPEATS != 0,
            stops_quest: flags & STOPS_QUEST != 0,
            is_with_player: flags & IS_WITH_PLAYER != 0,
            holds_player: flags & HOLDS_PLAYER != 0,
            is_small_talk,
            is_interruptible: is_small_talk || flags & IS_INTERRUPTIBLE != 0,
            has_camera: (flags & IS_WITH_PLAYER != 0) != (flags & SWAPS_CAMERA != 0),
            max_distance,
            quest_stages: quest_stages.map(stage),
        })
    }

    /// Takes the actors of a template, and the phases that it gives to others with all that is done in them.
    fn inherit(&mut self, template: &Self) {
        const BOTH: u16 = IS_FOR_WALK_AWAY | IS_INHERITED;

        self.actors.clone_from(&template.actors);
        self.has_camera ^= self.is_with_player != template.is_with_player;
        self.is_with_player = template.is_with_player;
        for (number, phase) in (0_u16..).zip(&template.phases).filter(|(_, phase)| phase.flags & BOTH == BOTH) {
            // Actions cannot name a phase behind this.
            let Ok(new) = u16::try_from(self.phases.len()) else { return };
            self.phases.push(phase.clone());
            let in_phase = template.actions.iter().filter(|action| is_in_phase(action, usize::from(number)));
            // They have no numbers of their own.
            let taken =
                in_phase.map(|action| Action { number: 0, first_phase: new, last_phase: new, ..action.clone() });
            self.actions.extend(taken);
        }
    }

    /// Somebody who takes part.
    pub(super) fn actor(&self, actor: u32) -> Option<&SceneActor> {
        self.actors.iter().find(|other| other.alias == actor)
    }

    /// Whether the scene can go on without somebody.
    pub fn is_optional(&self, actor: u32) -> bool {
        self.actor(actor).is_some_and(|actor| actor.flags & IS_OPTIONAL != 0)
    }
}

/// Whether an action is done in a phase.
pub(super) fn is_in_phase(action: &Action, phase: usize) -> bool {
    (usize::from(action.first_phase)..=usize::from(action.last_phase)).contains(&phase)
}
