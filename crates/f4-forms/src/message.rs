//! What the game tells players.

use f4_formats::plugin::Tag;

use crate::{
    Any, FormType, Forms, Link, condition::Conditions, finish::OBJECTS, quest::Quest, record::Field,
    transform::Transform,
};

/// A text for players, in a corner or in a box with buttons.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    /// What is above the text.
    pub title: Option<String>,
    /// A shorter `title`.
    pub short_title: Option<String>,
    /// The text.
    pub text: Option<String>,
    /// A picture.
    pub icon: Option<Link<Any>>,
    /// The quest that it belongs to.
    pub quest: Option<Link<Any>>,
    /// A film that is shown with it.
    pub film: Option<String>,
    /// Bits for how it is shown: 1 for a box.
    pub flags: u32,
    /// How long it is shown if it is not a box, in seconds.
    pub time: u32,
    /// The buttons of the box.
    pub buttons: Vec<Button>,
}

/// A button of a [`Message`].
#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    /// What it says.
    pub text: String,
    /// When it is there.
    pub conditions: Conditions,
}

impl Default for Message {
    fn default() -> Self {
        Self {
            title: None,
            short_title: None,
            text: None,
            icon: None,
            quest: None,
            film: None,
            flags: 0,
            time: 2,
            buttons: Vec::new(),
        }
    }
}

impl FormType for Message {
    const TAG: Tag = Tag(*b"MESG");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"NNAM" => self.short_title = Some(field.translated()),
            b"DESC" => self.text = Some(field.description()),
            b"INAM" => self.icon = field.link(),
            b"QNAM" => self.quest = field.link(),
            b"SNAM" => self.film = Some(field.text()),
            b"DNAM" => field.set(&mut self.flags),
            b"TNAM" => field.set(&mut self.time),
            b"ITXT" => self.buttons.push(Button { text: field.translated(), conditions: Conditions::default() }),
            b"CTDA" | b"CIS1" | b"CIS2" => {
                // The original ignores those before the first button.
                match self.buttons.last_mut() {
                    Some(button) => button.conditions.read(field),
                    None => field.skip(),
                }
            }
            _ => {}
        }
    }

    fn link(&mut self, forms: &Forms) {
        forms.only(&mut self.quest, &[Quest::TAG]);
    }
}

/// What is shown while the game loads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoadingScreen {
    /// The text.
    pub text: Option<String>,
    /// When it can be shown.
    pub conditions: Conditions,
    /// What is shown with it.
    pub model: Option<LoadingModel>,
}

/// The object of a [`LoadingScreen`].
#[derive(Clone, Debug, PartialEq)]
pub struct LoadingModel {
    /// The object.
    pub object: Option<Link<Any>>,
    /// How far players can turn it to both sides, in degrees.
    pub rotation: [i16; 2],
    /// A model with a movement of the camera.
    pub camera_path: Option<String>,
    /// How it is shown.
    pub transform: Option<Link<Transform>>,
    /// How near and how far players can go.
    pub zoom: [f32; 2],
}

impl Default for LoadingModel {
    fn default() -> Self {
        Self { object: None, rotation: [-180, 180], camera_path: None, transform: None, zoom: [-1.0, 1.0] }
    }
}

impl FormType for LoadingScreen {
    const TAG: Tag = Tag(*b"LSCR");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"DESC" => self.text = Some(field.description()),
            b"CTDA" | b"CIS1" | b"CIS2" => self.conditions.read(field),
            b"NNAM" => self.model.get_or_insert_default().object = field.link(),
            b"ONAM" => field.set_all(&mut self.model.get_or_insert_default().rotation),
            b"TNAM" => self.model.get_or_insert_default().transform = field.link(),
            b"ZNAM" => field.set_all(&mut self.model.get_or_insert_default().zoom),
            b"MOD2" if field.left() > 0 => self.model.get_or_insert_default().camera_path = Some(field.text()),
            _ => {}
        }
    }

    fn link(&mut self, forms: &Forms) {
        if let Some(model) = &mut self.model {
            let had_object = model.object.is_some();
            forms.only(&mut model.object, &OBJECTS);
            if had_object && model.object.is_none() {
                self.model = None;
            }
        }
    }
}
