//! Reads cells in the background.

use std::{
    collections::HashMap,
    fmt,
    sync::Arc,
    thread::{self, JoinHandle},
};

use f4_formats::Error;

use super::{
    contents::{CellRecords, PlacedThing},
    grid::Place,
};

type Contents = Result<Vec<PlacedThing>, Error>;

/// Cells that are being read, or were and are not needed yet.
///
/// Whoever needs a cell gets it with [`take`](Self::take), which waits if it is not ready. So it makes no difference
/// for the game how fast the threads are.
#[derive(Default)]
pub(super) struct Reading {
    running: Vec<Batch>,
    ready: HashMap<Place, Contents>,
}

/// Cells that one thread reads.
struct Batch {
    /// The cells in the order of the results. Those that nobody needs any more are `None`.
    places: Vec<Option<Place>>,
    thread: JoinHandle<Vec<Contents>>,
}

impl fmt::Debug for Reading {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let running: Vec<_> = self.running.iter().map(|batch| &batch.places).collect();
        let ready: Vec<_> = self.ready.keys().collect();
        formatter.debug_struct("Reading").field("running", &running).field("ready", &ready).finish()
    }
}

impl Reading {
    /// Begins to read cells.
    pub(super) fn ask(&mut self, places: Vec<Place>, records: &Arc<CellRecords>) {
        if places.is_empty() {
            return;
        }
        let (wanted, records) = (places.clone(), Arc::clone(records));
        let read = move || wanted.into_iter().map(|place| records.read(place)).collect();
        // Without another thread, they are read when they are needed.
        if let Ok(thread) = thread::Builder::new().name("cells".to_owned()).spawn(read) {
            self.running.push(Batch { places: places.into_iter().map(Some).collect(), thread });
        }
    }

    /// What is in a cell. Waits for it, or reads it now if nobody asked for it.
    pub(super) fn take(&mut self, place: Place, records: &CellRecords) -> Contents {
        if let Some(batch) = self.running.iter().position(|batch| batch.places.contains(&Some(place))) {
            let Batch { places, thread } = self.running.swap_remove(batch);
            // If the thread has failed, this one tries again and fails where it can be seen.
            if let Ok(contents) = thread.join() {
                let needed = places.into_iter().zip(contents).filter_map(|(place, contents)| Some((place?, contents)));
                self.ready.extend(needed);
            }
        }
        self.ready.remove(&place).unwrap_or_else(|| records.read(place))
    }

    /// Reads all of these cells at once, as they are needed now.
    pub(super) fn prepare(&mut self, places: Vec<Place>, records: &Arc<CellRecords>) {
        let is_known = |place: &Place| {
            self.ready.contains_key(place) || self.running.iter().any(|batch| batch.places.contains(&Some(*place)))
        };
        let missing: Vec<Place> = places.into_iter().filter(|place| !is_known(place)).collect();
        let threads = thread::available_parallelism().map_or(1, usize::from);
        for part in missing.chunks(missing.len().div_ceil(threads).max(1)) {
            self.ask(part.to_vec(), records);
        }
    }

    /// A cell is not needed any more.
    pub(super) fn forget(&mut self, place: Place) {
        self.ready.remove(&place);
        for other in self.running.iter_mut().flat_map(|batch| &mut batch.places) {
            other.take_if(|other| *other == place);
        }
        // A thread goes on, but what it gives is thrown away.
        self.running.retain(|batch| batch.places.iter().any(Option::is_some));
    }
}
