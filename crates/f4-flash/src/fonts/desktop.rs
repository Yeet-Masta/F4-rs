//! The fonts as Ruffle asks for them.

use std::rc::Rc;

use ruffle_core::{
    backend::ui::{
        DialogResultFuture, FileFilter, FontDefinition, FullscreenError, MouseCursor, MultiDialogResultFuture,
        NullUiBackend, UiBackend,
    },
    font::FontQuery,
};
use unic_langid::LanguageIdentifier;
use url::Url;

use super::{Imports, Style, movie::Drawer};

/// Gives Ruffle the fonts that it asks for. All else that a desktop has is not there for movies.
pub struct Desktop {
    imports: Rc<Imports>,
    nothing: NullUiBackend,
}

impl Desktop {
    pub fn new(imports: Rc<Imports>) -> Self {
        Self { imports, nothing: NullUiBackend::new() }
    }
}

impl UiBackend for Desktop {
    /// The font gets the name and style that were asked for, as Ruffle finds it by them.
    fn load_device_font(&self, query: &FontQuery, register: &mut dyn FnMut(FontDefinition)) {
        let (is_bold, is_italic) = (query.is_bold, query.is_italic);
        let found = self.imports.font(&query.name, Style { is_bold, is_italic });
        if let Some(letters) = found.and_then(|(movie, font)| movie.letters(&font)) {
            let (name, font_renderer) = (query.name.clone(), Box::new(Drawer(letters)));
            register(FontDefinition::ExternalRenderer { name, is_bold, is_italic, font_renderer });
        }
    }

    fn sort_device_fonts(&self, query: &FontQuery, register: &mut dyn FnMut(FontDefinition)) -> Vec<FontQuery> {
        self.nothing.sort_device_fonts(query, register)
    }

    fn mouse_visible(&self) -> bool {
        self.nothing.mouse_visible()
    }

    fn set_mouse_visible(&mut self, is_visible: bool) {
        self.nothing.set_mouse_visible(is_visible);
    }

    fn set_mouse_cursor(&mut self, cursor: MouseCursor) {
        self.nothing.set_mouse_cursor(cursor);
    }

    fn clipboard_content(&mut self) -> String {
        self.nothing.clipboard_content()
    }

    fn set_clipboard_content(&mut self, content: String) {
        self.nothing.set_clipboard_content(content);
    }

    fn set_fullscreen(&mut self, is_full: bool) -> Result<(), FullscreenError> {
        self.nothing.set_fullscreen(is_full)
    }

    fn display_root_movie_download_failed_message(&self, is_invalid: bool, error: String) {
        self.nothing.display_root_movie_download_failed_message(is_invalid, error);
    }

    fn message(&self, message: &str) {
        self.nothing.message(message);
    }

    fn open_virtual_keyboard(&self) {
        self.nothing.open_virtual_keyboard();
    }

    fn close_virtual_keyboard(&self) {
        self.nothing.close_virtual_keyboard();
    }

    fn language(&self) -> LanguageIdentifier {
        self.nothing.language()
    }

    fn display_unsupported_video(&self, address: Url) {
        self.nothing.display_unsupported_video(address);
    }

    fn display_file_open_dialog(&mut self, filters: Vec<FileFilter>) -> Option<DialogResultFuture> {
        self.nothing.display_file_open_dialog(filters)
    }

    fn display_file_open_dialog_multiple(&mut self, filters: Vec<FileFilter>) -> Option<MultiDialogResultFuture> {
        self.nothing.display_file_open_dialog_multiple(filters)
    }

    fn display_file_save_dialog(&mut self, name: String, title: String) -> Option<DialogResultFuture> {
        self.nothing.display_file_save_dialog(name, title)
    }

    fn close_file_dialog(&mut self) {
        self.nothing.close_file_dialog();
    }
}
