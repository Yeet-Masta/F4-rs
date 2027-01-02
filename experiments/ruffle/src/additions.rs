//! Puts classes of our own into a movie.

use std::{fs, sync::OnceLock};

use ruffle_core::swf::{
    self, Compression, DoAbc2, DoAbc2Flag, FileAttributes, Fixed8, Header, Matrix, PlaceObject, PlaceObjectAction,
    Rectangle, Sprite, SwfStr, SymbolClassLink, Tag, Twips,
    avm2::{
        read::Reader,
        types::{Index, Multiname, Namespace},
        write::Writer,
    },
    error::Error,
};

/// A class of Scaleform, as `f4-flash` has it.
macro_rules! shared {
    ($path:literal) => {
        ($path, include_str!(concat!("../../../crates/f4-flash/actionscript/", $path)))
    };
}

/// What Scaleform has beyond Flash, and the class that answers our questions.
const SCALEFORM: [(&str, &str); 6] = [
    shared!("scaleform/gfx/DisplayObjectEx.as"),
    shared!("scaleform/gfx/InteractiveObjectEx.as"),
    shared!("scaleform/gfx/Extensions.as"),
    shared!("scaleform/gfx/TextFieldEx.as"),
    shared!("scaleform/gfx/FocusManager.as"),
    ("Questions.as", include_str!("../actionscript/Questions.as")),
];

/// What stands for a class of ours in a movie.
#[derive(Clone, Copy)]
struct Thing {
    /// Movies number their things from 1, and none has so many.
    number: u16,
    /// In front of everything.
    depth: u16,
}

const QUESTIONS: Thing = Thing { number: u16::MAX - 1, depth: 16_001 };
const INJECTOR: Thing = Thing { number: u16::MAX - 2, depth: 16_000 };
const TRIALS: Thing = Thing { number: u16::MAX - 3, depth: 15_999 };
/// A clip of twelve frames with nothing in them, for `Trials.as`.
const FILM: u16 = u16::MAX - 4;
/// A clip of twelve frames, with a film from the first and a nest from the second. The film moves by ten pixels in each
/// frame.
const REEL: u16 = u16::MAX - 5;
/// A clip of one frame, which makes a film for itself.
const NEST: u16 = u16::MAX - 6;

/// Compiles classes, each of which comes after those that it needs. Ruffle brings the compiler, which needs Java.
fn compile(sources: &[(&str, &str)]) -> Vec<u8> {
    let (main, others) = sources.split_last().expect("there is something to compile");
    let folder = tempfile::tempdir().expect("a folder for the compiler can be made");
    let mut arguments = vec!["-AS3", "-optimize", "-import", ruffle_core::PLAYERGLOBAL_ABC_PATH];
    for (name, source) in sources {
        let path = folder.path().join(name);
        fs::create_dir_all(path.parent().expect("it is in the folder")).expect("folders can be made");
        fs::write(path, source).expect("the sources can be written");
    }
    arguments.extend(others.iter().flat_map(|(name, _)| ["-in", name]));
    arguments.push(main.0);
    let mut config = asc::AscConfig::new(arguments);
    config.working_directory(folder.path());
    asc::run_asc(config).expect("Java runs the compiler, and our classes have no errors");
    fs::read(folder.path().join(main.0).with_extension("abc")).expect("the compiler has written the classes")
}

/// Adds what Scaleform has beyond Flash to a movie, and the class that answers our questions.
pub fn with_questions(movie: &[u8]) -> Result<Vec<u8>, Error> {
    static CLASSES: OnceLock<Vec<u8>> = OnceLock::new();
    with_class(movie, CLASSES.get_or_init(|| compile(&SCALEFORM)), "Questions", QUESTIONS, &[])
}

/// Adds `Trials.as` to a movie, as `root1.Trials`.
pub fn with_trials(movie: &[u8]) -> Result<Vec<u8>, Error> {
    static CLASSES: OnceLock<Vec<u8>> = OnceLock::new();
    let classes = CLASSES.get_or_init(|| {
        let classes = compile(&[
            ("scaleform/gfx/MouseEventEx.as", include_str!("../actionscript/MouseEventEx.as")),
            ("Film.as", include_str!("../actionscript/Film.as")),
            ("Parent.as", include_str!("../actionscript/Parent.as")),
            ("Child.as", include_str!("../actionscript/Child.as")),
            ("Nest.as", include_str!("../actionscript/Nest.as")),
            ("Members.as", include_str!("../actionscript/Members.as")),
            ("Reel.as", include_str!("../actionscript/Reel.as")),
            ("Trials.as", include_str!("../actionscript/Trials.as")),
        ]);
        without_private_names(&classes).expect("the compiler writes classes that can be read")
    });
    let first = placed(Thing { number: FILM, depth: 1 }, SwfStr::from_utf8_str("first"));
    let second = placed(Thing { number: NEST, depth: 2 }, SwfStr::from_utf8_str("second"));
    let link = |id, name| SymbolClassLink { id, class_name: SwfStr::from_utf8_str(name) };
    let clips = [
        Tag::DefineSprite(Sprite { id: FILM, num_frames: 12, tags: (0..12).map(|_| Tag::ShowFrame).collect() }),
        Tag::DefineSprite(Sprite { id: NEST, num_frames: 1, tags: vec![Tag::ShowFrame] }),
        Tag::DefineSprite(Sprite {
            id: REEL,
            num_frames: 12,
            tags: [first, Tag::ShowFrame, second]
                .into_iter()
                .chain((1..12).flat_map(|place| [moved(1, place * 10), Tag::ShowFrame]))
                .collect(),
        }),
        Tag::SymbolClass(vec![link(FILM, "Film"), link(NEST, "Nest"), link(REEL, "Reel")]),
    ];
    with_class(movie, classes, "Trials", TRIALS, &clips)
}

/// Changes the movie of the HUD so that it loads HUDFramework.
pub fn with_injector(movie: &[u8]) -> Result<Vec<u8>, Error> {
    static CLASSES: OnceLock<Vec<u8>> = OnceLock::new();
    let classes = CLASSES.get_or_init(|| compile(&[("Injector.as", include_str!("../actionscript/Injector.as"))]));
    with_class(&opened(movie, b"HUDMenu")?, classes, "Injector", INJECTOR, &[])
}

/// A movie of our own that HUDFramework can load into the HUD.
pub fn widget() -> Result<Vec<u8>, Error> {
    /// The thing that is the movie itself.
    const MOVIE: u16 = 0;
    const MARK: u16 = 1;
    let classes = compile(&[
        ("hudframework/IHUDWidget.as", include_str!("../actionscript/hudframework/IHUDWidget.as")),
        ("Mark.as", include_str!("../actionscript/Mark.as")),
        ("Widget.as", include_str!("../actionscript/Widget.as")),
    ]);
    let name = SwfStr::from_utf8_str("Widget");
    let tags = [
        Tag::FileAttributes(FileAttributes::IS_ACTION_SCRIPT_3),
        Tag::DoAbc2(DoAbc2 { flags: DoAbc2Flag::empty(), name, data: &classes }),
        Tag::DefineSprite(Sprite { id: MARK, num_frames: 2, tags: vec![Tag::ShowFrame, Tag::ShowFrame] }),
        // The class is `Mark`. Mods rely on Scaleform finding it.
        Tag::SymbolClass(vec![
            SymbolClassLink { id: MARK, class_name: SwfStr::from_utf8_str("mark") },
            SymbolClassLink { id: MOVIE, class_name: name },
        ]),
        Tag::ShowFrame,
    ];
    let header = Header {
        compression: Compression::None,
        version: 15,
        stage_size: Rectangle {
            x_min: Twips::ZERO,
            x_max: Twips::from_pixels(100.0),
            y_min: Twips::ZERO,
            y_max: Twips::from_pixels(100.0),
        },
        frame_rate: Fixed8::from_f32(30.0),
        num_frames: 1,
    };
    let mut movie = Vec::new();
    swf::write_swf(&header, &tags, &mut movie)?;
    Ok(movie)
}

/// Lets scripts add variables to objects of a class, which a movie otherwise forbids.
fn opened(movie: &[u8], class: &[u8]) -> Result<Vec<u8>, Error> {
    let movie = swf::decompress_swf(movie)?;
    let header = movie.header.swf_header();
    let mut movie = swf::parse_swf(&movie)?;
    let mut changed = Vec::new();
    for tag in &movie.tags {
        if let Tag::DoAbc2(classes) = tag {
            changed.push(open_class(classes.data, class)?);
        }
    }
    let classes = movie.tags.iter_mut().filter_map(|tag| match tag {
        Tag::DoAbc2(classes) => Some(classes),
        _ => None,
    });
    for (classes, changed) in classes.zip(&changed) {
        classes.data = changed;
    }
    let mut result = Vec::new();
    swf::write_swf(header, &movie.tags, &mut result)?;
    Ok(result)
}

fn open_class(classes: &[u8], name: &[u8]) -> Result<Vec<u8>, Error> {
    let mut file = Reader::new(classes).read()?;
    // Numbers of names begin with 1.
    let pool = &file.constant_pool;
    let is_named = |index: &Index<Multiname>| match pool.multinames.get(index.0.wrapping_sub(1) as usize) {
        Some(Multiname::QName { name: found, .. }) => {
            pool.strings.get(found.0.wrapping_sub(1) as usize).is_some_and(|found| found == name)
        }
        _ => false,
    };
    for instance in file.instances.iter_mut().filter(|instance| is_named(&instance.name)) {
        instance.is_sealed = false;
    }
    let mut result = Vec::new();
    Writer::new(&mut result).write(file)?;
    Ok(result)
}

/// Puts a thing into a frame.
fn placed(thing: Thing, name: &SwfStr) -> Tag<'_> {
    Tag::PlaceObject(Box::new(PlaceObject {
        version: 2,
        action: PlaceObjectAction::Place(thing.number),
        depth: thing.depth,
        matrix: None,
        color_transform: None,
        ratio: None,
        name: Some(name),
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
    }))
}

/// Moves what is at a depth, in pixels from the left.
fn moved(depth: u16, x: i32) -> Tag<'static> {
    let Tag::PlaceObject(mut place) = placed(Thing { number: 0, depth }, SwfStr::from_utf8_str("")) else {
        unreachable!("this places something");
    };
    place.action = PlaceObjectAction::Modify;
    place.name = None;
    place.matrix = Some(Matrix::translate(Twips::from_pixels(x.into()), Twips::ZERO));
    Tag::PlaceObject(place)
}

/// Takes their names from all private namespaces, as the movies of the game have them.
fn without_private_names(classes: &[u8]) -> Result<Vec<u8>, Error> {
    let mut file = Reader::new(classes).read()?;
    for namespace in &mut file.constant_pool.namespaces {
        if let Namespace::Private(name) = namespace {
            *name = Index::new(0);
        }
    }
    let mut result = Vec::new();
    Writer::new(&mut result).write(file)?;
    Ok(result)
}

/// Adds classes to a movie, in front of its own, and something of the class `name` to its first frame. `others` are
/// there before it.
///
/// The first class of a name counts, so that ours take the place of the empty ones that movies bring for Scaleform's.
fn with_class(movie: &[u8], classes: &[u8], name: &str, thing: Thing, others: &[Tag<'_>]) -> Result<Vec<u8>, Error> {
    let movie = swf::decompress_swf(movie)?;
    let version = movie.header.version();
    // The attributes have to stay the first tag.
    let mut reader = swf::read::Reader::new(&movie.data, version);
    let attributes = match reader.read_tag()? {
        Tag::FileAttributes(attributes) => attributes,
        _ => {
            reader = swf::read::Reader::new(&movie.data, version);
            FileAttributes::empty()
        }
    };
    let name = SwfStr::from_utf8_str(name);
    let before = [
        Tag::FileAttributes(attributes),
        Tag::DoAbc2(DoAbc2 { flags: DoAbc2Flag::LAZY_INITIALIZE, name, data: classes }),
    ];
    let after = [
        Tag::DefineSprite(Sprite { id: thing.number, num_frames: 1, tags: vec![Tag::ShowFrame] }),
        Tag::SymbolClass(vec![SymbolClassLink { id: thing.number, class_name: name }]),
        placed(thing, name),
    ];
    let mut tags = Vec::new();
    for tag in before.iter().chain(others).chain(&after) {
        swf::write::write_tag(tag, version, &mut tags)?;
    }
    tags.extend_from_slice(reader.get_ref());
    let mut result = Vec::new();
    swf::write::write_swf_raw_tags(movie.header.swf_header(), &tags, &mut result)?;
    Ok(result)
}
