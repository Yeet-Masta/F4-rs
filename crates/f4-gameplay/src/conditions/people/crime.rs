//! Questions about crimes, bounties and the law, and about bribes and threats.

use f4_ai::conditions::{
    ParameterKind::{Form, Number, Reference},
    Question,
};
use f4_forms::{Any, Link, faction::Faction};
use f4_world::{ActorKey, ReferenceKey};

use super::{Function, Player, actor, form, number, one, subject, two};

/// What these questions have to know.
pub trait Crime: Player {
    /// Whether somebody knows of a crime of this kind that somebody else did to them. Without a kind, any counts.
    fn suffered_crime(&self, victim: ActorKey, criminal: ActorKey, kind: Option<CrimeKind>) -> bool;

    /// The faction that hears of crimes against somebody.
    fn crime_faction(&self, actor: ActorKey) -> Option<Link<Faction>>;

    /// Whether somebody is in a faction that cares about crimes against another one.
    fn cares_about_crimes(&self, actor: ActorKey, against: Link<Faction>) -> bool;

    /// The bounty of a faction on the player, in caps.
    fn bounty(&self, faction: Link<Faction>) -> Bounty;

    /// How many caps the player has.
    fn players_caps(&self) -> u32;

    /// What the player stole from a faction is worth, in caps.
    fn stolen_worth(&self, faction: Link<Faction>) -> StolenWorth;

    /// Whether the player murdered somebody.
    fn is_player_murderer(&self) -> bool;

    /// Whether somebody is an enemy of the player because of a crime.
    fn is_enemy_by_crime(&self, actor: ActorKey) -> bool;

    /// The base of whom the crime was done to for which the conditions are asked now.
    fn victim(&self) -> Option<Link<Any>>;

    /// What somebody is one of.
    fn base(&self, reference: ReferenceKey) -> Option<Link<Any>>;

    /// Whether somebody is under arrest.
    fn is_arrested(&self, actor: ActorKey) -> bool;

    /// Whether somebody arrests somebody else.
    fn is_arresting(&self, actor: ActorKey) -> bool;

    /// Whether the player has bribed somebody.
    fn is_bribed(&self, actor: ActorKey) -> bool;

    /// Whether the player has intimidated somebody.
    fn is_intimidated(&self, actor: ActorKey) -> bool;

    /// Whether the player could bribe somebody now.
    fn can_be_bribed(&self, actor: ActorKey) -> bool;

    /// Whether the player could intimidate somebody now.
    fn can_be_intimidated(&self, actor: ActorKey) -> bool;
}

/// A kind of crime.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the names say it")]
pub enum CrimeKind {
    Theft,
    Pickpocketing,
    Trespassing,
    Attack,
    Murder,
    Escape,
    /// The game does not use it.
    Unused,
}

impl CrimeKind {
    const ALL: [Self; 7] =
        [Self::Theft, Self::Pickpocketing, Self::Trespassing, Self::Attack, Self::Murder, Self::Escape, Self::Unused];

    /// The one with the number that conditions have. Others mean any crime.
    fn from_number(number: u32) -> Option<Self> {
        Self::ALL.get(usize::try_from(number).ok()?).copied()
    }
}

/// A bounty in caps. The original asks for each of these by itself, so the total stands here too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bounty {
    /// All of it.
    pub total: u32,
    /// For violence.
    pub violent: u32,
    /// For anything else.
    pub nonviolent: u32,
}

/// What stolen things are worth, in caps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StolenWorth {
    /// Those of whose theft the faction knows.
    pub noticed: u32,
    /// Those of whose theft it does not know.
    pub unnoticed: u32,
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Crime>(id: u16) -> Option<Function<W>> {
    Some(match id {
        116 => Function::<W>::whether("IsIntimidatedbyPlayer", W::is_intimidated),
        122 => Function::<W>::whether_asked("GetCrime", suffered_crime).with(two(Reference, Number)),
        152 => Function::<W>::whether_asked("GetIsCrimeFaction", is_crime_faction).with(one(Form)),
        176 => Function::<W>::whether_asked("IsPCAMurderer", |world, _| world.is_player_murderer()).without_subject(),
        // The original has no answer but this one.
        192 => Function::<W>::whether_asked("GetIgnoreCrime", |_, _| false).without_subject(),
        314 => Function::<W>::whether("IsActorAVictim", |world, actor| {
            world.base(actor.into()).is_some_and(|base| world.victim() == Some(base))
        }),
        366 => Function::<W>::asked("GetStolenItemValueNoCrime", |world, question| {
            stolen_worth(world, question).unnoticed as f32
        })
        .with(one(Form))
        .without_subject(),
        373 => {
            Function::<W>::asked("GetStolenItemValue", |world, question| stolen_worth(world, question).noticed as f32)
                .with(one(Form))
                .without_subject()
        }
        375 => about_bounty("GetCrimeGoldViolent", |world, question| caps(world, question, |bounty| bounty.violent)),
        376 => {
            about_bounty("GetCrimeGoldNonviolent", |world, question| caps(world, question, |bounty| bounty.nonviolent))
        }
        402 => Function::<W>::whether("IsBribedbyPlayer", W::is_bribed),
        458 => Function::<W>::whether("GetActorCrimePlayerEnemy", W::is_enemy_by_crime),
        459 => about_bounty("GetCrimeGold", |world, question| caps(world, question, |bounty| bounty.total)),
        497 => Function::<W>::whether_asked("CanPayCrimeGold", |world, question| {
            bounty(world, question).is_some_and(|bounty| world.players_caps() >= bounty.total)
        })
        .with(one(Form)),
        652 => Function::<W>::whether_asked("GetInSharedCrimeFaction", shares_crime_faction).with(one(Reference)),
        654 => Function::<W>::whether("GetBribeSuccess", W::can_be_bribed),
        655 => Function::<W>::whether("GetIntimidateSuccess", W::can_be_intimidated),
        656 => Function::<W>::whether("GetArrestedState", W::is_arrested),
        657 => Function::<W>::whether("GetArrestingActor", W::is_arresting),
        _ => return None,
    })
}

/// A function about the bounty of a faction, or of the one that hears of crimes against somebody.
const fn about_bounty<W: Crime>(name: &'static str, caps: fn(&W, &Question<'_>) -> f32) -> Function<W> {
    Function::asked(name, caps).with(one(Form))
}

fn suffered_crime(world: &impl Crime, question: &Question<'_>) -> bool {
    subject(world, question).zip(actor(world, question, 0)).is_some_and(|(victim, criminal)| {
        world.suffered_crime(victim, criminal, CrimeKind::from_number(number(question, 1)))
    })
}

/// Also true if no faction hears of crimes against somebody, and the condition names none.
fn is_crime_faction(world: &impl Crime, question: &Question<'_>) -> bool {
    subject(world, question).is_some_and(|actor| world.crime_faction(actor) == form(question, 0))
}

fn shares_crime_faction(world: &impl Crime, question: &Question<'_>) -> bool {
    let faction = || world.crime_faction(actor(world, question, 0)?);
    subject(world, question).zip(faction()).is_some_and(|(actor, faction)| world.cares_about_crimes(actor, faction))
}

fn stolen_worth(world: &impl Crime, question: &Question<'_>) -> StolenWorth {
    form(question, 0).map_or_else(StolenWorth::default, |faction| world.stolen_worth(faction))
}

/// The bounty of the faction that the condition names, or of the one that hears of crimes against somebody. Nothing if
/// the question is not about an actor, also if it names a faction.
fn bounty(world: &impl Crime, question: &Question<'_>) -> Option<Bounty> {
    let actor = subject(world, question)?;
    let faction = form(question, 0).or_else(|| world.crime_faction(actor));
    Some(faction.map_or_else(Bounty::default, |faction| world.bounty(faction)))
}

fn caps(world: &impl Crime, question: &Question<'_>, part: impl Fn(Bounty) -> u32) -> f32 {
    bounty(world, question).map_or(0.0, |bounty| part(bounty) as f32)
}
