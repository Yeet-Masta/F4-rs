//! Commands about quests and talk.

use f4_forms::{Link, quest::Quest};

use super::{
    Asked, DONE, Deed, Known, Outcome, Society,
    deeds::{ObjectiveNow, StageNow},
    do_all,
};
use crate::quests::ObjectiveState;

pub(super) fn carry_out(world: &mut impl Society, asked: Asked<'_>) -> Option<Outcome> {
    let quest = asked.link::<Quest>(0);
    let deed = match asked.name() {
        "StartQuest" | "StopQuest" => return Some(start_or_stop(world, asked)),
        "CompleteQuest" => quest.map(Deed::CompleteQuest),
        "ResetQuest" => return Some(reset(world, asked)),
        "CompleteAllObjectives" => quest.map(Deed::CompleteObjectives),
        "FailAllObjectives" => quest.map(Deed::FailObjectives),
        "SetQuestDelay" => quest.map(|quest| Deed::SetQuestDelay { quest, seconds: asked.number(1) }),
        "SetStage" => return Some(set_stage(world, asked)),
        "SetObjectiveCompleted" | "SetObjectiveDisplayed" | "SetObjectiveFailed" => {
            return Some(set_objective(world, asked));
        }
        "UpdateQuestInstanceGlobal" => return Some(update_text(world, asked)),
        "ShowQuestStages" => return Some(show_stages(world, asked)),
        "ShowQuestObjectives" => return Some(show_objectives(world, asked)),
        "AddTopic" => asked.form(0).map(Deed::AddTopic),
        "StartConversation" => return Some(talk(world, asked)),
        "SetTalkingActivatorActor" => return Some(set_voice(world, asked)),
        "ShowDialogSubtitles" | "ShowSubtitle" => Some(Deed::SetShowsAllWords(asked.is_not_0(0))),
        // These read what was typed, and do nothing with it.
        "StartRadioConversation" => None,
        "SetNPCRadio" => return Some(accept_station(world, asked)),
        _ => return None,
    };
    Some(do_all(world, deed))
}

/// Nothing is left of radios that people carry, but the command still fails without somebody and a station.
fn accept_station(world: &impl Society, asked: Asked<'_>) -> Outcome {
    Ok(asked.somebody(world).zip(asked.reference(1, world)).map(|_| 0.0))
}

fn start_or_stop(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(quest) = asked.link(0) else { return DONE };
    let now = world.quest(quest)?;
    let deed = if asked.name() == "StartQuest" {
        (!now.starts_with_event).then_some(Deed::StartQuest(quest))
    } else {
        now.is_enabled.then_some(Deed::StopQuest(quest))
    };
    do_all(world, deed)
}

/// The quest goes on or not from now on, as it did when the game began.
fn reset(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(quest) = asked.link(0) else { return DONE };
    let now = world.quest(quest)?;
    let change = match (now.is_enabled, now.starts_with_game) {
        (false, true) => Some(Deed::BeginQuest(quest)),
        (true, false) => Some(Deed::EndQuest(quest)),
        _ => None,
    };
    do_all(world, [Deed::ResetQuest(quest)].into_iter().chain(change))
}

fn set_stage(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let quest = asked.link(0);
    if let Some(quest) = quest {
        let now = world.quest(quest)?;
        // Its event has to begin it first.
        if !now.is_enabled && now.starts_with_event {
            return DONE;
        }
    }
    if !world.is_game_running()? {
        world.print("SetStage ignored - please start the game or go into a cell first".to_owned());
        return DONE;
    }
    // The original also keeps only 16 bits of the number.
    do_all(world, quest.map(|quest| Deed::SetStage { quest, stage: asked.whole(1) as u16 }))
}

fn set_objective(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(quest) = asked.link(0) else { return DONE };
    // The original also keeps only 16 bits of the number.
    let objective = asked.whole(1) as u16;
    let Some(now) = world.objective(quest, objective)? else { return DONE };
    let is_wanted = asked.is_not_0(2);
    let to = match asked.name() {
        _ if world.is_completed(quest)? => None,
        "SetObjectiveDisplayed" if is_wanted => (!now.is_displayed()).then_some(ObjectiveState::Displayed),
        "SetObjectiveDisplayed" => Some(ObjectiveState::Dormant),
        "SetObjectiveFailed" if is_wanted => (!now.is_over()).then(|| now.failed()),
        "SetObjectiveFailed" => Some(ObjectiveState::Dormant),
        _ if is_wanted => (!now.is_over()).then(|| now.completed()),
        // This also takes back that it failed.
        _ => now.is_over().then_some(if now.is_displayed() {
            ObjectiveState::Displayed
        } else {
            ObjectiveState::Dormant
        }),
    };
    do_all(world, to.map(|to| Deed::SetObjective { quest, objective, to }))
}

fn update_text(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let (quest, variable) = (asked.link::<Quest>(0), asked.link(1));
    let has_value = match quest {
        Some(quest) => world.do_deed(Deed::UpdateQuestText { quest, variable })?,
        None => false,
    };
    let Some((quest, variable)) = quest.zip(variable).filter(|_| has_value) else {
        world.print("UpdateQuestInstanceGlobal >> FAILED".to_owned());
        return DONE;
    };
    let (name, of) = (world.name(quest.id), world.name(variable.id));
    let (instance, value) = (world.instance(quest)?, world.global(variable)?);
    world.print(format!("{name}[{instance}].{of} >> {value:.2}"));
    Ok(Some(1.0))
}

fn show_stages(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(quest) = asked.link::<Quest>(0) else { return DONE };
    let now = world.quest(quest)?;
    let name = world.name(quest.id);
    world.print(if now.is_enabled && !now.waits_for_stage {
        format!("Quest: {name} - Running - Current Stage: {}", now.stage)
    } else {
        format!("Quest: {name} - Stopped")
    });
    for StageNow { number, entries, is_done } in now.stages {
        let state = match (is_done, number == now.stage) {
            (true, _) => "done",
            (false, true) => "current",
            (false, false) => "not set",
        };
        // One line for each entry, which all say the same.
        for _ in 0..entries.max(1) {
            world.print(format!("({state})\t{number}"));
        }
    }
    DONE
}

fn show_objectives(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    if let Some(quest) = asked.link(0) {
        world.objectives(quest)?.iter().for_each(|objective| world.print(line_of(objective)));
        return DONE;
    }
    let mut last = None;
    for objective in world.known_objectives()? {
        let quest = objective.quest;
        // An objective from an earlier time of the same quest gets a title of its own each time.
        if last != Some(quest) || objective.instance != world.instance(quest)? {
            if last.is_some() {
                world.print(" ".to_owned());
            }
            print_title(world, quest, objective.instance)?;
            last = Some(quest);
        }
        world.print(line_of(&objective));
    }
    DONE
}

fn print_title(world: &mut impl Society, quest: Link<Quest>, instance: u32) -> Known<()> {
    let title = world.quest_title(quest, instance)?;
    world.print(format!("== {title} =="));
    world.print(format!("( Instance: {instance} )"));
    Ok(())
}

/// A failed objective counts as displayed or dormant, as if it was still to be done.
fn line_of(objective: &ObjectiveNow) -> String {
    let state = match objective.state {
        ObjectiveState::Completed | ObjectiveState::CompletedDisplayed => "COMPLETED",
        ObjectiveState::Displayed | ObjectiveState::FailedDisplayed => "DISPLAYED",
        ObjectiveState::Dormant | ObjectiveState::Failed => "DORMANT",
    };
    format!("{} {} {state}", objective.number, objective.text)
}

/// Two people go and talk. If one of them is no actor or cannot get up, or the first one is the player, something is
/// used in place of it. The topic that one types is not looked at.
fn talk(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some((about, with)) = asked.about.zip(asked.reference(0, world)) else { return DONE };
    if world.is_disabled(about) || world.is_disabled(with) {
        return DONE;
    }
    if let Some((who, other)) = world.actor(about).zip(world.actor(with))
        && !world.is_bleeding_out(who)?
    {
        if who == world.player()? {
            return do_all(world, [Deed::Activate { what: with, by: about }]);
        }
        let at = [2, 3].map(|place| asked.reference(place, world));
        return do_all(world, [Deed::Talk { who, with: other, at }]);
    }
    do_all(world, [Deed::Activate { what: about, by: with }])
}

fn set_voice(world: &mut impl Society, asked: Asked<'_>) -> Outcome {
    let Some(activator) = asked.about.and_then(|about| world.base(about)) else { return DONE };
    if !world.is_talking_activator(activator)? {
        return DONE;
    }
    do_all(world, [Deed::SetVoiceOfActivator { activator, actor: asked.actor(0, world) }])
}
