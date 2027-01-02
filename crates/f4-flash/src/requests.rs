//! What a movie asks the game for.

use std::{borrow::Cow, cell::RefCell, collections::HashMap, fmt, rc::Rc, time::Duration};

use async_channel::{Receiver, Sender};
use f4_platform::files::Files;
use f4_ui::{movie::fonts::FontConfig, translate::Translations};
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

use crate::{
    fonts::{Fonts, Imports},
    pictures::Pictures,
    texts::{self, Words},
};

/// Names of pictures begin with this.
const PICTURE: &str = "img://";

/// What means something else in an address. The rest is encoded by [`Url`].
const NOT_IN_PATHS: &AsciiSet = &CONTROLS.add(b'%').add(b'?').add(b'#').add(b':');

/// Says which fonts there are. Mods replace it.
const FONT_CONFIG: &str = r"Interface\FontConfig.txt";

/// What all movies of a game have in common: fonts, and texts in the language of the player. It is read once, so that a
/// menu opens quickly.
pub struct Shared {
    pub(crate) fonts: Rc<Fonts>,
    pub(crate) words: Rc<dyn Words>,
}

impl fmt::Debug for Shared {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Shared").field("fonts", &self.fonts).finish_non_exhaustive()
    }
}

impl Default for Shared {
    /// Neither fonts nor texts.
    fn default() -> Self {
        Self::new(Fonts::default(), Translations::default())
    }
}

impl Shared {
    /// Movies with these fonts and texts.
    pub fn new(fonts: Fonts, words: impl Words + 'static) -> Self {
        Self { fonts: Rc::new(fonts), words: Rc::new(words) }
    }

    /// Reads the fonts of the game and its texts in this language, as `sLanguage:General` names it. Then come the texts
    /// of plugins, which are those that are switched on, in the order of `Plugins.txt`.
    ///
    /// Gives the paths of files that should be there and are not, or that are broken, too. All else works without them.
    pub fn read(files: &Files, language: &str, plugins: &[&str]) -> (Self, Vec<String>) {
        let config = files.read(FONT_CONFIG);
        let mut problems: Vec<_> = config.is_err().then(|| FONT_CONFIG.to_owned()).into_iter().collect();
        let config = FontConfig::read(&config.unwrap_or_default());
        let (fonts, missing) = Fonts::new(config, |path| files.read(path).ok());
        let (words, broken) = texts::read(files, language, plugins);
        problems.extend(missing.into_iter().chain(broken));
        (Self::new(fonts, words), problems)
    }

    /// The texts that movies show.
    pub fn words(&self) -> &dyn Words {
        &*self.words
    }
}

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

    /// Gives the movie what it asks for, if it is among the files of the game or the pictures that it lends.
    pub fn answer_from(self, files: &Files, pictures: &Pictures) {
        let contents = match &self.wanted {
            Wanted::File(path) => files.read(path).ok(),
            Wanted::Picture(name) => pictures.file(name),
        };
        self.answer(contents);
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
pub fn path_of(address: &Url) -> Option<String> {
    let path = address.path().strip_prefix('/').filter(|_| address.scheme() == "file")?;
    Some(percent_decode_str(path).decode_utf8_lossy().into_owned())
}

/// Those who wait for a file that somebody else has asked for, by its path.
type Waiting = Rc<RefCell<HashMap<String, Vec<Sender<Option<Vec<u8>>>>>>>;

/// Writes down what the movie asks for.
pub struct Asking {
    imports: Rc<Imports>,
    requests: Rc<RefCell<Vec<Request>>>,
    waiting: Waiting,
    spawner: NullSpawner,
}

impl Asking {
    pub fn new(imports: Rc<Imports>, requests: Rc<RefCell<Vec<Request>>>, spawner: NullSpawner) -> Self {
        Self { imports, requests, waiting: Rc::default(), spawner }
    }

    fn wanted(&self, address: &str) -> Option<Wanted> {
        if let Some(name) = address.strip_prefix(PICTURE) {
            return Some(Wanted::Picture(name.to_owned()));
        }
        path_of(&self.imports.movie().join(address).ok()?).map(Wanted::File)
    }
}

impl NavigatorBackend for Asking {
    fn navigate_to_url(&self, _: &str, _: &str, _: Option<(NavigationMethod, IndexMap<String, String>)>) {}

    fn fetch(&self, request: Fetch) -> OwnedFuture<Box<dyn SuccessResponse>, ErrorResponse> {
        let url = request.url().to_owned();
        let Some(wanted) = self.wanted(&url) else {
            return async_return(Err(create_fetch_error(&url, "not a file")));
        };
        if let Wanted::File(path) = &wanted
            && let Some(contents) = self.imports.known(path)
        {
            return async_return(found(url, Some(contents)));
        }
        let (answer, answered) = async_channel::bounded(1);
        let file = match &wanted {
            Wanted::File(path) => Some(path.clone()),
            Wanted::Picture(_) => None,
        };
        // Several parts of a movie can import the same one. It is enough to read it once.
        if let Some(path) = &file
            && let Some(others) = self.waiting.borrow_mut().get_mut(path)
        {
            others.push(answer);
            return Box::pin(async move { found(url, answered.recv().await.ok().flatten()) });
        }
        if let Some(path) = &file {
            self.waiting.borrow_mut().insert(path.clone(), Vec::new());
        }
        self.requests.borrow_mut().push(Request { wanted, answer });
        let (imports, waiting) = (Rc::clone(&self.imports), Rc::clone(&self.waiting));
        Box::pin(async move {
            let mut contents = answered.recv().await.ok().flatten();
            if let Some(path) = file {
                contents = contents.map(|contents| imports.arrive(&path, contents));
                for other in waiting.borrow_mut().remove(&path).unwrap_or_default() {
                    // This fails only if nobody waits any more.
                    let _ = other.try_send(contents.clone());
                }
            }
            found(url, contents)
        })
    }

    fn resolve_url(&self, url: &str) -> Result<Url, ParseError> {
        self.imports.movie().join(url)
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

/// What Ruffle gets for an address.
fn found(url: String, contents: Option<Vec<u8>>) -> Result<Box<dyn SuccessResponse>, ErrorResponse> {
    match contents {
        Some(contents) => Ok(Box::new(Found { url, contents: Some(contents) })),
        None => Err(create_fetch_error(&url, "there is no such file")),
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
