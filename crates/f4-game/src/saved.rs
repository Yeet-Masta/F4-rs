//! What a save says, and how the running game goes on from there.

use std::{collections::HashSet, sync::Arc};

use f4_formats::{
    plugin::Tag,
    save::{ChangedForm as Packed, Save},
};
use f4_forms::{FormId, load_order::LoadOrder};
use f4_gameplay::{Engine, people::SavedPerson, saved::Globals};
use f4_save::{
    ChangedForm, FormNumbers, Part, PartContents, Reader, ReferenceChanges, SavedPlugins,
    base_actor::ChangedBaseActor,
    cell::{self, CellChanges, SkyCell},
    location::EncounterZoneChanges,
    player::{self, Statistics},
    reference::Place,
    sky::Weather,
};
use f4_world::{
    Reference, ReferenceKey,
    cells::{self, Cells, Change},
    saved::{
        Loading, PlayerPlace, SavedCell, SavedCells, SavedReference, SavedReferences, SavedZone, SavedZones, SkyRest,
    },
};
use glam::Vec3;
use thiserror::Error;

use crate::game::around;

/// Why a game cannot go on from a save.
#[derive(Debug, Error)]
pub enum SaveError {
    /// It is broken, or from a version that nobody can read.
    #[error(transparent)]
    Broken(#[from] f4_formats::Error),
    /// A part is missing that each save has.
    #[error("the save has no part {0:?}")]
    NoPart(Part),
    /// The plugin with the place of the player is gone.
    #[error("the place of the player is gone with its plugin")]
    NoPlace,
}

/// The parts of a save that the game goes on from, with the numbers that forms have in today's load order.
///
/// Quests and scripts are not among them, as nothing in the game has them yet.
#[derive(Clone, Debug)]
pub struct SavedGame {
    pub(crate) plugins: SavedPlugins,
    pub(crate) statistics: Statistics,
    pub(crate) globals: player::Globals,
    pub(crate) place: cell::PlayerPlace,
    pub(crate) weather: Weather,
    pub(crate) sky: Vec<SkyCell>,
    pub(crate) references: Vec<SavedReference>,
    pub(crate) cells: Vec<SavedCell>,
    pub(crate) zones: Vec<SavedZone>,
    /// The records of people that changed for everybody who is made from them.
    pub(crate) people: Vec<(FormId, ChangedBaseActor)>,
}

/// What the save, from which the game goes on, says about what was not in the world since.
#[derive(Debug, Default)]
pub(crate) struct Waiting {
    references: SavedReferences,
    sky: Vec<SkyCell>,
    plugins: SavedPlugins,
    /// Of whom and of what the running game has taken over how they are. From then on, it knows better.
    known: HashSet<FormId>,
}

/// The number of the player's own reference.
const PLAYER: FormId = FormId(0x14);

impl SavedGame {
    /// Reads the file of a save. Forms whose plugins are gone are left out.
    ///
    /// # Errors
    ///
    /// If it is broken, or has not all that is needed here.
    pub fn read(data: &[u8], order: &LoadOrder) -> Result<Self, SaveError> {
        let save = Save::read(data)?;
        let plugins = SavedPlugins::new(&save.plugins, &save.small_plugins, order);
        let numbers = plugins.convert_all(&save.form_numbers);
        let part = |part: Part| {
            let mut parts = save.first.iter().chain(&save.second).chain(&save.third);
            let found = parts.find(|found| found.number == part.number()).ok_or(SaveError::NoPart(part))?;
            Ok::<_, SaveError>(PartContents::read(part, Reader::new(found.contents, &numbers, save.layout))?)
        };
        /// Takes the contents of a part out of its variant.
        macro_rules! contents {
            ($name:ident) => {
                match part(Part::$name)? {
                    PartContents::$name(contents) => contents,
                    _ => return Err(SaveError::NoPart(Part::$name)),
                }
            };
        }
        let mut saved = Self {
            statistics: contents!(Statistics),
            globals: contents!(Globals),
            place: contents!(PlayerLocation),
            weather: *contents!(Weather),
            sky: contents!(SkyCells),
            plugins,
            references: Vec::new(),
            cells: Vec::new(),
            zones: Vec::new(),
            people: Vec::new(),
        };
        for form in &save.changed_forms {
            saved.take(form, &numbers)?;
        }
        Ok(saved)
    }

    /// Takes a changed form, if it is one of those that are needed and its plugin is there.
    fn take(&mut self, form: &Packed<'_>, numbers: &FormNumbers) -> Result<(), SaveError> {
        let kind = form.kind.tag();
        if ![*b"REFR", *b"ACHR", *b"CELL", *b"ECZN", *b"NPC_"].map(Tag).contains(&kind) {
            return Ok(());
        }
        let id = Reader::new(&form.form, numbers, form.layout).form()?;
        if id == FormId::default() {
            return Ok(());
        }
        let data = form.unpack()?;
        let contents = ChangedForm::read(form.kind, id, form.changes, Reader::new(&data, numbers, form.layout))?;
        match contents {
            ChangedForm::Cell(contents) => {
                let changes = CellChanges::from_bits_retain(form.changes);
                self.cells.push(SavedCell { id, changes, contents });
            }
            ChangedForm::EncounterZone(contents) => {
                let changes = EncounterZoneChanges::from_bits_retain(form.changes);
                self.zones.push(SavedZone { id, changes, contents });
            }
            ChangedForm::BaseActor(contents) => self.people.push((id, *contents)),
            contents => {
                let changes = ReferenceChanges::from_bits_retain(form.changes);
                self.references.push(SavedReference { id, changes, contents });
            }
        }
        Ok(())
    }

    /// Where the player stands and how they are turned, in radians around each axis.
    pub(crate) fn stand(&self) -> [Vec3; 2] {
        let player = self.references.iter().find(|reference| reference.id == PLAYER);
        let angles = player.and_then(|player| match &player.contents {
            ChangedForm::Actor(actor) => match actor.place.place.as_ref()? {
                Place::Near(place) => Some(place.angles),
                Place::Far(place) => Some(place.now.angles),
                Place::Created(place) => Some(place.position.angles),
            },
            _ => None,
        });
        [self.place.position.into(), angles.unwrap_or_default().into()]
    }

    /// Puts what was saved into a game that has not begun. Gives what happened to cells, and what has to wait.
    pub(crate) fn enter(self, engine: &mut Engine) -> Result<(Vec<Change>, Waiting), SaveError> {
        let Self { plugins, sky, .. } = self;
        let forms = Arc::clone(&engine.forms);
        let player = PlayerPlace::load(&self.place, &forms).ok_or(SaveError::NoPlace)?;
        engine.statistics.revert();
        engine.statistics.load(&self.statistics);
        engine.globals = Globals::load(&self.globals, &mut engine.calendar, &forms);
        (engine.weather, _) = SkyRest::load(self.weather);
        let (cells, mut game) = around(engine);
        let changes = player.enter(cells, &mut game);
        let mut loading = Loading { cells, game: &mut game, sky: &sky, plugins: &plugins };
        let (references, changed) = SavedReferences::load(self.references, &mut loading);
        SavedZones::load(self.zones, &mut cells.zones, &forms);
        SavedCells::default().load(self.cells, &mut cells.states, &forms);
        engine.load_bases(&self.people);
        let mut waiting = Waiting { references, sky, plugins, known: HashSet::new() };
        for key in changed {
            waiting.load_person(key, engine);
        }
        Ok((changes, waiting))
    }
}

impl Waiting {
    /// Changes what came into the world with cells to how the save has it, before anybody looks at it.
    pub(crate) fn follow(&mut self, changes: &[Change], cells: &mut Cells, game: &mut cells::Game<'_>) {
        let Self { references, sky, plugins, known: _ } = self;
        references.follow(changes, &mut Loading { cells, game, sky, plugins });
    }

    /// Takes over what the save says of people and containers that came into the world with cells.
    pub(crate) fn load_people(&mut self, changes: &[Change], engine: &mut Engine) {
        for change in changes {
            if let Change::Loaded { came, .. } = change {
                for &key in came {
                    self.load_person(key, engine);
                }
            }
        }
    }

    /// Takes over what the save says of somebody or something, if nobody has yet.
    fn load_person(&mut self, key: ReferenceKey, engine: &mut Engine) {
        let Some(id) = engine.references.get(key).map(Reference::id) else { return };
        if !self.known.insert(id) {
            return;
        }
        if let Some(items) = self.references.take_inventory(id) {
            engine.load_items(key, items, &self.plugins);
        }
        if let Some(who) = engine.references.actor(key) {
            let saved = SavedPerson { only: self.references.person(id), leveled: self.references.leveled(id) };
            engine.load_person(who, saved);
        }
    }
}
