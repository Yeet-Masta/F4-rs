//! Gives Ruffle the files of the game. It asks for them as if they were on a disk, under `file:///`.

use std::{borrow::Cow, cell::RefCell, collections::HashSet, rc::Rc, sync::Arc, time::Duration};

use async_channel::{Receiver, Sender};
use f4_oracle::{
    player::Picture,
    scaleform::{Files, Request as Asked},
};
use ruffle_core::{
    backend::navigator::{
        ErrorResponse, NavigationMethod, NavigatorBackend, NullExecutor, NullSpawner, OwnedFuture, Request,
        SuccessResponse, async_return, create_fetch_error,
    },
    indexmap::IndexMap,
    loader::Error,
    socket::{ConnectionState, SocketAction, SocketHandle},
    swf::{self, Encoding, Tag, UTF_8},
};
use url::{ParseError, Url};

/// The address of a file by its path in the archives.
pub fn address(path: &str) -> Url {
    Url::from_file_path(format!("/{}", path.replace('\\', "/"))).expect("the path begins with a slash")
}

/// The path in the archives, or nothing for what is not a file.
fn path_of(address: &str) -> Option<String> {
    let path = Url::parse(address).ok()?.to_file_path().ok()?;
    Some(path.to_str()?.trim_start_matches('/').replace('/', "\\"))
}

/// What a movie asks for is read at the end of its step in the order in which it was asked for, as in the game. Data that a
/// script asks for when it gets other data is read in the same step, and movies and pictures in the next. So a script that
/// asks for something else whenever a movie is not there gets on with the other things, and does not hold up everything.
#[derive(Clone, Default)]
pub struct Waiting(Rc<RefCell<Vec<Reader>>>);

/// Somebody who wants to read something, and what.
type Reader = (Kind, Sender<()>);

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// A movie or a picture.
    Shown,
    Data,
}

impl Waiting {
    /// Lets everything be read that was asked for until now.
    pub fn end(&self) {
        for (_, reader) in self.0.take() {
            // If nobody waits any more, nobody has to be told.
            let _ = reader.try_send(());
        }
    }

    /// Lets the data be read that was asked for since, and says whether there was any.
    pub fn end_data(&self) -> bool {
        let (data, others): (Vec<_>, Vec<_>) = self.0.take().into_iter().partition(|(kind, _)| *kind == Kind::Data);
        self.0.replace(others);
        for (_, reader) in &data {
            let _ = reader.try_send(());
        }
        !data.is_empty()
    }

    /// Waits for the next end.
    fn until_end(&self, kind: Kind) -> Receiver<()> {
        let (sender, receiver) = async_channel::bounded(1);
        self.0.borrow_mut().push((kind, sender));
        receiver
    }
}

/// The files from which a movie imports something.
fn imports_of(movie: &[u8]) -> Vec<String> {
    let Ok(movie) = swf::decompress_swf(movie) else { return Vec::new() };
    let Ok(movie) = swf::parse_swf(&movie) else { return Vec::new() };
    let urls = movie.tags.iter().filter_map(|tag| match tag {
        Tag::ImportAssets { url, .. } | Tag::ImportAssets2 { url, .. } => Some(url.to_string_lossy(UTF_8)),
        _ => None,
    });
    urls.filter_map(|url| Some(file_name(&url)?.to_owned())).collect()
}

fn file_name(path: &str) -> Option<&str> {
    path.rsplit(['\\', '/']).next()
}

pub struct Archives {
    files: Arc<Files>,
    /// What the movie opened at the beginning is, by its path. It is not asked for.
    movie: Url,
    /// The pictures that the game lends to the movie.
    pictures: Vec<Picture>,
    asked: Rc<RefCell<Vec<Asked>>>,
    /// The files that were there, once read.
    read: Rc<RefCell<HashSet<String>>>,
    /// The names of the files from which the movies import something.
    imports: Rc<RefCell<HashSet<String>>>,
    waiting: Waiting,
    spawner: NullSpawner,
}

impl Archives {
    pub fn new(
        files: Arc<Files>,
        movie: Url,
        pictures: Vec<Picture>,
        asked: Rc<RefCell<Vec<Asked>>>,
        contents: &[u8],
        waiting: Waiting,
        executor: &NullExecutor,
    ) -> Self {
        let imports = Rc::new(RefCell::new(imports_of(contents).into_iter().collect()));
        Self { files, movie, pictures, asked, read: Rc::default(), imports, waiting, spawner: executor.spawner() }
    }
}

impl NavigatorBackend for Archives {
    fn navigate_to_url(&self, _: &str, _: &str, _: Option<(NavigationMethod, IndexMap<String, String>)>) {}

    fn fetch(&self, request: Request) -> OwnedFuture<Box<dyn SuccessResponse>, ErrorResponse> {
        let url = request.url().to_owned();
        if let Some(name) = url.strip_prefix("img://") {
            let picture = self.pictures.iter().find(|picture| picture.name == name).map(|picture| blank(picture.size));
            let step = self.waiting.until_end(Kind::Shown);
            return Box::pin(async move {
                let _ = step.recv().await;
                found_at(&url, picture)
            });
        }
        let Some(path) = self.resolve_url(&url).ok().and_then(|url| path_of(url.as_str())) else {
            return async_return(Err(create_fetch_error(&url, "not a file")));
        };
        // What a movie imports is read together with it.
        let is_import = file_name(&path).is_some_and(|name| self.imports.borrow().contains(name));
        let kind = if path.to_ascii_lowercase().ends_with(".swf") { Kind::Shown } else { Kind::Data };
        let step = (!is_import).then(|| self.waiting.until_end(kind));
        let (files, asked, read) = (Arc::clone(&self.files), Rc::clone(&self.asked), Rc::clone(&self.read));
        let imports = Rc::clone(&self.imports);
        Box::pin(async move {
            if let Some(step) = step {
                let _ = step.recv().await;
            }
            let contents = files.read(&path);
            imports.borrow_mut().extend(contents.iter().flat_map(|contents| imports_of(contents)));
            // The game keeps the movies that it has read.
            if contents.is_none() || read.borrow_mut().insert(path.clone()) {
                asked.borrow_mut().push(Asked { path, is_found: contents.is_some() });
            }
            found_at(&url, contents)
        })
    }

    fn resolve_url(&self, url: &str) -> Result<Url, ParseError> {
        self.movie.join(url)
    }

    fn spawn_future(&mut self, future: OwnedFuture<(), Error>) {
        self.spawner.spawn_local(future);
    }

    fn pre_process_url(&self, url: Url) -> Url {
        url
    }

    fn connect_socket(
        &mut self,
        _: String,
        _: u16,
        _: Duration,
        handle: SocketHandle,
        _: Receiver<Vec<u8>>,
        sender: Sender<SocketAction>,
    ) {
        // If nobody listens, nobody has to be told.
        let _ = sender.try_send(SocketAction::Connect(handle, ConnectionState::Failed));
    }
}

fn found_at(url: &str, contents: Option<Vec<u8>>) -> Result<Box<dyn SuccessResponse>, ErrorResponse> {
    match contents {
        Some(contents) => Ok(Box::new(Found { url: url.to_owned(), contents: Some(contents) })),
        None => Err(create_fetch_error(url, "there is no such file")),
    }
}

/// A file with a picture of this size on which nothing is.
fn blank([width, height]: [u32; 2]) -> Vec<u8> {
    let mut file = Vec::new();
    let mut picture = png::Encoder::new(&mut file, width, height);
    picture.set_color(png::ColorType::Grayscale);
    let pixels = vec![0; width as usize * height as usize];
    let written = picture.write_header().and_then(|mut writer| writer.write_image_data(&pixels));
    written.expect("there is room for a picture in memory");
    file
}

/// A file that was there.
struct Found {
    url: String,
    /// Nothing if it was handed out already.
    contents: Option<Vec<u8>>,
}

impl SuccessResponse for Found {
    fn url(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.url)
    }

    fn set_url(&mut self, url: String) {
        self.url = url;
    }

    fn body(self: Box<Self>) -> OwnedFuture<Vec<u8>, Error> {
        async_return(Ok(self.contents.unwrap_or_default()))
    }

    fn text_encoding(&self) -> Option<&'static Encoding> {
        None
    }

    fn status(&self) -> u16 {
        200
    }

    fn redirected(&self) -> bool {
        false
    }

    fn next_chunk(&mut self) -> OwnedFuture<Option<Vec<u8>>, Error> {
        async_return(Ok(self.contents.take()))
    }

    fn expected_length(&self) -> Result<Option<u64>, Error> {
        Ok(self.contents.as_ref().map(|contents| contents.len() as u64))
    }
}
