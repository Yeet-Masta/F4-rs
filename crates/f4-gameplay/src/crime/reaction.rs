//! What witnesses do a moment after a crime.

use f4_world::ActorKey;

use super::{
    Crime, CrimeKind, Law, People,
    law::{Consequence, Deed, Scene},
    people::Cause,
};

/// How a witness reacts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reaction {
    /// They fight against the criminal.
    Fight,
    /// They go after the criminal, or flee.
    Alarm,
    /// They do not mind.
    Forget,
}

impl Law {
    /// Lets somebody react to the crime that they saw last, if all that follows from it at once is done.
    ///
    /// They only forget it once they know whether they see the criminal and the victim. Until then, this has to be
    /// called again.
    pub fn react(&mut self, who: ActorKey, scene: Scene<'_, impl People>) {
        let Some(offense) = self.offenses.get(who) else { return };
        let is_searching = offense.is_searching;
        let Some(key) = offense.reacts_to else { return };
        let Some(crime) = self.crimes.get(key) else {
            self.offenses.change(who, |offense| offense.reacts_to = None);
            return;
        };
        if !crime.is_settled {
            return;
        }
        let Scene { people, forms, .. } = scene;
        let condition = people.condition(who);
        if is_searching {
            if condition.is_in_combat && condition.is_searching && crime.fine == 0 {
                self.charge(who, key, scene);
            }
            self.offenses.change(who, |offense| {
                offense.is_searching = false;
                offense.reacts_to = None;
            });
            return;
        }
        let Crime { kind, criminal, target, faction, fine, .. } = *crime;
        let victim = target.and_then(|target| people.as_actor(target));
        let deed = Deed { kind, criminal, target, value: fine };
        let cares = faction.is_some_and(|faction| people.member(who).cares_about_crimes(faction, forms));
        let sees = |whom: Option<ActorKey>| whom.filter(|&whom| people.detection(who, whom) > 0);
        if let Some(criminal) = sees(criminal).filter(|_| cares) {
            let minds = !self.is_ignored(who, deed, scene);
            if !condition.is_in_combat {
                let reaction = if !minds {
                    Reaction::Forget
                } else if !condition.is_guard && self.fights_for(who, criminal, victim, deed, scene) {
                    Reaction::Fight
                } else {
                    Reaction::Alarm
                };
                self.act(who, criminal, deed, reaction, scene);
                return;
            }
            if minds {
                self.offenses.change(who, |offense| offense.reacts_to = None);
                return;
            }
        }
        if let Some(victim) = sees(victim) {
            let helps = criminal.filter(|&criminal| {
                let helps_victim = || {
                    people.would_help(who, victim) && (!people.would_help(who, criminal) || faction.is_some() && cares)
                };
                condition.is_guard && cares || people.would_attack(who, criminal, Cause::None) || helps_victim()
            });
            if let Some(criminal) = helps {
                self.avenge(who, criminal, deed, scene);
                return;
            }
            if kind == CrimeKind::Murder {
                self.say_again(who, deed, true, scene);
            }
        }
        let is_known = |whom: Option<ActorKey>| whom.is_none_or(|whom| people.has_looked_for(who, whom));
        if is_known(criminal) && is_known(victim) {
            if let Some(crime) = self.crimes.get_mut(key) {
                crime.witnesses.retain(|&witness| witness != who);
            }
            self.offenses.change(who, |offense| offense.reacts_to = None);
        }
    }

    /// Whether somebody who sees the criminal fights at once. For a victim of murder that they would help, they do only
    /// as long as there is something left to say about it, as in the original.
    fn fights_for(
        &self,
        who: ActorKey,
        criminal: ActorKey,
        victim: Option<ActorKey>,
        deed: Deed,
        scene: Scene<'_, impl People>,
    ) -> bool {
        let Scene { people, rules, .. } = scene;
        let crime = self.offenses.get(who).and_then(|offense| self.crimes.get(offense.reacts_to?));
        let is_news = crime.is_some_and(|crime| i32::from(crime.comments) < rules.tolerance.comments);
        let is_grave = matches!(deed.kind, CrimeKind::Murder | CrimeKind::Escape);
        people.would_attack(who, criminal, Cause::None)
            || is_news && is_grave && victim.is_some_and(|victim| people.would_help(who, victim))
    }

    /// Somebody who sees the criminal reacts.
    fn act(
        &mut self,
        who: ActorKey,
        criminal: ActorKey,
        deed: Deed,
        reaction: Reaction,
        scene: Scene<'_, impl People>,
    ) {
        let Some(key) = self.offenses.get(who).and_then(|offense| offense.reacts_to) else { return };
        match reaction {
            Reaction::Fight => {
                self.tell(key, who);
                self.consequences.push(Consequence::Fight { who, against: criminal });
            }
            Reaction::Alarm => {
                self.tell(key, who);
                self.say_again(who, deed, true, scene);
                self.consequences.push(Consequence::Alarm { who, crime: key });
            }
            Reaction::Forget => {
                if self.say_again(who, deed, false, scene)
                    && let Some(crime) = self.crimes.get_mut(key)
                {
                    crime.witnesses.retain(|&witness| witness != who);
                }
            }
        }
        self.offenses.change(who, |offense| offense.reacts_to = None);
    }

    /// Somebody who sees the victim, but not the criminal, goes to look for them.
    fn avenge(&mut self, who: ActorKey, criminal: ActorKey, deed: Deed, scene: Scene<'_, impl People>) {
        if criminal == scene.people.player() {
            self.offenses.change(who, |offense| offense.is_angry_at_player = true);
        }
        self.consequences.push(Consequence::Fight { who, against: criminal });
        self.consequences.push(Consequence::Search { who, criminal });
        if let Some(target) = deed.target.filter(|_| deed.kind == CrimeKind::Murder) {
            self.consequences.push(Consequence::MournFriend { who, victim: target });
        }
        self.offenses.change(who, |offense| offense.is_searching = true);
    }

    /// Says something about the crime that somebody reacts to, unless enough others did. Says whether it was so.
    fn say_again(&mut self, who: ActorKey, deed: Deed, minds: bool, scene: Scene<'_, impl People>) -> bool {
        let Some(key) = self.offenses.get(who).and_then(|offense| offense.reacts_to) else { return false };
        let Some(crime) = self.crimes.get_mut(key) else { return false };
        if i32::from(crime.comments) >= scene.rules.tolerance.comments {
            return false;
        }
        crime.comments = crime.comments.wrapping_add(1);
        if let Some(target) = deed.target {
            self.say(who, deed, target, minds, scene);
        }
        true
    }
}
