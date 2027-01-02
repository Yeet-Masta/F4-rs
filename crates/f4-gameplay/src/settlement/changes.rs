//! What follows when a thing of a settlement gets power or loses it, breaks, or is repaired.

use super::handling::Life;

/// How much of a resource a thing gives now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ResourceChange {
    /// So much more damage to the actor value.
    Lose(f32),
    /// So much of the damage is undone, or all of it if there is less.
    Regain(f32),
}

/// How a thing that can break has changed. Both can be true: a script can say that something is broken that looks whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Damaged {
    /// Whether it is of no use until it is repaired.
    pub is_broken: bool,
    /// Whether it looks whole again.
    pub is_mended: bool,
}

impl Damaged {
    /// What a change of the destruction stage means for the settlement, if anything. `needs_repair` is what
    /// [`Item::needs_repair`](super::handling::Item::needs_repair) says now, and the stages count from 0, which is
    /// whole.
    pub fn of_stages(needs_repair: bool, before: u32, now: u32) -> Option<Self> {
        let is_mended = now == 0 && before > 0;
        (needs_repair || is_mended).then_some(Self { is_broken: needs_repair, is_mended })
    }

    /// What becomes of a resource that the thing gives. `base` is what it gives if it is whole, and `damage` what is
    /// lost of that, which is 0 or less.
    pub fn resource(self, base: f32, damage: f32) -> Option<ResourceChange> {
        /// More than is lost is given back, so that nothing stays lost by rounding.
        const MARGIN: f32 = 1.0;
        if base == 0.0 {
            None
        } else if self.is_broken && damage == 0.0 {
            Some(ResourceChange::Lose(base))
        } else {
            (self.is_mended && damage < 0.0).then_some(ResourceChange::Regain(MARGIN - damage))
        }
    }
}

/// What becomes of a resource that a turret or another machine gives, when it starts or stops to live.
///
/// As in the original, one that breaks twice loses twice as much, and gets back only half of that.
pub fn machine_resource_after(has_health: bool, base: f32) -> Option<ResourceChange> {
    (base != 0.0).then_some(if has_health { ResourceChange::Regain(base) } else { ResourceChange::Lose(base) })
}

/// What is done for a thing that got power or lost it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PowerStep {
    /// Tell scripts, and then let its animations go to the event `Powered` or `Unpowered`.
    Tell,
    /// Let people find their way around it anew, as it can open and close.
    UpdateWays,
    /// Switch its light, if it has one.
    SwitchLight,
    /// Wake it up, or let it sleep.
    SwitchMachine,
}

/// What is done for a thing that got power or lost it. Those that do not use power only have their light switched.
pub fn after_power(uses_power: bool, life: Life) -> Vec<PowerStep> {
    let mut steps = Vec::new();
    if uses_power {
        steps.push(PowerStep::Tell);
        if life == Life::Thing {
            steps.push(PowerStep::UpdateWays);
        }
    }
    steps.push(PowerStep::SwitchLight);
    if uses_power && matches!(life, Life::Turret { has_health: true, .. }) {
        steps.push(PowerStep::SwitchMachine);
    }
    steps
}

/// The event that the animations of a thing go to when it is new or repaired, by its keywords
/// `WorkshopStartPoweredOnObject` and `WorkshopStartPoweredOffObject`.
pub fn first_animation(starts_on: bool, starts_off: bool) -> Option<&'static str> {
    if starts_on { Some("Powered") } else { starts_off.then_some("TurnOff") }
}

/// Whether people can walk through a thing, such as a door that only opens with power.
pub fn is_passable(uses_power: bool, is_powered: bool, is_open: bool) -> bool {
    if uses_power { is_powered } else { is_open }
}

/// What is done to repair a thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RepairStep {
    /// Give it all its health back, and the model that it had.
    Restore,
    /// Let a machine live again that had no health left.
    Revive,
    /// Wake a machine up if it has power, and let it sleep if it has none.
    SwitchMachine,
    /// Let a machine give its resources again, as [`machine_resource_after`] says.
    RegainResources,
    /// Tell the thing and its workbench that it is repaired.
    Tell,
    /// Let its animations begin anew with the event `Reset`, and then with that of [`first_animation`].
    Animate,
    /// Have the resources of the settlement added up again soon.
    AddUpResources,
}

/// A thing that is repaired.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Repaired {
    /// Whether it lives.
    pub life: Life,
    /// Whether it uses power.
    pub uses_power: bool,
    /// Whether it is linked to a workbench.
    pub is_in_settlement: bool,
    /// Whether the reference has the flag `0x0100_0000`. It is not known what that means. The resources of the
    /// settlement are not added up for such a thing.
    pub has_unknown_flag: bool,
}

/// What is done to repair a thing, in this order.
pub fn repair(thing: &Repaired) -> Vec<RepairStep> {
    let mut steps = vec![RepairStep::Restore];
    if let Life::Turret { has_health: false, .. } = thing.life {
        steps.push(RepairStep::Revive);
        if thing.uses_power {
            steps.push(RepairStep::SwitchMachine);
        }
        steps.push(RepairStep::RegainResources);
    }
    if thing.is_in_settlement {
        steps.push(RepairStep::Tell);
    }
    steps.push(RepairStep::Animate);
    if thing.is_in_settlement && !thing.has_unknown_flag {
        steps.push(RepairStep::AddUpResources);
    }
    steps
}

/// What follows in the whole settlement when one of its things changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FollowUp {
    /// Change each resource that the thing gives, as [`Damaged::resource`] or [`machine_resource_after`] says.
    ChangeResources,
    /// Let power flow anew with [`Network::refresh`](super::power::Network::refresh). Not while a save is loaded.
    RefreshPower,
    /// Remember that the workbench belongs in the next save.
    KeepInSaves,
    /// Have the resources added up again soon.
    AddUpResources,
    /// Let terminals open doors through the wires that there are, as [`establish`](super::terminals::establish) says.
    LinkTerminals,
    /// Work out anew what the menu shows about [power](super::resources::PowerRating).
    RatePower,
}

/// Whether the settlement has to know that something was opened or closed, because it lets power through or stops it.
pub fn is_switched(is_switch: bool, is_in_settlement: bool, needs_repair: bool) -> bool {
    is_switch && is_in_settlement && !needs_repair
}

/// What follows when a switch was opened or closed.
pub fn after_switch() -> Vec<FollowUp> {
    vec![FollowUp::RefreshPower, FollowUp::KeepInSaves, FollowUp::AddUpResources, FollowUp::LinkTerminals]
}

/// What follows when a thing of a settlement broke or is whole again. `gives_power` is whether it is made to give power,
/// through wires or without them.
pub fn after_damage(gives_power: bool) -> Vec<FollowUp> {
    let mut steps = vec![FollowUp::ChangeResources];
    steps.extend(after_switch());
    if gives_power {
        steps.extend([FollowUp::RatePower, FollowUp::AddUpResources]);
    }
    steps
}

/// What follows when somebody in a settlement lost all health or got some back. Only machines give resources by
/// themselves.
pub fn after_life(life: Life) -> Vec<FollowUp> {
    match life {
        Life::Turret { .. } => vec![FollowUp::ChangeResources, FollowUp::AddUpResources],
        Life::Thing | Life::Alive | Life::Dead => Vec::new(),
    }
}
