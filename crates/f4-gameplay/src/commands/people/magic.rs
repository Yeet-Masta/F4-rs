//! Commands about spells, perks, and what magic looks like.

use f4_forms::{
    FormType,
    magic::{Spell, SpellKind},
};
use f4_world::{ActorKey, ReferenceKey};

use super::{
    Asked, DONE, Deed, Known, Outcome, Society,
    deeds::{Look, Notice},
    do_all,
};

/// The left hand, as commands number what one casts with.
const LEFT: u32 = 0;
/// The right hand.
const RIGHT: u32 = 1;
/// What somebody casts at once, without a hand.
const AT_ONCE: u32 = 3;
/// The highest number.
const LAST_SOURCE: u32 = AT_ONCE;

pub(super) fn carry_out(world: &mut impl Society, asked: Asked<'_>) -> Option<Outcome> {
    Some(match asked.name() {
        "AddSpell" => add_spell(world, asked),
        "RemoveSpell" => remove_spell(world, asked),
        "Cast" => cast(world, asked),
        "CastImmediateOnSelf" => cast_on_self(world, asked),
        "DualCast" => cast_with_both_hands(world, asked),
        "InterruptCast" => do_all(world, asked.about.map(Deed::InterruptCasting)),
        "DispelAllSpells" => {
            let who = asked.somebody(world);
            do_all(world, who.map(Deed::DispelAll))
        }
        "EvaluateSpellConditions" => do_all(world, asked.about.map(Deed::CheckSpellConditions)),
        "SelectPlayerSpell" | "EquipSpell" => choose_spell(world, asked),
        "AddPerk" => add_perk(world, asked),
        "RemovePerk" => match asked.somebody(world).zip(asked.link(0)) {
            Some((who, perk)) => do_all(world, [Deed::RemovePerk { who, perk }]),
            None => DONE,
        },
        "PlayMagicShaderVisuals" | "PlayMagicEffectVisuals" | "PlayReferenceEffect" => show(world, asked),
        "StopMagicShaderVisuals" | "StopMagicEffectVisuals" | "StopReferenceEffect" => hide(world, asked),
        _ => return None,
    })
}

fn add_spell(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some((who, spell)) = asked.somebody(world).zip(asked.form(0)) else { return DONE };
    let is_player = who == world.player()?;
    let is_new = world.do_deed(Deed::AddSpell { who, spell })?;
    let (name, whose) = (world.name(spell), world.name_of_base(world.reference_of(who)));
    if !is_new {
        world.print(format!("Spell '{name}' not added to {whose}"));
        return DONE;
    }
    world.print(format!("Spell '{name}' added to {whose}"));
    if is_player {
        world.do_deed(Deed::Announce { what: spell, notice: Notice::Learned })?;
    }
    Ok(Some(1.0))
}

fn remove_spell(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some((who, spell)) = asked.somebody(world).zip(asked.form(0)) else { return DONE };
    let was_known = world.do_deed(Deed::RemoveSpell { who, spell })?;
    let (name, whose) = (world.name(spell), world.name_of_base(world.reference_of(who)));
    if was_known {
        world.print(format!("Spell '{name}' removed from {whose}"));
        Ok(Some(1.0))
    } else {
        world.print(format!("Spell '{name}' not found in {whose}"));
        DONE
    }
}

fn cast(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let source = asked.whole(2).cast_unsigned();
    let Some((who, spell)) = asked.somebody(world).zip(asked.form(0)).filter(|_| source <= LAST_SOURCE) else {
        return DONE;
    };
    if matches!(world.kind_of_magic(spell)?, Some(SpellKind::Disease | SpellKind::Ability | SpellKind::Addiction)) {
        return DONE;
    }
    let can_cast = can_cast(world, who, source)?;
    world.do_deed(Deed::ChooseSpell { who, spell: Some(spell), source })?;
    if can_cast {
        let at = asked.reference(1, world);
        world.do_deed(Deed::InterruptHand { who, source })?;
        world.do_deed(Deed::Cast { who, spell, source, at })?;
    }
    DONE
}

fn can_cast(world: &impl Society, who: ActorKey, source: u32) -> Known<bool> {
    Ok(world.can_cast_with(who, source)? && world.is_cell_loaded(world.reference_of(who))?)
}

/// Unlike [`cast`], this also lets something cast that is no actor.
fn cast_on_self(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some((by, spell)) = asked.about.zip(asked.form(0)) else { return DONE };
    if world.kind_of_magic(spell)? == Some(SpellKind::Ability) || !world.can_cast_at_once(by)? {
        return DONE;
    }
    let is_loaded = world.is_cell_loaded(by)?;
    world.do_deed(Deed::InterruptCastingAtOnce(by))?;
    if is_loaded {
        world.do_deed(Deed::CastOnSelf { by, spell })?;
    }
    DONE
}

/// The target that one types is lost in the original, so that nobody is aimed at.
fn cast_with_both_hands(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(who) = asked.somebody(world) else { return DONE };
    if who == world.player()? {
        return DONE;
    }
    let spell = asked.form(0);
    do_all(
        world,
        [
            Deed::InterruptCasting(world.reference_of(who)),
            Deed::ChooseSpell { who, spell, source: LEFT },
            Deed::ChooseSpell { who, spell, source: RIGHT },
            Deed::CastWithBothHands { who, at: None },
        ],
    )
}

/// `EquipSpell` names whom it is about, but gives the spell to the player, as in the original.
fn choose_spell(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let who = world.player()?;
    let whose = if asked.name() == "EquipSpell" {
        let Some(named) = asked.somebody(world) else { return DONE };
        world.name_of_base(world.reference_of(named))
    } else {
        "Player".to_owned()
    };
    let source = asked.whole(1).cast_unsigned();
    let Some(form) = asked.found(0).filter(|_| source <= LAST_SOURCE) else { return DONE };
    let spell = (form.kind == Spell::TAG).then_some(form.id);
    if let Some(spell) = spell {
        world.do_deed(Deed::EquipSpell { who, spell, source })?;
    }
    let hand = if source == LEFT { "Left" } else { "Right" };
    let name = spell.map_or_else(|| "NONE".to_owned(), |spell| world.name(spell));
    world.print(format!("{whose} {hand} Spell set to {name}"));
    DONE
}

fn add_perk(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some((who, perk)) = asked.somebody(world).zip(asked.link(0)) else { return DONE };
    world.do_deed(Deed::AddPerk { who, perk })?;
    let rank = world.perk_rank(who, perk)?;
    if rank != 0 {
        let (name, whose) = (world.name(perk.id), world.name_of_base(world.reference_of(who)));
        world.print(format!("Added Perk {name} to {whose} with rank {rank}"));
    }
    DONE
}

/// What one sees because of the effect or shader that was typed. Nothing if there is none.
fn look(world: &impl Society, asked: Asked<'_>) -> Known<Option<Look>> {
    Ok(match asked.name() {
        "PlayMagicShaderVisuals" | "StopMagicShaderVisuals" => Some(Look { shader: asked.form(0), ..Look::default() }),
        "PlayReferenceEffect" | "StopReferenceEffect" => match asked.link(0) {
            Some(effect) => Some(world.look_of_effect(effect)?),
            None => None,
        },
        _ => match asked.link(0) {
            Some(effect) => Some(world.look_of_magic(effect)?),
            None => None,
        },
    })
}

fn show(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    /// As long as nobody ends it.
    const FOREVER: f32 = -1.0;

    let on = asked.about_or_player(world)?;
    if !world.is_cell_loaded(on)? || !world.has_model(on)? {
        return DONE;
    }
    let Some(look) = look(world, asked)? else { return DONE };
    let seconds = asked.number_or(1, FOREVER);
    let toward = asked.reference(2, world).filter(|_| look.faces_target);
    let model = look.model.map(|model| Deed::ShowModel { on, model, seconds, toward, hangs: look.hangs });
    let shader = look.shader.map(|shader| Deed::ShowShader { on, shader, seconds, toward });
    do_all(world, model.into_iter().chain(shader))
}

fn hide(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let on = asked.about_or_player(world)?;
    let Some(look) = look(world, asked)? else { return DONE };
    let model = look.model.map(|model| Deed::HideModel { on, model });
    let shader = look.shader.map(|shader| Deed::HideShader { on, shader });
    do_all(world, model.into_iter().chain(shader))?;
    let what = match asked.name() {
        "StopMagicShaderVisuals" => "Shader effect".to_owned(),
        "StopReferenceEffect" => format!("Visual effect {}", world.name(asked.form(0).unwrap_or_default())),
        _ => "Visual effect".to_owned(),
    };
    let whose = name_or_reference(world, on);
    world.print(format!("{what} has been removed from {whose}"));
    DONE
}

fn name_or_reference(world: &impl Society, what: ReferenceKey) -> String {
    let name = world.name_of_base(what);
    if name.is_empty() { "reference".to_owned() } else { name }
}
