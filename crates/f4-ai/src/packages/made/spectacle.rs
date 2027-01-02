//! Somebody watches a fight, and keeps away from it.

use f4_core::{random::Random, settings};
use f4_navigation::{Hazard, HazardKind};
use f4_world::ReferenceKey;
use glam::Vec3;

settings! {
    /// How careful people are who watch a fight.
    pub struct Caution {
        /// How far people keep away from somebody who shoots or throws something, in game units.
        from_shots: f32 = Game("fAISpectatorThreatDistRanged", 256.0),
        /// The same for somebody who strikes.
        from_blows: f32 = Game("fAISpectatorThreatDistMelee", 512.0),
        /// The same for somebody who throws what explodes.
        from_explosions: f32 = Game("fAISpectatorThreatDistExplosion", 512.0),
        /// The same for somebody who lays mines.
        from_mines: f32 = Game("fAISpectatorThreatDistMine", 256.0),
        /// For how many seconds people remember a fighter whom they do not see any more.
        memory: f32 = Game("fAISpectatorRememberThreatTimer", 20.0),
        /// People who are twice as far away as this from the middle of it do not watch.
        reach: f32 = Game("fAISpectatorShutdownDistance", 1000.0),
        /// How often people say something about it, in percent of the frames in which they can.
        comment_chance: f32 = Game("fAISocialchanceForConversation", 60.0),
        /// How many seconds they are quiet after that.
        silence: f32 = Game("fAISpectatorCommentTimer", 20.0),
    }
}

/// The fights that somebody watches.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spectacle {
    /// Who threatens whom.
    pub threats: Vec<Threat>,
    /// The middle of it all.
    pub center: Vec3,
    /// How far it reaches from there, in game units.
    pub radius: f32,
    /// Whether nothing is left to watch.
    pub is_over: bool,
    /// When they last looked for a way out, in milliseconds.
    pub sought_way_at: u64,
    /// A number that only saves have. Nothing in the original reads or changes it.
    pub unused_timer: f32,
    /// How many seconds they are still quiet.
    pub silence: f32,
}

/// Somebody who fights, and whom they fight.
#[derive(Clone, Debug, PartialEq)]
pub struct Threat {
    /// Who fights.
    pub attacker: Option<ReferenceKey>,
    /// Whom they fight.
    pub victim: Option<ReferenceKey>,
    /// How dangerous the attacker was at most.
    pub danger: Danger,
    /// When the onlooker last noticed the attacker, in milliseconds.
    pub noticed_at: u64,
    /// How far to keep away from both, in game units.
    pub radius: f32,
    /// Where the attacker was last, if there was one at the beginning.
    pub attacker_position: Option<Vec3>,
    /// Where the victim was last, if there was one at the beginning.
    pub victim_position: Option<Vec3>,
}

impl Default for Threat {
    fn default() -> Self {
        Self {
            attacker: None,
            victim: None,
            danger: Danger::None,
            noticed_at: 0,
            // Who has no weapon is no danger, but still has some room.
            radius: 1.0,
            attacker_position: None,
            victim_position: None,
        }
    }
}

/// How dangerous a fighter is for those who watch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum Danger {
    /// Not at all.
    #[default]
    None = 0,
    /// They strike.
    Low = 1,
    /// They shoot.
    Medium = 2,
    /// Something may explode.
    High = 3,
}

/// With what somebody fights, as far as it matters to those who watch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Arms {
    /// Something to strike with, or their hands.
    Melee,
    /// Something that shoots, or that is thrown and does not explode by itself.
    Ranged,
    /// Something to throw that explodes after a time.
    Explosive,
    /// Mines.
    Mines,
}

/// What an onlooker has to know of those who fight.
pub trait Fighters {
    /// Where somebody is, if they are in the world.
    fn position(&self, person: ReferenceKey) -> Option<Vec3>;

    /// Whom somebody fights. They can be gone already.
    fn opponent(&self, person: ReferenceKey) -> Option<ReferenceKey>;

    /// With what somebody fights.
    fn arms(&self, person: ReferenceKey) -> Option<Arms>;

    /// Whether nobody has to fight somebody any more: they are dead, gone, or lie on the ground.
    fn is_beaten(&self, person: ReferenceKey) -> bool;

    /// Whether the onlooker notices somebody now. Who does not think at all notices everybody.
    fn notices(&mut self, person: ReferenceKey) -> bool;
}

/// The person, if they are still in the world.
fn there(person: Option<ReferenceKey>, fighters: &impl Fighters) -> Option<ReferenceKey> {
    person.filter(|&person| fighters.position(person).is_some())
}

impl Threat {
    /// Where the fighters were, as far as there are any.
    fn positions(&self) -> impl Iterator<Item = Vec3> {
        [self.attacker_position, self.victim_position].into_iter().flatten()
    }

    /// What a way around them has to keep away from.
    fn hazard(&self) -> Option<Hazard> {
        const COST: f32 = 100.0;

        let (position, kind) = match (self.attacker_position, self.victim_position) {
            (Some(attacker), Some(victim)) => (attacker, HazardKind::Line(victim)),
            (Some(only), None) | (None, Some(only)) => (only, HazardKind::Sphere),
            (None, None) => return None,
        };
        Some(Hazard { position, radius: self.radius, cost: COST, kind })
    }

    /// Looks at both again. Who is gone is nobody from then on.
    fn look(&mut self, now: u64, fighters: &impl Fighters, caution: &Caution) {
        (self.attacker, self.victim) = (there(self.attacker, fighters), there(self.victim, fighters));
        let position = |person: Option<ReferenceKey>| fighters.position(person?);
        let attacker = position(self.attacker);
        if let Some(position) = attacker {
            self.noticed_at = now;
            self.attacker_position = Some(position);
        }
        if let Some(position) = position(self.victim) {
            self.victim_position = Some(position);
        }
        let arms = attacker.and(self.attacker).and_then(|attacker| fighters.arms(attacker));
        let Some(arms) = arms else { return };
        let (danger, radius) = match arms {
            Arms::Melee => (Danger::Low, caution.from_blows),
            Arms::Ranged => (Danger::Medium, caution.from_shots),
            Arms::Explosive => (Danger::High, caution.from_explosions),
            Arms::Mines => (Danger::High, caution.from_mines),
        };
        self.radius = radius;
        self.danger = self.danger.max(danger);
    }
}

impl Spectacle {
    /// Begins to watch somebody and whom they fight, or looks at them again.
    pub fn watch(&mut self, attacker: ReferenceKey, now: u64, fighters: &impl Fighters, caution: &Caution) {
        let victim = fighters.opponent(attacker);
        let is_known = |threat: &Threat| {
            there(threat.attacker, fighters) == Some(attacker)
                && there(threat.victim, fighters) == there(victim, fighters)
        };
        let place = self.threats.iter().position(is_known).unwrap_or_else(|| {
            self.threats.push(Threat::default());
            self.threats.len() - 1
        });
        let threat = &mut self.threats[place];
        (threat.attacker, threat.victim) = (Some(attacker), victim);
        // Both are known to be there, or not, from now on.
        threat.attacker_position = fighters.position(attacker);
        threat.victim_position = victim.and_then(|victim| fighters.position(victim));
        threat.look(now, fighters, caution);
        self.find_center();
    }

    /// Looks whom the fighters fight now, and forgets those who were not seen for a while.
    pub fn update(&mut self, onlooker: ReferenceKey, now: u64, fighters: &mut impl Fighters, caution: &Caution) {
        let mut has_changed = false;
        for place in 0..self.threats.len() {
            let Threat { attacker: Some(attacker), victim: Some(victim), .. } = self.threats[place] else { continue };
            if fighters.position(attacker).is_none() {
                continue;
            }
            let opponent = there(fighters.opponent(attacker), fighters);
            if opponent.is_some_and(|opponent| opponent != victim) {
                // As in the original. It should be the attacker, but what is added is whom the onlooker fights.
                self.watch(onlooker, now, fighters, caution);
                has_changed = true;
            }
        }
        let mut place = 0;
        while place < self.threats.len() {
            match self.threats[place].check(now, fighters, caution) {
                Check::Stays => {}
                Check::Changes => has_changed = true,
                Check::Leaves => {
                    self.threats.swap_remove(place);
                    has_changed = true;
                    continue;
                }
            }
            place += 1;
        }
        if has_changed {
            self.find_center();
        }
    }

    /// Takes out somebody who gives up. The center stays as it is until the next [`update`](Self::update).
    pub fn forget(&mut self, person: ReferenceKey) {
        let is_about = |threat: &Threat| threat.attacker == Some(person) || threat.victim == Some(person);
        while let Some(place) = self.threats.iter().position(is_about) {
            // The first one matters: it is at whom the onlooker looks.
            self.threats.swap_remove(place);
        }
    }

    /// Whether there is nothing to watch.
    pub fn is_complete(&self) -> bool {
        self.threats.is_empty() || self.is_over
    }

    /// Whether a position is so close that somebody there watches, or has to get away.
    pub fn reaches(&self, position: Vec3, caution: &Caution) -> bool {
        /// Twice the distance, squared.
        const TWICE: f32 = 4.0;

        caution.reach * caution.reach * TWICE > (self.center - position).length_squared()
    }

    /// What a way out has to keep away from.
    ///
    /// The original also has something for fighters of whom nobody was ever there: whatever was in memory.
    pub fn hazards(&self) -> Vec<Hazard> {
        self.threats.iter().filter_map(Threat::hazard).collect()
    }

    /// At whom the onlooker looks: whom the first attacker fights.
    pub fn attraction(&self, fighters: &impl Fighters) -> Option<ReferenceKey> {
        there(self.threats.first()?.victim, fighters)
    }

    /// Lets time pass until the onlooker says something about it. Returns about whom, if that is now.
    ///
    /// `is_speaking` says that they say something already.
    pub fn comment(
        &mut self,
        is_speaking: bool,
        seconds: f32,
        random: &mut Random,
        fighters: &impl Fighters,
        caution: &Caution,
    ) -> Option<ReferenceKey> {
        if self.threats.is_empty() {
            return None;
        }
        let percent = random.index_between(0, u32::MAX) % 100;
        let about = self.attraction(fighters)?;
        let speaks = !is_speaking && (percent as f32) < caution.comment_chance && self.silence <= 0.0;
        if speaks {
            self.silence = caution.silence;
        }
        self.silence -= seconds;
        speaks.then_some(about)
    }

    /// Finds the middle of all fighters, and how far it is to the farthest one with what is dangerous around them.
    ///
    /// How far to keep away from a fighter counts for the middle, but not for those of the first threat.
    fn find_center(&mut self) {
        if self.threats.is_empty() {
            return;
        }
        let mut known = self.threats.iter().filter(|threat| threat.positions().next().is_some());
        let Some(first) = known.next() else {
            self.is_over = true;
            return;
        };
        let (mut low, mut high) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        for position in first.positions() {
            (low, high) = (low.min(position), high.max(position));
        }
        for threat in known {
            for position in threat.positions() {
                (low, high) = (low.min(position - threat.radius), high.max(position + threat.radius));
            }
        }
        let center = (low + high) * 0.5;
        let (mut farthest, mut danger) = (0.0, 0.0);
        for (threat, position) in self.threats.iter().flat_map(|threat| threat.positions().map(move |at| (threat, at)))
        {
            let distance = (center - position).length_squared();
            if distance >= farthest {
                (farthest, danger) = (distance, threat.radius);
            }
        }
        self.center = center;
        self.radius = farthest.sqrt() + danger;
    }
}

/// What becomes of a threat.
enum Check {
    /// Nothing changes.
    Stays,
    /// Something is different now.
    Changes,
    /// It is forgotten.
    Leaves,
}

impl Threat {
    /// Looks whether both still fight, every two seconds.
    fn check(&mut self, now: u64, fighters: &mut impl Fighters, caution: &Caution) -> Check {
        const PAUSE: u64 = 2000;
        const MILLISECONDS: f32 = 1000.0;

        if now <= self.noticed_at.wrapping_add(PAUSE) {
            return Check::Stays;
        }
        // The precision is that of the original, which counts from when the computer was started.
        if now as f32 > caution.memory * MILLISECONDS + self.noticed_at as f32 {
            return Check::Leaves;
        }
        let victim = there(self.victim, fighters);
        if victim.is_some_and(|victim| fighters.is_beaten(victim)) {
            self.victim = None;
            return Check::Changes;
        }
        if let Some(attacker) = there(self.attacker, fighters) {
            if !fighters.notices(attacker) {
                return Check::Stays;
            }
            let opponent = there(fighters.opponent(attacker), fighters);
            if victim.is_some() && opponent != victim {
                return Check::Stays;
            }
        }
        self.look(now, fighters, caution);
        Check::Changes
    }
}
