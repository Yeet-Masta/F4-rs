//! All that the game remembers about crimes, and who wants to fight or to arrest somebody because of it.

use f4_core::settings::settings;
use f4_forms::{Any, Forms, Link, faction::Faction};
use f4_world::{ActorKey, ReferenceKey, ownership::Who};

use super::{
    Bounties, Crime, CrimeKey, CrimeKind, Crimes, Grudges, Now, Offenses, People,
    bounties::BountyChange,
    fines::{self, Fines},
    grudges::Patience,
    persuasion::{Bribes, Favor, Reason, Threats},
};
use crate::factions::{
    Attitude,
    relationships::{Favors, Level, Relationships, Values},
};

settings! {
    /// When people lose patience with the player, and when they do not care.
    pub struct Tolerance {
        /// What was stolen from somebody has to be worth so many caps for them to fight.
        stolen_value: i32 = Game("iCrimeValueAttackValue", 100),
        /// Guards attack at once if the bounty for violent crimes is higher. Never if it is not above 0.
        attack_for_violence: i32 = Game("iAttackOnSightViolent", 2999),
        /// The same for all other crimes.
        attack_for_others: i32 = Game("iAttackOnSightNonViolent", 0),
        /// Guards arrest the player if the bounty for violent crimes is higher. Never if it is not above 0.
        arrest_for_violence: i32 = Game("iArrestOnSightViolent", 999),
        /// The same for all other crimes.
        arrest_for_others: i32 = Game("iArrestOnSightNonViolent", 1000),
        /// How good a friend has to be for each cap of the damage, to ignore a crime.
        friend_factor: f32 = Game("fCrimeFavorMult", 1.0),
        /// How good a friend has to be for any crime.
        friend_base: i32 = Game("iCrimeFavorBaseValue", 0),
        /// How many witnesses say something about a crime.
        comments: i32 = Game("iCrimeCommentNumber", 2),
        /// How often owners only warn a thief.
        steal_warnings: i32 = Game("iStealWarnings", 2),
        /// How many guards come because of a criminal.
        guards: i32 = Game("iNumberGuardsCrimeResponse", 4),
        /// Seconds in which one can get away with a crime by killing all witnesses.
        time_to_silence: f32 = Game("fKillWitnessesTimerSetting", 30.0),
        /// Days after which crimes are forgotten.
        days_remembered: i32 = Game("iAINumberDaysToStayAngryforCrime", 1),
        /// How much easier each unit of its weight makes it to notice a theft.
        weight_factor: f32 = Game("fObjectWeightPickupDetectionMult", 1.0),
        /// Seconds after which an owner is tired of warning.
        warning_time: f32 = Game("fWarningTimer", 5.0),
        /// What a stolen horse is worth, in caps.
        horse_value: i32 = Game("iCrimeGoldStealHorse", 25),
    }
}

/// All settings that decide about crimes.
#[derive(Clone, Copy, Debug, Default)]
#[expect(missing_docs, reason = "the types say it")]
pub struct Rules {
    pub fines: Fines,
    pub patience: Patience,
    pub tolerance: Tolerance,
    pub values: Values,
    pub favors: Favors,
    pub bribes: Bribes,
    pub threats: Threats,
}

/// What does not change while the consequences of a crime are found out.
#[derive(Debug)]
pub struct Scene<'a, P> {
    /// Who is there.
    pub people: &'a P,
    /// What the plugins say.
    pub forms: &'a Forms,
    /// What people are to each other.
    pub relationships: &'a Relationships,
    /// The settings.
    pub rules: &'a Rules,
    /// When it is.
    pub now: Now,
}

impl<P> Clone for Scene<'_, P> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<P> Copy for Scene<'_, P> {}

/// What others have to do because of a crime, in this order.
#[derive(Clone, Debug, PartialEq)]
pub enum Consequence {
    /// Somebody says something about a crime.
    Comment(Comment),
    /// Somebody notices somebody else, whatever they see or hear.
    Notice {
        /// Who.
        who: ActorKey,
        /// Whom.
        whom: ActorKey,
    },
    /// Somebody starts to fight.
    Fight {
        /// Who.
        who: ActorKey,
        /// Against whom.
        against: ActorKey,
    },
    /// Fighters look for somebody where they are now.
    Search {
        /// Who.
        who: ActorKey,
        /// For whom.
        criminal: ActorKey,
    },
    /// Somebody gets alarmed: they go after the criminal or flee.
    Alarm {
        /// Who.
        who: ActorKey,
        /// Because of what.
        crime: CrimeKey,
    },
    /// Whoever is alarmed because of a crime stops, as it is forgotten.
    CalmDown(CrimeKey),
    /// Somebody calls for help, which others hear.
    CallForHelp {
        /// Who.
        who: ActorKey,
        /// Because of what.
        crime: CrimeKey,
    },
    /// Somebody says something about a friend who was killed.
    MournFriend {
        /// Who.
        who: ActorKey,
        /// The friend.
        victim: ReferenceKey,
    },
    /// An owner tells a thief to give something back.
    Warn {
        /// The owner.
        who: ActorKey,
        /// The thief.
        thief: ActorKey,
        /// Whom the thing belongs to.
        owner: Option<Who>,
    },
    /// The player reads something.
    Message(Message),
    /// A bounty changed.
    Bounty(BountyChange),
    /// Quests and statistics are told what happened.
    Happened(Happening),
}

/// What somebody says about a crime.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Comment {
    /// Who says it.
    pub who: ActorKey,
    /// What the crime was.
    pub about: CrimeKind,
    /// Whether they mind.
    pub minds: bool,
    /// Who or what the crime was done to.
    pub target: ReferenceKey,
    /// Whom they say it to or about: the victim of violence, and otherwise the criminal.
    pub partner: Option<ActorKey>,
}

/// What the player reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Message {
    /// So many caps were added to the bounty of a faction (`sAddCrimeGold`).
    Fined(u32, Link<Faction>),
    /// No witness is left. So many caps are not owed any more (`sWitnessKilled`, `sRemoveCrimeGold`).
    WitnessesKilled(u32, Option<Link<Faction>>),
    /// The owner saw the theft and fights (`sStealAttack`).
    CaughtStealing,
    /// The owner saw the theft and wants the thing back (`sStealTakeBack`).
    AskedToGiveBack,
}

/// What happened, for quests and statistics.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Happening {
    /// Somebody was attacked.
    Attacked {
        /// Who.
        victim: ActorKey,
        /// By whom.
        attacker: ActorKey,
        /// Whether somebody saw it who minds.
        is_crime: bool,
    },
    /// Somebody was killed.
    Killed {
        /// Who.
        victim: ActorKey,
        /// By whom, if it is known.
        killer: Option<ActorKey>,
        /// Whether somebody saw it who minds.
        is_crime: bool,
        /// What the two were to each other.
        level: Level,
    },
    /// Somebody went where they may not be.
    Trespassed {
        /// Who.
        who: ActorKey,
        /// Where.
        place: Option<ReferenceKey>,
        /// Whether guards come.
        guards_respond: bool,
    },
    /// The player attacked somebody, which the statistics count.
    PlayerAssaulted,
    /// The player murdered somebody, which the statistics count.
    PlayerMurdered,
    /// The player stole a horse.
    HorseStolen,
    /// It is too late to silence the witnesses of a crime.
    WellKnown(CrimeKey),
}

/// All that the game remembers about crimes.
#[derive(Clone, Debug)]
pub struct Law {
    /// The crimes.
    pub crimes: Crimes,
    /// What the player owes.
    pub bounties: Bounties,
    /// What factions remember.
    pub grudges: Grudges,
    /// What the game remembers about single people.
    pub offenses: Offenses,
    /// Whether the player can commit crimes. Scripts turn it off.
    pub is_enforced: bool,
    /// Somebody whom the player pretends to be.
    pub identity: Option<ActorKey>,
    /// How many crimes the player committed, by kind. For thefts, it is the number of stolen things.
    pub committed: [u32; CrimeKind::ALL.len()],
    /// How often owners only warned the player about thefts.
    pub theft_warnings: Warnings,
    /// How often people only warned the player about a hand in their pocket.
    pub pickpocket_warnings: Warnings,
    /// The last violent crime that somebody saw, until the player gives up.
    pub last_violence: Option<CrimeKey>,
    /// Whether the player gave up since the last violent crime.
    pub tried_to_yield: bool,
    /// What others have to do now. Whoever does it takes it out.
    pub consequences: Vec<Consequence>,
}

impl Default for Law {
    fn default() -> Self {
        Self {
            crimes: Crimes::default(),
            bounties: Bounties::default(),
            grudges: Grudges::default(),
            offenses: Offenses::default(),
            is_enforced: true,
            identity: None,
            committed: [0; CrimeKind::ALL.len()],
            theft_warnings: Warnings::default(),
            pickpocket_warnings: Warnings::default(),
            last_violence: None,
            tried_to_yield: false,
            consequences: Vec::new(),
        }
    }
}

/// Warnings that the player got.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Warnings {
    /// How many.
    pub count: i32,
    /// Seconds until they are forgotten, from the first one.
    pub seconds_left: Option<f32>,
}

impl Warnings {
    /// One more.
    pub fn add(&mut self, tolerance: &Tolerance) {
        self.count = self.count.wrapping_add(1);
        self.seconds_left.get_or_insert(tolerance.warning_time);
    }
}

/// Why somebody is angry at the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anger {
    /// The player did something to them.
    Personal,
    /// The player is an enemy of their faction.
    Faction,
    /// The player stole too much that is theirs.
    Theft,
    /// They are a guard, and the bounty is too high.
    Bounty,
}

impl Law {
    /// Lets the player pretend to be somebody, or nobody any more.
    pub fn pretend(&mut self, identity: Option<ActorKey>) {
        self.identity = identity;
    }

    /// Ends it that the player pretends to be somebody, or only if it is this one. Says whether they did.
    pub fn stop_pretending(&mut self, to_be: Option<ActorKey>) -> bool {
        let is_meant = self.identity.is_some_and(|identity| to_be.is_none_or(|who| who == identity));
        if is_meant {
            self.identity = None;
        }
        is_meant
    }

    /// Whether the player, or whoever they pretend to be, is in a faction.
    pub fn player_is_in(&self, faction: Link<Faction>, people: &impl People) -> bool {
        people.member(self.identity.unwrap_or(people.player())).is_in(faction)
    }

    /// Somebody does what the player wants for some days, or does not any more.
    pub fn set_favor(&mut self, who: ActorKey, reason: Option<Reason>, now: Now, rules: &Rules) {
        let favor = reason.map(|reason| {
            let days = match reason {
                Reason::Bribed => rules.bribes.days,
                Reason::Intimidated => rules.threats.days,
            };
            Favor::new(reason, now.date, days)
        });
        self.offenses.change(who, |offense| offense.favor = favor);
    }

    /// Whether somebody does what the player wants, for this reason.
    pub fn does_favor(&self, who: ActorKey, reason: Reason, now: Now) -> bool {
        let favor = self.offenses.get(who).and_then(|offense| offense.favor);
        favor.is_some_and(|favor| favor.holds(reason, now.date))
    }

    /// Why somebody is angry at the player, if they are.
    ///
    /// Whoever acts because of [`Anger::Theft`] has to make the player a [thief](super::offenses::Offense::is_thief).
    pub fn anger(&self, who: ActorKey, scene: Scene<'_, impl People>) -> Option<Anger> {
        let Scene { people, rules, now, .. } = scene;
        if self.offenses.is_angry_at_player(who) {
            return Some(Anger::Personal);
        }
        let condition = people.condition(who);
        let faction = people.member(who).crime_faction();
        if condition.is_guard {
            let Tolerance { attack_for_violence, attack_for_others, .. } = rules.tolerance;
            let bounty = self.bounties.bounty(faction?);
            let is_wanted = exceeds(bounty.violent, attack_for_violence) || exceeds(bounty.other, attack_for_others);
            return is_wanted.then_some(Anger::Bounty);
        }
        if faction.is_some_and(|faction| self.grudges.is_enemy(faction, now, &rules.patience)) {
            return Some(Anger::Faction);
        }
        if condition.warns_of.is_some() {
            return None;
        }
        let mut stolen = 0_i32;
        for crime in self.offenses.get(who)?.suffered.iter().filter_map(|&crime| self.crimes.get(crime)) {
            if crime.witnesses.contains(&who) {
                stolen = stolen.wrapping_add(crime.value as i32);
                if stolen >= rules.tolerance.stolen_value {
                    return Some(Anger::Theft);
                }
            }
        }
        None
    }

    /// What somebody does about somebody else if there is a fight.
    ///
    /// `is_lenient` leaves out what the player did to them and to the faction that hears of it.
    pub fn attitude(&self, who: ActorKey, whom: ActorKey, is_lenient: bool, scene: Scene<'_, impl People>) -> Attitude {
        let Scene { people, forms, rules, relationships, now } = scene;
        let player = people.player();
        let whom = match self.identity.filter(|_| whom == player) {
            Some(identity) if identity == who => return Attitude::Ally,
            Some(identity) => identity,
            None => whom,
        };
        let (member, other) = (people.member(who), people.member(whom));
        if whom != player {
            let liking = rules.values.value(relationships.level([member.person, other.person]));
            return member.attitude(&other, liking, &rules.values, forms);
        }
        let crime_faction = member.crime_faction();
        let is_enemy = |faction| self.grudges.is_enemy(faction, now, &rules.patience);
        if !is_lenient && (crime_faction.is_some_and(is_enemy) || self.anger(who, scene).is_some()) {
            return Attitude::Enemy;
        }
        let mut factions = member.factions().into_iter();
        if factions.any(|faction| is_enemy(faction) && !(is_lenient && Some(faction) == crime_faction)) {
            return Attitude::Enemy;
        }
        member.attitude(&other, self.liking_of_player(who, scene), &rules.values, forms)
    }

    /// What the player is worth to somebody. People of whom there can be others have no opinion.
    fn liking_of_player(&self, who: ActorKey, scene: Scene<'_, impl People>) -> i32 {
        let Scene { people, rules, relationships, now, .. } = scene;
        if self.does_favor(who, Reason::Intimidated, now) {
            return rules.values.friend;
        }
        if !people.condition(who).is_unique {
            return 0;
        }
        let bases = [people.player(), who].map(|who| people.member(who).person);
        rules.values.value(relationships.level(bases))
    }

    /// Whether somebody does not mind a crime: because of their factions, or because they are a friend and the damage
    /// is small.
    pub fn is_ignored(&self, who: ActorKey, deed: Deed, scene: Scene<'_, impl People>) -> bool {
        let Scene { people, forms, .. } = scene;
        let Some(criminal) = deed.criminal else { return false };
        let victim = deed.target.and_then(|target| people.as_actor(target));
        let member = people.member(who);
        let ignores = |link: Link<Faction>| {
            let (Some(faction), Some(victim)) = (forms.get(link), victim) else { return false };
            if people.member(victim).is_in(link) {
                faction.data.flags & KEEPS_QUIET != 0
            } else {
                fines::ignores(&faction.data, deed.kind)
            }
        };
        if member.factions().into_iter().chain(member.crime_faction()).any(ignores) {
            return true;
        }
        let is_personal = match deed.kind {
            CrimeKind::Pickpocket => true,
            CrimeKind::Attack => deed.target == Some(who.into()),
            CrimeKind::Steal | CrimeKind::Trespass | CrimeKind::Murder | CrimeKind::Escape => false,
        };
        !is_personal && criminal == people.player() && self.is_forgiven_by_friend(who, deed, scene)
    }

    fn is_forgiven_by_friend(&self, who: ActorKey, deed: Deed, scene: Scene<'_, impl People>) -> bool {
        let Scene { people, rules, relationships, .. } = scene;
        if !people.condition(who).is_unique {
            return false;
        }
        let favor = deed.target.map_or(0, |target| whole(people.favor_cost(target)));
        let damage = (deed.value as i32).wrapping_add(favor).max(1);
        let Tolerance { friend_factor, friend_base, .. } = rules.tolerance;
        let needed = whole(damage as f32 * friend_factor + friend_base as f32);
        let bases = [people.player(), who].map(|who| people.member(who).person);
        needed <= relationships.level(bases).rank()
    }

    /// Whether a guard wants to arrest the player. If they fight and are known as a thief, that is forgotten.
    ///
    /// `resists` says whether the player refuses to come with guards, and `is_in_jail` whether they are there or on
    /// their way.
    pub fn arrests(&mut self, guard: ActorKey, resists: bool, is_in_jail: bool, scene: Scene<'_, impl People>) -> bool {
        let Scene { people, rules, now, .. } = scene;
        let player = people.player();
        let (condition, criminal) = (people.condition(guard), people.condition(player));
        let is_busy = condition.is_in_combat || condition.is_alarmed;
        if !condition.is_guard || criminal.is_down || is_busy || resists || is_in_jail {
            return false;
        }
        if criminal.is_in_combat && self.offenses.get(player).is_some_and(|offense| offense.is_thief) {
            self.offenses.change(player, |offense| offense.is_thief = false);
            return true;
        }
        let Some(faction) = people.member(guard).crime_faction() else { return false };
        let bounty = self.bounties.bounty(faction);
        let Tolerance { arrest_for_violence, arrest_for_others, .. } = rules.tolerance;
        self.grudges.is_enemy(faction, now, &rules.patience) && bounty.total() != 0
            || exceeds(bounty.other, arrest_for_others)
            || exceeds(bounty.violent, arrest_for_violence)
    }

    /// Makes the player an enemy of a faction from now on.
    pub fn make_enemy(&mut self, faction: Link<Faction>, now: Now) {
        self.grudges.of_mut(faction).enemy_since = Some(now.hours());
    }

    /// Lets a faction make peace with the player. The crimes that it remembers stay.
    pub fn make_peace(&mut self, faction: Link<Faction>) {
        self.grudges.of_mut(faction).enemy_since = None;
    }

    /// The player refuses to come with the guards of a faction. Those who notice the player fight.
    pub fn resist(&mut self, faction: Link<Faction>, scene: Scene<'_, impl People>) {
        let Scene { people, now, .. } = scene;
        let player = people.player();
        self.grudges.of_mut(faction).resisted_at = Some(now.seconds);
        for &who in people.near() {
            let is_guard_of = people.condition(who).is_guard && people.member(who).crime_faction() == Some(faction);
            if is_guard_of && people.detection(who, player) > 0 {
                self.consequences.push(Consequence::Fight { who, against: player });
            }
        }
    }

    /// The player resists arrest by a faction, or does not any more.
    pub fn set_resisting(&mut self, faction: Link<Faction>, resists: bool, scene: Scene<'_, impl People>) {
        if resists {
            self.make_enemy(faction, scene.now);
            self.alarm_about(scene.people.player());
            self.resist(faction, scene);
        } else {
            self.grudges.of_mut(faction).resisted_at = None;
        }
    }

    /// Somebody did something for which others can be alarmed again.
    pub(super) fn alarm_about(&mut self, criminal: ActorKey) {
        self.offenses.change(criminal, |offense| {
            offense.is_forgiven = false;
            offense.is_arrested = false;
        });
    }

    /// Counts a crime for all factions of somebody that want to know about crimes.
    pub fn count_against(&mut self, victim: ActorKey, is_major: bool, scene: Scene<'_, impl People>) {
        for faction in scene.people.member(victim).factions() {
            self.grudges.count(faction, scene.forms, is_major, 1);
        }
    }

    /// How many crimes there were against all factions of somebody.
    pub fn crimes_against(&self, victim: ActorKey, is_major: bool, people: &impl People) -> i32 {
        let counts = people.member(victim).factions().into_iter().map(|faction| {
            let grudge = self.grudges.of(faction);
            if is_major { grudge.major_crimes } else { grudge.minor_crimes }
        });
        counts.fold(0, i32::wrapping_add)
    }

    /// Lets the faction of a victim, or of whoever owns the victim, want a fine. It counts only for the player.
    pub(super) fn charge(&mut self, victim: ActorKey, key: CrimeKey, scene: Scene<'_, impl People>) {
        let Scene { people, forms, rules, now, .. } = scene;
        let Some(crime) = self.crimes.get(key) else { return };
        let found = crime.faction.or_else(|| people.member(victim).crime_faction());
        let Some(link) = found.or_else(|| self.faction_of_owner(victim, scene)) else { return };
        let (criminal, kind, value) = (crime.criminal, crime.kind, crime.value);
        if let Some(crime) = self.crimes.get_mut(key) {
            crime.faction = Some(link);
        }
        let Some(criminal) = criminal else { return };
        self.offenses.change(criminal, |offense| offense.is_forgiven = false);
        let Some(faction) = forms.get(link).filter(|_| criminal == people.player()) else { return };
        let fine = fines::fine(kind, value, &rules.fines.of(&faction.data));
        if let Some(crime) = self.crimes.get_mut(key) {
            crime.fine = fine.into();
        }
        let change = self.bounties.add(link, kind.is_violent(), fine.into());
        self.consequences.push(Consequence::Bounty(change));
        self.make_enemy(link, now);
        if fine != 0 {
            self.consequences.push(Consequence::Message(Message::Fined(fine.into(), link)));
        }
    }

    fn faction_of_owner(&self, victim: ActorKey, scene: Scene<'_, impl People>) -> Option<Link<Faction>> {
        let Scene { people, forms, .. } = scene;
        let Who::Base(owner) = people.owner(victim.into())? else { return None };
        if let Some(faction) = as_faction(owner, forms) {
            return match someone_of(faction, people) {
                Some(who) => people.member(who).crime_faction(),
                None => Some(faction),
            };
        }
        match people.near().iter().find(|&&who| people.member(who).person == owner.id) {
            Some(&who) => people.member(who).crime_faction(),
            None => forms.get(Link::<f4_forms::person::Person>::new(owner.id))?.data.crime_faction,
        }
    }

    /// Lets factions make peace with the player that were angry for long enough, and forget their crimes.
    pub fn calm_down(&mut self, scene: Scene<'_, impl People>) {
        let Scene { people, rules, now, .. } = scene;
        for faction in self.grudges.calmed(now, &rules.patience) {
            self.make_peace(faction);
            self.forget_all(people, |crime| crime.faction == Some(faction));
        }
    }

    /// Forgets what is over: crimes without witnesses or after some time, and the anger of factions. To be called once
    /// a second.
    pub fn update(&mut self, scene: Scene<'_, impl People>) {
        let Scene { people, rules, now, .. } = scene;
        self.calm_down(scene);
        let (mut forgiven, mut last_faction) = (0_u32, None);
        for kind in CrimeKind::ALL {
            let mut place = 0;
            while let Some(&key) = self.crimes.of_kind(kind).get(place) {
                place += 1;
                if !self.crimes.get(key).is_some_and(|crime| crime.is_settled) {
                    continue;
                }
                if self.is_over(key, scene) {
                    let Some(crime) = self.crimes.get(key).cloned() else { continue };
                    if let Some(faction) = crime.faction {
                        self.forgive(&crime, faction, people);
                        last_faction = Some(faction);
                        if !crime.witnesses.is_empty() || kind == CrimeKind::Attack {
                            forgiven = forgiven.wrapping_add(crime.fine);
                        }
                        self.make_peace(faction);
                    }
                    self.forget(key, people);
                    // Others are looked at again, as in the original.
                    place = 0;
                    continue;
                }
                let Some(crime) = self.crimes.get(key) else { continue };
                if let Some(faction) = crime.faction.filter(|_| !crime.witnesses.is_empty())
                    && !self.grudges.is_enemy(faction, now, &rules.patience)
                {
                    self.make_enemy(faction, now);
                }
            }
        }
        if forgiven != 0 {
            self.consequences.push(Consequence::Message(Message::WitnessesKilled(forgiven, last_faction)));
        }
    }

    /// The player does not owe anything for a crime any more, and its victim is not angry.
    fn forgive(&mut self, crime: &Crime, faction: Link<Faction>, people: &impl People) {
        if crime.criminal == Some(people.player()) {
            let fine = (crime.fine as i32).wrapping_neg();
            let change = self.bounties.take_back(faction, crime.kind.is_violent(), fine);
            self.consequences.push(Consequence::Bounty(change));
        }
        if let Some(victim) = crime.target.and_then(|target| people.as_actor(target)) {
            self.offenses.change(victim, |offense| offense.is_angry_at_player = false);
        }
    }

    /// Whether a crime can be forgotten.
    fn is_over(&mut self, key: CrimeKey, scene: Scene<'_, impl People>) -> bool {
        /// Seconds in which nothing is forgotten.
        const LEAST: f32 = 1.0;
        let Scene { people, rules, now, .. } = scene;
        let is_last = self.tried_to_yield && self.last_violence == Some(key);
        let Some(crime) = self.crimes.get_mut(key) else { return false };
        let elapsed = now.seconds - crime.time;
        if elapsed <= LEAST {
            return false;
        }
        if is_last {
            crime.is_known_for_good = true;
            return false;
        }
        if crime.is_known_for_good {
            return crime.day.wrapping_add_signed(rules.tolerance.days_remembered) <= now.day;
        }
        if elapsed >= rules.tolerance.time_to_silence {
            crime.is_known_for_good = true;
            self.consequences.push(Consequence::Happened(Happening::WellKnown(key)));
            return false;
        }
        let offenses = &self.offenses;
        let cannot_tell = |&who: &ActorKey| {
            let reacts = offenses.get(who).is_some_and(|offense| offense.reacts_to == Some(key));
            people.condition(who).is_dead && !reacts
        };
        crime.witnesses.iter().all(cannot_tell)
    }

    /// Forgets a crime. Its victim is not angry any more, and neither is the faction that wanted the fine, unless there
    /// is another attack or murder that it remembers. What the player owes stays.
    pub fn forget(&mut self, key: CrimeKey, people: &impl People) -> Option<Crime> {
        for offense in self.offenses.iter_mut() {
            offense.suffered.retain(|&other| other != key);
            offense.reacts_to = offense.reacts_to.filter(|&other| other != key);
        }
        let crime = self.crimes.remove(key)?;
        self.consequences.push(Consequence::CalmDown(key));
        if let Some(faction) = crime.faction.filter(|&faction| !self.crimes.has_other_violence(faction, key)) {
            self.make_peace(faction);
            self.grudges.of_mut(faction).resisted_at = None;
        }
        if let Some(victim) = crime.target.and_then(|target| people.as_actor(target)) {
            self.offenses.change(victim, |offense| offense.is_angry_at_player = false);
        }
        if self.last_violence == Some(key) {
            self.last_violence = None;
            self.tried_to_yield = false;
        }
        Some(crime)
    }

    /// Forgets some of the listed crimes.
    fn forget_all(&mut self, people: &impl People, is_meant: impl Fn(&Crime) -> bool) {
        let crimes = self.crimes.listed().filter(|(_, crime)| is_meant(crime)).map(|(key, _)| key);
        for key in crimes.collect::<Vec<_>>() {
            self.forget(key, people);
        }
    }

    /// Forgets what somebody did, suffered or saw who is not in the world any more, or something that was stolen.
    pub fn forget_reference(&mut self, reference: ReferenceKey, people: &impl People) {
        let is_it = |who: ActorKey| ReferenceKey::from(who) == reference;
        self.forget_all(people, |crime| crime.criminal.is_some_and(is_it) || crime.target == Some(reference));
        self.crimes.forget_witness(reference);
        if let Some(who) = people.as_actor(reference) {
            let is_listed = |&key: &CrimeKey| self.crimes.is_listed(key);
            let reacts_to = self.offenses.get(who).and_then(|offense| offense.reacts_to);
            let other = reacts_to.filter(|key| !is_listed(key));
            self.offenses.change(who, |offense| offense.reacts_to = other);
        }
    }

    /// Nobody asks any more what somebody did. Witnesses still know it, and react to it.
    pub fn acquit(&mut self, criminal: ActorKey, people: &impl People) {
        let crimes = self.crimes.listed().filter(|(_, crime)| crime.criminal == Some(criminal));
        let crimes: Vec<_> = crimes.map(|(key, crime)| (key, crime.faction, crime.target)).collect();
        for (key, faction, target) in crimes {
            if let Some(faction) = faction.filter(|&faction| !self.crimes.has_other_violence(faction, key)) {
                self.make_peace(faction);
            }
            if let Some(victim) = target.and_then(|target| people.as_actor(target)) {
                self.offenses.change(victim, |offense| offense.is_angry_at_player = false);
            }
            self.crimes.unlist(key);
        }
    }

    /// Lets those forgive the player who suffered from a crime in the last seconds, as the player gives up. Gives the
    /// crimes, the last one first, so that they can be [remembered again](Self::remember_again) if the fight goes on.
    pub fn take_recent(&mut self, seconds: f32, scene: Scene<'_, impl People>) -> Vec<CrimeKey> {
        let Scene { people, now, .. } = scene;
        let recent = self.crimes.listed().filter(|(_, crime)| now.seconds - crime.time <= seconds);
        let recent = recent.filter_map(|(key, crime)| Some((key, crime.faction, people.as_actor(crime.target?)?)));
        let mut taken = Vec::new();
        for (key, faction, victim) in recent.collect::<Vec<_>>() {
            if let Some(faction) = faction {
                self.make_peace(faction);
            }
            self.offenses.change(victim, |offense| {
                offense.suffered.retain(|&other| other != key);
                offense.is_angry_at_player = false;
            });
            self.crimes.unlist(key);
            taken.insert(0, key);
        }
        taken
    }

    /// Remembers a crime again that was forgiven. The original adds it to the crimes against the criminal, and not to
    /// those against the victim.
    pub fn remember_again(&mut self, key: CrimeKey, scene: Scene<'_, impl People>) {
        let Some(crime) = self.crimes.get(key) else { return };
        let (faction, criminal) = (crime.faction, crime.criminal);
        if let Some(faction) = faction {
            self.make_enemy(faction, scene.now);
        }
        let player = scene.people.player();
        self.crimes.list(key, player);
        if criminal == Some(player) {
            self.offenses.change(player, |offense| offense.suffer(key));
        }
    }

    /// Lets a faction and its guards be content after the player paid or was in jail.
    pub fn settle(&mut self, faction: Link<Faction>, player: ActorKey) {
        self.make_peace(faction);
        let change = self.bounties.clear(faction);
        self.consequences.push(Consequence::Bounty(change));
        self.offenses.change(player, |offense| offense.is_forgiven = false);
    }
}

/// Members do not say who did something to them.
const KEEPS_QUIET: u32 = 1 << 11;

/// What somebody may ignore.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Deed {
    /// What was done.
    pub kind: CrimeKind,
    /// By whom.
    pub criminal: Option<ActorKey>,
    /// To whom or what.
    pub target: Option<ReferenceKey>,
    /// What the damage is worth, in caps.
    pub value: u32,
}

/// The first one near the player whose base is in a faction, and who can tell about a crime.
pub(super) fn someone_of(faction: Link<Faction>, people: &impl People) -> Option<ActorKey> {
    people.near().iter().copied().find(|&who| {
        let condition = people.condition(who);
        let can_tell = !condition.is_down && !condition.is_unconscious;
        can_tell && people.member(who).is_in_by_base(faction) && people.is_close_to_player(who)
    })
}

/// The faction that a form is, if it is one.
pub(super) fn as_faction(form: Link<Any>, forms: &Forms) -> Option<Link<Faction>> {
    let link = Link::new(form.id);
    forms.get(link).map(|_: &f4_forms::Form<Faction>| link)
}

/// Whether a bounty is above a limit that only counts if it is above 0.
fn exceeds(caps: u32, limit: i32) -> bool {
    u32::try_from(limit).is_ok_and(|limit| limit > 0 && caps > limit)
}

/// The whole number that the original makes of a float.
fn whole(number: f32) -> i32 {
    if number.abs() < 2_147_483_648.0 { number as i32 } else { i32::MIN }
}
