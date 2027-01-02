//! The station for power armor: its frame stands there, and the player changes its pieces.
//!
//! The list has the pieces that the player carries, and those that are on the frame. The latter are marked as worn.

use std::sync::Arc;

use f4_forms::FormId;
use f4_platform::input::event::Signal;
use f4_world::Message;

use super::workbench::{
    Amount, Choice, Grip, View, WorkSound,
    confirm::{About, Question},
    parts::{self, PartsHost, Selected, Tinker, Tinkering},
    station::{self, Asked, Bench, Station},
};
use crate::{
    items::Thing,
    menu::{Action, Display, Menu, MenuKind, Reach, Reaction},
    movie::Value,
    names::GameMenu,
    objects::color::Colored,
};

/// Texts of the game's settings about repairs.
#[derive(Clone, Copy, Debug)]
pub struct RepairTexts<'a> {
    /// `sNoNeedToRepairMessage`
    pub is_whole: &'a str,
    /// `sCannotRepairMessage`, above a list of what there is not enough of.
    pub cannot_repair: &'a str,
    /// `sCantEquipBrokenItem`
    pub is_broken: &'a str,
}

/// What the menu needs from the rest of the game.
pub trait Host: PartsHost {
    /// Lays the pieces that are on the frame among the things of the player, as
    /// [temporary](crate::items::Thing::is_temporary) ones, in the place of those that were there before. Or takes them
    /// away, and shows the frame as it is.
    fn borrow_pieces(&mut self, is_open: bool);

    /// What it takes to repair a piece, which is what it takes to make one. Nothing if no recipe makes it.
    fn repair(&self, piece: FormId) -> Option<Choice>;

    /// Makes a piece whole again, and its like on the frame if it is one of those. What that takes is gone.
    fn make_whole(&mut self, piece: Selected);

    /// How much of something is in the frame itself. Of a component, this is what all junk together gives.
    fn amount_in_frame(&self, object: FormId) -> u32;

    /// Takes a piece from the player and puts it on the frame, in the place of what is there. The sound is that of picking
    /// it up. Gives the place of its stack among the things of the player, which borrow it again.
    fn mount(&mut self, piece: Selected) -> Option<u16>;

    /// Takes a piece off the frame and gives it to the player. The sound is that of putting it down.
    fn take_down(&mut self, piece: FormId);

    /// Texts from the settings.
    fn repair_texts(&self) -> RepairTexts<'_>;
}

/// The game's half of `PowerArmorModMenu`.
#[derive(Debug, Default)]
pub struct PowerArmorMenu {
    bench: Bench,
    tinkering: Tinkering,
    /// What repairing the chosen piece takes.
    repair: Option<Choice>,
    /// Whether that is what the player is asked about, and not a part.
    is_repairing: bool,
}

/// How the menu is registered.
pub fn kind<E: Host + 'static>() -> MenuKind<E> {
    station::kind::<E, PowerArmorMenu>(GameMenu::PowerArmorMod)
}

impl PowerArmorMenu {
    /// What the movie shows in colors of the game, for whoever draws it.
    pub fn colored(&self) -> impl Iterator<Item = &Colored> {
        self.bench.colored()
    }

    /// Takes a movement of a stick, and says what that does with the model.
    pub fn stick<E: Host>(&mut self, signal: &Signal, reach: &mut Reach<'_, E>) -> Option<Grip> {
        station::push_stick(self, signal, reach)
    }

    /// Does something with the stacks of the line that the movie has chosen.
    fn with_chosen<E: Host, R>(&self, reach: &mut Reach<'_, E>, action: impl FnOnce(&[&Thing<'_>]) -> R) -> Option<R> {
        let entry = self.tinkering.entry(&self.bench, reach)?;
        Some(reach.engine.look(|things| action(&entry.things(things.own).collect::<Vec<_>>())))
    }

    /// Whether the chosen piece is damaged. Nothing if there is none.
    fn is_damaged<E: Host>(&self, reach: &mut Reach<'_, E>) -> Option<bool> {
        self.with_chosen(reach, |stacks| stacks.first().map(|piece| piece.item.is_damaged())).flatten()
    }

    fn is_on_frame<E: Host>(&self, reach: &mut Reach<'_, E>) -> bool {
        self.with_chosen(reach, |stacks| stacks.iter().any(|piece| piece.is_temporary)).unwrap_or(false)
    }

    /// Whether the chosen piece is damaged, and there is enough to repair it.
    fn can_repair<E: Host>(&self, reach: &mut Reach<'_, E>) -> bool {
        self.is_damaged(reach).unwrap_or(false) && self.repair.as_ref().is_some_and(|repair| repair.can_be_made)
    }

    fn ask_to_repair<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        match self.is_damaged(reach) {
            Some(true) => {
                self.is_repairing = true;
                station::ask_to_build(self, reach);
            }
            Some(false) => {
                let text = reach.engine.repair_texts().is_whole.to_owned();
                reach.engine.tell(&text);
            }
            None => {}
        }
    }

    /// Puts the chosen piece on the frame, or takes it down.
    fn move_piece<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let Some(piece) = self.tinkering.entry(&self.bench, reach).map(|entry| entry.object) else { return };
        let mut place = None;
        if self.is_on_frame(reach) {
            reach.engine.take_down(piece);
        } else {
            let whole =
                |stacks: &[&Thing<'_>]| stacks.iter().find(|piece| !piece.item.is_broken()).map(|piece| piece.stack);
            let Some(stack) = self.with_chosen(reach, whole).flatten() else {
                let text = reach.engine.repair_texts().is_broken.to_owned();
                reach.engine.tell(&text);
                return;
            };
            place =
                reach.engine.mount(Selected { object: piece, stack }).map(|stack| Selected { object: piece, stack });
        }
        parts::show_things(self, reach);
        let Some(clips) = self.bench.clips.clone() else { return };
        if let Some(place) = place.and_then(|piece| self.tinkering.place_of(piece)) {
            reach.movie.set_member(&clips.things, "selectedIndex", (place as i32).into());
        }
        reach.invoke(self, &clips.things, "RefreshList", &[]);
        station::tell(self, "UpdateButtons", &[], reach);
        parts::lay_down(self, reach);
    }

    fn finish_repair<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let Some(trial) = self.tinkering.trial else { return };
        reach.engine.make_whole(trial.item);
        let needs = self.repair.take().and_then(|repair| repair.needs).unwrap_or_default();
        self.bench.work(needs.into_iter().map(|(part, _)| part), reach.engine, WorkSound::Smithing);
        parts::show_things(self, reach);
        if let Some(clips) = self.bench.clips.clone() {
            reach.invoke(self, &clips.things, "RefreshList", &[]);
        }
        parts::lay_down(self, reach);
        self.show_card(false, reach);
        self.is_repairing = false;
        station::tell(self, "UpdateButtons", &[], reach);
    }
}

impl<E: Host> Station<E> for PowerArmorMenu {
    const MENU: GameMenu = GameMenu::PowerArmorMod;

    fn bench(&mut self) -> &mut Bench {
        &mut self.bench
    }

    fn begin(&mut self, reach: &mut Reach<'_, E>) {
        parts::begin(self, reach);
        reach.engine.borrow_pieces(true);
        parts::show_things(self, reach);
        for (name, is_allowed) in [("allowEquip", true), ("allowRepair", true), ("allowRename", false)] {
            station::set(&self.bench, name, is_allowed.into(), reach);
        }
    }

    fn show_places(&mut self, reach: &mut Reach<'_, E>) {
        parts::show_places(self, reach);
    }

    fn show_choices(&mut self, reach: &mut Reach<'_, E>) {
        parts::show_offers(self, reach);
    }

    fn choice(&self) -> Option<&Choice> {
        if self.is_repairing { self.repair.as_ref() } else { self.tinkering.offer().map(|offer| &offer.choice) }
    }

    fn choose(&mut self, place: i32, reach: &mut Reach<'_, E>) {
        parts::try_offer(self, place, reach);
    }

    fn revert(&mut self, reach: &mut Reach<'_, E>) {
        reach.engine.keep_place();
        parts::lay_down(self, reach);
        self.show_subject(reach);
        self.show_card(false, reach);
    }

    fn show_subject(&mut self, reach: &mut Reach<'_, E>) {
        parts::show_name(self, reach);
    }

    fn show_card(&mut self, compares: bool, reach: &mut Reach<'_, E>) {
        parts::show_card(self, compares, reach);
    }

    fn question(&self, host: &mut E) -> Option<Question> {
        if !self.is_repairing {
            return self.tinkering.offer().and_then(|offer| parts::question(offer, host));
        }
        let repair = self.repair.as_ref()?;
        let needs: Vec<Amount> = repair.needs.clone()?;
        Some(Question {
            text: format!("$$Repair {}?", repair.title).into(),
            accept: "$REPAIR".into(),
            about: About::Cost { used: host.cost(&needs), needs },
        })
    }

    fn build(&mut self, reach: &mut Reach<'_, E>) {
        if self.is_repairing {
            self.finish_repair(reach);
        } else {
            parts::build(self, reach);
        }
    }

    fn cancel(&mut self) {
        self.is_repairing = false;
    }

    fn refuse(&mut self, reach: &mut Reach<'_, E>) {
        if !self.is_repairing {
            let text = reach.engine.texts().cannot_build.to_owned();
            reach.engine.tell(&text);
            return;
        }
        let needs = self.repair.as_ref().and_then(|repair| repair.needs.clone()).unwrap_or_default();
        let needs = needs.into_iter().map(|need| (need, reach.engine.amount_in_frame(need.0))).collect();
        let text: Arc<str> = reach.engine.repair_texts().cannot_repair.into();
        let question = Question { text, accept: "$OK".into(), about: About::Lack { needs } };
        station::ask(&mut self.bench, Asked::Nothing, question, reach.engine);
        self.is_repairing = false;
    }

    fn scrap(&mut self, reach: &mut Reach<'_, E>) {
        parts::scrap(self, reach);
    }

    fn call_own(&mut self, function: &str, _: &[Value], reach: &mut Reach<'_, E>) -> Option<Value> {
        match function {
            "ToggleItemEquipped" => self.move_piece(reach),
            "RepairSelectedItem" => self.ask_to_repair(reach),
            "CanRepairSelectedItem" => return Some(self.can_repair(reach).into()),
            "IsSelectedItemEquipped" => return Some(self.is_on_frame(reach).into()),
            _ => return parts::call(self, function, reach),
        }
        Some(Value::Undefined)
    }

    fn end(&mut self, host: &mut E) {
        host.borrow_pieces(false);
    }
}

impl<E: Host> Tinker<E> for PowerArmorMenu {
    /// Armor.
    const PAGES: u32 = 1 << 2;
    const IS_IN_CAPITALS: bool = true;

    fn tinkering(&mut self) -> &mut Tinkering {
        &mut self.tinkering
    }

    fn halves(&mut self) -> (&Bench, &mut Tinkering) {
        (&self.bench, &mut self.tinkering)
    }

    fn takes(thing: &Thing<'_>, view: &View<'_>) -> bool {
        thing.has_label(view.known.power_armor, view.forms)
    }

    fn is_marked(things: &[&Thing<'_>]) -> Option<bool> {
        Some(things.iter().any(|piece| piece.is_temporary))
    }

    fn select(&mut self, reach: &mut Reach<'_, E>) {
        self.repair = self.tinkering.trial.and_then(|trial| reach.engine.repair(trial.item.object));
    }
}

impl<E: Host> Menu<E> for PowerArmorMenu {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        station::call(self, function, arguments, reach)
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        station::receive(self, message, reach)
    }

    fn wants(&self, action: &Action) -> bool {
        station::wants(&self.bench, action)
    }

    fn update(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        station::update(self, seconds, reach);
    }

    fn redisplay(&mut self, display: Display, reach: &mut Reach<'_, E>) {
        station::redisplay(&mut self.bench, display, reach);
    }
}
