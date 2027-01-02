//! What follows when the player begins or stops to sneak.

use f4_world::ActorKey;

/// What the player's body does, as far as it matters for sneaking.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Posture {
    /// Whether they are told to sneak.
    pub sneaks: bool,
    /// Whether they swim.
    pub swims: bool,
    /// Whether they wear power armor, in which they walk under water.
    pub has_power_armor: bool,
    /// Whether they ride.
    pub rides: bool,
}

/// Something that follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SneakDeed {
    /// The body begins or stops to sneak.
    Sneak(bool),
    /// A follower looks for another package, as they may sneak as well.
    ChoosePackage(ActorKey),
    /// What can be done with the thing that the player looks at is found out again.
    TellPickedChanged,
    /// The HUD shows how hidden the player is.
    ShowMeter,
}

impl Posture {
    /// Whether the player really sneaks.
    pub fn is_sneaking(&self) -> bool {
        self.sneaks && (!self.swims || self.has_power_armor) && !self.rides
    }

    /// What follows if the player should sneak from now on, or not any more, in this order.
    pub fn sneak(&self, sneaks: bool, followers: &[ActorKey]) -> impl Iterator<Item = SneakDeed> {
        let followers = if sneaks == self.is_sneaking() { &[] } else { followers };
        std::iter::once(SneakDeed::Sneak(sneaks))
            .chain(followers.iter().copied().map(SneakDeed::ChoosePackage))
            .chain([SneakDeed::TellPickedChanged, SneakDeed::ShowMeter])
    }
}
