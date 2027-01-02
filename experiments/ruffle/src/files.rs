//! Gives Ruffle the files of the game. It asks for them as if they were on a disk, under `file:///`.

use std::{borrow::Cow, cell::RefCell, rc::Rc, sync::Arc, time::Duration};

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
    swf::Encoding,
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

pub struct Archives {
    files: Arc<Files>,
    /// What the movie opened at the beginning is, by its path. It is not asked for.
    movie: Url,
    /// The pictures that the game lends to the movie.
    pictures: Vec<Picture>,
    asked: Rc<RefCell<Vec<Asked>>>,
    spawner: NullSpawner,
}

impl Archives {
    pub fn new(
        files: Arc<Files>,
        movie: Url,
        pictures: Vec<Picture>,
        asked: Rc<RefCell<Vec<Asked>>>,
        executor: &NullExecutor,
    ) -> Self {
        Self { files, movie, pictures, asked, spawner: executor.spawner() }
    }
}

impl NavigatorBackend for Archives {
    fn navigate_to_url(&self, _: &str, _: &str, _: Option<(NavigationMethod, IndexMap<String, String>)>) {}

    fn fetch(&self, request: Request) -> OwnedFuture<Box<dyn SuccessResponse>, ErrorResponse> {
        if let Some(name) = request.url().strip_prefix("img://") {
            let picture = self.pictures.iter().find(|picture| picture.name == name);
            return found_at(request.url(), picture.map(|picture| blank(picture.size)));
        }
        let Some(path) = self.resolve_url(request.url()).ok().and_then(|url| path_of(url.as_str())) else {
            return async_return(Err(create_fetch_error(request.url(), "not a file")));
        };
        let contents = self.files.read(&path);
        self.asked.borrow_mut().push(Asked { path, is_found: contents.is_some() });
        found_at(request.url(), contents)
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

fn found_at(url: &str, contents: Option<Vec<u8>>) -> OwnedFuture<Box<dyn SuccessResponse>, ErrorResponse> {
    async_return(match contents {
        Some(contents) => Ok(Box::new(Found { url: url.to_owned(), contents: Some(contents) })),
        None => Err(create_fetch_error(url, "there is no such file")),
    })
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
