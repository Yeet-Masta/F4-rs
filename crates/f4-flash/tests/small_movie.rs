//! A movie of our own runs without the game.

use std::{error::Error, fs, path::Path, sync::LazyLock};

use asc::{AscConfig, run_asc};
use f4_flash::{Flash, OpenError, Request, Wanted};
use ruffle_core::{
    PLAYERGLOBAL_ABC_PATH,
    swf::{
        self, Compression, DoAbc2, DoAbc2Flag, FileAttributes, Fixed8, Header, Rectangle, SwfStr, SymbolClassLink, Tag,
        Twips,
    },
};

/// Seconds for a frame of the movie.
const FRAME: f32 = 0.125;

/// `Small.as` as a movie of 320 x 200 pixels with three frames, eight in a second.
static SMALL: LazyLock<Vec<u8>> = LazyLock::new(|| {
    /// The thing that is the movie itself.
    const MOVIE: u16 = 0;

    let classes = compile();
    let name = SwfStr::from_utf8_str("Small");
    let tags = [
        Tag::FileAttributes(FileAttributes::IS_ACTION_SCRIPT_3),
        Tag::DoAbc2(DoAbc2 { flags: DoAbc2Flag::empty(), name, data: &classes }),
        Tag::SymbolClass(vec![SymbolClassLink { id: MOVIE, class_name: name }]),
        Tag::ShowFrame,
        Tag::ShowFrame,
        Tag::ShowFrame,
    ];
    let header = Header {
        compression: Compression::None,
        version: 15,
        stage_size: Rectangle {
            x_min: Twips::ZERO,
            x_max: Twips::from_pixels(320.0),
            y_min: Twips::ZERO,
            y_max: Twips::from_pixels(200.0),
        },
        frame_rate: Fixed8::from_f32(1.0 / FRAME),
        num_frames: 3,
    };
    let mut movie = Vec::new();
    swf::write_swf(&header, &tags, &mut movie).unwrap();
    movie
});

/// Compiles the scripts of the movie, which needs Java, as building this crate does.
fn compile() -> Vec<u8> {
    const SOURCES: [&str; 2] = ["scaleform/gfx/Extensions.as", "Small.as"];

    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("small_movie");
    for source in SOURCES {
        let copy = folder.join(source);
        fs::create_dir_all(copy.parent().unwrap()).unwrap();
        fs::copy(Path::new("tests/actionscript").join(source), copy).unwrap();
    }
    let [other, main] = SOURCES;
    let mut compiler = AscConfig::new(["-AS3", "-import", PLAYERGLOBAL_ABC_PATH, "-in", other, main]);
    compiler.working_directory(&folder);
    run_asc(compiler).unwrap();
    fs::read(folder.join("Small.abc")).unwrap()
}

fn open() -> Flash {
    Flash::open("Interface/Small.swf", &SMALL).unwrap()
}

fn file(path: &str) -> Wanted {
    Wanted::File(path.to_owned())
}

fn wanted(requests: &[Request]) -> Vec<Wanted> {
    requests.iter().map(|request| request.wanted().clone()).collect()
}

#[test]
fn its_frames_run_when_they_are_due() {
    let mut movie = open();
    assert_eq!(movie.frame(), None);
    let frames = [(); 5].map(|()| {
        movie.advance(FRAME);
        movie.frame()
    });
    assert_eq!(frames, [1, 2, 3, 1, 2].map(Some));
    movie.advance(FRAME / 2.0);
    assert_eq!(movie.frame(), Some(2));
    movie.advance(FRAME / 2.0);
    assert_eq!(movie.frame(), Some(3));
}

#[test]
fn it_asks_for_files_and_pictures_and_has_the_classes_of_scaleform() {
    let mut movie = open();
    movie.advance(FRAME);
    let first = movie.take_requests();
    assert_eq!(wanted(&first), [file("Interface/scaleform true")]);
    movie.advance(FRAME);
    let map = Wanted::Picture("Map".to_owned());
    assert_eq!(wanted(&movie.take_requests()), [file("Interface/stage 320 x 200"), map]);
}

#[test]
fn it_goes_on_when_it_is_answered() {
    let mut movie = open();
    movie.advance(FRAME);
    let request = movie.take_requests().pop().unwrap();
    request.answer(Some("50% é".into()));
    movie.advance(0.0);
    assert_eq!(wanted(&movie.take_requests()), [file("got 50% é in frame 1")]);
}

#[test]
fn what_is_not_answered_is_not_there() {
    for answer in [|request: Request| request.answer(None), drop::<Request>] {
        let mut movie = open();
        movie.advance(FRAME);
        answer(movie.take_requests().pop().unwrap());
        movie.advance(0.0);
        assert_eq!(wanted(&movie.take_requests()), [file("Interface/missing in frame 1")]);
    }
}

#[test]
fn what_is_no_movie_cannot_be_opened() {
    for contents in [&b""[..], b"FWS", b"a text that is no movie"] {
        let error = Flash::open("Interface/Small.swf", contents).unwrap_err();
        assert!(matches!(error, OpenError::Contents(_)), "{error:?}");
        assert!(error.source().is_some());
    }
}
