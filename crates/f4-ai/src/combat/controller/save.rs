//! Fighters in saves.

use f4_core::name::Name;
use f4_formats::{Error, Result};
use f4_forms::FormId;
use f4_save::{Reader, Writer};
use f4_world::{ActorKey, time::Clock};

use super::{Choice, Fighter, GroupId, Loaded, Saved, Stance, Stances, Thing, Things};
use crate::{
    combat::{
        board::{Board, load_timer, save_timer},
        events::{EventKind, Listener, Listeners},
        state::State,
    },
    packages::places::saves::{load_count, save_count},
};

/// Stands for no place in a list.
const NO_PLACE: u32 = u32::MAX;

/// What saves have of a fighter between their state and their trees: the weapons, which belong to somebody else.
pub trait SavedParts: Things {
    /// Writes what the fighter knows of their weapons.
    fn save_weapons(&self, saved: &mut Saved, clock: Clock, writer: &mut Writer<'_>);
    /// Reads what [`save_weapons`](Self::save_weapons) wrote.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load_weapons(&mut self, loaded: &mut Loaded, clock: Clock, reader: &mut Reader<'_>) -> Result<()>;
}

impl Fighter {
    /// Writes everything but where they are in the trees, which comes right after it.
    pub fn save(&self, parts: &impl SavedParts, saved: &mut Saved, clock: Clock, writer: &mut Writer<'_>) {
        writer.form(parts.id(self.actor.into()));
        writer.form(self.target.map_or(FormId(0), |target| parts.id(target.into())));
        writer.bytes(self.group.0.to_le_bytes());
        writer.bytes((self.stances.current as u32).to_le_bytes());
        writer.bytes((self.stances.wanted as u32).to_le_bytes());
        writer
            .bytes([self.has_begun, self.must_stop, self.is_stopping, self.is_paused, self.is_inactive].map(u8::from));
        writer.bytes(self.walk_seconds.to_le_bytes());
        save_timer(self.far_timer, clock, writer);

        let mut save_all = |things: &mut dyn Iterator<Item = Thing>, count, writer: &mut Writer<'_>| {
            save_count(count, writer);
            things.for_each(|thing| saved.save(Some(thing), parts, clock, writer));
        };
        save_all(&mut self.aims.all().iter().map(|&aim| Thing::Aim(aim)), self.aims.all().len(), writer);
        save_place(&self.aims, self.aims.best(), writer);
        save_place(&self.aims, self.current_aim, writer);
        save_all(&mut self.views.all().iter().map(|&view| Thing::View(view)), self.views.all().len(), writer);
        save_place(&self.views, self.views.best(), writer);
        save_all(&mut self.areas.all().iter().map(|&area| Thing::Area(area)), self.areas.all().len(), writer);
        save_place(&self.areas, self.areas.best(), writer);
        let selectors = self.selectors.all();
        save_all(&mut selectors.iter().map(|&selector| Thing::Selector(selector)), selectors.len(), writer);
        saved.save(self.default_selector.map(Thing::Selector), parts, clock, writer);
        saved.save(self.selectors.best().map(Thing::Selector), parts, clock, writer);
        save_count(self.kept.len(), writer);
        self.kept.iter().for_each(|&kept| saved.save(Some(kept), parts, clock, writer));

        save_count(self.own_trees.len(), writer);
        for (name, tree) in &self.own_trees {
            writer.text(name.as_bytes());
            writer.text(tree.as_bytes());
        }
        self.state.save(parts, clock, writer);
        parts.save_weapons(saved, clock, writer);
        self.board.save(parts, saved, clock, writer);
    }

    /// Reads what [`save`](Self::save) wrote, for an actor who is known already.
    ///
    /// The caller then [chooses the style](Self::change_style), and puts the fighter [back into the
    /// group](super::Fights::rejoin).
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(
        actor: ActorKey,
        parts: &mut impl SavedParts,
        loaded: &mut Loaded,
        clock: Clock,
        reader: &mut Reader<'_>,
    ) -> Result<Self> {
        // The fighter is the one whose data this is.
        reader.form()?;
        let target = parts.actor(reader.form()?);
        let group = GroupId(reader.read()?);
        let current = Stance::from_number(reader.read()?);
        let wanted = Stance::from_number(reader.read()?);
        let [has_begun, must_stop, is_stopping, is_paused, is_inactive] = reader.read::<[u8; 5]>()?.map(|it| it != 0);
        let walk_seconds = reader.read()?;
        let far_timer = load_timer(clock, reader)?;

        let aims = load_all(parts, loaded, clock, reader, |thing| match thing {
            Thing::Aim(aim) => Some(aim),
            _ => None,
        })?;
        let best_aim = load_place(&aims, reader)?;
        let current_aim = load_place(&aims, reader)?;
        let views = load_all(parts, loaded, clock, reader, |thing| match thing {
            Thing::View(view) => Some(view),
            _ => None,
        })?;
        let view = load_place(&views, reader)?;
        let areas = load_all(parts, loaded, clock, reader, |thing| match thing {
            Thing::Area(area) => Some(area),
            _ => None,
        })?;
        let area = load_place(&areas, reader)?;
        let as_selector = |thing| match thing {
            Thing::Selector(selector) => Some(selector),
            _ => None,
        };
        let selectors = load_all(parts, loaded, clock, reader, as_selector)?;
        let default_selector = loaded.load(parts, clock, reader)?.and_then(as_selector);
        let selector = loaded.load(parts, clock, reader)?.and_then(as_selector);
        let kept = load_all(parts, loaded, clock, reader, Some)?;

        let mut own_trees = Vec::new();
        for _ in 0..load_count(reader)? {
            own_trees.push((load_name(reader)?, load_name(reader)?));
        }
        let state = State::load(parts, clock, reader)?;
        parts.load_weapons(loaded, clock, reader)?;
        let board = Board::load(parts, loaded, clock, reader)?;

        let mut listeners = Listeners::default();
        listeners.listen(EventKind::PathChanged, Listener::Fighter);
        listeners.listen(EventKind::PathStarted, Listener::Fighter);
        Ok(Self {
            actor,
            group,
            target,
            last_target: target,
            state,
            board,
            listeners,
            stances: Stances::from_saved(current, wanted),
            style: None,
            aims: Choice::from_saved(aims, best_aim),
            current_aim,
            views: Choice::from_saved(views, view),
            areas: Choice::from_saved(areas, area),
            selectors: Choice::from_saved(selectors, selector),
            default_selector,
            kept,
            own_trees,
            far_timer,
            walk_seconds,
            has_begun,
            must_stop,
            is_stopping,
            is_paused,
            is_inactive,
        })
    }
}

fn load_all<K>(
    things: &mut dyn Things,
    loaded: &mut Loaded,
    clock: Clock,
    reader: &mut Reader<'_>,
    pick: impl Fn(Thing) -> Option<K>,
) -> Result<Vec<K>> {
    (0..load_count(reader)?)
        .map(|_| {
            loaded
                .load(things, clock, reader)?
                .and_then(&pick)
                .ok_or_else(|| invalid("a fighter has a part that does not belong there"))
        })
        .collect()
}

fn load_name(reader: &mut Reader<'_>) -> Result<Name> {
    Ok(Name::new(&String::from_utf8_lossy(reader.text()?)))
}

/// Writes where one of several things stands among them.
fn save_place<K: Copy + PartialEq>(choice: &Choice<K>, key: Option<K>, writer: &mut Writer<'_>) {
    let place = key.and_then(|key| choice.all().iter().position(|&other| other == key));
    // Nobody has that many things.
    let place = place.and_then(|place| u32::try_from(place).ok()).unwrap_or(NO_PLACE);
    writer.bytes(place.to_le_bytes());
}

fn load_place<K: Copy>(all: &[K], reader: &mut Reader<'_>) -> Result<Option<K>> {
    match reader.read::<u32>()? {
        NO_PLACE => Ok(None),
        place => {
            all.get(place as usize).copied().map(Some).ok_or_else(|| invalid("a fighter uses a part that is not there"))
        }
    }
}

fn invalid(problem: &str) -> Error {
    // The reader of saves does not say where it is.
    Error::Invalid { position: 0, problem: problem.to_owned() }
}
