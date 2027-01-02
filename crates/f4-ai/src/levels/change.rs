//! From one kind of attention to another.

use f4_save::actor::Attention;
use f4_world::ActorKey;

use super::{Deed, Levels, Mover, Now, Package, Parts, People, Person};
use crate::{
    life::{Fading, Flight, LifeState},
    packages::{
        choose::Posture,
        rules::{flags::Flags, kind::Kind},
    },
};

/// What became of somebody for whom the attention was to change.
#[must_use = "who is gone has to be deleted"]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Change {
    /// Everything is as it should be, whether it had to change or not.
    Settled,
    /// It did not change, as they are about to vanish.
    Vanishing,
    /// They are to be deleted: they have vanished, or there is no place for them without their cell.
    Gone,
}

impl Levels {
    /// Finds out anew how closely the game looks at those for whom somebody [asked](Self::ask_for_change) for it.
    ///
    /// Dead ones who can come back do so here, and who is disabled or deleted does not think any more. Who is still
    /// being read from a file waits. The game leaves this out while the player sleeps or waits.
    ///
    /// Those to be [deleted](Deed::Delete) come last. Whoever does it calls [`end`](Self::end).
    pub fn change_waiting(&mut self, now: &Now, people: &mut impl People) {
        let mut gone = Vec::new();
        for actor in self.lists.waiting().to_vec() {
            let Some(person) = people.person(actor) else {
                self.lists.stop_waiting(actor);
                continue;
            };
            if person.is_being_read || person.is_place_changing {
                continue;
            }
            if person.comes_back() {
                if person.rest.is_forbidden {
                    continue;
                }
                if !person.place.is_placed_dead {
                    people.act(actor, Deed::Resurrect);
                }
                people.act(actor, Deed::DeleteDroppedItems);
            } else if person.is_disabled {
                self.stop_thinking(actor, people);
            } else if self.settle(actor, &person, now, people) {
                gone.push(actor);
            }
            self.lists.stop_waiting(actor);
        }
        for actor in gone {
            people.act(actor, Deed::Delete);
        }
    }

    /// Changes the attention to everybody in a cell at once, as it is loaded or goes away.
    pub fn change_cell(&mut self, actors: &[ActorKey], now: &Now, people: &mut impl People) {
        for &actor in actors {
            let Some(person) = people.person(actor) else { continue };
            if !self.minds.contains_key(actor) {
                continue;
            }
            if person.is_deleted || person.is_disabled {
                self.lower_to_low(actor, now, people);
                self.stop_thinking(actor, people);
            } else {
                // Who has no place without the cell is left alone, as in the original.
                let _ = self.change(actor, person.place.attention(), true, now, people);
            }
        }
    }

    /// Gives somebody who is not disabled what they should have. Says whether they are to be deleted.
    fn settle(&mut self, actor: ActorKey, person: &Person, now: &Now, people: &mut impl People) -> bool {
        if person.is_deleted {
            let vanishes = !person.is_from_plugin && !person.is_persistent;
            if vanishes {
                if let Some(attention) = self.attention(actor) {
                    self.lists.remove(actor, attention);
                }
            } else if self.minds.contains_key(actor) {
                self.lower_to_low(actor, now, people);
                self.stop_thinking(actor, people);
            }
            return vanishes;
        }
        match self.minds.get_mut(actor) {
            Some(mind) if mind.is_led => {
                if !person.keeps_company {
                    mind.is_led = false;
                    let attention = mind.attention;
                    self.lists.add(actor, attention);
                }
                false
            }
            Some(mind) if mind.attention == person.place.attention() => {
                self.stay(actor);
                false
            }
            _ => self.change(actor, person.place.attention(), false, now, people) == Change::Gone,
        }
    }

    /// Makes sure that somebody is in the list for the attention that they have, and if they were found in a wrong one,
    /// in no other.
    fn stay(&mut self, actor: ActorKey) {
        let Some(attention) = self.attention(actor) else { return };
        if self.misplaced.remove(actor).is_some() {
            for other in [Attention::High, Attention::MiddleHigh, Attention::MiddleLow, Attention::Low] {
                if other != attention {
                    self.lists.remove(actor, other);
                }
            }
        }
        self.lists.add(actor, attention);
    }

    fn stop_thinking(&mut self, actor: ActorKey, people: &mut impl People) {
        if let Some(mind) = self.minds.remove(actor) {
            self.lists.remove(actor, mind.attention);
            people.act(actor, Deed::StopThinking);
        }
    }

    /// Changes how closely the game looks at somebody to what it [should](super::Whereabouts::attention) be. Somebody
    /// who does not think stays like that.
    ///
    /// Whoever is about to [vanish](Fading) for good does so now. `at_once` says whether they are disabled now and not
    /// in the next frame.
    pub fn change(
        &mut self,
        actor: ActorKey,
        to: Attention,
        at_once: bool,
        now: &Now,
        people: &mut impl People,
    ) -> Change {
        let Some(from) = self.attention(actor).filter(|from| *from != to) else { return Change::Settled };
        let who = people.mover(actor);
        if from == Attention::High {
            if who.fetches {
                people.act(actor, Deed::ReleaseFetched);
            }
            if let Some(vanished) = vanish(actor, &who, at_once, people) {
                return vanished;
            }
        }
        if to != Attention::High {
            people.act(actor, Deed::EndCommand);
            if who.escorts_player {
                people.act(actor, Deed::Halt);
            }
        }
        self.look(actor, to, now, people);
        if matches!(to, Attention::MiddleLow | Attention::Low) && !who.is_persistent {
            let who = people.mover(actor);
            if !who.has_place() {
                if !who.is_summoned && who.has_cell {
                    people.act(actor, Deed::DispelPermanent { for_good: false });
                    people.act(actor, Deed::DispelAll);
                    people.act(actor, Deed::Unload);
                }
                return Change::Gone;
            }
        }
        Change::Settled
    }

    /// Looks at somebody as closely as `to` says, whatever should be. They begin to think if they did not, and with
    /// nothing they stop.
    pub fn set_attention(&mut self, actor: ActorKey, to: Option<Attention>, now: &Now, people: &mut impl People) {
        let Some(to) = to else {
            if let Some(from) = self.attention(actor) {
                self.lists.remove(actor, from);
                people.act(actor, Deed::RemoveModel);
                self.minds.remove(actor);
                people.act(actor, Deed::StopThinking);
            }
            return;
        };
        self.begin(actor);
        let from = self.attention(actor);
        if from == Some(to) {
            return;
        }
        let who = people.mover(actor);
        if from == Some(Attention::High) && who.fetches {
            people.act(actor, Deed::ReleaseFetched);
        }
        let was_near = matches!(from, Some(Attention::High | Attention::MiddleHigh));
        let is_far = matches!(to, Attention::MiddleLow | Attention::Low);
        if was_near && is_far && !who.place.is_placed_dead && who.body.has_model {
            people.act(actor, Deed::RemoveModel);
        }
        self.look(actor, to, now, people);
    }

    /// Looks at somebody more or less closely, with all that follows from it.
    fn look(&mut self, actor: ActorKey, to: Attention, now: &Now, people: &mut impl People) {
        match to {
            Attention::High => self.raise(actor, people),
            Attention::MiddleHigh => self.move_to_middle_high(actor, now, people),
            Attention::MiddleLow => self.lower_to_middle_low(actor, now, people),
            Attention::Low => self.lower_to_low(actor, now, people),
        }
    }

    /// Looks at somebody as closely as possible.
    ///
    /// Who was placed as a dead body only gets into the list, and keeps the attention that they had.
    fn raise(&mut self, actor: ActorKey, people: &mut impl People) {
        people.act(actor, Deed::ShowUsualFace);
        let Some(from) = self.attention(actor) else { return };
        let who = people.mover(actor);
        if from == Attention::High || who.place.is_placed_dead && !who.wakes_placed_dead {
            self.raise_no_further(actor, from, &who, people);
            return;
        }

        note_seen(actor, 0, 0, &who, people);
        if from != Attention::MiddleHigh && !who.place.is_loading_save {
            people.act(actor, Deed::LeaveFurniture);
            people.act(actor, Deed::CountAsStanding);
        }
        if !who.is_fighting && !who.place.is_loading_save && !who.is_being_read {
            people.act(actor, Deed::ChoosePackage { is_forced: true });
        }
        let who = people.mover(actor);
        if !who.state.is_dead() {
            people.act(actor, Deed::JoinLiving);
        }
        let draws_weapon = draws_weapon(&who);
        self.lists.remove(actor, from);
        get_to_safe_place(actor, from, &who, people);
        people.act(actor, Deed::NotePackageStart);
        self.keep_parts(actor, from, Attention::High, people);
        self.lists.add(actor, Attention::High);

        if who.is_in_elevator {
            people.act(actor, Deed::HideInElevator);
        }
        people.act(actor, Deed::ForgetFace);
        if draws_weapon {
            people.act(actor, Deed::DrawWeapon);
        }
        people.act(actor, Deed::NoteTargetPlace);
        people.act(actor, Deed::FinishDoors);
        people.act(actor, Deed::TellFighter { from });
        place_body(actor, &who, people);
        if who.errand.running() == Some(Kind::Travel) {
            people.act(actor, Deed::RestartPackage);
        }
        if who.is_leader_away && self.mind(actor).is_some_and(|mind| mind.is_led) {
            self.lists.remove(actor, Attention::High);
        }
        people.act(actor, Deed::UpdateKnown);
        begin_moving(actor, from, &who, people);
    }

    /// What is left to do for somebody who is looked at as closely as possible already, or who was placed dead.
    fn raise_no_further(&mut self, actor: ActorKey, from: Attention, who: &Mover, people: &mut impl People) {
        if from != Attention::High {
            self.lists.remove(actor, from);
        }
        if who.place.is_placed_dead && !self.lists.members(Attention::High).contains(&actor) {
            self.lists.add(actor, Attention::High);
            people.act(actor, Deed::CloseEyes);
        }
        people.act(actor, Deed::Appear);
        if draws_weapon(who) {
            people.act(actor, Deed::DrawWeapon);
        }
    }

    /// Looks at somebody who is nearly out of sight, or came nearly into it.
    fn move_to_middle_high(&mut self, actor: ActorKey, now: &Now, people: &mut impl People) {
        const TO: Attention = Attention::MiddleHigh;
        let Some(from) = self.attention(actor) else { return };
        if from == TO {
            return;
        }
        if from == Attention::High {
            end_what_only_close_ones_do(actor, TO, people);
        }
        people.act(actor, Deed::UseDoor);
        end_interruption_nearly_out_of_sight(actor, people);
        let who = people.mover(actor);
        if who.has_voice_timer {
            people.act(actor, Deed::EndVoiceTimer);
        }
        if ends_made_interruption(&who) {
            people.act(actor, Deed::EndInterruption);
        }

        if who.state == LifeState::Dying {
            people.act(actor, Deed::FinishDying);
        } else if who.state.is_dead_for_good() && from == Attention::High {
            people.act(actor, Deed::NoteBodyMoved);
        } else if who.state == LifeState::EssentialDown {
            people.act(actor, Deed::GetUp);
        }
        people.act(actor, Deed::NoteSeen { hour: 0 });
        if people.mover(actor).state.is_dead_for_good() {
            people.act(actor, Deed::WakeReanimated);
        }
        settle_in_furniture(actor, people);
        people.act(actor, Deed::ForgetKnock);
        if who.body.has_graph {
            people.act(actor, Deed::ForgetAwaitedAnimations);
        }

        self.lists.remove(actor, from);
        leave_people(actor, people);
        if people.mover(actor).state == LifeState::EssentialDown {
            people.act(actor, Deed::GetUpHealthy);
        }
        self.keep_parts(actor, from, TO, people);
        if who.is_alert {
            people.act(actor, Deed::DrawWeapon);
        }
        self.lists.add(actor, TO);
        if !who.is_world_ending && !who.place.is_loading_save {
            self.go_on(actor, from, &who, who.keeps_up_with_player, now, people);
            if who.is_trespasser_gone {
                people.act(actor, Deed::EndInterruption);
                people.act(actor, Deed::LockDoors);
            }
        }
        people.act(actor, Deed::UpdateKnown);
        end_moving(actor, from > TO, &who, people);
    }

    /// Looks at somebody only a little.
    fn lower_to_middle_low(&mut self, actor: ActorKey, now: &Now, people: &mut impl People) {
        const TO: Attention = Attention::MiddleLow;
        people.act(actor, Deed::CountAsStanding);
        let Some(from) = self.attention(actor) else { return };
        if from == TO {
            return;
        }
        if from == Attention::High {
            end_what_only_close_ones_do(actor, TO, people);
        }
        let was_near = from <= Attention::MiddleHigh;
        if was_near {
            note_out_of_sight(actor, now, people);
        }
        people.act(actor, Deed::UseDoor);
        end_interruption_out_of_sight(actor, people);
        people.act(actor, Deed::StopCasting);
        let who = people.mover(actor);
        if who.has_voice_timer {
            people.act(actor, Deed::EndVoiceTimer);
        }
        forget_magic(actor, false, was_near, people);
        die_out_of_sight(actor, from, people);

        self.lists.remove(actor, from);
        leave_people(actor, people);
        let who = people.mover(actor);
        if !who.is_world_ending && who.errand.kind() == Some(Kind::Wander) {
            people.act(actor, Deed::RestartPackage);
        }
        if who.state == LifeState::EssentialDown {
            people.act(actor, Deed::GetUpHealthy);
        }
        forget_what_goes_on(actor, was_near, people);
        people.act(actor, Deed::WearQueued);
        self.keep_parts(actor, from, TO, people);
        if ends_interruption_for_good(&who) {
            people.act(actor, Deed::EndInterruption);
        }
        self.lists.add(actor, TO);

        if who.goes_on_for_player && !who.is_fighting {
            people.act(actor, Deed::ChoosePackage { is_forced: false });
        }
        if !who.is_world_ending {
            self.go_on(actor, from, &who, who.follows_player_now, now, people);
        }
        people.act(actor, Deed::UpdateKnown);
        end_moving(actor, was_near, &who, people);
        people.act(actor, Deed::ForgetCasters);
        people.act(actor, Deed::ForgetMoves);
        people.act(actor, Deed::ForgetBoneSizes);
    }

    /// Nearly stops looking at somebody.
    fn lower_to_low(&mut self, actor: ActorKey, now: &Now, people: &mut impl People) {
        const TO: Attention = Attention::Low;
        let Some(from) = self.attention(actor) else { return };
        if from == TO {
            return;
        }
        if from == Attention::High {
            end_what_only_close_ones_do(actor, TO, people);
        }
        let was_near = from <= Attention::MiddleHigh;
        if was_near {
            note_out_of_sight(actor, now, people);
        }
        let who = people.mover(actor);
        if who.has_voice_timer {
            people.act(actor, Deed::EndVoiceTimer);
        }
        people.act(actor, Deed::StopSneaking);
        if who.is_angry {
            people.act(actor, Deed::ForgetAnger);
        }
        people.act(actor, Deed::ForgetSuspicion);
        people.act(actor, Deed::UseDoor);
        end_interruption_out_of_sight(actor, people);
        people.act(actor, Deed::LeaveLiving);
        if people.mover(actor).state == LifeState::EssentialDown {
            people.act(actor, Deed::GetUpHealthy);
        }
        end_talk_and_alarm(actor, people);
        people.act(actor, Deed::StopCasting);
        forget_magic(actor, true, was_near, people);
        die_out_of_sight(actor, from, people);
        people.act(actor, Deed::LeaveChatter);

        let who = people.mover(actor);
        if ends_interruption_for_good(&who) {
            people.act(actor, Deed::EndInterruption);
        }
        if who.has_furniture {
            people.act(actor, Deed::LeaveFurniture);
        }
        forget_what_goes_on(actor, was_near, people);
        self.keep_parts(actor, from, TO, people);
        self.lists.remove(actor, from);
        if !who.place.is_placed_dead {
            self.lists.add(actor, TO);
        }

        if who.goes_on_for_player && !who.is_fighting {
            people.act(actor, Deed::ChoosePackage { is_forced: false });
        }
        if !who.is_world_ending && !who.place.is_loading_save {
            self.go_on(actor, from, &who, who.keeps_up_with_player, now, people);
        }
        people.act(actor, Deed::UpdateKnown);
        people.act(actor, Deed::ForgetTemporaryValues);
        end_moving(actor, was_near, &who, people);
        people.act(actor, Deed::ForgetMoves);
        people.act(actor, Deed::ForgetCasters);
        people.act(actor, Deed::ForgetBoneSizes);
    }

    /// Changes the attention itself, and what is kept with it.
    fn keep_parts(&mut self, actor: ActorKey, from: Attention, to: Attention, people: &mut impl People) {
        if let Some(mind) = self.minds.get_mut(actor) {
            mind.attention = to;
        }
        let (before, after) = (Parts::of(from), Parts::of(to));
        let (lost, new) = (before - after, after - before);
        if !lost.is_empty() {
            people.act(actor, Deed::Forget(lost));
        }
        if !new.is_empty() {
            people.act(actor, Deed::Make(new));
        }
    }

    /// Lets somebody go on with what they do when the game looks less closely. Who goes with the player, or has to be
    /// found by a quest, thinks again very soon.
    fn go_on(
        &mut self,
        actor: ActorKey,
        from: Attention,
        who: &Mover,
        goes_with_player: bool,
        now: &Now,
        people: &mut impl People,
    ) {
        if who.goes_on_for_player {
            people.act(actor, Deed::ChoosePackage { is_forced: false });
        }
        people.act(actor, Deed::TellFighter { from });
        if !who.is_fighting
            && (who.is_for_quest && who.updates_quest_targets || goes_with_player)
            && let Some(mind) = self.minds.get_mut(actor)
        {
            mind.hurry(now);
            let attention = mind.attention;
            self.lists.add(actor, attention);
        }
        people.act(actor, Deed::UpdateQuestTargets);
    }
}

/// Lets somebody who is about to vanish for good do so at once.
fn vanish(actor: ActorKey, who: &Mover, at_once: bool, people: &mut impl People) -> Option<Change> {
    match who.fading {
        Fading::OutAndDelete => {
            if who.is_persistent {
                people.act(actor, Deed::WantDelete);
            }
            people.act(actor, Deed::RemoveModel);
            people.act(actor, Deed::MarkDeleted);
            Some(if who.is_persistent { Change::Vanishing } else { Change::Gone })
        }
        Fading::OutAndDisable => {
            if at_once {
                people.act(actor, Deed::RemoveModel);
            }
            people.act(actor, Deed::Disable { at_once });
            Some(Change::Vanishing)
        }
        Fading::None | Fading::In | Fading::Out | Fading::Arriving | Fading::Leaving => None,
    }
}

/// Whether somebody who is close should have their weapon out.
fn draws_weapon(who: &Mover) -> bool {
    let wants_weapon =
        who.is_alert || who.errand.package.is_some_and(|package| package.flags.contains(Flags::WEAPON_DRAWN));
    !who.state.is_dead() && !who.body.is_marked_dead && wants_weapon
}

/// Gets somebody who comes close to where they can stand.
///
/// Without attention, people move in straight lines, so they may be in a wall. Who follows the player is left alone.
fn get_to_safe_place(actor: ActorKey, from: Attention, who: &Mover, people: &mut impl People) {
    let (mut moves, mut at_once) = (false, false);
    if !who.is_temporary {
        if who.is_place_bad {
            people.act(actor, Deed::ForgetBadPlace);
            moves = true;
            at_once = who.has_health;
        } else {
            let was_far = from > Attention::MiddleHigh && !who.place.is_loading_save;
            moves = who.position == glam::Vec3::ZERO || was_far;
        }
    }
    if who.is_walking && matches!(who.flight, Flight::None | Flight::Perching) {
        (moves, at_once) = (true, true);
    }
    if moves && !who.follows_player {
        people.act(actor, Deed::MoveToSafePlace { at_once });
    }
}

/// Puts the body of somebody who comes close to where it belongs.
fn place_body(actor: ActorKey, who: &Mover, people: &mut impl People) {
    if who.state.is_dead_for_good() && !who.body.is_kept {
        people.act(actor, Deed::MarkDead);
    }
    people.act(actor, Deed::PlaceInPhysics);
    people.act(actor, Deed::RepairRagdoll);
    if who.state.is_down() {
        people.act(actor, Deed::MarkDown(true));
    }
    if who.body.has_model {
        people.act(actor, Deed::UpdateTransparency);
    }
}

/// Lets somebody who comes close move as people do who are seen.
fn begin_moving(actor: ActorKey, from: Attention, who: &Mover, people: &mut impl People) {
    if who.body.has_mover {
        people.act(actor, Deed::BeginMoving);
    }
    if from > Attention::MiddleHigh && who.place.is_in_sky {
        people.act(actor, Deed::FindPathAnew);
    }
    if who.body.has_graph {
        people.act(actor, Deed::SaveAnimations);
    }
    if who.flight != Flight::None && who.crashes {
        people.act(actor, Deed::HoldDeath);
    }
    if who.posture != Posture::Sleeps {
        people.act(actor, Deed::UpdateAnimations);
    }
    if !who.state.is_dead() && who.needs_values {
        people.act(actor, Deed::WorkOutValues);
    }
    people.act(actor, Deed::CheckDamagedValues);
}

/// Lets somebody who is not close any more move without being seen.
fn end_moving(actor: ActorKey, finds_path_in_sky: bool, who: &Mover, people: &mut impl People) {
    if who.body.has_mover {
        people.act(actor, Deed::EndMoving);
    }
    if finds_path_in_sky && who.place.is_in_sky {
        people.act(actor, Deed::FindPathAnew);
    }
}

fn end_what_only_close_ones_do(actor: ActorKey, to: Attention, people: &mut impl People) {
    let who = people.mover(actor);
    people.act(actor, Deed::StopTalking);
    people.act(actor, Deed::EndInterruption);
    people.act(actor, Deed::RemoveFarModel);
    if to == Attention::Low && who.is_arrested {
        people.act(actor, Deed::StopAlarm);
    }
    people.act(actor, Deed::ForgetWhatToSay);
    people.act(actor, Deed::LeaveRandomScene);
    if who.is_in_power_armor {
        people.act(actor, Deed::SimplifyPowerArmor { to });
    }
}

fn note_seen(actor: ActorKey, hour: u32, hour_in_location: u32, who: &Mover, people: &mut impl People) {
    people.act(actor, Deed::NoteSeen { hour });
    if who.matters_in_location {
        people.act(actor, Deed::NoteSeenInLocation { hour: hour_in_location });
    }
}

/// Notes when the player saw somebody last, which decides when they come back after their death.
fn note_out_of_sight(actor: ActorKey, now: &Now, people: &mut impl People) {
    let who = people.mover(actor);
    let hour = now.hours_passed;
    note_seen(actor, hour, if who.respawns { hour } else { u32::MAX }, &who, people);
}

/// Ends what interrupts somebody if it makes no sense when nobody sees it.
fn end_interruption_out_of_sight(actor: ActorKey, people: &mut impl People) {
    let who = people.mover(actor);
    let ends = match who.errand.running() {
        Some(Kind::InGameDialogue) => who.talks_to_player,
        Some(Kind::Trespass) => true,
        _ => false,
    };
    if ends {
        people.act(actor, Deed::EndInterruption);
    }
}

/// The same for somebody who still can be seen a little. Who gets up at the moment is asked about their own package.
fn end_interruption_nearly_out_of_sight(actor: ActorKey, people: &mut impl People) {
    let who = people.mover(actor);
    let running = who.errand.running().filter(|kind| *kind != Kind::GetUp).or(who.errand.kind());
    let ends = match running {
        Some(Kind::InGameDialogue) => who.talks_to_player,
        Some(Kind::Trespass | Kind::BumpReaction) => true,
        _ => false,
    };
    if ends {
        people.act(actor, Deed::EndInterruption);
    }
}

/// Whether what the game has made somebody do ends when they are nearly out of sight. It does if it keeps them from
/// serving customers in their own cell.
fn ends_made_interruption(who: &Mover) -> bool {
    /// What it means is not known. No editor shows it.
    const UNKNOWN: Flags = Flags::from_bits_retain(1 << 9);

    let serves =
        |package: Package| package.kind != Kind::Alarm && package.flags.contains(Flags::OFFERS_SERVICES | UNKNOWN);
    who.errand.interruption.is_some_and(|interruption| interruption.is_made)
        && who.errand.package.is_some_and(serves)
        && who.owns_cell
}

/// Whether what interrupts somebody ends as the game hardly looks at them any more. Who fights, or raises an alarm,
/// goes on.
fn ends_interruption_for_good(who: &Mover) -> bool {
    !who.is_fighting && who.errand.kind().is_some_and(|kind| kind.is_interruption() && kind != Kind::Alarm)
}

/// Ends the talk of somebody with others than the player, and an alarm.
fn end_talk_and_alarm(actor: ActorKey, people: &mut impl People) {
    let who = people.mover(actor);
    if who.errand.kind() == Some(Kind::InGameDialogue) && !who.targets_player {
        people.act(actor, Deed::EndInterruption);
    }
    let who = people.mover(actor);
    if who.errand.kind() == Some(Kind::Alarm) && !who.is_guard && !who.is_player_inside {
        people.act(actor, Deed::EndInterruption);
    }
}

/// Lets somebody in furniture stay in it, or get up from it if that had begun.
fn settle_in_furniture(actor: ActorKey, people: &mut impl People) {
    let who = people.mover(actor);
    if who.posture == Posture::Free {
        return;
    }
    let changes = who.posture == Posture::Changes;
    if changes && who.has_furniture || who.errand.running() == Some(Kind::GetUp) {
        people.act(actor, Deed::FinishGettingUp);
    }
    if changes && !people.mover(actor).has_furniture {
        people.act(actor, Deed::CountAsStanding);
    }
}

fn leave_people(actor: ActorKey, people: &mut impl People) {
    people.act(actor, Deed::LeaveLiving);
    people.act(actor, Deed::LeaveChatter);
}

/// Ends all magic on somebody.
fn forget_magic(actor: ActorKey, is_far: bool, was_near: bool, people: &mut impl People) {
    people.act(actor, Deed::DispelPermanent { for_good: is_far });
    if was_near {
        people.act(actor, Deed::UnloadPermanentMagic);
    }
    if is_far {
        people.act(actor, Deed::CountAsStanding);
        if !was_near {
            people.act(actor, Deed::UpdateAnimations);
        }
    }
    people.act(actor, Deed::DispelAll);
}

/// Ends the death of somebody who is out of sight.
fn die_out_of_sight(actor: ActorKey, from: Attention, people: &mut impl People) {
    let state = people.mover(actor).state;
    if state == LifeState::Dying {
        people.act(actor, Deed::FinishDying);
    } else if state.is_dead() && from == Attention::High {
        people.act(actor, Deed::NoteBodyMoved);
    }
}

/// Ends what goes on only while the game looks closely.
fn forget_what_goes_on(actor: ActorKey, was_near: bool, people: &mut impl People) {
    if was_near {
        people.act(actor, Deed::ForgetMounting);
    }
    people.act(actor, Deed::LeaveSharedAnimation);
    people.act(actor, Deed::RevertEffects);
}
