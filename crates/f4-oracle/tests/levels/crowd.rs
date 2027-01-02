//! A crowd walks through cells for thousands of frames, here and in the game.

use f4_ai::levels::{Levels, Now, Parts, People, Resting, Turn};
use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use f4_save::actor::Attention;

use super::{
    original::{Original, members_of, mind_of},
    stage::{CROWD, Note, Somebody, Stage, chance, random_cell},
};

const LEVELS: [Attention; 4] = [Attention::High, Attention::MiddleHigh, Attention::MiddleLow, Attention::Low];

/// Both sides, and the time.
struct Both<'a> {
    game: &'a Game,
    original: Original,
    levels: Levels,
    ours: Stage,
    now: Now,
    /// How often each thing happened, by its name.
    seen: std::collections::BTreeMap<String, usize>,
}

/// Calls a function of the game that gets the lists first.
macro_rules! call {
    ($both:expr, $address:literal ($($argument:expr => $type:ty),*)) => {{
        // SAFETY: the signature was compared with what the original's callers pass.
        let function: unsafe extern "win64" fn(usize $(, $type)*) = unsafe { $both.game.function($address) };
        // SAFETY: the lists are as the game has them.
        unsafe { function($both.original.lists() $(, $argument)*) }
    }};
}

impl Both<'_> {
    /// Compares everything, after `step`.
    fn compare(&mut self, step: &str) {
        let theirs = self.original.stage();
        for (place, (ours, theirs)) in self.ours.notes.iter().zip(&theirs.notes).enumerate() {
            let before = &self.ours.notes[place.saturating_sub(6)..place];
            let (Note::Did(who, _) | Note::Thought(who, _)) = *ours;
            assert_eq!(ours, theirs, "{step}: note {place} after {before:?}, {:?}", self.ours.crowd[who]);
        }
        let (count, other) = (self.ours.notes.len(), theirs.notes.len());
        let more = (self.ours.notes.get(other..), theirs.notes.get(count..));
        assert_eq!(count, other, "{step}: one side did more: {more:?}");
        for list in LEVELS.into_iter().map(Some).chain([None]) {
            let ours = members_of(&self.levels, list, &self.ours);
            assert_eq!(ours, self.original.members(list), "{step}: {list:?}");
        }
        for (who, (ours, theirs)) in self.ours.crowd.iter().zip(&theirs.crowd).enumerate() {
            if !ours.exists {
                continue;
            }
            let key = self.ours.keys[who];
            assert_eq!(self.levels.mind(key).map(mind_of), self.original.mind(who), "{step}: {who}, {ours:?}");
            assert_eq!(self.levels.lists().is_waiting(key), self.original.is_waiting(who), "{step}: {who}");
            let (actor, person) = (self.original.actor(who), self.ours.person(key).expect("somebody"));
            // SAFETY: the function gets an actor.
            let thinks = unsafe { self.game.function::<unsafe extern "win64" fn(usize) -> bool>(0x1_40e6_e3d0)(actor) };
            assert_eq!(self.levels.can_think(key, &person), thinks, "{step}: {who}");
            let marks = |it: &Somebody| (it.parts, it.flags, it.more_flags, it.seen, it.has_furniture);
            assert_eq!(marks(ours), marks(theirs), "{step}: {who}");
        }
        for note in self.ours.notes.drain(..) {
            let name = match note {
                Note::Did(_, deed) => format!("{deed:?}").split(['(', ' ']).next().unwrap_or_default().to_owned(),
                Note::Thought(_, seconds) => format!("Thought, {}", if seconds == 0.0 { "as usual" } else { "long" }),
            };
            *self.seen.entry(name).or_default() += 1;
        }
    }

    /// Changes the same for somebody in both.
    fn change(&mut self, change: impl Fn(&mut Stage)) {
        change(&mut self.ours);
        self.original.change(self.game, change);
    }

    fn set_attention(&mut self, who: usize, to: Option<Attention>) {
        let number = to.map_or(u32::MAX, |attention| attention as u32);
        let actor = self.original.actor(who);
        // SAFETY: as in `call`. It gets the actor and not the lists.
        unsafe { self.game.function::<unsafe extern "win64" fn(usize, u32) -> bool>(0x1_40d8_c470)(actor, number) };
        self.levels.set_attention(self.ours.keys[who], to, &self.now, &mut self.ours);
        self.compare(&format!("{who} gets {to:?}"));
    }

    fn ask_for_change(&mut self, who: usize) {
        call!(self, 0x1_40f0_97d0(self.original.actor(who) => usize));
        self.levels.ask_for_change(self.ours.keys[who]);
        self.compare(&format!("{who} waits"));
    }

    fn stop_waiting(&mut self, who: usize) {
        call!(self, 0x1_40f0_9940(self.original.actor(who) => usize));
        self.levels.stop_waiting(self.ours.keys[who]);
        self.compare(&format!("{who} waits no longer"));
    }

    fn change_waiting(&mut self) {
        call!(self, 0x1_40f0_3c70());
        self.levels.change_waiting(&self.now, &mut self.ours);
        self.compare("those who wait");
    }

    /// One frame, in which the time is over after so many looks at the clock.
    fn take_turns(&mut self, looks: i64) {
        // What begins a round also looks at the clock, and looks are counted from there.
        self.original.set_clock(0);
        let count = self.original.members(Some(Attention::Low)).len() as u32;
        // SAFETY: as in `call`, but these have no lists. The last one writes the time for the round.
        unsafe {
            self.game.function::<unsafe extern "win64" fn()>(0x1_40f1_bed0)();
            let begin: unsafe extern "win64" fn(usize, f32, f32, bool, f32, u32) = self.game.function(0x1_40f1_8400);
            begin(0, 20.0, self.now.hour, false, 0.0, count);
            *self.game.global::<i64>(0x1_45ac_92f8) = looks;
        }
        call!(self, 0x1_40f0_4dc0(true => bool));
        call!(self, 0x1_40f0_4b50(false => bool));
        call!(self, 0x1_40f1_1650(true => bool));
        let mut clock = 0;
        self.levels.take_turns(&self.now, &mut self.ours, || {
            clock += 1;
            clock > looks
        });
        self.compare(&format!("turns, {looks} looks"));
    }

    fn take_close_turns(&mut self, seconds: f32, only_thinks: bool) {
        call!(self, 0x1_40f0_c0d0(seconds => f32, only_thinks => bool));
        let turn = Turn { seconds, only_thinks, is_resting: self.ours.world.is_resting };
        self.levels.take_close_turns(turn, &self.now, &mut self.ours);
        self.compare("close turns");
    }

    fn rest(&mut self, who: Resting, seconds: f32, is_asleep: bool) {
        self.original.set_clock(0);
        call!(self, 0x1_40f0_49a0(seconds => f32, is_asleep => bool, u32::from(who.bits()) => u32));
        self.levels.rest(who, seconds, is_asleep, &self.now, &mut self.ours);
        self.compare(&format!("{who:?} rest for {seconds}"));
    }

    fn arrive(&mut self) {
        call!(self, 0x1_40f0_edf0());
        let (crowd, keys) = (self.ours.crowd.clone(), self.ours.keys.clone());
        self.levels.arrive(&self.now, &mut self.ours, |actor| {
            let who = &crowd[keys.iter().position(|key| *key == actor).expect("somebody from here")];
            who.cell.is_none() || who.is_fighting || who.follows_player || who.escorts_player
        });
        self.compare("arrival");
    }

    fn change_cell(&mut self, actors: &[usize]) {
        // What the game has here says among other things whether attention changes.
        let mut context = [0u8; 0x28];
        context[0x22] = 1;
        for who in actors {
            let actor = self.original.actor(*who);
            // SAFETY: as in `call`. It gets what goes through a cell, and where the actor is.
            unsafe {
                self.game.function::<unsafe extern "win64" fn(usize, &usize) -> u32>(0x1_40f1_9130)(
                    context.as_mut_ptr().expose_provenance(),
                    &actor,
                );
            }
        }
        let keys: Vec<_> = actors.iter().map(|who| self.ours.keys[*who]).collect();
        self.levels.change_cell(&keys, &self.now, &mut self.ours);
        self.compare("a cell");
    }

    fn forget_missing(&mut self) {
        call!(self, 0x1_40f0_4650());
        let (crowd, keys) = (&self.ours.crowd, &self.ours.keys);
        self.levels.forget_missing(|actor| {
            crowd[keys.iter().position(|key| *key == actor).expect("somebody from here")].exists
        });
        self.compare("who is gone");
    }

    fn set_time(&mut self, hours: f32) {
        self.now.hour += hours;
        if self.now.hour >= 24.0 {
            self.now.hour -= 24.0;
            self.now.day = self.now.day & !0x1f | ((self.now.day & 0x1f) % 28 + 1);
        }
        self.now.hours_passed += 1;
        self.original.set_time(&self.now);
    }
}

fn start<'a>(game: &'a mut Game, random: &mut Random) -> Both<'a> {
    let stage = Stage::random(random);
    let original = Original::new(game, stage.clone());
    let time_scale = [20.0, 1.0, 100.0, 0.1][random.below(4) as usize];
    let day = (random.between(70.0, 99.0) as u32) << 13 | (random.below(12) + 1) << 9 | (random.below(28) + 1);
    let now = Now { hour: random.between(0.0, 24.0), day, time_scale, hours_passed: 100 };
    original.set_time(&now);
    Both { game, original, levels: Levels::default(), ours: stage, now, seen: Default::default() }
}

/// Everything that people have to do, but for what the original only notes without a call.
const DEEDS: [&str; 80] = [
    "FindTargetAnew",
    "CheckPackage",
    "Live",
    "LiveWithoutAi",
    "Recover",
    "Resurrect",
    "DeleteDroppedItems",
    "StopThinking",
    "Delete",
    "WantDelete",
    "MarkDeleted",
    "Disable",
    "RemoveModel",
    "Unload",
    "DispelAll",
    "DispelPermanent",
    "UnloadPermanentMagic",
    "ReleaseFetched",
    "EndCommand",
    "Halt",
    "ShowUsualFace",
    "NoteSeenInLocation",
    "LeaveFurniture",
    "CountAsStanding",
    "FinishGettingUp",
    "ChoosePackage",
    "JoinLiving",
    "LeaveLiving",
    "LeaveChatter",
    "ForgetBadPlace",
    "MoveToSafePlace",
    "NotePackageStart",
    "HideInElevator",
    "ForgetFace",
    "DrawWeapon",
    "NoteTargetPlace",
    "FinishDoors",
    "TellFighter",
    "PlaceInPhysics",
    "RepairRagdoll",
    "UpdateTransparency",
    "RestartPackage",
    "UpdateKnown",
    "BeginMoving",
    "EndMoving",
    "FindPathAnew",
    "SaveAnimations",
    "ForgetTemporaryValues",
    "HoldDeath",
    "WorkOutValues",
    "CheckDamagedValues",
    "CloseEyes",
    "Appear",
    "StopTalking",
    "EndInterruption",
    "RemoveFarModel",
    "StopAlarm",
    "ForgetWhatToSay",
    "SimplifyPowerArmor",
    "EndVoiceTimer",
    "StopSneaking",
    "ForgetAnger",
    "ForgetSuspicion",
    "UseDoor",
    "GetUpHealthy",
    "GetUp",
    "StopCasting",
    "FinishDying",
    "NoteBodyMoved",
    "WakeReanimated",
    "ForgetKnock",
    "ForgetAwaitedAnimations",
    "ForgetMounting",
    "LeaveSharedAnimation",
    "RevertEffects",
    "WearQueued",
    "LockDoors",
    "ForgetMoves",
    "ForgetCasters",
    "ForgetBoneSizes",
];

#[test]
#[ignore = "needs the game's executable"]
fn the_same_crowd_walks_through_cells() {
    let mut game = game();
    let mut random = Random::new(13);
    let mut seen = std::collections::BTreeMap::new();
    let mut frames = 0;
    // So many crowds, or more if somebody asks for it.
    let crowds = if std::env::var_os("F4_ALL_CROWDS").is_some() { 3_000 } else { 300 };
    for _ in 0..crowds {
        let mut both = start(&mut game, &mut random);
        for who in 0..CROWD {
            if !chance(&mut random, 8) {
                both.set_attention(who, Some(LEVELS[random.below(4) as usize]));
            }
        }
        for frame in 0..200 {
            frames += 1;
            // Somebody walks into another cell or changes, and sometimes the whole world.
            for _ in 0..random.below(4) {
                let who = random.below(CROWD as u32) as usize;
                let cell = random_cell(&mut random);
                let next = Somebody::random(&mut random);
                let changes_wholly = chance(&mut random, 3);
                let goes = chance(&mut random, 300);
                let is_led = chance(&mut random, 6);
                both.change(|stage| {
                    let somebody = &mut stage.crowd[who];
                    if changes_wholly && somebody.exists {
                        let has_furniture = next.has_furniture && somebody.parts.contains(Parts::MUCH);
                        *somebody = Somebody { parts: somebody.parts, has_furniture, ..next.clone() };
                    }
                    somebody.cell = cell;
                    somebody.exists &= !goes;
                });
                if !both.ours.crowd[who].exists {
                    continue;
                }
                let key = both.ours.keys[who];
                if both.levels.mind(key).is_some() {
                    both.levels.set_led(key, is_led);
                    both.original.lead(who, is_led);
                }
                if !chance(&mut random, 4) {
                    both.ask_for_change(who);
                }
                if chance(&mut random, 20) {
                    both.stop_waiting(who);
                }
            }
            let world = [chance(&mut random, 30), chance(&mut random, 30), chance(&mut random, 10)];
            let is_player_inside = chance(&mut random, 2);
            both.change(|stage| {
                stage.world.is_loading_save = world[0];
                stage.world.is_ending = world[1];
                stage.world.wakes_placed_dead = world[2];
                stage.world.is_player_inside = is_player_inside;
            });
            both.change_waiting();
            let looks = if chance(&mut random, 2) { 1_000 } else { i64::from(random.below(20)) };
            both.take_turns(looks);
            let seconds = if chance(&mut random, 5) { 0.0 } else { 0.03 };
            let is_resting = chance(&mut random, 10);
            both.change(|stage| stage.world.is_resting = is_resting);
            // While the player rests, nobody's attention changes.
            if is_resting {
                call!(both, 0x1_40f0_3c70());
                both.compare("those who wait for the player to wake up");
            }
            both.take_close_turns(seconds, chance(&mut random, 4));
            both.change(|stage| stage.world.is_resting = false);
            match random.below(40) {
                0 => both.set_attention(frame % CROWD, None),
                1 if both.ours.crowd[frame % CROWD].exists => {
                    both.set_attention(frame % CROWD, Some(LEVELS[random.below(4) as usize]));
                }
                2 => {
                    let who = Resting::from_bits_truncate(random.below(8) as u8);
                    let seconds = if chance(&mut random, 3) { 0.0 } else { random.between(1.0, 9_000.0) };
                    both.rest(who, seconds, chance(&mut random, 2));
                }
                3 => both.arrive(),
                4 | 5 => {
                    let first = random.below(CROWD as u32 - 5) as usize;
                    let there: Vec<usize> = (first..first + 5).filter(|who| both.ours.crowd[*who].exists).collect();
                    both.change_cell(&there);
                }
                6 => both.forget_missing(),
                _ => {}
            }
            let hours = if chance(&mut random, 20) { 1.5 } else { random.between(0.0, 0.01) };
            both.set_time(hours);
        }
        for (name, count) in both.seen {
            *seen.entry(name).or_insert(0) += count;
        }
    }
    assert_eq!(frames, crowds * 200);
    for name in DEEDS.iter().chain(&["Thought, as usual", "Thought, long"]) {
        let count = seen.get(*name).copied().unwrap_or(0);
        assert!(count >= 10, "{name} happened {count} times only");
    }
}
