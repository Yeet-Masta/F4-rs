//! Weapons: blows, shots, bows, and how a gun is held.

use f4_ai::{
    combat::attacks::{AttackState, EquipIndex},
    life::{Gun, Weapon as Place},
};
use f4_forms::{Link, sound::Sound};

use super::{Animated, Change, Deed, Others, Weapon, payload};

impl<O: Others> Animated<'_, O> {
    /// The slot that a payload names, or that of their weapon.
    fn slot(&self, payload: &str) -> EquipIndex {
        payload::slot(payload).unwrap_or(EquipIndex(self.body.weapon_slot))
    }

    /// The slot for a blow: that which the payload names, or with which they strike, or that of their weapon.
    fn striking_slot(&self, payload: &str) -> EquipIndex {
        /// Stands for no slot, also in a payload.
        const NONE: EquipIndex = EquipIndex(u32::MAX);
        let named = payload::slot(payload).or(self.body.striking_slot.map(EquipIndex));
        named.filter(|slot| *slot != NONE).unwrap_or(EquipIndex(self.body.weapon_slot))
    }

    pub(super) fn swing(&mut self, payload: &str) {
        let slot = self.striking_slot(payload);
        self.act(Deed::SetAttack(slot, AttackState::Swing));
        self.play(self.others.weapon(slot).and_then(|weapon| weapon.attack_sound));
        self.act(Deed::Swing(slot));
    }

    fn play(&mut self, sound: Option<Link<Sound>>) {
        if let Some(sound) = sound {
            self.act(Deed::PlaySound(sound));
        }
    }

    pub(super) fn allow_next_attack(&mut self, payload: &str) {
        let slot = self.striking_slot(payload);
        let is_bow = is_past_bow_draw(self.others.attack_state(slot));
        let next = if is_bow { AttackState::BowNextAttack } else { AttackState::NextAttack };
        self.act(Deed::SetAttack(slot, next));
    }

    pub(super) fn follow_through(&mut self, payload: &str) {
        let slot = self.striking_slot(payload);
        let state = self.others.attack_state(slot);
        if state != AttackState::None {
            let is_bow = is_past_bow_draw(state);
            let end = if is_bow { AttackState::BowFollowThrough } else { AttackState::FollowThrough };
            self.act(Deed::SetAttack(slot, end));
        }
    }

    pub(super) fn stop_attack(&mut self, payload: &str) {
        self.act_if_thinking(Deed::ForgetAttack);
        let slot = self.striking_slot(payload);
        self.act(Deed::SetAttack(slot, AttackState::None));
    }

    /// Returns whether the blow was still on its way when it hit.
    pub(super) fn hit(&mut self, payload: &str) -> bool {
        if self.body.is_dead {
            return false;
        }
        let slot = self.striking_slot(payload);
        self.act(Deed::Strike(slot));
        let was_swinging = self.others.attack_state(slot) == AttackState::Swing;
        if was_swinging {
            self.act(Deed::SetAttack(slot, AttackState::Hit));
        }
        was_swinging
    }

    pub(super) fn announce_strike(&mut self, payload: &str) {
        let slot = self.striking_slot(payload);
        self.act(Deed::AnnounceStrike(slot));
    }

    pub(super) fn begin_draw(&mut self) {
        self.play_for_all(|weapon| weapon.equip_sound);
        // The camera changes as soon as they begin, so that it is there when the weapon is.
        let is_still_away = matches!(self.posture.weapon, Place::Away | Place::WantsToDraw | Place::Drawing);
        if is_still_away && (self.body.is_watched || self.body.is_on_mount) {
            self.act(Deed::ShowWeaponDrawn);
        }
    }

    pub(super) fn begin_sheathe(&mut self) {
        self.play_for_all(|weapon| weapon.unequip_sound);
    }

    fn play_for_all(&mut self, sound: impl Fn(&Weapon) -> Option<Link<Sound>>) {
        for weapon in self.others.weapons() {
            self.play(sound(&weapon));
        }
    }

    pub(super) fn play_fast_equip(&mut self) {
        // The slot of guns, whatever else they hold.
        self.play(self.others.weapon(EquipIndex(0)).and_then(|weapon| weapon.fast_equip_sound));
    }

    pub(super) fn fire(&mut self, payload: &str) {
        let slot = self.slot(payload);
        let Some(weapon) = self.others.weapon(slot) else {
            return;
        };
        let state = self.others.attack_state(slot);
        if is_shooting(state) {
            if state == AttackState::Fire {
                let next = if weapon.is_automatic { AttackState::Firing } else { AttackState::Fired };
                self.act(Deed::SetAttack(slot, next));
            }
            self.act(Deed::Fire(slot));
        }
        self.act(Deed::ShowDebris(slot));
    }

    pub(super) fn eject_shell(&mut self, payload: &str) {
        self.act_with_weapon(payload, Deed::EjectShell);
    }

    pub(super) fn attach_weapon(&mut self, payload: &str) {
        self.act_with_weapon(payload, Deed::AttachWeapon);
    }

    fn act_with_weapon(&mut self, payload: &str, deed: impl FnOnce(EquipIndex) -> Deed) {
        let slot = self.slot(payload);
        if self.others.weapon(slot).is_some() {
            self.act(deed(slot));
        }
    }

    pub(super) fn detach_weapon(&mut self, payload: &str) {
        let slot = self.slot(payload);
        let is_thrown = matches!(self.others.attack_state(slot), AttackState::Fire | AttackState::Firing);
        if is_thrown && self.others.weapon(slot).is_some() {
            self.act(Deed::DetachWeapon(slot));
        }
    }

    pub(super) fn reload(&mut self, payload: &str) {
        let slot = self.slot(payload);
        self.act(Deed::Reload(slot));
    }

    pub(super) fn set_bow(&mut self, payload: &str, state: AttackState) {
        let slot = self.slot(payload);
        self.act(Deed::SetAttack(slot, state));
    }

    pub(super) fn attach_arrow(&mut self, payload: &str) {
        let slot = self.slot(payload);
        self.act(Deed::AttachArrow(slot));
        self.act(Deed::SetAttack(slot, AttackState::BowAttached));
    }

    pub(super) fn detach_arrow(&mut self, payload: &str) {
        let slot = self.slot(payload);
        if is_past_bow_draw(self.others.attack_state(slot)) {
            self.act(Deed::DetachArrow(slot));
            self.act(Deed::SetAttack(slot, AttackState::None));
        }
    }

    pub(super) fn zoom_bow(&mut self, payload: &str) {
        if self.body.player.is_time_taken {
            return;
        }
        self.act(Deed::SetTimeFactor(self.body.player.bow_time_factor));
        let slot = self.slot(payload);
        if self.others.bow_zoom(slot) != 0.0 {
            self.act(Deed::ZoomBow(true));
            self.act(Deed::Breathe { holds: true });
            if self.body.is_player {
                self.act(Deed::NoteSights(true));
            }
        }
    }

    pub(super) fn end_bow_zoom(&mut self) {
        if !self.body.player.is_time_taken {
            self.act(Deed::SetTimeFactor(1.0));
        }
        if self.body.player.is_bow_zoomed {
            self.act(Deed::Breathe { holds: false });
        }
        self.act(Deed::ZoomBow(false));
        self.act(Deed::NoteSights(false));
    }

    pub(super) fn change_attack(&mut self, payload: &str, slot: EquipIndex) {
        match Change::of(payload) {
            Some(Change::Enter) => {
                self.act(Deed::SetAttack(slot, AttackState::Fire));
                self.set_gun(Gun::Firing, true);
            }
            Some(Change::Exit) => {
                // Bows count here, but not below.
                if self.is_any_weapon(is_ranged) {
                    self.act(Deed::SetAttack(slot, AttackState::None));
                }
                // What is in another slot may go on.
                if !self.is_any_weapon(is_shooting) {
                    self.set_gun(Gun::Firing, false);
                }
            }
            None => {}
        }
    }

    fn is_any_weapon(&self, attacks: impl Fn(AttackState) -> bool) -> bool {
        self.others.weapons().iter().any(|weapon| attacks(weapon.attack))
    }

    pub(super) fn change_gun(&mut self, payload: &str, state: Gun) {
        if let Some(change) = Change::of(payload) {
            self.set_gun(state, change.begins());
        }
    }

    fn set_gun(&mut self, state: Gun, begins: bool) {
        let before = self.posture.gun;
        self.change_gun_quietly(state, begins);
        if self.posture.gun != before {
            self.act_if_thinking(Deed::NoteGun);
        }
    }

    /// Changes how they hold the gun without telling anybody.
    fn change_gun_quietly(&mut self, state: Gun, begins: bool) {
        let gun = &mut self.posture.gun;
        if begins {
            gun.begin(state);
        } else {
            gun.end(state);
        }
    }

    pub(super) fn change_reload(&mut self, payload: &str) {
        let Some(change) = Change::of(payload) else {
            return;
        };
        self.change_gun_quietly(Gun::Reloading, change.begins());
        self.act(Deed::ShowReloading(change.begins()));
    }

    pub(super) fn change_sights(&mut self, payload: &str) {
        let Some(change) = Change::of(payload) else {
            return;
        };
        self.act(Deed::SetSighted(change.begins()));
        if change.begins() && self.body.is_player {
            self.act(Deed::StopTalking);
            if let Some(target) = self.body.player.aimed_at {
                self.act(Deed::TellAimedAt(target));
            }
        }
    }

    /// The player keeps aiming while the view changes, but for a fight.
    pub(super) fn change_players_sights(&mut self, payload: &str) {
        let player = &self.body.player;
        let only_changes_view = player.is_switching_view && !player.is_in_combat;
        if !(only_changes_view && Change::of(payload) == Some(Change::Exit)) {
            self.change_sights(payload);
        }
    }

    pub(super) fn update_sights(&mut self) {
        let aims = matches!(self.posture.gun, Gun::Aiming | Gun::FiringAimed);
        if let Some(should_aim) = self.body.should_aim
            && should_aim != aims
        {
            self.act(Deed::Aim(should_aim));
        }
    }

    pub(super) fn change_sneaking(&mut self, payload: &str) {
        if let Some(change) = Change::of(payload) {
            self.act(Deed::Sneak(change.begins()));
        }
    }

    pub(super) fn change_players_sneaking(&mut self, payload: &str) {
        if !self.body.player.is_switching_view {
            self.change_sneaking(payload);
        }
    }
}

/// Whether an arrow is on the string, or was.
fn is_past_bow_draw(state: AttackState) -> bool {
    state as u8 > AttackState::BowDraw as u8
}

/// Whether an attack is none with a blow: one with a bow, a gun or something that is thrown.
fn is_ranged(state: AttackState) -> bool {
    state as u8 >= AttackState::BowDraw as u8
}

/// Whether somebody shoots or throws.
fn is_shooting(state: AttackState) -> bool {
    matches!(state, AttackState::Fire | AttackState::Firing | AttackState::Fired)
}
