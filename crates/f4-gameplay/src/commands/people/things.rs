//! Commands about what people have and wear, and about leveled lists.

use f4_forms::{FormType, equipment::Ammo, leveled::LeveledItem};
use f4_world::ActorKey;

use super::{Asked, DONE, Deed, FormId, Known, Outcome, Society, deeds::Notice, do_all};

pub(super) fn carry_out(world: &mut impl Society, asked: Asked<'_>) -> Option<Outcome> {
    Some(match asked.name() {
        "AddItem" => add(world, asked),
        "RemoveItem" => remove(world, asked),
        "Drop" => match asked.about {
            Some(who) => do_all(world, [Deed::Drop { who, what: asked.form(0), count: asked.whole(1) }]),
            None => DONE,
        },
        "RemoveAllItems" => match asked.about {
            Some(from) => {
                let to = asked.reference(0, world);
                let keeps_owners = asked.is_not_0(1);
                do_all(world, [Deed::MoveAllItems { from, to, keeps_owners }, Deed::UpdateQuestTargets(from)])
            }
            None => DONE,
        },
        "DuplicateAllItems" => {
            let to = asked.reference(0, world);
            do_all(world, asked.about.map(|from| Deed::CopyAllItems { from, to }))
        }
        "ResetInventory" => reset(world, asked),
        "EquipItem" => equip(world, asked),
        "UnequipItem" => unequip(world, asked),
        "UnequipItemSlot" => {
            let slot = asked.whole(0).cast_unsigned();
            do_all(world, asked.about.map(|who| Deed::UnequipSlot { who, slot }))
        }
        "SetItemValue" => set_worth(world, asked),
        "OpenActorContainer" => open(world, asked),
        "AddFormToLeveledList" => add_to_list(world, asked),
        "RevertLeveledList" => revert_list(world, asked),
        _ => return None,
    })
}

fn add(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let to = asked.about_or_player(world)?;
    let Some(what) = asked.found(0) else { return DONE };
    let typed = asked.whole_or(1, 1);
    // How often something is taken from a leveled list has 16 bits.
    let count = if what.kind == LeveledItem::TAG { (typed as u16).into() } else { typed };
    if count == 0 {
        return DONE;
    }
    do_all(world, [Deed::AddItems { to, what: what.id, count, is_silent: asked.whole(2) == 1 }])
}

fn remove(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some((from, form)) = asked.about.zip(asked.form(0)) else { return DONE };
    let count = asked.whole_or(1, 1);
    for what in world.things_meant(from, form)? {
        match world.actor(from) {
            Some(who) => take_away(world, who, what, count)?,
            None => do_all(world, [Deed::RemoveItems { from, what, count }])?,
        };
    }
    DONE
}

/// Takes from an actor what they have, but not more. What they wear they take off before.
fn take_away(world: &mut impl Society, who: ActorKey, what: FormId, count: i32) -> Outcome {
    let from = world.reference_of(who);
    let carried = i32::try_from(world.carried(from, what)?).unwrap_or(i32::MAX);
    let count = count.min(carried);
    let was_worn = world.wears(who, what)?;
    let gets_dressed = was_worn && who != world.player()? && world.is_processed(who)? && world.has_model(from)?;
    if was_worn {
        world.do_deed(Deed::SetFixed { who, what, is_fixed: false })?;
    }
    if count <= 0 {
        return DONE;
    }
    if was_worn {
        world.do_deed(Deed::DispelFrom { who, what })?;
    }
    world.do_deed(Deed::RemoveItems { from, what, count })?;
    if gets_dressed {
        world.do_deed(Deed::ReplaceWorn(who))?;
    }
    DONE
}

fn reset(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(what) = asked.about else { return DONE };
    let is_seen = world.actor(what).is_some() && world.is_cell_loaded(what)?;
    world.do_deed(Deed::ResetItems(what))?;
    if is_seen {
        world.do_deed(Deed::ReloadModel(what))?;
    }
    DONE
}

fn equip(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some((who, what)) = asked.somebody(world).zip(asked.found(0)) else { return DONE };
    let is_fixed = asked.whole(1) > 0;
    let (carried, is_worn) = (world.carried(world.reference_of(who), what.id)?, world.wears(who, what.id)?);
    if is_worn {
        return do_all(world, [Deed::SetFixed { who, what: what.id, is_fixed }]);
    }
    if carried == 0 {
        world.do_deed(Deed::AddOne { to: who, what: what.id })?;
    }
    let count = if what.kind == Ammo::TAG { carried.max(1) } else { 1 };
    world.do_deed(Deed::Equip { who, what: what.id, count, is_fixed })?;
    tell_player(world, asked, who, what.id, Notice::Equipped)
}

fn unequip(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    /// A hand that stands for none.
    const ANY_HAND: i32 = 4;

    let Some((who, what)) = asked.somebody(world).zip(asked.form(0)) else { return DONE };
    if !world.wears(who, what)? {
        return DONE;
    }
    let (is_forbidden, hand) = (asked.whole(1) > 0, asked.whole_or(2, ANY_HAND).cast_unsigned());
    world.do_deed(Deed::SetFixed { who, what, is_fixed: false })?;
    world.do_deed(Deed::Unequip { who, what, hand, is_forbidden })?;
    tell_player(world, asked, who, what, Notice::Unequipped)
}

/// Shows the player what they wear now, unless one typed that they should not be told.
fn tell_player(world: &mut impl Society, asked: Asked<'_>, who: ActorKey, what: FormId, notice: Notice) -> Outcome {
    if who != world.player()? || asked.is_not_0(3) {
        return DONE;
    }
    do_all(world, [Deed::Announce { what, notice }, Deed::UpdatePlayersBody])
}

fn set_worth(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(what) = asked.about else { return DONE };
    let Some(base) = world.base(what) else { return DONE };
    if !world.has_worth(base)? {
        return DONE;
    }
    let caps = asked.whole(0);
    world.do_deed(Deed::SetWorth { base, caps })?;
    let name = world.name_of_base(what);
    world.print(format!("{name} has been set to a VALUE of {caps}"));
    DONE
}

/// Shows what somebody has who follows the player, or anybody if a 1 was typed.
fn open(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(who) = asked.somebody(world) else { return DONE };
    if asked.is_not_0(0) || world.is_teammate(who)? {
        world.do_deed(Deed::OpenItemsOf(who))?;
    }
    DONE
}

fn add_to_list(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some((list, what)) = asked.form(0).zip(asked.found(1)) else { return DONE };
    let count = asked.whole(3);
    if count == 0 {
        return DONE;
    }
    let line = match world.can_hold(list, what.kind)? {
        // The original also keeps only 16 bits of both numbers.
        Some(true) => {
            let (level, count) = (asked.whole(2) as u16, count as u16);
            world.do_deed(Deed::AddToList { list, what: what.id, level, count })?;
            "Form added.".to_owned()
        }
        Some(false) => {
            let name = world.name(list);
            format!("Leveled list {name} cannot hold forms of type {}.", what.kind)
        }
        None => no_list(world, list),
    };
    world.print(line);
    DONE
}

fn revert_list(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(list) = asked.form(0) else { return DONE };
    let line = if is_leveled_list(world, list)? {
        world.do_deed(Deed::RevertList(list))?;
        "Leveld list script changes removed.".to_owned()
    } else {
        no_list(world, list)
    };
    world.print(line);
    DONE
}

fn is_leveled_list(world: &impl Society, form: FormId) -> Known<bool> {
    Ok(world.can_hold(form, LeveledItem::TAG)?.is_some())
}

fn no_list(world: &impl Society, form: FormId) -> String {
    format!("Form {} is not a leveled list.", world.name(form))
}
