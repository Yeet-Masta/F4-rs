//! Numbers, lists and globals.

use f4_forms::{FormId, FormType, Link, list::FormList};
use f4_script::console::{Call, Forms, World};

use super::{DONE, Given, Running};
use crate::{
    quests::event::{Event, EventKind, Told},
    statistics::Stat,
};

/// `Sqrt number`
pub fn square_root(call: &Call<'_>) -> Option<f32> {
    Some(Given::to(call).number(0, 0.0).sqrt())
}

/// `Log number base`. Without a base, it is that of the natural logarithm.
pub fn logarithm(call: &Call<'_>) -> Option<f32> {
    let given = Given::to(call);
    let (number, base) = (given.number(0, 0.0), given.number(1, std::f32::consts::E));
    // As in the original, no number as the base counts as 1, for which there is no logarithm.
    Some(if base == 1.0 || base.is_nan() { 0.0 } else { number.ln() / base.ln() })
}

/// `Abs number`
pub fn size(call: &Call<'_>) -> Option<f32> {
    Some(Given::to(call).number(0, 0.0).abs())
}

/// `ModPCMiscStat name amount`. How hard the game was made cannot be changed.
pub fn change_statistic(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    const LOCKED: [Stat; 2] = [Stat::GameDifficulty, Stat::SurvivalDenied];
    let given = Given::to(call);
    let name = given.text(0);
    let statistics = &mut game.engine.statistics;
    let found = statistics.numbers().iter().find(|number| number.name.eq_ignore_ascii_case(name));
    if found.and_then(|number| number.stat).is_some_and(|stat| LOCKED.contains(&stat)) {
        game.lines.push("Nice try.".to_owned());
    } else {
        // For a name that there is not, nothing happens in the original either.
        _ = statistics.change_named(name, given.whole(1, 0), &mut game.engine.requests);
    }
    DONE
}

/// `SetINISetting name value`, which no file keeps
pub fn change_setting(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    let given = Given::to(call);
    let lines = game.files.set_ini_setting(given.text(0), given.text(1));
    game.lines.extend(lines);
    DONE
}

/// The list that a command is about, or nothing if it is another form, which the console says then.
fn list(game: &mut Running<'_>, list: FormId) -> Option<Link<FormList>> {
    if game.engine.forms.type_of(list) == Some(FormList::TAG) {
        return Some(Link::new(list));
    }
    let name = Forms::name_of(game, list);
    game.lines.push(format!("Form {name} is not a form list."));
    None
}

/// `AddFormToFormList list form`
pub fn add_to_list(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    /// Numbers of what the game made begin with this.
    const MADE: u32 = 0xff;
    let given = Given::to(call);
    if game.world_parts.lists.is_none() {
        return game.not_there_yet(call);
    }
    if let (Some(to), Some(form)) = (given.form(0), given.form(1))
        && let Some(to) = list(game, to)
    {
        let forms = &game.engine.forms;
        let is_passing = form.0 >> 24 == MADE || game.engine.references.key(form).is_some();
        let is_recorded = forms.get(to).is_some_and(|list| list.data.forms.contains(&Some(Link::new(form))));
        if let Some(lists) = &mut game.world_parts.lists {
            lists.add(to, form, is_passing, is_recorded);
        }
        game.lines.push("Form added.".to_owned());
    }
    DONE
}

/// `RevertFormList list`. What scripts added to it is gone.
pub fn revert_list(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    if game.world_parts.lists.is_none() {
        return game.not_there_yet(call);
    }
    if let Some(from) = Given::to(call).form(0)
        && let Some(from) = list(game, from)
    {
        if let Some(lists) = &mut game.world_parts.lists {
            lists.clear(from);
        }
        game.lines.push("Formlist script changes removed.".to_owned());
    }
    DONE
}

/// `CreateEvent keyword location reference reference number number`, as the function `SendStoryEvent` of scripts
pub fn tell_story(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    const BY_SCRIPT: [u8; 4] = *b"SCPT";
    let given = Given::to(call);
    let Some(quests) = &mut game.world_parts.quests else { return game.not_there_yet(call) };
    if let Some(kind) = EventKind::named(BY_SCRIPT) {
        let forms = [0, 1, 2, 3].map(|place| Told::Form(given.form(place)));
        let numbers = [4, 5].map(|place| Told::Number(given.whole(place, 0)));
        quests.tell(Event { kind, told: forms.into_iter().chain(numbers).collect() });
    }
    DONE
}

/// `ExitGame`. Despite its name, it only says with a global that the credits are wanted.
pub fn play_credits(game: &mut Running<'_>) -> Option<f32> {
    const PLAY_CREDITS: FormId = FormId(0x63);
    game.set_global(PLAY_CREDITS, 1.0);
    DONE
}
