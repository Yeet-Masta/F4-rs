//! How people begin to follow somebody because the game tells them to.

use f4_forms::{
    Any, FormId, Link,
    package::{PackageTarget, TargetChoice},
};

use crate::packages::{
    choose::{Content, MadePackage},
    inputs::older::{Details, Older},
    old::steps::Step,
    rules::{
        flags::Flags,
        kind::{Action, Kind},
    },
};

/// What somebody does when they should come to the player to talk.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Occupation {
    /// The kind of their package, if they have one.
    pub kind: Option<Kind>,
    /// The step that they are at.
    pub step: Step,
    /// Whether somebody commands them, or they obey or talk to the player already.
    pub is_with_player: bool,
    /// Whether their package lets them greet the player and come closer for it.
    pub greets: bool,
}

impl Occupation {
    /// Whether they leave it for the player. Who goes somewhere comes once they are there.
    pub fn lets_come(&self) -> bool {
        match self.kind {
            None => true,
            Some(_) if self.is_with_player || self.greets => true,
            Some(Kind::Wander) => self.step == Step::Wander,
            Some(Kind::Travel | Kind::Explore) => self.step == Step::Done,
            Some(_) => false,
        }
    }
}

/// A package to follow somebody, who may be so far away.
fn follow(id: FormId, leader: Link<Any>, distance: i32, action: Action) -> Option<(MadePackage, Older)> {
    let mut older = Older::new(Kind::Follow)?;
    older.flags |= Flags::MUST_REACH_PLACE | Flags::MUST_COMPLETE;
    older.target = Some(PackageTarget { who: TargetChoice::Reference(Some(leader)), value: distance });
    Some((MadePackage::older(id, older.clone(), action), older))
}

impl MadePackage {
    /// Comes to the player to talk. Who talks from where they are, as with `stays`, only turns and may be far away.
    ///
    /// If their package has the weapon out, this one does too.
    pub fn come_to_player(id: FormId, player: Link<Any>, stays: bool, own: Option<&Self>) -> Option<Self> {
        const FAR: i32 = 3000;
        const NEAR: i32 = 200;

        let (mut package, mut older) = follow(id, player, if stays { FAR } else { NEAR }, Action::Follow)?;
        if let Some(own) = own {
            older.flags |= Flags::from_bits_retain(own.package.flags) & Flags::WEAPON_DRAWN;
            package.package.combat_style = own.package.combat_style;
        }
        package.package.flags = older.flags.bits();
        package.content = Content::Older(older);
        Some(package)
    }

    /// Follows somebody who escorts them, to the place of that `escort`.
    pub fn follow_escort(id: FormId, leader: Link<Any>, escort: &Self) -> Option<Self> {
        let Content::Older(own) = &escort.content else { return None };
        let distance = own.target.map_or(0, |target| target.value);
        let (_, mut older) = follow(id, leader, distance, Action::FollowWithEscort)?;
        older.place = own.place.map(|mut place| {
            if let Some(Details::Escort { follow_radius, .. }) = own.details() {
                place.radius = *follow_radius;
            }
            place
        });
        Some(Self::older(id, older, Action::FollowWithEscort).inherit(&escort.package))
    }
}
