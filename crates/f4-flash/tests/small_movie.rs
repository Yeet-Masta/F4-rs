//! A movie of our own runs without the game.

use std::{error::Error, fs, path::Path, rc::Rc, sync::LazyLock};

use asc::{AscConfig, run_asc};
use f4_flash::{Flash, Fonts, OpenError, Picture, Pictures, Request, Shared, Wanted};
use f4_platform::files::Files;
use f4_ui::{Movie, movie::Nobody};
use f4_ui::{movie::fonts::FontConfig, translate::Translations};
use ruffle_core::{
    PLAYERGLOBAL_ABC_PATH,
    swf::{
        self, Compression, DoAbc2, DoAbc2Flag, ExportedAsset, FileAttributes, Fixed8, Font2, FontFlag, FontLayout,
        Glyph, Header, Language, PlaceObject, PlaceObjectAction, Rectangle, Sprite, SwfStr, SymbolClassLink, Tag,
        Twips,
    },
};

/// Seconds for a frame of the movie.
const FRAME: f32 = 0.125;

/// `Small.as` as a movie of 320 x 200 pixels with three frames, eight in a second.
static SMALL: LazyLock<Vec<u8>> = LazyLock::new(|| small(None));

/// Makes that movie, with a clip of eight frames in it, and a tag in front of its first frame if there is one.
fn small(first: Option<Tag>) -> Vec<u8> {
    /// The thing that is the movie itself.
    const MOVIE: u16 = 0;
    const CLIP: u16 = 1;

    static CLASSES: LazyLock<Vec<u8>> = LazyLock::new(compile);
    let name = SwfStr::from_utf8_str("Small");
    let mut tags = vec![Tag::FileAttributes(FileAttributes::IS_ACTION_SCRIPT_3)];
    tags.extend(first);
    tags.extend([
        Tag::DoAbc2(DoAbc2 { flags: DoAbc2Flag::empty(), name, data: &CLASSES }),
        Tag::DefineSprite(Sprite { id: CLIP, num_frames: 8, tags: (0..8).map(|_| Tag::ShowFrame).collect() }),
        Tag::SymbolClass(vec![SymbolClassLink { id: MOVIE, class_name: name }]),
        Tag::PlaceObject(Box::new(PlaceObject {
            version: 2,
            action: PlaceObjectAction::Place(CLIP),
            depth: 1,
            name: Some(SwfStr::from_utf8_str("clip")),
            matrix: None,
            color_transform: None,
            ratio: None,
            clip_depth: None,
            class_name: None,
            filters: None,
            background_color: None,
            blend_mode: None,
            clip_actions: None,
            has_image: false,
            is_bitmap_cached: None,
            is_visible: None,
            amf_data: None,
        })),
        Tag::ShowFrame,
        Tag::ShowFrame,
        Tag::ShowFrame,
    ]);
    write(&tags)
}

/// The file of a movie.
fn write(tags: &[Tag]) -> Vec<u8> {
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
    swf::write_swf(&header, tags, &mut movie).unwrap();
    movie
}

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
        movie.advance(FRAME, &mut Nobody);
        movie.frame()
    });
    assert_eq!(frames, [1, 2, 3, 1, 2].map(Some));
    movie.advance(FRAME / 2.0, &mut Nobody);
    assert_eq!(movie.frame(), Some(2));
    movie.advance(FRAME / 2.0, &mut Nobody);
    assert_eq!(movie.frame(), Some(3));
}

#[test]
fn it_asks_for_files_and_pictures_and_has_the_classes_of_scaleform() {
    let mut movie = open();
    movie.advance(FRAME, &mut Nobody);
    let first = movie.take_requests();
    assert_eq!(wanted(&first), [file("Interface/scaleform true")]);
    movie.advance(FRAME, &mut Nobody);
    let map = Wanted::Picture("Map".to_owned());
    let expected = [file("Interface/text $OK"), file("Interface/stage 320 x 200"), map, file("Interface/drawn")];
    let second = movie.take_requests();
    assert_eq!(wanted(&second), expected);
    // The clip stands still while nobody can see it.
    for _ in 0..3 {
        movie.advance(FRAME, &mut Nobody);
    }
    assert_eq!(wanted(&movie.take_requests()), [file("Interface/hidden clip in frame 2")]);
}

#[test]
fn it_waits_for_what_it_imports() {
    const FONTS: &str = "fonts_en.swf";

    let imports = vec![ExportedAsset { id: 7, name: SwfStr::from_utf8_str("$MAIN_Font") }];
    let import = Tag::ImportAssets { url: SwfStr::from_utf8_str(FONTS), imports };
    let mut movie = Flash::open("Interface/Small.swf", &small(Some(import))).unwrap();
    movie.advance(FRAME, &mut Nobody);
    let request = movie.take_requests().pop().unwrap();
    assert_eq!(*request.wanted(), file("Interface/fonts_en.swf"));
    movie.advance(FRAME, &mut Nobody);
    assert_eq!(movie.frame(), None);
    request.answer(Some(SMALL.clone()));
    movie.advance(FRAME, &mut Nobody);
    assert_eq!(movie.frame(), Some(1));
}

#[test]
fn what_several_parts_import_is_read_once() {
    let import = || Tag::ImportAssets { url: SwfStr::from_utf8_str("Parts.swf"), imports: Vec::new() };
    let importer = write(&[import(), import(), Tag::ShowFrame]);
    let mut movie = Flash::open("Interface/Small.swf", &importer).unwrap();
    movie.advance(FRAME, &mut Nobody);
    let mut requests = movie.take_requests();
    assert_eq!(wanted(&requests), [file("Interface/Parts.swf")]);
    // It imports itself twice, which is known by then.
    requests.remove(0).answer(Some(importer));
    movie.advance(FRAME, &mut Nobody);
    movie.advance(FRAME, &mut Nobody);
    assert!(movie.frame().is_some());
    assert_eq!(wanted(&movie.take_requests()), []);
}

/// A font with two letters, `A` and `B`, without anything to see. They are as wide as the font is high, times these.
fn font(id: u16, name: &'static str, widths: [f32; 2]) -> Tag<'static> {
    /// What fonts of this version are drawn in.
    const SIZE: f32 = 20480.0;
    let letter = |(code, width): (u8, f32)| Glyph {
        shape_records: Vec::new(),
        code: code.into(),
        advance: (width * SIZE) as u16,
        bounds: Some(Rectangle { x_min: Twips::ZERO, x_max: Twips::ZERO, y_min: Twips::ZERO, y_max: Twips::ZERO }),
    };
    Tag::DefineFont2(Box::new(Font2 {
        version: 3,
        id,
        name: SwfStr::from_utf8_str(name),
        language: Language::Latin,
        layout: Some(FontLayout { ascent: 16000, descent: 4000, leading: 0, kerning: Vec::new() }),
        glyphs: b"AB".iter().copied().zip(widths).map(letter).collect(),
        flags: FontFlag::HAS_WIDE_CODES | FontFlag::HAS_LAYOUT,
    }))
}

#[test]
fn it_gets_pictures_texts_and_fonts_of_the_game() {
    let config = FontConfig::read(b"fontlib \"Interface\\Fonts.swf\"\nmap \"$Some_Font\" = \"Right\" Normal\n");
    let library = write(&[font(1, "Wrong", [0.25, 0.25]), font(2, "Right", [0.5, 1.5]), Tag::ShowFrame]);
    let (fonts, missing) = Fonts::new(config, |path| (path == r"Interface\Fonts.swf").then(|| library.clone()));
    assert!(missing.is_empty());
    let mut texts = Translations::default();
    texts.add(&"$OK\tFine".encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>());
    let shared = Shared::new(fonts, texts);
    let (files, mut pictures) = (Files::new(env!("CARGO_TARGET_TMPDIR")), Pictures::default());
    let pixels = [[0; 4], [0x10, 0x20, 0x30, 0xff]].concat();
    pictures.lend("MAP", &Rc::new(Picture::new([2, 1], pixels).unwrap()));

    // Nobody has to answer for the library.
    let import = Tag::ImportAssets { url: SwfStr::from_utf8_str("fonts.swf"), imports: Vec::new() };
    let mut movie = Flash::open_with("Interface/Small.swf", &small(Some(import)), &shared).unwrap();
    let mut seen = Vec::new();
    for _ in 0..5 {
        movie.advance(FRAME, &mut Nobody);
        for request in movie.take_requests() {
            seen.push(request.wanted().clone());
            if *request.wanted() == file("Interface/same") {
                request.answer(Some(Vec::new()));
            } else {
                request.answer_from(&files, &pictures);
            }
        }
    }
    assert!(!seen.contains(&file("Interface/fonts.swf")), "{seen:?}");
    assert_eq!(seen.iter().filter(|wanted| **wanted == file("Interface/same")).count(), 1);
    for expected in ["text Fine", "map 2 x 1 with ff102030", "text 10 and 30 wide, 19.5 high", "loaded 2 times"] {
        assert!(seen.contains(&file(&format!("Interface/{expected}"))), "{expected}: {seen:?}");
    }
}

#[test]
fn it_goes_on_when_it_is_answered() {
    let mut movie = open();
    movie.advance(FRAME, &mut Nobody);
    let request = movie.take_requests().pop().unwrap();
    request.answer(Some("50% é".into()));
    // The answer is there before the next frame.
    movie.advance(2.0 * FRAME, &mut Nobody);
    assert_eq!(wanted(&movie.take_requests())[0], file("got 50% é in frame 1"));
}

#[test]
fn what_is_not_answered_is_not_there() {
    for answer in [|request: Request| request.answer(None), drop::<Request>] {
        let mut movie = open();
        movie.advance(FRAME, &mut Nobody);
        answer(movie.take_requests().pop().unwrap());
        movie.advance(0.0, &mut Nobody);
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
