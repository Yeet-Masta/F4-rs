//! Commands about how people look, and about their animations.

use super::{Asked, DONE, Deed, FAILED, Outcome, Society, deeds::Impact, do_all};

pub(super) fn carry_out(world: &mut impl Society, asked: Asked<'_>) -> Option<Outcome> {
    Some(match asked.name() {
        "SetActorAlpha" => set_visible(world, asked),
        "SetActorRefraction" => bend_light(world, asked),
        "MatchRace" => match_race(world, asked),
        "SetActorFullName" => set_name(world, asked),
        "ShowLooksMenu" => {
            let (who, mode) = (asked.reference(0, world), asked.whole(1).cast_unsigned());
            do_all(world, [Deed::OpenLooksMenu { who, mode }])
        }
        "PlayImpactEffect" => show_impact(world, asked),
        "SendAnimEvent" => send_event(world, asked),
        "RecvAnimEvent" => tell_event(world, asked),
        "SetAnimGraphVar" => set_variable(world, asked),
        "AddFaceAnimNote" => {
            world.print("Add Face Anim Note no longer supported".to_owned());
            DONE
        }
        _ => return None,
    })
}

fn set_visible(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(who) = world.actor(asked.about_or_player(world)?) else { return DONE };
    if !world.is_processed(who)? {
        return DONE;
    }
    let part = asked.number(0).clamp(0.0, 1.0);
    do_all(world, [Deed::SetVisible { who, part, fades: asked.is_not_0(1) }, Deed::UpdateVisible(who)])
}

fn bend_light(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    /// More does not make a difference.
    const MOST: f32 = 10.0;
    /// The original multiplies with this, as if the value was in percent, though it is between 0 and 1.
    const PERCENT: f32 = 0.01;

    let about = asked.about_or_player(world)?;
    let Some(who) = world.actor(about) else { return DONE };
    if !world.is_processed(who)? {
        return DONE;
    }
    let typed = asked.number(0);
    let strength = if typed > 0.0 { typed.min(MOST) } else { 0.0 };
    world.do_deed(Deed::SetBending { who, strength })?;
    let invisible = world.invisibility(who)?;
    if invisible > 0.0 && who == world.player()? {
        let [least, greatest] = world.strengths_of_invisibility()?;
        let strength = (1.0 - invisible * PERCENT) * (greatest - least) + least;
        do_all(world, [Deed::ShowWhole(who), Deed::Bend { who, strength: Some(strength) }])?;
    } else if strength > 0.0 {
        world.do_deed(Deed::Bend { who, strength: Some(strength) })?;
    } else {
        do_all(world, [Deed::Bend { who, strength: None }, Deed::UpdateVisible(who)])?;
    }
    let name = world.name_of_base(about);
    world.print(format!("{name} refraction has been set to {strength:.6}"));
    DONE
}

/// The one whom one names gets the race that they have already, and the body of the other one is made anew. So in the
/// original, nobody gets the race of somebody else.
fn match_race(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some((who, other)) = asked.somebody(world).zip(asked.actor(0, world)) else { return DONE };
    let race = world.race(other)?;
    if race == world.race(who)? {
        return DONE;
    }
    do_all(world, [Deed::SetRace { who: other, race }, Deed::MakeBodyAnew(who)])
}

fn set_name(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some((about, message)) = asked.about.zip(asked.form(0)) else { return DONE };
    let base = match world.actor(about) {
        Some(who) => Some(world.person(who)?.id),
        None => match world.base(about) {
            Some(base) if world.is_talking_activator(base)? => Some(base),
            _ => None,
        },
    };
    do_all(world, base.map(|base| Deed::SetName { base, message }))
}

fn show_impact(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    /// Straight down.
    const DIRECTION: [f32; 3] = [0.0, 0.0, -1.0];
    /// In game units.
    const LENGTH: f32 = 512.0;

    let from = match asked.about {
        Some(about) if world.has_physics(about)? => about,
        _ => {
            world.print("Unable to find the reference or the reference parent cell.".to_owned());
            return FAILED;
        }
    };
    let [x, y, z] = DIRECTION;
    let impact = Impact {
        from,
        impacts: asked.text(0).to_owned(),
        node: asked.text(1).to_owned(),
        direction: [asked.number_or(2, x), asked.number_or(3, y), asked.number_or(4, z)],
        length: asked.number_or(5, LENGTH),
        turns_with_node: asked.is_not_0(6),
        is_local: asked.is_not_0(7),
    };
    if world.do_deed(Deed::ShowImpact(impact))? {
        return DONE;
    }
    world.print("Unable to play the impact effect.".to_owned());
    FAILED
}

fn send_event(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let to = asked.about_or_player(world)?;
    let [event, file] = [0, 1].map(|place| asked.text(place).to_owned());
    if file.is_empty() {
        if !world.do_deed(Deed::SendAnimation { to, event })? {
            world.print("The event was not processed by the graph.".to_owned());
        }
        return DONE;
    }
    if !event.is_empty()
        && let Some(actor) = world.actor(to)
        && world.has_behavior(to)?
    {
        world.do_deed(Deed::SendAnimationFile { to: actor, event, file })?;
    }
    DONE
}

fn tell_event(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let of = asked.about_or_player(world)?;
    if !world.has_behavior(of)? {
        world.print("No reference selected or it has no animation graph manager.".to_owned());
        return DONE;
    }
    let [event, with] = [0, 1].map(|place| asked.text(place).to_owned());
    if !world.do_deed(Deed::TellAnimation { of, event, with })? {
        world.print("Unable to Call Notify properly for unspecified reason.".to_owned());
    }
    DONE
}

fn set_variable(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let of = asked.about_or_player(world)?;
    if !world.has_behavior(of)? {
        return DONE;
    }
    let name = asked.text(0);
    if world.is_variable_driven(of, name)? {
        world.print(format!("Data channel mapped to variable {name}. Value not set."));
        return DONE;
    }
    let word = |place| if place < asked.call.arguments.len() { asked.text(place) } else { "0" }.to_owned();
    let words = [1, 2, 3].map(word);
    if !world.do_deed(Deed::SetAnimationVariable { of, name: name.to_owned(), words })? {
        world.print(format!("Could not find variable or variable not using supported type ({name})"));
    }
    DONE
}
