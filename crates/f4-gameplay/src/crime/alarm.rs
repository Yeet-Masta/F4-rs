//! What follows at once when somebody does something: who sees it, which faction wants a fine, and who gets angry.

use f4_forms::{
    Any, Form, FormId, Link,
    faction::{CrimeValues, Faction},
    person::Person,
};
use f4_world::{ActorKey, ReferenceKey, ownership::Who};

use super::{
    Crime, CrimeKey, CrimeKind, Law, People,
    law::{Comment, Consequence, Deed, Happening, Message, Scene, as_faction, someone_of},
    people::{Cause, Warning},
};

/// What a thief takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theft {
    /// The thing, or the container or person that it is taken out of.
    pub from: Option<ReferenceKey>,
    /// What is taken, if it is not the thing itself.
    pub loot: Option<Loot>,
    /// How many things.
    pub count: u32,
    /// What it is worth, in caps, if there is no loot.
    pub value: u32,
    /// Whom it belongs to, if not whom `from` belongs to.
    pub owner: Option<Who>,
    /// Whether the owner may only warn the thief.
    pub allows_warning: bool,
    /// It is a horse or power armor, for which nobody only warns.
    pub is_ride: bool,
    /// What it is taken from is a horse.
    pub is_from_horse: bool,
    /// Its owner has a keyword with which nobody ignores the theft.
    pub is_never_ignored: bool,
}

/// Things of a kind that somebody takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loot {
    /// What they are.
    pub base: Link<Any>,
    /// What one of them is worth, in caps.
    pub value: i32,
    /// What one of them weighs.
    pub weight: f32,
    /// Whether it is somebody, such as a horse.
    pub is_person: bool,
}

/// A faction that may want a fine, while one after the other of the witnesses is looked at.
#[derive(Default)]
struct Claim {
    /// The one that wants it now.
    faction: Option<Link<Faction>>,
    /// The first one of a witness who is no guard.
    of_witness: Option<Link<Faction>>,
    /// Whether a guard claimed it for theirs.
    is_of_guard: bool,
}

impl Claim {
    /// Another faction can want the fine if nobody has one from a witness yet.
    fn is_open_for(&self, faction: Option<Link<Faction>>) -> Option<Link<Faction>> {
        faction.filter(|_| self.of_witness.is_none() && self.faction != faction)
    }

    /// Lets the faction of a witness claim it.
    fn take(&mut self, faction: Link<Faction>, is_guard: bool) {
        if is_guard {
            self.faction = Some(faction);
            self.is_of_guard = true;
        } else {
            self.of_witness = Some(faction);
        }
    }

    /// Who wants the fine in the end.
    fn settle(&mut self) {
        if let Some(faction) = self.of_witness.filter(|_| !self.is_of_guard) {
            self.faction = Some(faction);
        }
    }
}

impl Law {
    /// Somebody attacks somebody else. `is_minor` says that the weapon does not really hurt.
    pub fn attack(&mut self, victim: ActorKey, attacker: ActorKey, is_minor: bool, scene: Scene<'_, impl People>) {
        let Scene { people, forms, rules, .. } = scene;
        let player = people.player();
        let (hurt, hurting) = (people.condition(victim), people.condition(attacker));
        let is_allowed = hurt.is_in_kill_move
            || attacker == player && !self.is_enforced
            || hurt.is_combatant && hurting.is_combatant
            || hurting.is_guard
            || people.would_attack(victim, attacker, Cause::None);
        if is_allowed {
            return;
        }
        let faction = people.member(victim).crime_faction();
        let minds = faction.and_then(|faction| forms.get(faction)).is_some_and(|faction| {
            let value = rules.fines.of(&faction.data).assault.into();
            let (criminal, target) = (Some(attacker), Some(victim.into()));
            !self.is_ignored(victim, Deed { kind: CrimeKind::Attack, criminal, target, value }, scene)
        });
        if !minds {
            if attacker == player && people.detection(victim, attacker) > 0 {
                self.offenses.change(victim, |offense| offense.is_angry_at_player = true);
            }
            return;
        }
        // The original also counts those that others commit.
        self.commit(CrimeKind::Attack, 1);
        let mut crime = Crime::new(CrimeKind::Attack, Some(attacker), Some(victim.into()), scene.now);
        crime.faction = faction;
        let key = self.crimes.add(crime);
        let is_seen = self.show_attack(key, victim, attacker, scene);
        self.crimes.list(key, player);
        self.comment(victim, key, true, scene);
        let notices = || !hurt.is_dead && people.detection(victim, attacker) > 0;
        let is_crime = is_seen.by_enemy || notices();
        if is_crime {
            self.charge(victim, key, scene);
            if attacker == player {
                self.tell(key, victim);
                self.remember_violence(victim, key, scene);
                self.consequences.push(Consequence::Happened(Happening::PlayerAssaulted));
            }
            self.call_for_help(victim, key);
        }
        self.settle_crime(key);
        if !hurt.is_unimportant {
            let is_crime = is_crime || is_seen.by_guard;
            self.consequences.push(Consequence::Happened(Happening::Attacked { victim, attacker, is_crime }));
        }
        self.count_against(victim, !is_minor, scene);
    }

    /// Lets everybody near see an attack.
    fn show_attack(
        &mut self,
        key: CrimeKey,
        victim: ActorKey,
        attacker: ActorKey,
        scene: Scene<'_, impl People>,
    ) -> Seen {
        let Scene { people, forms, .. } = scene;
        let mut seen = Seen::default();
        let mut claim = Claim { faction: self.faction_of(key), ..Claim::default() };
        for who in self.witnesses(key, people) {
            if who == victim || people.detection(who, attacker) <= 0 {
                continue;
            }
            let is_guard = people.condition(who).is_guard;
            seen.by_guard |= is_guard;
            self.show(key, who);
            let member = people.member(who);
            let cares = !people.would_attack(who, victim, Cause::None)
                && claim.faction.is_some_and(|faction| member.cares_about_crimes(faction, forms))
                && people.detection(who, people.player()) > 0;
            if cares {
                seen.by_enemy = true;
                let other = claim.is_open_for(member.crime_faction());
                if let Some(faction) = other.filter(|&faction| fines(faction, scene).assault > 0) {
                    claim.take(faction, is_guard);
                }
            }
        }
        claim.settle();
        self.set_faction(key, claim.faction);
        seen
    }

    /// Somebody kills somebody else, or nobody knows who did it.
    pub fn murder(&mut self, victim: ActorKey, killer: Option<ActorKey>, scene: Scene<'_, impl People>) {
        let Scene { people, relationships, .. } = scene;
        let player = people.player();
        let is_player = killer == Some(player);
        if is_player && !self.is_enforced {
            return;
        }
        let killer_condition = killer.map(|killer| people.condition(killer)).unwrap_or_default();
        let killed = people.condition(victim);
        let is_war = killed.is_combatant && (killer_condition.is_combatant || killer_condition.is_guard);
        let is_crime = is_player && !is_war && self.commit_murder(victim, player, scene);
        if killed.is_unimportant {
            return;
        }
        let level =
            killer.map(|killer| relationships.level([people.member(killer).person, people.member(victim).person]));
        let level = level.unwrap_or_default();
        self.consequences.push(Consequence::Happened(Happening::Killed { victim, killer, is_crime, level }));
    }

    /// The player murders somebody. Says whether it is a crime that somebody saw.
    fn commit_murder(&mut self, victim: ActorKey, player: ActorKey, scene: Scene<'_, impl People>) -> bool {
        let Scene { people, forms, .. } = scene;
        let mut crime = Crime::new(CrimeKind::Murder, Some(player), Some(victim.into()), scene.now);
        crime.faction = people.member(victim).crime_faction();
        let key = self.crimes.add(crime);
        self.crimes.list(key, player);
        self.commit(CrimeKind::Murder, 1);
        self.consequences.push(Consequence::Happened(Happening::PlayerMurdered));
        // Once guards are after somebody, every murder is known.
        let mut is_seen = has_alarmed_guard(people);
        let mut claim = Claim { faction: self.faction_of(key), ..Claim::default() };
        for who in self.witnesses(key, people) {
            let condition = people.condition(who);
            let member = people.member(who);
            let cares = claim.faction.is_some_and(|faction| member.cares_about_crimes(faction, forms));
            if !condition.is_near || !cares || people.detection(who, player) <= 0 {
                continue;
            }
            is_seen = true;
            if claim.of_witness.is_some() || people.would_attack(who, victim, Cause::None) {
                continue;
            }
            let other = claim.is_open_for(member.crime_faction());
            if let Some(faction) = other.filter(|&faction| fines(faction, scene).murder > 0) {
                claim.take(faction, condition.is_guard);
                self.show(key, who);
            }
        }
        claim.settle();
        self.set_faction(key, claim.faction);
        if is_seen {
            self.count_against(victim, true, scene);
            self.charge(victim, key, scene);
            self.remember_violence(victim, key, scene);
            self.consequences.push(Consequence::CallForHelp { who: victim, crime: key });
        }
        self.settle_crime(key);
        is_seen
    }

    /// Somebody is caught with a hand in somebody's pocket.
    pub fn pickpocket(
        &mut self,
        thief: ActorKey,
        victim: ActorKey,
        loot: Option<Loot>,
        count: u32,
        scene: Scene<'_, impl People>,
    ) {
        let Scene { people, forms, now, .. } = scene;
        let player = people.player();
        let condition = people.condition(victim);
        if thief == player && !self.is_enforced || condition.warns_of == Some(Warning::Pickpocket) {
            return;
        }
        self.consequences.push(Consequence::Notice { who: victim, whom: thief });
        let value = loot.map_or(0, |loot| worth(&loot, count)).max(1);
        let (kind, target) = (CrimeKind::Pickpocket, Some(victim.into()));
        let deed = Deed { kind, criminal: Some(thief), target, value };
        let is_trespassing = self.offenses.get(victim).is_some_and(|offense| offense.is_trespassing);
        if self.is_ignored(victim, deed, scene) || is_trespassing {
            self.say(victim, deed, victim.into(), false, scene);
            self.offenses.change(victim, |offense| offense.noticed_pickpocket = true);
            return;
        }
        if thief != player && people.condition(thief).sneaks_perfectly {
            return;
        }
        let key = self.crimes.add(with_loot(Crime::new(kind, Some(thief), target, now), loot, count, scene));
        self.consequences.push(Consequence::Notice { who: thief, whom: victim });
        self.offenses.change(victim, |offense| offense.suffer(key));
        self.count_against(victim, false, scene);
        self.tell(key, thief);
        self.crimes.list(key, player);
        self.offenses.change(thief, |offense| {
            if !offense.is_thief {
                offense.is_thief = true;
                offense.stole_on = Some(now.date);
            } else if offense.stole_on.is_some_and(|date| date.day != now.date.day) {
                offense.is_thief = false;
            }
        });
        self.comment(victim, key, true, scene);
        self.consequences.push(Consequence::Alarm { who: victim, crime: key });
        // The original forgets to ask for the faction of the victim.
        let mut claim = Claim::default();
        for who in self.witnesses(key, people) {
            let member = people.member(who);
            let other = claim.is_open_for(member.crime_faction());
            let cares = other.filter(|&faction| {
                fines(faction, scene).pickpocket > 0
                    && claim.faction.is_some_and(|faction| member.cares_about_crimes(faction, forms))
                    && people.detection(who, player) > 0
            });
            if let Some(faction) = cares {
                claim.take(faction, people.condition(who).is_guard);
            }
            self.show(key, who);
        }
        claim.settle();
        self.set_faction(key, claim.faction);
        self.call_for_help(thief, key);
        self.charge(victim, key, scene);
        if !condition.is_guard {
            self.offenses.change(victim, |offense| offense.is_angry_at_player = true);
        }
        if !self.crimes.get(key).is_some_and(|crime| crime.guards_respond) {
            self.consequences.push(Consequence::Fight { who: victim, against: thief });
        }
        if let Some(faction) = claim.faction {
            self.make_enemy(faction, now);
        }
        self.settle_crime(key);
    }

    /// Somebody takes something that is not theirs. Nothing happens if it is neither the player nor somebody who
    /// follows them. What followers take, the player has taken.
    pub fn steal(&mut self, thief: ActorKey, theft: Theft, scene: Scene<'_, impl People>) {
        let people = scene.people;
        let player = people.player();
        let is_teammate = people.condition(thief).is_teammate;
        if !is_teammate && thief != player {
            return;
        }
        if self.steal_as(thief, theft, scene) == Blame::Player {
            self.steal_as(player, Theft { allows_warning: true, ..theft }, scene);
        }
    }

    fn steal_as(&mut self, thief: ActorKey, theft: Theft, scene: Scene<'_, impl People>) -> Blame {
        let Scene { people, now, .. } = scene;
        let player = people.player();
        if thief == player && !self.is_enforced {
            return Blame::Settled;
        }
        let value = theft.loot.map_or(theft.value, |loot| worth(&loot, theft.count)).max(1);
        let from = theft.from.and_then(|from| people.as_actor(from));
        let deed = Deed { kind: CrimeKind::Steal, criminal: Some(thief), target: theft.from, value };
        if let (Some(from), Some(target)) = (from, theft.from)
            && !theft.is_never_ignored
            && self.is_ignored(from, deed, scene)
        {
            self.say(from, deed, target, false, scene);
            return Blame::Settled;
        }
        let owner = theft.owner.or_else(|| people.owner(theft.from?));
        let claimed = from.and_then(|from| people.member(from).crime_faction());
        let crime = Crime::new(CrimeKind::Steal, Some(thief), theft.from, now);
        let crime = Crime { owner: theft.owner, faction: claimed, ..crime };
        let key = self.crimes.add(with_loot(crime, theft.loot, theft.count, scene));
        self.crimes.list(key, player);
        let Some(victim) = self.find_owner(owner, key, thief == player, scene) else {
            self.miss(thief, value, people);
            return Blame::Settled;
        };
        let condition = people.condition(victim);
        let is_noticed = !condition.is_dead && people.detection(victim, player) > 0;
        self.set_faction(key, people.member(victim).crime_faction());
        let mut warns = is_noticed
            // As in the original, this asks the thief and not the owner. The player never attacks themselves.
            && !people.would_attack(thief, player, Cause::None)
            && condition.is_near
            && !condition.is_in_scene
            && theft.allows_warning
            && self.theft_warnings.count < scene.rules.tolerance.steal_warnings
            && !theft.is_ride;
        if thief == player {
            self.commit(CrimeKind::Steal, theft.count);
            if theft.is_from_horse {
                self.consequences.push(Consequence::Happened(Happening::HorseStolen));
            }
        }
        if condition.is_near && is_noticed {
            self.consequences.push(Consequence::Notice { who: victim, whom: thief });
            if !warns {
                self.tell(key, victim);
            }
            self.offenses.change(victim, |offense| offense.suffer(key));
        }
        let is_carrying = people.condition(player).is_carrying;
        self.offenses.change(thief, |offense| {
            if offense.is_thief {
                offense.is_thief = offense.stole_on.is_none_or(|date| date.day == now.date.day);
                warns &= !offense.is_thief;
            } else if !is_carrying {
                offense.is_thief = true;
                offense.stole_on = Some(now.date);
            }
        });
        if warns {
            let owner = theft.owner.or_else(|| people.owner(from?.into()));
            self.warn(victim, thief, owner, scene);
            return Blame::Settled;
        }
        if people.condition(thief).is_teammate {
            return Blame::Player;
        }
        self.count_against(victim, false, scene);
        if let Some(target) = theft.from {
            self.say(thief, deed, target, true, scene);
        }
        if condition.is_near && is_noticed {
            self.consequences.push(Consequence::Message(Message::CaughtStealing));
            self.consequences.push(Consequence::Alarm { who: victim, crime: key });
        }
        self.settle_theft(key, Caught { victim, claimed, value, is_noticed }, scene);
        Blame::Settled
    }

    /// An owner who does not fight yet only warns a thief.
    fn warn(&mut self, who: ActorKey, thief: ActorKey, owner: Option<Who>, scene: Scene<'_, impl People>) {
        if !scene.people.condition(who).is_in_combat {
            self.consequences.push(Consequence::Message(Message::AskedToGiveBack));
            self.consequences.push(Consequence::Warn { who, thief, owner });
            self.theft_warnings.add(&scene.rules.tolerance);
        }
    }

    /// Lets everybody near see a theft, and the right faction want a fine.
    fn settle_theft(&mut self, key: CrimeKey, caught: Caught, scene: Scene<'_, impl People>) {
        let Scene { people, forms, now, .. } = scene;
        let Caught { victim, claimed, value, mut is_noticed } = caught;
        let player = people.player();
        let Some((thief, target)) = self.crimes.get(key).and_then(|crime| Some((crime.criminal?, crime.target))) else {
            return;
        };
        let mut claim = Claim { faction: claimed, ..Claim::default() };
        let can_answer = self.faction_of(key).is_some() && can_be_caught(Some(thief), people);
        if let Some(faction) = claimed.filter(|_| can_answer && thief == player) {
            let stolen = &mut self.bounties.stolen_mut(faction).noticed;
            *stolen = stolen.wrapping_add(value);
        }
        let witnesses = if can_answer { self.witnesses(key, people) } else { Vec::new() };
        for who in witnesses {
            if target == Some(who.into()) {
                continue;
            }
            let member = people.member(who);
            let cares = |claim: &Claim| claim.faction.is_some_and(|faction| member.cares_about_crimes(faction, forms));
            let other = claim.is_open_for(member.crime_faction()).filter(|&faction| {
                fines(faction, scene).steal_factor > 0.0 && cares(&claim) && people.detection(who, player) > 0
            });
            if let Some(faction) = other {
                claim.take(faction, people.condition(who).is_guard);
                if claim.is_of_guard {
                    self.set_faction(key, claim.faction);
                }
            }
            is_noticed = is_noticed || people.detection(who, thief) > 0 && cares(&claim);
            self.show(key, who);
        }
        let had_witness = claim.of_witness.is_some() && !claim.is_of_guard;
        claim.settle();
        if had_witness {
            self.set_faction(key, claim.faction);
        }
        if is_noticed {
            if let Some(faction) = claim.faction {
                self.set_faction(key, claim.faction);
                self.make_enemy(faction, now);
            }
            self.charge(victim, key, scene);
            self.call_for_help(thief, key);
        } else {
            self.miss(thief, value, people);
        }
        self.settle_crime(key);
    }

    /// Nobody saw how the player stole something. The faction of the place only knows that it is gone.
    fn miss(&mut self, thief: ActorKey, value: u32, people: &impl People) {
        if let Some(faction) = people.faction_of_place().filter(|_| thief == people.player()) {
            let stolen = &mut self.bounties.stolen_mut(faction).unnoticed;
            *stolen = stolen.wrapping_add(value);
        }
    }

    /// The one that something was stolen from: an owner who is near and sees it, or else the only one who there is.
    fn find_owner(
        &mut self,
        owner: Option<Who>,
        key: CrimeKey,
        by_player: bool,
        scene: Scene<'_, impl People>,
    ) -> Option<ActorKey> {
        let Scene { people, forms, .. } = scene;
        // For a single actor, it is everybody with the same base.
        let owner = match owner? {
            Who::Base(owner) => owner,
            Who::Actor(actor) => Link::new(people.member(people.numbered(actor)?).person),
        };
        let faction = as_faction(owner, forms);
        if let Some(who) = self.find_owner_who_sees(owner.id, faction, key, by_player, scene) {
            return Some(who);
        }
        let person = match faction {
            Some(faction) => match only_member(faction, scene) {
                (_, Some(who)) => return Some(who),
                (person, None) => person?,
            },
            None => forms.get(Link::<Person>::new(owner.id))?,
        };
        is_unique(person).then(|| people.only_one(person.id))?
    }

    /// The first one near the player who owns something and notices the thief.
    fn find_owner_who_sees(
        &mut self,
        person: FormId,
        faction: Option<Link<Faction>>,
        key: CrimeKey,
        by_player: bool,
        scene: Scene<'_, impl People>,
    ) -> Option<ActorKey> {
        let Scene { people, rules, .. } = scene;
        let player = people.player();
        let crime = self.crimes.get(key)?;
        let (criminal, target, value) = (crime.criminal, crime.target, crime.value);
        let noise = if crime.weight > 0.0 { crime.weight * rules.tolerance.weight_factor } else { crime.weight };
        for &who in people.near() {
            let (member, condition) = (people.member(who), people.condition(who));
            let is_owner = faction.map_or(member.person == person, |faction| member.is_in_by_base(faction));
            if !is_owner || condition.is_down || condition.is_unconscious {
                continue;
            }
            let detection = if by_player { people.detection(who, player) } else { people.best_detection_of_player() };
            let deed = Deed { kind: CrimeKind::Steal, criminal, target, value };
            if by_player && self.is_ignored(who, deed, scene) {
                if let Some(target) = target.filter(|_| detection > 0) {
                    self.say(who, deed, target, false, scene);
                }
            } else if detection as f32 + noise > 0.0 {
                return Some(who);
            }
        }
        None
    }

    /// The player is where they may not be, or does it again after `earlier`. `owner` is whose place it is.
    pub fn trespass(
        &mut self,
        who: ActorKey,
        place: Option<ReferenceKey>,
        owner: Option<Link<Any>>,
        earlier: Option<CrimeKey>,
        scene: Scene<'_, impl People>,
    ) -> Option<CrimeKey> {
        let Scene { people, now, .. } = scene;
        let player = people.player();
        // What followers do, the player does.
        let who = if people.condition(who).is_teammate { player } else { who };
        if who != player || !self.is_enforced {
            return None;
        }
        let key = earlier.unwrap_or_else(|| {
            let key = self.crimes.add(Crime::new(CrimeKind::Trespass, Some(who), place, now));
            self.crimes.list(key, player);
            key
        });
        self.crimes.get(key)?;
        self.commit(CrimeKind::Trespass, 1);
        if let Some(owner) = owner {
            self.report_trespass(key, owner, scene);
        }
        if self.faction_of(key).is_some() && can_be_caught(Some(who), people) {
            for witness in self.witnesses(key, people) {
                self.show(key, witness);
            }
        }
        let guards_respond = self.crimes.get(key)?.guards_respond;
        self.consequences.push(Consequence::Happened(Happening::Trespassed { who, place, guards_respond }));
        self.settle_crime(key);
        Some(key)
    }

    /// Lets the owner of a place, or their faction, want a fine for a trespass.
    fn report_trespass(&mut self, key: CrimeKey, owner: Link<Any>, scene: Scene<'_, impl People>) {
        let Scene { people, forms, .. } = scene;
        let witness = match as_faction(owner, forms) {
            Some(faction) => someone_of(faction, people).or_else(|| only_member(faction, scene).1),
            None => people.near().iter().copied().find(|&who| people.member(who).person == owner.id),
        };
        if let Some(witness) = witness {
            self.charge(witness, key, scene);
            self.call_for_help(people.player(), key);
            return;
        }
        let person = forms.get(Link::<Person>::new(owner.id));
        if let Some(faction) = person.and_then(|person| person.data.crime_faction) {
            let fine = fines(faction, scene).trespass;
            if let Some(crime) = self.crimes.get_mut(key) {
                crime.fine = fine.into();
                crime.faction = Some(faction);
            }
        }
    }

    /// Everybody near who can react to a crime.
    fn witnesses(&self, key: CrimeKey, people: &impl People) -> Vec<ActorKey> {
        let Some(crime) = self.crimes.get(key).filter(|crime| can_be_caught(crime.criminal, people)) else {
            return Vec::new();
        };
        let can_react = |&who: &ActorKey| {
            let condition = people.condition(who);
            let is_able = !condition.is_ridden
                && !condition.is_unconscious
                && !condition.is_paralyzed
                && !condition.is_down
                && !condition.is_gone;
            is_able && !condition.is_commanded && !condition.is_teammate && crime.criminal != Some(who)
        };
        people.near().iter().copied().filter(can_react).collect()
    }

    /// Somebody says something about a crime.
    fn comment(&mut self, who: ActorKey, key: CrimeKey, minds: bool, scene: Scene<'_, impl People>) {
        let Some(crime) = self.crimes.get(key) else { return };
        let Crime { kind, criminal, target: Some(target), value, .. } = *crime else { return };
        self.say(who, Deed { kind, criminal, target: Some(target), value }, target, minds, scene);
    }

    /// Somebody says something about what somebody did, if they can talk and a faction would hear of it.
    pub(super) fn say(
        &mut self,
        who: ActorKey,
        deed: Deed,
        target: ReferenceKey,
        minds: bool,
        scene: Scene<'_, impl People>,
    ) {
        let people = scene.people;
        let condition = people.condition(who);
        if condition.is_dead || !condition.can_talk || people.member(who).crime_faction().is_none() {
            return;
        }
        let partner = if deed.kind.is_violent() { people.as_actor(target) } else { deed.criminal };
        let comment = Comment { who, about: deed.kind, minds, target, partner };
        self.consequences.push(Consequence::Comment(comment));
    }

    /// Lets a witness know of a crime, and react to it soon.
    fn show(&mut self, key: CrimeKey, who: ActorKey) {
        self.tell(key, who);
        self.offenses.change(who, |offense| offense.reacts_to = Some(key));
    }

    pub(super) fn tell(&mut self, key: CrimeKey, who: ActorKey) {
        if let Some(crime) = self.crimes.get_mut(key) {
            crime.tell(who);
        }
    }

    /// The player did something to somebody that their faction and its guards do not forget so soon.
    fn remember_violence(&mut self, victim: ActorKey, key: CrimeKey, scene: Scene<'_, impl People>) {
        self.offenses.change(victim, |offense| offense.suffer(key));
        if let Some(faction) = self.faction_of(key) {
            self.make_enemy(faction, scene.now);
            self.alarm_about(scene.people.player());
            self.resist(faction, scene);
        }
        self.last_violence = Some(key);
        self.tried_to_yield = false;
    }

    fn call_for_help(&mut self, who: ActorKey, key: CrimeKey) {
        if self.faction_of(key).is_some() {
            self.consequences.push(Consequence::CallForHelp { who, crime: key });
        }
    }

    fn faction_of(&self, key: CrimeKey) -> Option<Link<Faction>> {
        self.crimes.get(key)?.faction
    }

    fn set_faction(&mut self, key: CrimeKey, faction: Option<Link<Faction>>) {
        if let Some(crime) = self.crimes.get_mut(key) {
            crime.faction = faction;
        }
    }

    fn settle_crime(&mut self, key: CrimeKey) {
        if let Some(crime) = self.crimes.get_mut(key) {
            crime.is_settled = true;
        }
    }

    fn commit(&mut self, kind: CrimeKind, count: u32) {
        let committed = &mut self.committed[kind as usize];
        *committed = committed.wrapping_add(count);
    }
}

/// Who saw an attack.
#[derive(Clone, Copy, Default)]
struct Seen {
    /// A guard, who may not mind.
    by_guard: bool,
    /// Somebody who minds.
    by_enemy: bool,
}

/// Who answers for a theft.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Blame {
    /// Nobody else.
    Settled,
    /// The player, because of a follower.
    Player,
}

/// A theft whose owner was found.
struct Caught {
    victim: ActorKey,
    /// The faction of whoever it was taken from.
    claimed: Option<Link<Faction>>,
    /// What it is worth, in caps.
    value: u32,
    is_noticed: bool,
}

/// Whether any guard is after somebody.
fn has_alarmed_guard(people: &impl People) -> bool {
    people.loaded().iter().map(|&who| people.condition(who)).any(|who| who.is_guard && who.is_alarmed)
}

/// Nobody reacts to what somebody did who is dead or not there.
fn can_be_caught(criminal: Option<ActorKey>, people: &impl People) -> bool {
    let condition = criminal.map(|criminal| people.condition(criminal));
    !condition.is_some_and(|condition| condition.is_dead || condition.is_gone)
}

/// What a faction wants for crimes.
fn fines(faction: Link<Faction>, scene: Scene<'_, impl People>) -> CrimeValues {
    let Scene { forms, rules, .. } = scene;
    forms.get(faction).map(|faction| rules.fines.of(&faction.data)).unwrap_or_default()
}

/// What so many things are worth, in caps.
fn worth(loot: &Loot, count: u32) -> u32 {
    (loot.value as u32).wrapping_mul(count)
}

fn with_loot(crime: Crime, loot: Option<Loot>, count: u32, scene: Scene<'_, impl People>) -> Crime {
    let Some(loot) = loot else { return crime };
    let (value, weight) = if loot.is_person {
        // The original does not say what a horse weighs.
        (scene.rules.tolerance.horse_value as u32, 0.0)
    } else {
        (worth(&loot, count), loot.weight * count as f32)
    };
    Crime { loot: Some((loot.base, count)), value, weight, ..crime }
}

/// The first person in a faction of whom there is only one, and the first of them who is in the world and still in it.
fn only_member<'a>(
    faction: Link<Faction>,
    scene: Scene<'a, impl People>,
) -> (Option<&'a Form<Person>>, Option<ActorKey>) {
    let Scene { people, forms, .. } = scene;
    let mut first = None;
    for person in forms.people.iter().filter(|person| is_unique(person)) {
        if first.is_none() && people.factions().member(person, None).is_in_by_base(faction) {
            first = Some(person);
        }
        if let Some(who) = people.only_one(person.id).filter(|&who| people.member(who).is_in(faction)) {
            return (Some(person), Some(who));
        }
    }
    (first, None)
}

fn is_unique(person: &Form<Person>) -> bool {
    const IS_UNIQUE: u32 = 1 << 5;
    person.data.stats.flags & IS_UNIQUE != 0
}
