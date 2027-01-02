//! What a movie asks the game for.

use std::{borrow::Cow, cell::RefCell, rc::Rc, time::Duration};

use async_channel::{Receiver, Sender};
use percent_encoding::{AsciiSet, CONTROLS, percent_decode_str, utf8_percent_encode};
use ruffle_core::{
    backend::navigator::{
        ErrorResponse, NavigationMethod, NavigatorBackend, NullSpawner, OwnedFuture, Request as Fetch, SuccessResponse,
        async_return, create_fetch_error,
    },
    indexmap::IndexMap,
    loader::Error,
    socket::{ConnectionState, SocketAction, SocketHandle},
    swf::Encoding,
};
use url::{ParseError, Url};

/// Names of pictures begin with this.
const PICTURE: &str = "img://";

/// What means something else in an address. The rest is encoded by [`Url`].
const NOT_IN_PATHS: &AsciiSet = &CONTROLS.add(b'%').add(b'?').add(b'#').add(b':');

/// What a movie would like to have.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Wanted {
    /// A file, by its path in the folder `Data` or an archive, such as `Interface/Main_LoginHelper.swf`. Case is as the
    /// movie has it.
    File(String),
    /// A picture that the game lends to movies, by its name. The answer is a file with it, such as a `.png`.
    Picture(String),
}

/// Something that a movie asks for. It waits for the answer, and goes on with its frames if it can.
///
/// Without an answer, when this is dropped, there is no such thing.
#[derive(Debug)]
pub struct Request {
    wanted: Wanted,
    answer: Sender<Option<Vec<u8>>>,
}

impl Request {
    /// What it is.
    pub fn wanted(&self) -> &Wanted {
        &self.wanted
    }

    /// Gives the movie the contents, or nothing if there is no such thing. It sees them when it next advances.
    pub fn answer(self, contents: Option<Vec<u8>>) {
        // This fails only if the movie is gone, and then nobody waits.
        let _ = self.answer.try_send(contents);
    }
}

/// The address that stands for a path.
///
/// Ruffle knows files by address only. This one names no drive, so that it is the same on all systems.
pub fn address(path: &str) -> Result<Url, ParseError> {
    let path: String = utf8_percent_encode(path, NOT_IN_PATHS).collect();
    Url::parse("file:///")?.join(&path)
}

/// The path that an address stands for, or nothing if it is no file.
fn path_of(address: &Url) -> Option<String> {
    let path = address.path().strip_prefix('/').filter(|_| address.scheme() == "file")?;
    Some(percent_decode_str(path).decode_utf8_lossy().into_owned())
}

/// Writes down what the movie asks for.
pub struct Asking {
    /// Other addresses start from this one.
    movie: Url,
    requests: Rc<RefCell<Vec<Request>>>,
    spawner: NullSpawner,
}

impl Asking {
    pub fn new(movie: Url, requests: Rc<RefCell<Vec<Request>>>, spawner: NullSpawner) -> Self {
        Self { movie, requests, spawner }
    }

    fn wanted(&self, address: &str) -> Option<Wanted> {
        if let Some(name) = address.strip_prefix(PICTURE) {
            return Some(Wanted::Picture(name.to_owned()));
        }
        path_of(&self.movie.join(address).ok()?).map(Wanted::File)
    }
}

impl NavigatorBackend for Asking {
    fn navigate_to_url(&self, _: &str, _: &str, _: Option<(NavigationMethod, IndexMap<String, String>)>) {}

    fn fetch(&self, request: Fetch) -> OwnedFuture<Box<dyn SuccessResponse>, ErrorResponse> {
        let url = request.url().to_owned();
        let Some(wanted) = self.wanted(&url) else {
            return async_return(Err(create_fetch_error(&url, "not a file")));
        };
        let (answer, answered) = async_channel::bounded(1);
        self.requests.borrow_mut().push(Request { wanted, answer });
        Box::pin(async move {
            match answered.recv().await {
                Ok(Some(contents)) => Ok(Box::new(Found { url, contents: Some(contents) }) as Box<_>),
                _ => Err(create_fetch_error(&url, "there is no such file")),
            }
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

    /// Movies get no connection to anywhere.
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

/// Something that was there.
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
        /// As a server says that all is well.
        const FOUND: u16 = 200;
        FOUND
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

#[cfg(test)]
mod tests {
    use url::Url;

    use super::{address, path_of};

    #[test]
    fn paths_come_back_from_their_addresses() {
        for (path, expected_address, expected) in [
            (r"Interface\HUDMenu.swf", "file:///Interface/HUDMenu.swf", "Interface/HUDMenu.swf"),
            (r"Interface\..\MCM\a b.ini", "file:///MCM/a%20b.ini", "MCM/a b.ini"),
            ("100%25 #1?.swf", "file:///100%2525%20%231%3F.swf", "100%25 #1?.swf"),
            ("a:b/é.swf", "file:///a%3Ab/%C3%A9.swf", "a:b/é.swf"),
        ] {
            let address = address(path).unwrap();
            assert_eq!(address.as_str(), expected_address);
            assert_eq!(path_of(&address).as_deref(), Some(expected));
        }
        assert_eq!(path_of(&Url::parse("http://a/b.swf").unwrap()), None);
    }
}
