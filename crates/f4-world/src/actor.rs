//! What is different about one actor than about others with the same base.

use f4_forms::{Link, combat::CombatStyle, faction::Faction, voice::VoiceType};

/// What records, scripts and the game say about one actor, and not about who they are.
///
/// What they are doing, feel or suffer from is not here. The parts of the game that know about it have tables with
/// the same keys.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Actor {
    /// How strong they are for their place, if they come from a leveled list, as in
    /// [`Placed::level_choice`](f4_forms::placed::Placed::level_choice).
    pub level_choice: Option<u32>,
    /// Whether nothing can hurt them.
    pub is_ghost: bool,
    /// Whether they cannot die, if that is not as their base says.
    pub is_essential: Option<bool>,
    /// Whether only the player can kill them, if that is not as their base says.
    pub is_protected: Option<bool>,
    /// How they fight, if not as their base says.
    pub combat_style: Option<Link<CombatStyle>>,
    /// The least and the greatest distance from which they shoot, if somebody said so.
    pub shooting_distance: Option<[f32; 2]>,
    /// Their voice, if not that of their base.
    pub voice: Option<Link<VoiceType>>,
    /// Factions that they joined, left or have another rank in. The rank is -1 if they left.
    pub faction_ranks: Vec<(Link<Faction>, i8)>,
    /// The faction that hears of crimes against them.
    pub crime_faction: CrimeFaction,
}

/// The faction that hears of crimes against an [`Actor`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CrimeFaction {
    /// That of their base.
    #[default]
    AsBase,
    /// None.
    Nobody,
    /// Another one.
    Other(Link<Faction>),
}
