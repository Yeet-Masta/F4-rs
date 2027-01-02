//! Getting out of power armor.
//!
//! That takes several steps, as models have to be read: the frame appears where somebody stands, their things change
//! between them and the frame, and then they step out of it. Nobody waits for models far from the player.

use f4_ai::values::Known;
use f4_forms::{FormId, Link, activator::Furniture};
use f4_save::actor::Attention;

use super::{
    Change, Deed, Phase, ValueChange,
    battery::charge,
    core_change::{first_particulars, first_removal, one_of_first},
    entering::as_owner,
    pieces::{CONDITIONS, worn},
};
use crate::{
    equipment::{Body, TakeOff, choosing::Judge, letting_go::Leaving},
    inventory::moving::{PERSON_OF_PLAYER, Reason, Removal},
};

/// How a frame comes to who gets out.
#[derive(Clone, Copy, Debug)]
pub struct Opening<'a> {
    /// The frame that their record names, for people who began in power armor.
    pub of_record: Option<Link<Furniture>>,
    /// Whether the frame was made just now, as [`MakeFrame`] wanted it.
    pub is_new: bool,
    /// Whether the model of the frame can be seen already.
    pub is_frame_shown: bool,
    /// Whether the animations of their own body are read ahead: `bPreloadPAExit:GamePlay` says so, for who is close by in
    /// a cell that is there, if that is not done already.
    pub reads_ahead: bool,
    /// What follows at once far from the player.
    pub then: Surroundings<'a>,
}

/// Somebody has no frame yet: one has to be made where they stand, of this furniture, and they look where it does.
/// [`Change::open`] then goes on with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MakeFrame(pub Link<Furniture>);

/// What is around somebody who gets out.
#[derive(Clone, Copy)]
pub struct Surroundings<'a> {
    /// Whether the frame belongs to somebody.
    pub is_frame_owned: bool,
    /// Whether their cell belongs to somebody else. For the player, anybody counts.
    pub is_cell_of_others: bool,
    /// Whether they do what the player says, so that the frame is the player's.
    pub is_companion: bool,
    /// Whether the camera follows them.
    pub is_watched: bool,
    /// Whether they use furniture already.
    pub is_seated: bool,
    /// The animations of their own body.
    pub animations: Loading,
    /// How good weapons are for them.
    pub judge: &'a dyn Judge,
}

// A judge cannot be shown, so this cannot be derived.
impl std::fmt::Debug for Surroundings<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { is_frame_owned, is_cell_of_others, is_companion, is_watched, is_seated, animations, judge: _ } =
            self;
        f.debug_struct("Surroundings")
            .field("is_frame_owned", is_frame_owned)
            .field("is_cell_of_others", is_cell_of_others)
            .field("is_companion", is_companion)
            .field("is_watched", is_watched)
            .field("is_seated", is_seated)
            .field("animations", animations)
            .finish_non_exhaustive()
    }
}

/// How far something is that is read ahead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loading {
    /// Nobody reads it ahead.
    Not,
    /// It is not there yet.
    Waits,
    /// It is there.
    Done,
}

/// What is true in a frame of the game for somebody in power armor.
#[derive(Clone, Copy, Debug)]
pub struct Moment<'a> {
    /// How many seconds passed.
    pub seconds: f32,
    /// Whether they run.
    pub runs: bool,
    /// Whether they draw a weapon or have it out.
    pub has_weapon_out: bool,
    /// How fast they move, in game units per second.
    pub speed: f32,
    /// Whether the model of the frame can be seen.
    pub is_frame_shown: bool,
    /// Whether their own body is there with its animations, and they are not being moved or thrown around.
    pub is_body_ready: bool,
    /// Whether there is room to get out: see [`room`](super::room). The player finds that out before.
    pub has_room: bool,
    /// Whether they do something that interrupts what they usually do, so that they do not look for room.
    pub is_interrupted: bool,
    /// See [`Surroundings`].
    pub around: Surroundings<'a>,
}

impl<B: Body> Change<'_, '_, '_, B> {
    /// Somebody wants out. Their frame comes to where they stand.
    ///
    /// Nothing happens for who is not inside, or whose frame can still be seen. Who has no frame needs one, which this
    /// gives back.
    pub fn open(&mut self, opening: &Opening<'_>) -> Option<MakeFrame> {
        if self.phase() != Some(Phase::Inside) || (opening.is_frame_shown && self.frame.is_some() && !opening.is_new) {
            return None;
        }
        if self.is_player() && !opening.is_new {
            self.tell(Deed::ColorsChanged(false));
            self.tell(Deed::CommandEnded);
        }
        let Some(frame) = self.frame.as_ref().map(|frame| frame.holder.id) else {
            return opening.of_record.or(self.known.furniture).map(MakeFrame);
        };
        if opening.is_new {
            if let Some(suit) = self.suit {
                suit.frame = Some(frame);
            }
            self.tell(Deed::FrameGiven(as_owner(self.dressing.wearer.holder.base)));
            self.tell(Deed::FrameLinked);
        }
        self.tell(Deed::SeatKept);
        self.drop_spent_core();
        if opening.reads_ahead {
            self.tell(Deed::ReadAhead);
        }
        if !opening.is_new {
            /// The frame of the player waits above them for its model.
            const ABOVE_PLAYER: f32 = 200.0;
            let above = if self.is_player() { ABOVE_PLAYER } else { 0.0 };
            self.tell(Deed::FrameMoved { above });
            self.tell(Deed::FrameShown);
        }
        if self.is_player() {
            self.tell(Deed::ControlsLocked(true));
        }
        self.set_phase(Phase::WaitsForFrame);
        if !self.is_near() {
            self.frame_came(None, &opening.then);
        }
        None
    }

    /// A core that was used up while somebody was inside goes from the frame: what they wear has no part for it.
    fn drop_spent_core(&mut self) {
        let forms = self.forms();
        let frame_armor = self.frame_armor(false);
        let own = frame_armor.and_then(|armor| first_particulars(self.dressing.inventory, armor));
        let has_parts = own.and_then(|own| own.assembly.as_ref()).is_some_and(|assembly| !assembly.parts.is_empty());
        let Some(frame) = self.frame.as_mut().filter(|_| !has_parts) else { return };
        if let Some(core) = self.known.core_in(frame.inventory, forms) {
            frame.inventory.discard(
                frame.holder,
                Removal { stacks: &[], ..first_removal(core) },
                self.dressing.exchange,
            );
        }
    }

    /// The model of the frame is there. `attention` is how closely the game looks at them from now on, if that changes.
    fn frame_came(&mut self, attention: Option<Attention>, around: &Surroundings<'_>) {
        let Some(frame) = self.frame.as_ref().map(|frame| frame.holder.id) else { return };
        if self.suit.is_none() {
            return;
        }
        if around.animations == Loading::Waits {
            self.set_phase(Phase::WaitsForAnimations);
        } else {
            self.swap(attention, around.judge);
        }
        if !around.is_frame_owned && around.is_cell_of_others {
            // Otherwise, it would belong to the owner of the place.
            let owner = if around.is_companion { PERSON_OF_PLAYER } else { self.dressing.wearer.holder.base };
            self.tell(Deed::FrameGiven(as_owner(owner)));
        }
        if self.is_player() {
            if around.is_watched {
                self.let_camera_pass(true);
                self.tell(Deed::CameraFollowsSeat);
            }
            self.tell(Deed::CockpitShown(false));
            self.tell(Deed::LightOff);
            self.tell(Deed::LastUsed(frame));
        }
        if !super::is_near(attention.unwrap_or(self.attention)) {
            self.step_out(None, around.seat());
        }
        self.tell(Deed::FrameReleased);
    }

    /// The pieces go back to the frame, and somebody has their own race and clothes again.
    fn swap(&mut self, attention: Option<Attention>, judge: &(impl Judge + ?Sized)) {
        let forms = self.forms();
        let is_near = super::is_near(attention.unwrap_or(self.attention));
        if let Some(frame) = &mut self.frame {
            *frame.looks = None;
            // What is left there would be there twice.
            let armor = frame.inventory.held().iter().map(|held| held.object());
            let armor: Vec<FormId> = armor.filter(|object| forms.armor.get(*object).is_some()).collect();
            for object in armor {
                let one = Removal { object, count: 1, stacks: &[] };
                frame.inventory.discard(frame.holder, one, self.dressing.exchange);
            }
        }
        if let Some(frame_armor) = self.frame_armor(false) {
            self.return_pieces(frame_armor, true, judge);
            if is_near {
                self.tell(Deed::FrameChanged { hides_core: false });
            }
            self.dressing.inventory.set_fixed(frame_armor, false, forms);
            self.dressing.take_off(&TakeOff { is_forced: true, ..TakeOff::new(frame_armor) });
            self.discard(Leaving { object: frame_armor, count: 1, stack: None }, judge);
        }
        if let Some(suit) = self.suit {
            suit.is_worn = false;
        }
        self.dressing.wearer.is_in_power_armor = false;
        self.dressing.wearer.race = self.own_race;
        self.dressing.wear_again();
        if is_near {
            self.tell(Deed::BodyOutdated);
        }
        self.tell(Deed::FramePlaced);
        self.set_phase(Phase::WaitsForBody);
    }

    /// Takes off all pieces but the frame itself. They go into the frame if `is_kept`, and else they are gone.
    fn return_pieces(&mut self, frame_armor: FormId, is_kept: bool, judge: &(impl Judge + ?Sized)) {
        let forms = self.forms();
        let is_other_piece = |object: FormId| {
            object != frame_armor && forms.armor.get(object).is_some_and(|armor| self.known.is_piece(armor))
        };
        let pieces = worn(self.dressing.inventory).map(|(object, _)| object).filter(|object| is_other_piece(*object));
        for object in pieces.collect::<Vec<_>>() {
            self.dressing.take_off(&TakeOff { is_forced: true, ..TakeOff::new(object) });
            let Self { dressing, frame, .. } = self;
            match frame.as_mut().filter(|_| is_kept) {
                Some(frame) => dressing.lose(one_of_first(object), judge, |inventory, holder, removal, exchange| {
                    let to = (frame.holder, &mut *frame.inventory);
                    inventory.hand_over(holder, removal, Reason::Ordinary, to, exchange);
                }),
                None => self.discard(one_of_first(object), judge),
            }
        }
    }

    fn discard(&mut self, leaving: Leaving, judge: &(impl Judge + ?Sized)) {
        self.dressing.lose(leaving, judge, |inventory, holder, removal, exchange| {
            inventory.discard(holder, removal, exchange);
        });
    }

    /// The own model of somebody is there, and they step out of the frame. Far from the player, they are out then.
    pub(super) fn step_out(&mut self, attention: Option<Attention>, around: Seat) {
        let attention = attention.unwrap_or(self.attention);
        if self.suit.is_none() || self.frame.is_none() {
            return;
        }
        self.set_phase(Phase::SteppingOut);
        if attention == Attention::High && !around.is_seated {
            self.tell(Deed::CollisionOff);
            if around.is_watched {
                self.let_camera_pass(true);
            }
            self.tell(Deed::Seated);
        }
        self.keep_charge();
        for condition in CONDITIONS {
            self.change(condition.link(), ValueChange::Forget);
        }
        self.change(charge(), ValueChange::Set(0.0));
        self.change(charge(), ValueChange::Forget);
        if attention != Attention::High {
            self.tell(Deed::Misplaced);
            self.finish();
        }
        self.tell(Deed::ReadAheadDropped);
        self.hold_limbs(true);
    }

    /// The core in the frame has as much charge as is left. Who leaves armor without any gets back some action points,
    /// with which they could not run inside.
    fn keep_charge(&mut self) {
        let forms = self.forms();
        let left = self.now(charge());
        if left > 0.0 {
            let left = left / self.rules.capacity;
            if left < 1.0
                && let Some(frame) = &mut self.frame
                && let Some(core) = self.known.core_in(frame.inventory, forms)
            {
                frame.inventory.change_one(core, 0, forms, |stack| stack.particulars.item.set_health(left));
            }
        } else {
            self.change(Known::ActionPoints.link(), ValueChange::Restore(self.rules.points_after_leaving));
        }
    }

    /// Somebody is out of the frame.
    pub fn finish(&mut self) {
        let Some(suit) = *self.suit else { return };
        if suit.camera_passes && self.frame.is_some() {
            self.tell(Deed::CameraPasses(false));
        }
        self.tell(Deed::StyleChanged);
        *self.suit = None;
    }

    /// What happens in each frame of the game while somebody is in power armor, or gets out.
    pub fn go_on(&mut self, moment: &Moment<'_>) {
        /// Who is faster has to stop before they can get out.
        const SLOW: f32 = 5.0;

        if self.is_player() && moment.runs {
            self.drain(self.rules.running * moment.seconds);
        }
        let Some(phase) = self.phase().filter(|_| self.frame.is_some()) else { return };
        let gets_out = matches!(
            phase,
            Phase::WaitsForFrame | Phase::WaitsForAnimations | Phase::WaitsForBody | Phase::SteppingOut
        );
        if gets_out && moment.has_weapon_out {
            self.tell(Deed::WeaponPutAway);
            return;
        }
        if gets_out && moment.speed > SLOW {
            self.tell(Deed::Halted);
            return;
        }
        let around = &moment.around;
        match phase {
            Phase::WaitsForFrame if moment.is_frame_shown => self.frame_came(None, around),
            Phase::WaitsForAnimations if around.animations != Loading::Waits => self.swap(None, around.judge),
            Phase::WaitsForBody if around.animations == Loading::Not && moment.is_body_ready => {
                if self.is_player() || moment.has_room {
                    self.step_out(None, around.seat());
                } else if !moment.is_interrupted {
                    self.tell(Deed::RoomWanted);
                }
            }
            Phase::New
            | Phase::Entering
            | Phase::Inside
            | Phase::WaitsForFrame
            | Phase::WaitsForAnimations
            | Phase::WaitsForBody
            | Phase::SteppingOut => {}
        }
    }

    /// Somebody who was close by is not any more: the game looks at them with this attention. Who was getting out is out
    /// at once.
    pub fn leave_sight(&mut self, attention: Attention, around: &Surroundings<'_>) {
        let phase = self.phase();
        if let Some(phase @ (Phase::WaitsForFrame | Phase::WaitsForAnimations)) = phase {
            self.tell(Deed::ReadAheadDropped);
            let around = Surroundings { animations: Loading::Not, ..*around };
            if self.frame.is_some() {
                self.tell(Deed::SeatFreed);
            }
            if phase == Phase::WaitsForFrame {
                if self.frame.is_some() {
                    self.tell(Deed::FrameReleased);
                }
                self.frame_came(Some(attention), &around);
            } else if self.frame.is_some() {
                self.swap(Some(attention), around.judge);
                self.step_out(Some(attention), around.seat());
            }
        }
        if phase != Some(Phase::Inside) {
            *self.suit = None;
        }
    }

    /// Somebody died. If the frame was about to appear, it goes again, and they stay in what they wear.
    pub fn die(&mut self) {
        let Some(phase @ (Phase::WaitsForFrame | Phase::WaitsForAnimations)) = self.phase() else { return };
        self.tell(Deed::ReadAheadDropped);
        if self.frame.is_some() {
            self.tell(Deed::FrameGone);
            if phase == Phase::WaitsForFrame {
                self.tell(Deed::FrameReleased);
            }
        }
    }

    /// Somebody begins anew, and is not in power armor any more. Their frame is as its record says. If what they have
    /// stays, the pieces that they wear are taken away.
    pub fn reset(&mut self, takes_pieces: bool, judge: &(impl Judge + ?Sized)) {
        let forms = self.forms();
        if let Some(frame) = &mut self.frame {
            *frame.looks = None;
            self.tell(Deed::FrameShown);
            self.tell(Deed::FrameRefilled);
        }
        if takes_pieces && let Some(frame_armor) = self.frame_armor(false) {
            self.dressing.inventory.set_fixed(frame_armor, false, forms);
            self.discard(Leaving { object: frame_armor, count: 1, stack: None }, judge);
            self.return_pieces(frame_armor, false, judge);
        }
        self.take_over();
        *self.suit = None;
    }
}

/// What matters as somebody sits in the frame from which they step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seat {
    /// Whether the camera follows them.
    pub is_watched: bool,
    /// Whether they use furniture already.
    pub is_seated: bool,
}

impl Surroundings<'_> {
    fn seat(&self) -> Seat {
        Seat { is_watched: self.is_watched, is_seated: self.is_seated }
    }
}
