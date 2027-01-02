//! What happens as the charge of a core changes, and as somebody in power armor gets a new one.

use f4_forms::FormId;

use super::{
    Change, Deed, ValueChange,
    battery::{NO_CORE, charge},
    looks::part_made_from,
};
use crate::{
    equipment::{Body, Deed as Dressed, PutOn, TakeOff, choosing::Judge, letting_go::Leaving},
    inventory::{
        Inventory, Particulars,
        moving::{Reason, Removal},
    },
    workbench::changing::PartChange,
};

impl<B: Body> Change<'_, '_, '_, B> {
    /// The player uses charge.
    pub fn drain(&mut self, amount: f32) {
        let rate = self.known.drain_rate.map(|rate| self.now(rate));
        if let Some(harm) = self.rules.drain(amount, self.now(charge()), rate) {
            self.change(charge(), ValueChange::Damage(-harm));
        }
    }

    /// Does what follows from a change of the charge, which was `before` and changed by this.
    ///
    /// When a core is used up, the next one that somebody has is put in, and the armor is slow if there is none.
    pub fn charge_changed(&mut self, before: f32, by: f32, judge: &(impl Judge + ?Sized)) {
        /// Less than this is nothing.
        const EMPTY: f32 = 0.01;

        let now = before + by;
        let mut is_slow_now = false;
        if before >= 0.0 && now <= EMPTY && self.values.base(charge()) > 0.0 {
            self.tell(Deed::CoreUsedUp);
            if self.is_player() {
                self.let_hear(self.known.sounds.empty);
            }
            match self.known.core_in(self.dressing.inventory, self.forms()) {
                Some(core) => self.put_in_next(core, judge),
                None => {
                    self.switch_core_part(false);
                    is_slow_now = true;
                }
            }
        } else if self.is_player() && by < 0.0 && now < self.rules.low && before > self.rules.low {
            self.let_hear(self.known.sounds.low);
        }
        if is_slow_now || (before <= NO_CORE && now != NO_CORE) {
            self.tell(Deed::SpeedChanged);
        }
        if now < NO_CORE {
            self.change(charge(), ValueChange::Forget);
        }
    }

    /// Takes a core out of the inventory and puts it into the armor.
    fn put_in_next(&mut self, core: FormId, judge: &(impl Judge + ?Sized)) {
        let left = first_particulars(self.dressing.inventory, core).and_then(|own| own.item.health());
        self.change(charge(), ValueChange::Forget);
        self.charge_with(left);
        if self.is_player() {
            self.tell(Deed::Spent(core));
            self.let_hear(self.known.sounds.next);
            self.let_hear(self.known.sounds.full);
        }
        self.dressing.lose(one_of_first(core), judge, |inventory, holder, removal, exchange| {
            inventory.discard(holder, removal, exchange);
        });
        self.take_over();
    }

    /// Sets the charge to that of a core with this part of it left.
    pub(super) fn charge_with(&mut self, left: Option<f32>) {
        self.change(charge(), ValueChange::Set(self.rules.capacity));
        if let Some(missing) = self.rules.missing(left) {
            self.change(charge(), ValueChange::Damage(missing));
        }
    }

    /// The player in armor without charge got something, and puts it in if it is a core.
    ///
    /// `own` is what the thing was like. The core goes into the frame, if there is one and it has no other. Else it is
    /// gone.
    pub fn core_came(&mut self, object: FormId, own: Option<&Particulars>, judge: &(impl Judge + ?Sized)) {
        let forms = self.forms();
        if !self.is_player() || self.now(charge()) > 0.0 || !self.known.is_core(object, forms) {
            return;
        }
        let Self { dressing, frame, known, .. } = self;
        if let Some(frame) = frame {
            let has_one = known.core_in(frame.inventory, forms).is_some();
            dressing.lose(one_of_first(object), judge, |inventory, holder, removal, exchange| {
                if has_one {
                    inventory.discard(holder, removal, exchange);
                } else {
                    let to = (frame.holder, &mut *frame.inventory);
                    inventory.hand_over(holder, removal, Reason::Ordinary, to, exchange);
                }
            });
        }
        self.change(charge(), ValueChange::Set(self.rules.capacity));
        self.change(charge(), ValueChange::Forget);
        if let Some(missing) = self.rules.missing(own.and_then(|own| own.item.health())) {
            self.change(charge(), ValueChange::Damage(missing));
        }
        self.switch_core_part(true);
    }

    /// Puts the part that stands for a core onto the frame that somebody wears, or takes it off. They take the frame
    /// off and on for that, so that one sees it.
    fn switch_core_part(&mut self, is_there: bool) {
        let forms = self.forms();
        let Some(part) = self.known.core.and_then(|core| part_made_from(core.id, forms)) else { return };
        let frame = self.frame_armor(false);
        if !is_there {
            self.change(charge(), ValueChange::Set(NO_CORE));
        }
        let Some(frame) = frame else { return };
        let change = if is_there { PartChange::Attach(Some(part), 0) } else { PartChange::Detach(part) };
        let dressing = &mut self.dressing;
        dressing.inventory.change_parts(frame, 0, change, forms);
        dressing.inventory.set_fixed(frame, false, forms);
        dressing.take_off(&TakeOff::new(frame));
        dressing.put_on(&PutOn::new(frame, 0));
        dressing.inventory.set_fixed(frame, true, forms);
        self.tell(Deed::Dressed(Dressed::ArmorHidden(frame)));
    }

    /// The player throws the core out of the armor, which is as good as used up then.
    pub fn throw_core(&mut self) {
        let Some(launcher) = self.known.core_launcher else { return };
        self.dressing.put_on(&PutOn::new(launcher.id, 0));
        self.tell(Deed::Fired(launcher));
        self.change(charge(), ValueChange::Damage(-self.now(charge())));
        self.dressing.take_off(&TakeOff::new(launcher.id));
        self.tell(Deed::CoreThrown);
    }
}

/// One thing of the first stack of a kind.
pub(super) fn one_of_first(object: FormId) -> Leaving {
    Leaving { object, count: 1, stack: Some(0) }
}

/// The same for somebody who does not wear things.
pub(super) fn first_removal(object: FormId) -> Removal<'static> {
    Removal { object, count: 1, stacks: &[0] }
}

/// What the first stack of a kind is like.
pub(super) fn first_particulars(inventory: &Inventory, object: FormId) -> Option<&Particulars> {
    Some(&inventory.get(object)?.stacks().first()?.particulars)
}
