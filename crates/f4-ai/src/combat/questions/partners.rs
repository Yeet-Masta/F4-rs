//! Who of a group can do something together with somebody.

use bitflags::bitflags;
use f4_core::settings::settings;
use f4_navigation::Moves;
use f4_world::ActorKey;

bitflags! {
    /// What a partner has to be like.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Needs: u32 {
        /// They can come along.
        const MOVES = 1;
        /// Something is between them and their target.
        const IS_HIDDEN = 1 << 1;
        /// They fight from a distance.
        const SHOOTS = 1 << 2;
        /// They fight with what is in their hands.
        const STRIKES = 1 << 3;
    }
}

/// What moves somebody at the moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mover {
    /// Nothing ever asks for their movement.
    Absent,
    /// Nothing does now.
    Idle,
    /// Something with so high a rank.
    Ranked(u32),
}

/// How somebody can move, as far as they could come along with others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mobility {
    /// Whether they can move at all.
    pub is_mobile: bool,
    /// Where they can be.
    pub moves: Moves,
    /// Whether they may go to where the other one is, and there is nothing that keeps them from it.
    pub may_go_there: bool,
    /// Whether their legs are hurt.
    pub is_lame: bool,
    /// Whether they do not move because others ask them to.
    pub refuses_requests: bool,
    /// What moves them now.
    pub mover: Mover,
}

impl Mobility {
    /// Whether they could come along with somebody who moves like this.
    pub fn can_come(&self, moves: Moves) -> bool {
        let can_leave = match self.mover {
            Mover::Absent => true,
            // They have nothing to do that one could do together.
            Mover::Idle | Mover::Ranked(0) => false,
            // A higher one is too important to leave it.
            Mover::Ranked(rank) => rank <= 2,
        };
        self.is_mobile
            && self.moves == moves
            && self.may_go_there
            && !self.is_lame
            && !self.refuses_requests
            && can_leave
    }
}

/// Somebody else of a group who fights now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Comrade {
    /// Who it is.
    pub actor: ActorKey,
    /// The square of their distance. Nothing if they are in another world.
    pub distance_squared: Option<f32>,
    /// Whether nothing is between them and their target.
    pub has_clear_view: bool,
    /// Whether they shoot, or use magic.
    pub shoots: bool,
    /// Whether they strike.
    pub strikes: bool,
    /// Whether they flee.
    pub is_fleeing: bool,
    /// Whether they use cover.
    pub uses_cover: bool,
    /// Whether they follow a way.
    pub is_on_way: bool,
    /// How they can move.
    pub mobility: Mobility,
}

impl Comrade {
    /// Whether they are what somebody needs who moves like this.
    pub fn fits(&self, needs: Needs, moves: Moves) -> bool {
        let has = |need: Needs, is_so: bool| !needs.contains(need) || is_so;
        has(Needs::IS_HIDDEN, !self.has_clear_view)
            && has(Needs::SHOOTS, self.shoots)
            && has(Needs::STRIKES, self.strikes)
            && has(Needs::MOVES, self.mobility.can_come(moves))
            && !self.is_fleeing
    }
}

settings! {
    /// Who is the better partner.
    pub struct PartnerSettings {
        /// The factor for those who use cover.
        in_cover: f32 = Game("fCombatFindPartnerUsingCoverScoreMult", 0.1),
        /// The factor for those who follow a way.
        on_way: f32 = Game("fCombatFindPartnerPathingScoreMult", 0.25),
    }
}

impl PartnerSettings {
    /// Who could do something together with somebody who moves like this, the best one first. `comrades` are all others
    /// of the group who are alive and fight now.
    pub fn find<'a>(
        &self,
        comrades: impl IntoIterator<Item = &'a Comrade>,
        distance: f32,
        needs: Needs,
        moves: Moves,
    ) -> Vec<ActorKey> {
        let farthest = distance * distance;
        let mut partners: Vec<(f32, ActorKey)> = Vec::new();
        for comrade in comrades {
            let Some(distance_squared) = comrade.distance_squared.filter(|distance| *distance < farthest) else {
                continue;
            };
            if comrade.fits(needs, moves) {
                let for_cover = if comrade.uses_cover { self.in_cover } else { 1.0 };
                let for_way = if comrade.is_on_way { self.on_way } else { 1.0 };
                let score = farthest / distance_squared * for_cover * for_way;
                partners.insert(place_of(&partners, score), (score, comrade.actor));
            }
        }
        partners.into_iter().map(|(_, actor)| actor).collect()
    }
}

/// Where somebody with a score goes in a list that is sorted from the highest one down.
///
/// Among equal ones, this is before the one that it finds first, and depends on how it looks for it, as in the original.
fn place_of(partners: &[(f32, ActorKey)], score: f32) -> usize {
    let (mut low, mut high) = (0, partners.len());
    while low < high {
        let middle = low + (high - 1 - low) / 2;
        let other = partners[middle].0;
        if other > score {
            low = middle + 1;
        } else if other < score {
            high = middle;
        } else {
            return middle;
        }
    }
    low
}

#[cfg(test)]
mod tests {
    use slotmap::KeyData;

    use super::*;

    const COMES: Mobility = Mobility {
        is_mobile: true,
        moves: Moves::WALK,
        may_go_there: true,
        is_lame: false,
        refuses_requests: false,
        mover: Mover::Ranked(1),
    };

    fn comrade(number: u64, distance: f32) -> Comrade {
        Comrade {
            actor: KeyData::from_ffi(1 << 32 | number).into(),
            distance_squared: Some(distance * distance),
            has_clear_view: true,
            shoots: true,
            strikes: false,
            is_fleeing: false,
            uses_cover: false,
            is_on_way: false,
            mobility: COMES,
        }
    }

    #[test]
    fn near_ones_who_have_nothing_else_to_do_come_first() {
        let comrades = [
            comrade(1, 300.0),
            comrade(2, 200.0),
            // As if they were twice as far away.
            Comrade { is_on_way: true, ..comrade(3, 200.0) },
            comrade(4, 600.0),
            Comrade { is_fleeing: true, ..comrade(5, 10.0) },
            Comrade { distance_squared: None, ..comrade(6, 10.0) },
        ];
        let found = PartnerSettings::default().find(&comrades, 500.0, Needs::SHOOTS, Moves::WALK);
        assert_eq!(found, [1, 0, 2].map(|index: usize| comrades[index].actor));
    }

    #[test]
    fn who_can_come_along() {
        assert!(COMES.can_come(Moves::WALK) && !COMES.can_come(Moves::WALK | Moves::SWIM));
        assert!(!Mobility { mover: Mover::Ranked(3), ..COMES }.can_come(Moves::WALK));
        assert!(!Mobility { mover: Mover::Ranked(0), ..COMES }.can_come(Moves::WALK));
        assert!(!Mobility { mover: Mover::Idle, ..COMES }.can_come(Moves::WALK));
    }
}
