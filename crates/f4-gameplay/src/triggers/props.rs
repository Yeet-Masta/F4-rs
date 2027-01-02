//! Things that people only hold during an animation, such as cups, pipes and tools.
//!
//! An animation [loads](Props::load) one by its name, and [shows](Props::draw) it a little later. It is there as soon as
//! its model has [arrived](Props::arrive), and goes when an event [takes](Props::hear) it away or its holder
//! [vanishes](Props::release). As long as the player holds one, they cannot change between the two views, as it would be
//! in the wrong hand then.

use f4_core::name::Name;
use f4_forms::{FormId, Link, furnishing::AnimationObject};
use f4_save::{
    LongList,
    people::{AnimationObject as SavedProp, AnimationObjects as SavedProps},
};
use f4_world::ReferenceKey;

/// What [`Props`] needs from the rest of the game.
pub trait Stage {
    /// Whether this is the player.
    fn is_player(&self, holder: ReferenceKey) -> bool;

    /// Whether somebody is still there.
    fn exists(&self, holder: ReferenceKey) -> bool;

    /// Whether their model is there.
    fn has_model(&self, holder: ReferenceKey) -> bool;

    /// The event that takes an object away.
    fn unload_event(&self, object: Link<AnimationObject>) -> Option<Name>;

    /// Loads the model of an object, at once if it is `urgent`, and calls [`Props::arrive`] when it is there.
    fn load(&mut self, prop: Prop, is_urgent: bool);

    /// Puts the model of an object into the hand, or where else it belongs, and hides it if it is not
    /// [visible](Prop::is_visible). Lamps in it that an animation switches stay dark. If it has a behavior graph, that
    /// goes on with the one of its holder.
    fn attach(&mut self, prop: Prop);

    /// Shows an object that is attached.
    fn show(&mut self, prop: Prop);

    /// Takes an object away, with its lamps and its behavior graph, or no longer loads it.
    fn take(&mut self, prop: Prop);

    /// Forbids the player to change the view, and returns the number of that ban for saves. `known` is the number that
    /// it has in the save from which the game comes.
    fn lock_view(&mut self, known: Option<u32>) -> u32;

    /// Lifts that ban.
    fn unlock_view(&mut self);
}

/// Something that somebody holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prop {
    /// Who holds it.
    pub holder: ReferenceKey,
    /// What it is.
    pub object: Link<AnimationObject>,
    /// Whether it is seen, or will be as soon as it is there.
    pub is_visible: bool,
}

/// Where the model of an object is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Progress {
    /// It is being loaded.
    Loading,
    /// It is there, and waits until all of a save is loaded.
    WaitsForSave,
    /// It is attached.
    Attached,
}

/// All things that people hold for an animation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Props {
    held: Vec<(Prop, Progress)>,
    /// Whether the player cannot change the view because of them.
    is_view_locked: bool,
    /// The number of that in saves.
    lock: Option<u32>,
}

impl Props {
    /// What saves have if the player may change the view.
    const NO_LOCK: u32 = 0x7fff_ffff;

    /// What people hold.
    pub fn held(&self) -> impl Iterator<Item = Prop> {
        self.held.iter().map(|(prop, _)| *prop)
    }

    /// Loads something for somebody, if they do not have it already.
    pub fn load(&mut self, holder: ReferenceKey, object: Link<AnimationObject>, stage: &mut impl Stage) {
        if stage.exists(holder) && self.find(holder, object).is_none() {
            let prop = Prop { holder, object, is_visible: false };
            self.held.push((prop, Progress::Loading));
            stage.load(prop, stage.is_player(holder));
        }
    }

    /// Shows something that somebody has, or lets it be seen as soon as it is there.
    pub fn draw(&mut self, holder: ReferenceKey, object: Link<AnimationObject>, stage: &mut impl Stage) {
        let Some(place) = self.find(holder, object) else {
            return;
        };
        if !stage.exists(holder) {
            return self.take(place, stage);
        }
        if let Some((prop, progress)) = self.held.get_mut(place) {
            prop.is_visible = true;
            if *progress == Progress::Attached {
                stage.show(*prop);
            }
        }
    }

    /// The model of something is there. While a save `is_loading`, it waits for [`Self::finish_loading`].
    pub fn arrive(
        &mut self,
        holder: ReferenceKey,
        object: Link<AnimationObject>,
        is_loading: bool,
        stage: &mut impl Stage,
    ) {
        let Some(place) = self.find(holder, object) else {
            return;
        };
        if is_loading {
            if let Some((_, progress)) = self.held.get_mut(place) {
                *progress = Progress::WaitsForSave;
            }
        } else {
            self.attach(place, stage);
        }
    }

    /// All of a save is loaded.
    pub fn finish_loading(&mut self, stage: &mut impl Stage) {
        let mut place = 0;
        while let Some((_, progress)) = self.held.get(place) {
            // What has nobody to hold it is taken away, and another one is in its place then.
            if *progress != Progress::WaitsForSave || self.attach(place, stage) {
                place += 1;
            }
        }
    }

    /// Attaches something, or takes it away if its holder has no model. Returns whether it is attached.
    fn attach(&mut self, place: usize, stage: &mut impl Stage) -> bool {
        let Some((prop, progress)) = self.held.get_mut(place) else {
            return false;
        };
        let prop = *prop;
        if !stage.has_model(prop.holder) {
            self.take(place, stage);
            return false;
        }
        *progress = Progress::Attached;
        stage.attach(prop);
        if stage.is_player(prop.holder) {
            if !self.is_view_locked {
                self.lock = Some(stage.lock_view(self.lock));
            }
            self.is_view_locked = true;
        }
        true
    }

    /// An event of somebody's animation that nothing else has [answered](super::Animated::trigger) takes away the things
    /// that wait for it.
    ///
    /// The player can change the view again after that, but not if they still hold anything.
    pub fn hear(&mut self, holder: ReferenceKey, event: Name, stage: &mut impl Stage) {
        let took_any = self
            .take_if(stage, |(prop, _), stage| prop.holder == holder && stage.unload_event(prop.object) == Some(event));
        if took_any && !self.held().any(|prop| prop.holder == holder) {
            self.unlock(holder, stage);
        }
    }

    /// Takes everything away from somebody whose model goes, but not what still waits for a save to be loaded.
    pub fn release(&mut self, holder: ReferenceKey, stage: &mut impl Stage) {
        let took_any =
            self.take_if(stage, |(prop, progress), _| prop.holder == holder && *progress != Progress::WaitsForSave);
        if took_any {
            self.unlock(holder, stage);
        }
    }

    /// Takes everything away from everybody. This leaves the player's view as it is.
    pub fn release_all(&mut self, stage: &mut impl Stage) {
        for (prop, _) in self.held.drain(..) {
            stage.take(prop);
        }
    }

    /// What goes into a save. `number` gives those of holders, which are 0 if they no longer exist.
    pub fn save(&self, number: impl Fn(ReferenceKey) -> FormId) -> SavedProps {
        let objects = self.held().map(|prop| SavedProp {
            holder: number(prop.holder),
            object: prop.object.id,
            is_visible: prop.is_visible,
        });
        SavedProps { input_layer: self.lock.unwrap_or(Self::NO_LOCK), objects: LongList(objects.collect()) }
    }

    /// Loads what a save has, in addition to what is there. `find` looks up who holds something and what it is, as
    /// plugins can be gone.
    pub fn restore(
        &mut self,
        saved: &SavedProps,
        find: impl Fn(&SavedProp) -> Option<(ReferenceKey, Link<AnimationObject>)>,
        stage: &mut impl Stage,
    ) {
        if self.is_view_locked {
            stage.unlock_view();
        }
        self.is_view_locked = false;
        self.lock = Some(saved.input_layer).filter(|lock| *lock != Self::NO_LOCK);
        for prop in &saved.objects.0 {
            if let Some((holder, object)) = find(prop) {
                self.load(holder, object, stage);
                if prop.is_visible {
                    self.draw(holder, object, stage);
                }
            }
        }
    }

    fn find(&self, holder: ReferenceKey, object: Link<AnimationObject>) -> Option<usize> {
        self.held().position(|prop| prop.holder == holder && prop.object == object)
    }

    /// Takes one thing away. The last one gets its place, as saves keep the order.
    fn take(&mut self, place: usize, stage: &mut impl Stage) {
        let (prop, _) = self.held.swap_remove(place);
        stage.take(prop);
    }

    /// Takes away what fits, and returns whether there was any.
    fn take_if<S: Stage>(&mut self, stage: &mut S, fits: impl Fn(&(Prop, Progress), &S) -> bool) -> bool {
        let (before, mut place) = (self.held.len(), 0);
        while let Some(held) = self.held.get(place) {
            if fits(held, stage) { self.take(place, stage) } else { place += 1 }
        }
        self.held.len() < before
    }

    /// Lets the player change the view again, if it was they who held something.
    fn unlock(&mut self, holder: ReferenceKey, stage: &mut impl Stage) {
        if stage.is_player(holder) {
            if self.is_view_locked {
                stage.unlock_view();
            }
            (self.is_view_locked, self.lock) = (false, None);
        }
    }
}
