//! A marker of the compass in the movie.

use super::{Settings, markers::Marker};
use crate::{
    hud::markers::Icon,
    movie::{Calls, Movie},
    objects::{Clip, Line},
};

/// Something in the movie that shows a marker, and another one later.
///
/// It remembers what it told the movie last, also while it shows nothing.
#[derive(Debug)]
pub(super) struct Pointer {
    clip: Clip,
    /// Its number among the colored parts of the compass.
    part: usize,
    marker: Option<Marker>,
    frame: &'static str,
    detail: &'static str,
    symbol: &'static str,
    distance_squared: f32,
    warns: bool,
    /// Whether the color for that is not there yet.
    has_new_color: bool,
    /// The picture of a place, of somebody, or of power armor, which was made for this.
    picture: Option<Clip>,
    /// The part of the marker of a quest that gets smaller with the distance.
    shape: Option<Clip>,
}

impl Pointer {
    pub(super) fn new(clip: Clip, part: usize) -> Self {
        Self {
            clip,
            part,
            marker: None,
            frame: "",
            detail: "",
            symbol: "",
            distance_squared: 0.0,
            warns: false,
            has_new_color: false,
            picture: None,
            shape: None,
        }
    }

    pub(super) fn clip(&self) -> &Clip {
        &self.clip
    }

    pub(super) fn part(&self) -> usize {
        self.part
    }

    pub(super) fn marker(&self) -> Option<&Marker> {
        self.marker.as_ref()
    }

    /// Whether it shows this marker already, as it was in the last frame.
    pub(super) fn shows(&self, marker: &Marker) -> bool {
        self.marker.as_ref().is_some_and(|mine| mine.is_like(marker))
    }

    /// Shows nothing until the next marker comes.
    pub(super) fn clear(&mut self) {
        self.marker = None;
    }

    /// Whether it is for an enemy, if that is news.
    pub(super) fn take_warning(&mut self) -> Option<bool> {
        std::mem::take(&mut self.has_new_color).then_some(self.warns)
    }

    pub(super) fn show(
        &mut self,
        marker: &Marker,
        settings: &Settings,
        shows_cockpit: bool,
        movie: &mut dyn Movie,
        game: &mut dyn Calls,
    ) {
        self.marker = Some(*marker);
        let has_new_frame = change(&mut self.frame, marker.frame());
        let has_moved = change(&mut self.distance_squared, marker.distance_squared) || has_new_frame;
        self.has_new_color |= change(&mut self.warns, marker.is_hostile);
        let has_new_symbol = change(&mut self.symbol, marker.symbol());
        let has_new_detail = change(&mut self.detail, marker.detail(shows_cockpit)) || has_new_frame || has_new_symbol;

        if has_new_frame {
            self.clip.stop_at(movie, self.frame, game);
        }
        if has_new_symbol {
            let old = self.picture.take();
            if !self.symbol.is_empty() {
                self.picture = self.clip.attach(movie, self.symbol, "", game);
            }
            if let Some(old) = old {
                self.clip.detach(movie, &old, game);
            }
        }
        let Some(icon) = self.picture.clone().or_else(|| self.clip.part(movie, "MarkerIcon_mc")) else { return };
        let has_distance = matches!(marker.icon, Icon::Quest | Icon::QuestDoor | Icon::PlayerSet);
        if has_new_frame {
            self.shape = if has_distance { icon.part(movie, "MarkerShape_mc") } else { None };
        }
        if has_new_detail && !self.detail.is_empty() {
            icon.stop_at(movie, self.detail, game);
        }
        if let Some(picture) = self.picture.as_ref().filter(|_| has_new_symbol || has_moved) {
            let scale = picture.scale_for_height(marker.place_size(&settings.markers));
            picture.place(movie, |placement| {
                placement.scale = [scale; 2];
                placement.set_alpha(marker.place_alpha(&settings.markers));
            });
            picture.align(movie, Line::Bottom, settings.strip.picture_bottom);
        }
        if has_moved && has_distance {
            self.show_distance(marker, &icon, settings, shows_cockpit, movie);
        }
    }

    /// Writes how far it is to what a quest wants, if it is not too far, and makes the marker smaller from afar.
    fn show_distance(
        &self,
        marker: &Marker,
        icon: &Clip,
        settings: &Settings,
        shows_cockpit: bool,
        movie: &mut dyn Movie,
    ) {
        /// There is only room for two digits.
        const MOST: i64 = 99;

        if let Some(field) = icon.part(movie, "Distance_tf") {
            let distance = marker.distance as i64;
            let text = if distance <= MOST && !shows_cockpit { format!("{distance:02}") } else { String::new() };
            movie.set_member(field.object(), "autoSize", "center".into());
            field.show_text(movie, &text);
        }
        if let Some(shape) = &self.shape {
            let size = marker.quest_size(&settings.markers);
            shape.place(movie, |placement| placement.scale = [size; 2]);
        }
    }
}

/// Takes over a value, and says whether it is another one.
fn change<T: PartialEq>(mine: &mut T, new: T) -> bool {
    let is_new = *mine != new;
    *mine = new;
    is_new
}
