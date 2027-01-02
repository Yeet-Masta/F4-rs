//! Large buffers that stay, with room for what pictures need.
//!
//! A buffer that is made or dropped costs the more, the more there are, so pictures do not have any of their own. They
//! borrow places in these, and give them back by dropping what holds them. What has the same textures as something in
//! the picture before gets its place together with the group that leads there. So a picture of the same things needs
//! nothing new, wherever they and the camera have moved.

use std::{
    collections::HashMap,
    mem,
    ops::Range,
    sync::{
        Arc, Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

use f4_formats::material::Tiling;
use wgpu::{
    BindGroup, BindGroupEntry, BindGroupLayout, BindingResource, Buffer, BufferBinding, BufferDescriptor, BufferSize,
    BufferSlice, BufferUsages, Device, Queue, Sampler, Texture, TextureAspect, TextureView, TextureViewDescriptor,
};

use super::{
    buffer, new_buffer, new_group,
    places::{Place, Places},
};
use crate::mesh::new_sampler;

/// What one can do with a part of a page.
const USAGES: BufferUsages = BufferUsages::UNIFORM
    .union(BufferUsages::STORAGE)
    .union(BufferUsages::VERTEX)
    .union(BufferUsages::INDEX)
    .union(BufferUsages::COPY_SRC);

/// Lends parts of large buffers. A clone lends parts of the same ones.
#[derive(Clone, Debug, Default)]
pub struct Pages(Arc<Shared>);

#[derive(Debug, Default)]
struct Shared {
    /// What writes into the pages. Until somebody knows it, all that is borrowed has a buffer of its own.
    queue: OnceLock<Queue>,
    /// Whether something was borrowed whose contents are not on the graphics card yet.
    is_waiting: AtomicBool,
    /// Whether somebody will write all at once when the commands of the picture are complete.
    is_held: AtomicBool,
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    /// The number of the picture.
    picture: u64,
    places: Places,
    pages: Vec<Buffer>,
    /// What has to be written, one after the other, and where each part of it goes.
    contents: Vec<u8>,
    writes: Vec<(Place, usize)>,
    /// Groups of the picture before, which this one has not borrowed yet.
    idle: HashMap<Key, Vec<Idle>>,
    /// Groups that were borrowed and given back during this picture.
    returned: Vec<(Key, Idle)>,
    /// Views of whole textures, with the last picture that had them.
    views: HashMap<(Texture, TextureAspect), (TextureView, u64)>,
    samplers: HashMap<[bool; 2], Sampler>,
}

/// A group that nobody has at the moment.
#[derive(Debug)]
struct Idle {
    group: BindGroup,
    places: Vec<Place>,
}

/// What a group consists of, but for what its constants are.
#[derive(Debug, PartialEq, Eq, Hash)]
struct Key {
    layout: BindGroupLayout,
    parts: Vec<(u32, Part)>,
}

#[derive(Debug, PartialEq, Eq, Hash)]
enum Part {
    /// This many bytes on a page.
    Bytes(u64),
    Buffer(Buffer),
    /// A part of a buffer, with its beginning and its end.
    Stretch(Buffer, [u64; 2]),
    Texture(TextureView),
    Sampler(Sampler),
}

/// Something for a shader.
pub enum Given<'a> {
    /// Numbers, which are written onto a page. There have to be some.
    Bytes(Vec<u8>),
    /// A buffer that somebody else has.
    Buffer(&'a Buffer),
    /// Bytes that are on the graphics card already.
    Stretch(&'a Stretch),
    Texture(&'a TextureView),
    Sampler(&'a Sampler),
}

impl Given<'_> {
    fn part(&self) -> Part {
        match *self {
            Self::Bytes(ref bytes) => Part::Bytes(bytes.len() as u64),
            Self::Buffer(buffer) => Part::Buffer(buffer.clone()),
            Self::Stretch(Stretch { buffer, range, .. }) => Part::Stretch(buffer.clone(), [range.start, range.end]),
            Self::Texture(texture) => Part::Texture(texture.clone()),
            Self::Sampler(sampler) => Part::Sampler(sampler.clone()),
        }
    }
}

/// Writes what was borrowed when this is dropped, and lets nobody do that before.
#[derive(Debug)]
#[must_use = "what was borrowed is written as soon as this is dropped"]
pub struct Held(Pages);

impl Drop for Held {
    fn drop(&mut self) {
        self.0.0.is_held.store(false, Ordering::Relaxed);
        self.0.write();
    }
}

/// Places that somebody has until this is dropped.
#[derive(Debug)]
struct Loan {
    pages: Pages,
    places: Vec<Place>,
}

impl Drop for Loan {
    fn drop(&mut self) {
        if !self.places.is_empty() {
            self.pages.state().places.give_back(self.places.drain(..));
        }
    }
}

/// Bytes on the graphics card, such as the corners of a mesh. A clone is the same ones.
#[derive(Clone, Debug)]
pub struct Stretch {
    buffer: Buffer,
    range: Range<u64>,
    loan: Option<Arc<Loan>>,
}

impl Stretch {
    /// The bytes for commands that are on the graphics card after this.
    pub fn slice(&self) -> BufferSlice<'_> {
        if let Some(loan) = &self.loan {
            loan.pages.write_for_use();
        }
        self.buffer.slice(self.range.clone())
    }

    fn binding(&self) -> BindingResource<'_> {
        let Self { buffer, range, .. } = self;
        let size = BufferSize::new(range.end - range.start);
        BindingResource::Buffer(BufferBinding { buffer, offset: range.start, size })
    }
}

/// All of a buffer.
impl From<Buffer> for Stretch {
    fn from(buffer: Buffer) -> Self {
        Self { range: 0..buffer.size(), buffer, loan: None }
    }
}

/// What a shader gets. A clone is the same.
#[derive(Clone, Debug)]
pub struct Group(Arc<Bound>);

#[derive(Debug)]
struct Bound {
    group: BindGroup,
    borrowed: Option<Borrowed>,
}

/// What belongs to a group on pages.
#[derive(Debug)]
struct Borrowed {
    key: Key,
    loan: Loan,
    /// The picture that it was made for.
    picture: u64,
}

impl Group {
    /// The group for commands that are on the graphics card after this.
    pub fn ready(&self) -> &BindGroup {
        if let Some(borrowed) = &self.0.borrowed {
            borrowed.loan.pages.write_for_use();
        }
        &self.0.group
    }
}

/// A group without anything on pages.
impl From<BindGroup> for Group {
    fn from(group: BindGroup) -> Self {
        Self(Arc::new(Bound { group, borrowed: None }))
    }
}

impl Drop for Bound {
    fn drop(&mut self) {
        let Some(Borrowed { key, mut loan, picture }) = self.borrowed.take() else { return };
        // This is unlocked before the loan is dropped, which locks it again.
        let pages = loan.pages.clone();
        let mut state = pages.state();
        // What was there for longer does not come again with the next picture, and nobody should keep its textures.
        if state.picture == picture {
            let places = mem::take(&mut loan.places);
            state.returned.push((key, Idle { group: self.group.clone(), places }));
        }
    }
}

impl Pages {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Says what writes into the pages.
    pub fn write_with(&self, queue: &Queue) {
        self.0.queue.get_or_init(|| queue.clone());
    }

    /// Begins the next picture. What was given back is free from now on, as all commands that read it have to be on the
    /// graphics card.
    pub fn begin_picture(&self) {
        let unused = self.state().begin_picture();
        // Others need not wait until all these are gone.
        drop(unused);
    }

    /// Puts bytes on the graphics card.
    pub fn stretch(&self, device: &Device, bytes: &[u8]) -> Stretch {
        let Some(queue) = self.0.queue.get() else { return buffer(device, bytes, USAGES).into() };
        let mut state = self.state();
        let place = state.borrow(device, bytes.len() as u64);
        state.write(place, bytes);
        let buffer = state.pages[place.page].clone();
        self.note_writes(state, queue);
        let loan = Loan { pages: self.clone(), places: vec![place] };
        Stretch { buffer, range: place.offset..place.offset + bytes.len() as u64, loan: Some(Arc::new(loan)) }
    }

    /// Gives a shader what it needs, with the numbers of its bindings.
    pub fn group(&self, device: &Device, layout: &BindGroupLayout, given: &[(u32, Given<'_>)]) -> Group {
        let bytes = given.iter().filter_map(|(_, given)| match given {
            Given::Bytes(bytes) => Some(&**bytes),
            _ => None,
        });
        let Some(queue) = self.0.queue.get() else {
            let buffers: Vec<_> = bytes.map(|bytes| buffer(device, bytes, USAGES).into()).collect();
            return group_of(device, layout, given, &buffers).into();
        };

        let parts = given.iter().map(|(number, given)| (*number, given.part())).collect();
        let key = Key { layout: layout.clone(), parts };
        let mut state = self.state();
        let picture = state.picture;
        let known = state.idle.get_mut(&key).and_then(Vec::pop);
        let (known, places) = match known {
            Some(Idle { group, places }) => (Some(group), places),
            None => (None, bytes.clone().map(|bytes| state.borrow(device, bytes.len() as u64)).collect()),
        };
        places.iter().zip(bytes.clone()).for_each(|(place, bytes)| state.write(*place, bytes));
        let group = known.ok_or_else(|| {
            let buffer = |(place, bytes): (&Place, &[u8])| Stretch {
                buffer: state.pages[place.page].clone(),
                range: place.offset..place.offset + bytes.len() as u64,
                loan: None,
            };
            places.iter().zip(bytes).map(buffer).collect::<Vec<_>>()
        });
        self.note_writes(state, queue);
        let group = group.unwrap_or_else(|buffers| group_of(device, layout, given, &buffers));
        let loan = Loan { pages: self.clone(), places };
        Group(Arc::new(Bound { group, borrowed: Some(Borrowed { key, loan, picture }) }))
    }

    /// The view of all of a texture, or of one aspect of it. It is the same one in the next picture.
    pub fn view(&self, texture: &Texture, aspect: TextureAspect) -> TextureView {
        let new = || texture.create_view(&TextureViewDescriptor { aspect, ..TextureViewDescriptor::default() });
        if self.0.queue.get().is_none() {
            return new();
        }
        let mut state = self.state();
        let picture = state.picture;
        let (view, last) = state.views.entry((texture.clone(), aspect)).or_insert_with(|| (new(), picture));
        *last = picture;
        view.clone()
    }

    /// Reads textures as a material wants it.
    pub fn sampler(&self, device: &Device, tiling: Tiling) -> Sampler {
        let new = || new_sampler(device, tiling);
        self.state().samplers.entry([tiling.u, tiling.v]).or_insert_with(new).clone()
    }

    /// Remembers that there is something to write. Whoever makes much ready at once, such as a cell, writes it themselves,
    /// so that it does not wait for a picture.
    fn note_writes(&self, mut state: MutexGuard<'_, State>, queue: &Queue) {
        let is_much = state.contents.len() as u64 >= Places::PAGE;
        if is_much {
            state.write_all(queue);
        }
        self.0.is_waiting.store(!is_much, Ordering::Release);
    }

    /// Lets everything be written at once when the result is dropped.
    pub fn hold(&self) -> Held {
        self.0.is_held.store(true, Ordering::Relaxed);
        Held(self.clone())
    }

    /// Writes what was borrowed, as somebody uses it now, unless it is written later with the rest.
    fn write_for_use(&self) {
        if !self.0.is_held.load(Ordering::Relaxed) {
            self.write();
        }
    }

    /// Puts everything on the graphics card that was borrowed, for commands that are there after this.
    pub fn write(&self) {
        let Shared { queue, is_waiting, .. } = &*self.0;
        if !is_waiting.load(Ordering::Acquire) {
            return;
        }
        let Some(queue) = queue.get() else { return };
        // Whoever comes meanwhile has to wait, as their part may be among what is written here.
        let mut state = self.state();
        state.write_all(queue);
        is_waiting.store(false, Ordering::Release);
    }
}

impl State {
    /// Begins the next picture, and gives back the groups that the last one did not need any more.
    fn begin_picture(&mut self) -> Vec<Idle> {
        self.picture += 1;
        let unused: Vec<_> = self.idle.drain().flat_map(|(_, idle)| idle).collect();
        self.places.begin_picture(unused.iter().flat_map(|idle| &idle.places).copied());
        for (key, idle) in self.returned.drain(..) {
            self.idle.entry(key).or_default().push(idle);
        }
        let picture = self.picture;
        self.views.retain(|_, (_, last)| *last + 1 >= picture);
        unused
    }

    /// A place for so many bytes, with its page.
    fn borrow(&mut self, device: &Device, bytes: u64) -> Place {
        let place = self.places.take(bytes);
        for &size in &self.places.pages()[self.pages.len()..] {
            let usage = USAGES | BufferUsages::COPY_DST;
            self.pages.push(new_buffer(
                device,
                &BufferDescriptor { label: Some("page"), size, usage, mapped_at_creation: false },
            ));
        }
        place
    }

    /// Notes what has to be written. All of a place is, so that places beside each other are written at once.
    fn write(&mut self, place: Place, bytes: &[u8]) {
        let start = self.contents.len();
        self.contents.extend_from_slice(bytes);
        self.contents.resize(start + place.size as usize, 0);
        self.writes.push((place, start));
    }

    fn write_all(&mut self, queue: &Queue) {
        // Somebody may have given back a place before this, and somebody else has it now. Then the last one counts, and
        // equal places stay in their order.
        self.writes.sort_by_key(|(place, _)| *place);
        for run in self.writes.chunk_by(|(one, _), (next, _)| one.touches(*next)) {
            let [(first, _), ..] = run else { continue };
            let size = run.iter().map(|(place, _)| place.size).sum();
            let Some(size) = BufferSize::new(size) else { continue };
            // Without room, the device says so itself.
            let Some(mut view) = queue.write_buffer_with(&self.pages[first.page], first.offset, size) else { continue };
            for &(place, start) in run {
                let to = (place.offset - first.offset) as usize;
                let size = place.size as usize;
                view.slice(to..to + size).copy_from_slice(&self.contents[start..start + size]);
            }
        }
        self.writes.clear();
        self.contents.clear();
    }
}

/// A group of what was given. `buffers` have the bytes.
fn group_of(device: &Device, layout: &BindGroupLayout, given: &[(u32, Given<'_>)], buffers: &[Stretch]) -> BindGroup {
    let mut buffers = buffers.iter();
    let entries = given.iter().filter_map(|&(binding, ref given)| {
        let resource = match *given {
            Given::Bytes(_) => buffers.next()?.binding(),
            Given::Stretch(stretch) => stretch.binding(),
            Given::Buffer(buffer) => buffer.as_entire_binding(),
            Given::Texture(texture) => BindingResource::TextureView(texture),
            Given::Sampler(sampler) => BindingResource::Sampler(sampler),
        };
        Some(BindGroupEntry { binding, resource })
    });
    let entries: Vec<_> = entries.collect();
    new_group(device, layout, &entries)
}
