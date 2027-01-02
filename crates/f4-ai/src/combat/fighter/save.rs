//! A whole fighter in saves.
//!
//! Most of it is written by its modules. Here is what each [`Thing`] of a fighter is, and the order of the large parts:
//! the frame with state, weapons and what they keep in mind, and then where they are in the trees.

use std::sync::Arc;

use f4_core::random::Random;
use f4_formats::{Error, Result};
use f4_forms::{Any, FormId, Link, combat::CombatStyle};
use f4_save::{Reader, Writer};
use f4_world::{ActorKey, ReferenceKey, time::Clock};

use super::{Acting, Guide, Lent, Sorcery, TOLD_TO_TREES, World, mind::Steps};
use crate::{
    combat::{
        aim::{Aim, View},
        area::{Area, PlaceKeeper},
        attacks::{self, Archive},
        controller::{
            Class, Entry, Fighter, GroupId, KeptKey, Loaded, Saved, SavedParts, Stance, StyleTraits, Thing, Things,
        },
        events::{EventKind, Listener},
        magic::Plan,
        target::Selector,
        tree::{Machine, Moment},
        weapons::{Holdings, LoadedWeapons, Object, Wielder, load_object, save_object},
    },
    packages::places::Space,
};

impl<W: World, S: Steps<Self>> Things for Acting<W, S> {
    fn id(&self, reference: ReferenceKey) -> FormId {
        self.tools.lent.world.id(reference)
    }
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        self.tools.lent.world.reference(id)
    }
    fn actor(&self, id: FormId) -> Option<ActorKey> {
        self.tools.lent.world.actor(id)
    }
    fn space(&self, id: FormId) -> Option<Space> {
        self.tools.lent.world.space(id)
    }

    fn class(&self, thing: Thing) -> Class {
        let field = &self.tools.lent.field;
        let own = match thing {
            Thing::Aim(aim) => self.tools.aims.get(aim).map(Aim::class),
            Thing::View(view) => self.views.get(view).map(View::class),
            Thing::Area(area) => field.areas.get(area).map(Area::class),
            Thing::Selector(selector) => field.selectors.get(selector).map(Selector::class),
            Thing::Kept(key) => match self.kept(key) {
                Kept::Item => self.tools.weapons.class(key),
                Kept::Plan(plan) => Some(plan.class()),
                Kept::Keeper(_) => Some(PlaceKeeper::class()),
            },
            Thing::Cover(_) | Thing::Path(_) | Thing::Cluster(_) | Thing::Suppression(_) | Thing::Request(_) => None,
        };
        own.unwrap_or_else(|| self.tools.lent.world.class(thing))
    }

    fn save(&self, thing: Thing, saved: &mut Saved, clock: Clock, writer: &mut Writer<'_>) {
        let field = &self.tools.lent.field;
        match thing {
            Thing::Aim(aim) => self.tools.aims.get(aim).into_iter().for_each(|aim| aim.save(self, clock, writer)),
            Thing::View(view) => self.views.get(view).into_iter().for_each(|view| view.save(self, clock, writer)),
            Thing::Area(area) => field.areas.get(area).into_iter().for_each(|area| area.save(self, clock, writer)),
            Thing::Selector(selector) => {
                field.selectors.get(selector).into_iter().for_each(|selector| selector.save(self, clock, writer));
            }
            Thing::Kept(key) => match self.kept(key) {
                Kept::Item => self.tools.weapons.save_item(key, self, writer),
                Kept::Plan(plan) => plan.save(saved, self, clock, writer),
                Kept::Keeper(keeper) => keeper.save(self, writer),
            },
            Thing::Cover(_) | Thing::Path(_) | Thing::Cluster(_) | Thing::Suppression(_) | Thing::Request(_) => {
                self.tools.lent.world.save(thing, saved, clock, writer);
            }
        }
    }

    fn create(&mut self, class: Class) -> Option<Thing> {
        if let Some(aim) = Aim::of_class(class) {
            return Some(Thing::Aim(self.tools.aims.insert(aim)));
        }
        if let Some(view) = View::of_class(class) {
            return Some(Thing::View(self.views.insert(view)));
        }
        let Lent { field, world, .. } = &mut self.tools.lent;
        if let Some(area) = field.areas.create(class) {
            return Some(Thing::Area(area));
        }
        if let Some(selector) = field.selectors.create(class) {
            return Some(Thing::Selector(selector));
        }
        let key = Wielder::new_key(world);
        if class == PlaceKeeper::class() {
            self.keeper = Some((key, PlaceKeeper::default()));
        } else if let Some(plan) = Plan::of_class(class) {
            self.plans.insert(key, plan);
        } else if !self.tools.weapons.create(key, class) {
            Wielder::drop_key(world, key);
            return world.create(class);
        }
        Some(Thing::Kept(key))
    }

    fn load(&mut self, thing: Thing, loaded: &mut Loaded, clock: Clock, reader: &mut Reader<'_>) -> Result<()> {
        // Each thing is filled beside the others, as it can name them.
        match thing {
            Thing::Aim(key) => {
                if let Some(mut aim) = self.tools.aims.get(key).cloned() {
                    aim.load(self, clock, reader)?;
                    self.tools.aims.get_mut(key).into_iter().for_each(|place| place.clone_from(&aim));
                }
            }
            Thing::View(key) => {
                if let Some(mut view) = self.views.get(key).copied() {
                    view.load(self, clock, reader)?;
                    self.views[key] = view;
                }
            }
            Thing::Area(key) => {
                if let Some(mut area) = self.tools.lent.field.areas.get(key).cloned() {
                    area.load(self, clock, reader)?;
                    self.tools.lent.field.areas.get_mut(key).into_iter().for_each(|place| place.clone_from(&area));
                }
            }
            Thing::Selector(key) => {
                if let Some(mut selector) = self.tools.lent.field.selectors.get(key).cloned() {
                    selector.load(self, clock, reader)?;
                    let place = self.tools.lent.field.selectors.get_mut(key);
                    place.into_iter().for_each(|place| place.clone_from(&selector));
                }
            }
            Thing::Kept(key) => {
                if let Some(mut plan) = self.plans.get(key).cloned() {
                    plan.load(loaded, self, clock, reader)?;
                    self.plans.insert(key, plan);
                } else if self.keeper.is_some_and(|(keeper, _)| keeper == key) {
                    self.keeper = Some((key, PlaceKeeper::load(self, reader)?));
                } else {
                    let (weapons, world) = (&mut self.tools.weapons, &self.tools.lent.world);
                    // Nothing has that many effects.
                    let effects = |object| Sorcery::magic(world, object).map_or(0, |magic| magic.effects.len() as u32);
                    weapons.load_item(key, world, effects, reader)?;
                }
            }
            Thing::Cover(_) | Thing::Path(_) | Thing::Cluster(_) | Thing::Suppression(_) | Thing::Request(_) => {
                self.tools.lent.world.load(thing, loaded, clock, reader)?;
            }
        }
        Ok(())
    }
}

/// What something is that lasts as long as its fighter.
enum Kept<'a> {
    Item,
    Plan(&'a Plan),
    Keeper(PlaceKeeper),
}

impl<W: World, S: Steps<Self>> Holdings for Acting<W, S> {
    fn stack(&self, object: Object) -> Option<u32> {
        self.tools.lent.world.stack(object)
    }
    fn parts(&self, form: Link<Any>, stack: u32) -> Option<u64> {
        self.tools.lent.world.parts(form, stack)
    }
    fn exists(&self, form: Link<Any>) -> bool {
        self.tools.lent.world.exists(form)
    }
}

impl<W: World, S: Steps<Self>> SavedParts for Acting<W, S> {
    fn save_weapons(&self, saved: &mut Saved, clock: Clock, writer: &mut Writer<'_>) {
        self.tools.weapons.save(saved, self, clock, writer);
    }
    fn load_weapons(&mut self, loaded: &mut Loaded, clock: Clock, reader: &mut Reader<'_>) -> Result<()> {
        let weapons = LoadedWeapons::load(loaded, self, clock, reader)?;
        self.tools.weapons.take_loaded(weapons);
        Ok(())
    }
}

/// Writes what attacks hold on to.
struct Writing<'a, T> {
    things: &'a T,
    saved: &'a mut Saved,
    clock: Clock,
}

impl<T: Things + Holdings> Archive for Writing<'_, T> {
    fn save_thing(&mut self, thing: Option<Thing>, writer: &mut Writer<'_>) {
        self.saved.save(thing, self.things, self.clock, writer);
    }
    fn save_object(&mut self, object: Option<Object>, writer: &mut Writer<'_>) {
        save_object(object, self.things, writer);
    }
    fn load_thing(&mut self, _: &mut Reader<'_>) -> Result<Option<Thing>> {
        Err(only_written())
    }
    fn load_object(&mut self, _: &mut Reader<'_>) -> Result<Option<Object>> {
        Err(only_written())
    }
}

/// Reads what attacks hold on to.
struct Reading<'a, T> {
    things: &'a mut T,
    loaded: &'a mut Loaded,
    clock: Clock,
}

impl<T: Things + Holdings> Archive for Reading<'_, T> {
    /// Nothing is written while a save is read.
    fn save_thing(&mut self, _: Option<Thing>, _: &mut Writer<'_>) {}
    /// Nothing is written while a save is read.
    fn save_object(&mut self, _: Option<Object>, _: &mut Writer<'_>) {}
    fn load_thing(&mut self, reader: &mut Reader<'_>) -> Result<Option<Thing>> {
        self.loaded.load(self.things, self.clock, reader)
    }
    fn load_object(&mut self, reader: &mut Reader<'_>) -> Result<Option<Object>> {
        load_object(self.things, reader)
    }
}

fn only_written() -> Error {
    Error::Invalid { position: 0, problem: "a save that is being written cannot be read".to_owned() }
}

impl<W: World, S: Steps<Self>> Acting<W, S> {
    fn kept(&self, key: KeptKey) -> Kept<'_> {
        match (self.plans.get(key), self.keeper) {
            (Some(plan), _) => Kept::Plan(plan),
            (None, Some((known, keeper))) if known == key => Kept::Keeper(keeper),
            (None, _) => Kept::Item,
        }
    }

    /// Writes the whole fighter. `saved` knows what the save has already: the caller says when the [next
    /// fighter](Saved::next_fighter) comes.
    pub fn save(&self, saved: &mut Saved, writer: &mut Writer<'_>) {
        let clock = self.tools.lent.tick.clock;
        self.fighter.save(self, saved, clock, writer);
        // The trees write through the mind, which has to know it as well.
        std::mem::swap(saved, &mut self.saved.borrow_mut());
        self.machine.save(self, &self.guide.trees, clock, writer);
        std::mem::swap(saved, &mut self.saved.borrow_mut());
    }

    /// Reads what [`save`](Self::save) wrote. `style` is how the fighter fights now.
    ///
    /// Groups, areas and the rest of the field come before that, and the fighter goes back into their group here.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(
        actor: ActorKey,
        style: Option<(Link<CombatStyle>, StyleTraits)>,
        guide: Arc<Guide<W, S>>,
        lent: Lent<W>,
        loaded: &mut Loaded,
        reader: &mut Reader<'_>,
    ) -> Result<Self> {
        let clock = lent.tick.clock;
        let entry = Entry { stance: Stance::Normal, is_ignoring_combat: false, can_tunnel: false };
        let blank = Fighter::new(actor, GroupId(0), entry, &guide.rules.fight, &mut Random::new(0), clock);
        let mut this = Self::with(blank, guide, lent);
        this.fighter = Fighter::load(actor, &mut this, loaded, clock, reader)?;
        let target = this.fighter.target();
        this.fighter.group = this.tools.lent.field.fights.rejoin(actor, this.fighter.group, target);
        this.tools.lent.world.attend(&this.fighter);

        std::mem::swap(loaded, &mut this.loaded);
        let guide = Arc::clone(&this.guide);
        // Nobody throws dice while a save is read.
        let mut random = Random::new(0);
        let machine =
            Machine::load(reader, &mut Moment { forest: &guide.trees, clock, random: &mut random, mind: &mut this });
        std::mem::swap(loaded, &mut this.loaded);
        this.machine = machine?;
        this.listen_again();
        this.apart(|fighter, this| {
            if let Some((style, traits)) = style {
                fighter.change_style(style, traits, this);
            }
        });
        Ok(this)
    }

    /// Lets everything that belongs to the fighter hear of what happens again.
    fn listen_again(&mut self) {
        let Self { fighter, tools, keeper, .. } = self;
        let field = &tools.lent.field;
        field.areas.finish_load(fighter);
        field.selectors.finish_load(fighter);
        if let Some((_, keeper)) = keeper {
            keeper.listen(fighter);
        }
        for view in fighter.views.all().to_vec() {
            fighter.listeners.listen(EventKind::PathChanged, Listener::View(view));
        }
        for event in TOLD_TO_TREES {
            fighter.listeners.listen(event, Listener::Tree);
        }
    }

    pub(super) fn write_attack(&self, memory: &attacks::Memory, clock: Clock, writer: &mut Writer<'_>) {
        memory.save(&mut Writing { things: self, saved: &mut self.saved.borrow_mut(), clock }, clock, writer);
    }

    pub(super) fn read_attack(
        &mut self,
        task: attacks::Task,
        context: Option<&attacks::Memory>,
        clock: Clock,
        reader: &mut Reader<'_>,
    ) -> Result<attacks::Memory> {
        let (mut memory, rests) = self.with_loaded(|this, loaded| {
            task.load_alone(context, &mut Reading { things: this, loaded, clock }, clock, reader)
        })?;
        memory.find_strikes(&rests, self, &self.guide.rules.attacks);
        Ok(memory)
    }

    /// Lets something read with what was read before.
    pub(super) fn with_loaded<R>(&mut self, read: impl FnOnce(&mut Self, &mut Loaded) -> R) -> R {
        let mut loaded = std::mem::take(&mut self.loaded);
        let result = read(self, &mut loaded);
        self.loaded = loaded;
        result
    }
}
