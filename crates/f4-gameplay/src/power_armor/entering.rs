//! Getting into power armor.

use f4_ai::values::Known;
use f4_forms::{
    Any, FormId, FormType, Link,
    activator::Furniture,
    equipment::{Armor, WeaponKind},
    leveled::LeveledItem,
};
use f4_world::ownership::Who;

use super::{
    Change, Deed, Phase, Seat, Suit, ValueChange,
    battery::{NO_CORE, charge},
    core_change::{first_particulars, first_removal, one_of_first},
    looks::{attach, part_made_from},
    pieces::{CONDITIONS, head_condition, protects, worn},
};
use crate::{
    equipment::{Body, PutOn, TakeOff, choosing::Judge},
    inventory::{
        Particulars, Stack,
        moving::{Delivery, Reason},
    },
};

/// The conditions of the limbs that somebody has without power armor.
const LIMBS: [Known; 7] = [
    Known::PerceptionCondition,
    Known::EnduranceCondition,
    Known::LeftAttackCondition,
    Known::RightAttackCondition,
    Known::LeftMobilityCondition,
    Known::RightMobilityCondition,
    Known::BrainCondition,
];

/// How somebody begins to get into power armor.
#[derive(Clone, Copy, Debug)]
pub struct Approach {
    /// Whether an animation lets them in.
    pub is_animated: bool,
    /// Whether the camera follows them.
    pub is_watched: bool,
    /// Whether they use furniture already.
    pub is_seated: bool,
    /// Whether models are read ahead: `bPreloadPAEnter:GamePlay` says so, for who is close by in a cell that is there.
    pub reads_ahead: bool,
}

/// How somebody gets into power armor.
#[derive(Clone, Copy, Debug)]
pub enum Entrance<'a> {
    /// They get into their [`Frame`](super::Frame).
    Frame {
        /// Whether an animation lets them in, and did its part. If not, they are inside at once.
        is_animated: bool,
        /// Whose the frame is, if it is theft: see [`robbed`].
        robbed: Option<Who>,
    },
    /// They begin in power armor. Their record names the frame, or else they get one with nothing on it.
    Begins(Option<&'a Furniture>),
}

/// Who is robbed if somebody takes a frame: who owns it, or else its cell.
///
/// `is_allowed` says whether who takes it may use what belongs to that owner, and `is_no_crime` whether the frame is
/// marked so that nobody minds.
pub fn robbed(
    owner: Option<Who>,
    of_cell: Option<Who>,
    is_allowed: impl FnOnce() -> bool,
    is_no_crime: bool,
) -> Option<Who> {
    owner.or(of_cell).filter(|_| !is_allowed() && !is_no_crime)
}

impl<B: Body> Change<'_, '_, '_, B> {
    /// Somebody begins to get into the frame, before the animation does the rest.
    pub fn approach(&mut self, approach: Approach) {
        let Approach { is_animated, is_watched, is_seated, reads_ahead } = approach;
        match self.suit.get_or_insert_default().phase {
            Phase::New | Phase::Entering => self.set_phase(Phase::Entering),
            // They turn back before they were out.
            Phase::WaitsForBody => self.step_out(None, Seat { is_watched, is_seated }),
            Phase::Inside | Phase::WaitsForFrame | Phase::WaitsForAnimations | Phase::SteppingOut => {}
        }
        if is_animated {
            if reads_ahead {
                self.tell(Deed::ReadAhead);
            }
            if is_watched {
                self.let_camera_pass(true);
            }
        }
        self.tell(Deed::FrameLeveled);
    }

    /// Somebody is in power armor from now on: they wear the pieces, and have the race for it.
    ///
    /// What they wear comes off, but for what covers the head.
    pub fn enter(&mut self, entrance: Entrance<'_>, judge: &(impl Judge + ?Sized)) {
        let forms = self.forms();
        if !matches!(entrance, Entrance::Frame { is_animated: true, .. }) {
            self.suit.get_or_insert_default().phase = Phase::Entering;
        }
        self.hold_limbs(false);
        for condition in CONDITIONS {
            self.change(condition.link(), ValueChange::Set(0.0));
        }
        let frame = self.frame.as_ref().map(|frame| frame.holder.id);
        if let Some(suit) = self.suit.as_mut().filter(|_| frame.is_some()) {
            suit.frame = frame;
        }
        let frame_armor = self.frame_armor(false);
        self.undress();
        let suit = self.suit.get_or_insert_default();
        suit.is_worn = true;
        self.dressing.wearer.is_in_power_armor = true;
        if let Some(race) = self.known.race.and_then(|race| forms.get(race)) {
            self.dressing.wearer.race = &race.data;
        }
        let part = match entrance {
            Entrance::Frame { robbed, .. } => {
                if let Some(owner) = robbed {
                    self.tell(Deed::Stolen(owner));
                }
                let part = self.take_pieces();
                self.want_ways();
                part
            }
            Entrance::Begins(Some(furniture)) => {
                let part = self.begin_with(furniture, judge);
                self.want_ways();
                part
            }
            Entrance::Begins(None) => None,
        };
        if let Some(frame_armor) = frame_armor {
            self.wear_frame(frame_armor, part);
        }
        if let Entrance::Frame { is_animated, .. } = entrance {
            self.hide_frame(is_animated);
        }
        if self.is_player() {
            self.tell(Deed::ColorsChanged(true));
            self.tell(Deed::LightOff);
        } else {
            self.tell(Deed::StyleChanged);
        }
        self.begin_charge();
        self.set_phase(Phase::Inside);
        if self.is_player() {
            self.tell(Deed::CockpitShown(true));
        }
    }

    /// Lets crippled limbs not count while somebody is in power armor, or lets them count again.
    ///
    /// Each crippled limb is healed a little and crippled again for that, so that everything follows that depends on it.
    pub(super) fn hold_limbs(&mut self, they_count: bool) {
        /// Enough that a limb is not crippled.
        const HEALED: f32 = 1.0;

        let limbs = LIMBS.map(|limb| (limb.link(), self.now(limb.link())));
        let crippled: Vec<_> = limbs.into_iter().filter(|(_, condition)| *condition <= 0.0).collect();
        for (limb, condition) in &crippled {
            self.change(*limb, ValueChange::Damage(HEALED - condition));
        }
        let ignored = if they_count { 0.0 } else { 1.0 };
        self.change(Known::IgnoreCrippledLimbs.link(), ValueChange::Set(ignored));
        for (limb, condition) in &crippled {
            self.change(*limb, ValueChange::Damage(condition - HEALED));
        }
    }

    /// Takes off what one cannot wear inside: all armor that does not cover the head, and what stands for bare fists.
    /// Armor comes back on later.
    fn undress(&mut self) {
        let forms = self.forms();
        self.dressing.inventory.mark_to_wear_again(|object| forms.armor.get(object).is_some(), forms);
        let Some(head) = head_condition(self.own_race, forms) else { return };
        let is_unfit = |object: FormId| {
            let covers_head = |armor: &Armor| protects(armor, head, forms);
            let armor = forms.armor.get(object).map(|armor| !covers_head(&armor.data));
            let weapon = forms
                .weapons
                .get(object)
                .map(|weapon| matches!(weapon.data.stats.kind, None | Some(WeaponKind::HandToHand)));
            armor.or(weapon).unwrap_or(false)
        };
        let unfit = worn(self.dressing.inventory).map(|(object, _)| object).filter(|object| is_unfit(*object));
        for object in unfit.collect::<Vec<_>>() {
            self.dressing.take_off(&TakeOff { is_forced: true, ..TakeOff::new(object) });
        }
    }

    /// Takes the pieces from the frame and puts them on. Gives the core of the frame, which stays there. If there are
    /// several, the last one counts.
    fn take_pieces(&mut self) -> Option<FormId> {
        let forms = self.forms();
        let Self { dressing, frame, known, .. } = self;
        let frame = frame.as_mut()?;
        let objects: Vec<FormId> = frame.inventory.held().iter().map(|held| held.object()).collect();
        let mut core = None;
        let mut pieces: Vec<(FormId, Stack)> = Vec::new();
        for object in objects {
            if forms.armor.get(object).is_some() {
                // They belong to who wears them now, and do not go when the frame is filled anew.
                let first = frame.inventory.change_one(object, 0, forms, |stack| {
                    stack.particulars.item.leveled_list = None;
                    stack.clone()
                });
                pieces.extend(first.map(|first| (object, first)));
            } else if known.is_core(object, forms) {
                core = Some(object);
            }
        }
        for (object, first) in pieces {
            let to = (dressing.wearer.holder, &mut *dressing.inventory);
            frame.inventory.hand_over(frame.holder, first_removal(object), Reason::Ordinary, to, dressing.exchange);
            let stacks = dressing.inventory.get(object).map_or(&[][..], |held| held.stacks());
            let stack = stacks.iter().position(|stack| stack.can_join(&first, forms)).unwrap_or(0);
            dressing.put_on(&PutOn::new(object, stack));
        }
        core
    }

    /// Gives somebody who begins in power armor what the record of their frame says, and puts it on. Gives the core.
    fn begin_with(&mut self, furniture: &Furniture, judge: &(impl Judge + ?Sized)) -> Option<FormId> {
        let forms = self.forms();
        let mut core = None;
        for Link { id, .. } in furniture.contents.items.iter().filter_map(|entry| entry.item) {
            let dressing = &mut self.dressing;
            let is_list = forms.type_of(id) == Some(LeveledItem::TAG);
            let came = if is_list {
                dressing.inventory.receive_drawn(dressing.wearer.holder, id, dressing.exchange)
            } else {
                vec![id]
            };
            for object in came {
                if forms.armor.get(object).is_some() {
                    if !is_list {
                        let one = Delivery::new(object, 1);
                        dressing.inventory.receive(dressing.wearer.holder, one, dressing.exchange);
                    }
                    dressing.put_on(&PutOn::new(object, 0));
                } else if core.is_none() && self.known.is_core(object, forms) {
                    core = Some(object);
                    if is_list {
                        dressing.lose(one_of_first(object), judge, |inventory, holder, removal, exchange| {
                            inventory.discard(holder, removal, exchange);
                        });
                    }
                }
            }
        }
        core
    }

    fn want_ways(&mut self) {
        if self.is_near() {
            self.tell(Deed::WaysWanted);
        }
    }

    /// Gives somebody the armor that stands for the frame, which they cannot take off. A core is a part of it.
    fn wear_frame(&mut self, frame_armor: FormId, core: Option<FormId>) {
        let forms = self.forms();
        let mut particulars = Particulars::default();
        if let Some(part) = core.and_then(|core| part_made_from(core, forms)) {
            attach(particulars.assembly.get_or_insert_default(), part, forms);
        }
        let dressing = &mut self.dressing;
        let delivery = Delivery { particulars, ..Delivery::new(frame_armor, 1) };
        dressing.inventory.receive(dressing.wearer.holder, delivery, dressing.exchange);
        dressing.put_on(&PutOn { is_forced: true, ..PutOn::new(frame_armor, 0) });
        dressing.inventory.set_fixed(frame_armor, true, forms);
    }

    fn hide_frame(&mut self, is_animated: bool) {
        if self.is_near() {
            self.tell(Deed::BodyReplaced);
        }
        self.tell(Deed::FrameHidden);
        if is_animated {
            self.tell(Deed::ControlsLocked(false));
            if let Some(frame) = self.frame.as_ref().map(|frame| frame.holder.id) {
                self.tell(Deed::Found(frame));
            }
            self.set_phase(Phase::Inside);
            self.tell(Deed::StoodUp);
        }
    }

    /// The charge is that of the core in the frame. People who begin in power armor have a full one, and a frame without
    /// a core has none.
    fn begin_charge(&mut self) {
        let forms = self.forms();
        self.change(charge(), ValueChange::Set(self.rules.capacity));
        let Some(frame) = &self.frame else { return };
        let core = self.known.core_in(frame.inventory, forms);
        let left = core.and_then(|core| first_particulars(frame.inventory, core)?.item.health());
        if core.is_none() {
            self.change(charge(), ValueChange::Set(NO_CORE));
        } else if let Some(missing) = self.rules.missing(left) {
            self.change(charge(), ValueChange::Damage(missing));
        }
    }

    /// Puts on again what somebody wears in power armor, after all was taken off: a frame, and all pieces that they
    /// have. Without a frame, they are not in power armor any more.
    pub fn dress_again(&mut self, judge: &(impl Judge + ?Sized)) {
        let forms = self.forms();
        let old = self.frame_armor(false).filter(|frame| self.dressing.inventory.count(*frame) > 0);
        let Some(old) = old else {
            *self.suit = None;
            return;
        };
        let mut particulars = first_particulars(self.dressing.inventory, old).cloned().unwrap_or_default();
        particulars.unique = None;
        self.dressing.lose(one_of_first(old), judge, |inventory, holder, removal, exchange| {
            inventory.discard(holder, removal, exchange);
        });
        let Some(new) = self.frame_armor(true) else { return };
        let dressing = &mut self.dressing;
        let delivery = Delivery { particulars, ..Delivery::new(new, 1) };
        dressing.inventory.receive(dressing.wearer.holder, delivery, dressing.exchange);
        dressing.inventory.mark_to_wear_again(|object| forms.armor.get(object).is_some(), forms);
        dressing.put_on(&PutOn { is_heard: true, ..PutOn::new(new, 0) });
        dressing.inventory.set_fixed(new, true, forms);
        let armor = dressing.inventory.held().iter().filter_map(|held| forms.armor.get(held.object()));
        let pieces: Vec<FormId> = armor.filter(|armor| self.known.is_piece(armor)).map(|armor| armor.id).collect();
        for piece in pieces {
            self.dressing.put_on(&PutOn { is_heard: true, ..PutOn::new(piece, 0) });
        }
        self.take_over();
    }

    /// Somebody who was in power armor is there again after a save was read: their model is read with the race for it.
    pub fn resume(&mut self) {
        self.suit.get_or_insert_default().is_worn = true;
        self.tell(Deed::BodyOutdated);
        if let Some(frame) = &mut self.frame {
            *frame.looks = None;
        }
        self.tell(Deed::WaysWanted);
        if self.is_player() {
            self.tell(Deed::ColorsChanged(true));
        }
    }

    pub(super) fn let_camera_pass(&mut self, passes: bool) {
        if let Some(Suit { camera_passes, .. }) = self.suit {
            *camera_passes = passes;
        }
        self.tell(Deed::CameraPasses(passes));
    }
}

/// What somebody is, as an owner.
pub(super) fn as_owner(base: FormId) -> Who {
    Who::Base(Link::<Any>::new(base))
}
