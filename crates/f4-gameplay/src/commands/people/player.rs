//! Commands that are only about the player.

use super::{Asked, DONE, Deed, Outcome, Society, deeds::Controls, do_all};

pub(super) fn carry_out(world: &mut impl Society, asked: Asked<'_>) -> Option<Outcome> {
    /// What `DisablePlayerControls` takes away if nothing else is typed.
    const USUAL: Controls = Controls::MOVE
        .union(Controls::FIGHT)
        .union(Controls::ACTIVATE)
        .union(Controls::VATS)
        .union(Controls::FAVORITES);

    let deed = match asked.name() {
        "EnablePlayerControls" => Deed::SetControls { controls: controls(asked, Controls::all()), are_on: true },
        "DisablePlayerControls" => Deed::SetControls { controls: controls(asked, USUAL), are_on: false },
        "SetPlayerAIDriven" => Deed::SetPlayerDriven(asked.is_not_0(0)),
        "SetPCSleepHours" => Deed::Sleep { hours: asked.whole(0) },
        "SetShowQuestItems" => Deed::SetShowsQuestItems(asked.whole(0) > 0),
        // These do nothing in the released game.
        "ScriptEffectElapsedSeconds" | "EssentialDeathReload" | "PreloadMagicEffect" => return Some(DONE),
        _ => return None,
    };
    Some(do_all(world, [deed]))
}

/// The controls for which something else than 0 is typed, and those of the usual ones that are left out.
fn controls(asked: Asked<'_>, usual: Controls) -> Controls {
    const IN_ORDER: [Controls; 10] = [
        Controls::MOVE,
        Controls::FIGHT,
        Controls::SWITCH_VIEW,
        Controls::LOOK,
        Controls::SNEAK,
        Controls::MENUS,
        Controls::ACTIVATE,
        Controls::JOURNAL,
        Controls::VATS,
        Controls::FAVORITES,
    ];
    let is_meant = |place: usize, control| asked.whole_or(place, usual.contains(control).into()) != 0;
    let meant = IN_ORDER.into_iter().enumerate().filter(|&(place, control)| is_meant(place, control));
    meant.map(|(_, control)| control).collect()
}
