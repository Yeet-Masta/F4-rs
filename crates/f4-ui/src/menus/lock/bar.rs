//! The bar with buttons in the movie of a menu.

use f4_core::name::Name;

use crate::{
    buttons::{MenuBar, Request},
    menu::{Menu, Reach},
    movie::{Object, Value},
    objects::{
        Clip,
        color::{Colored, GameColors, Tint},
    },
};

/// What a menu with a bar needs from the game.
pub trait BarHost {
    /// The colors of the game.
    fn colors(&self) -> GameColors;

    /// Hands something on to the bar above all menus, [`ButtonBar`](crate::buttons::ButtonBar).
    fn ask_bar(&mut self, request: Request);
}

/// The bar of a menu, if its movie has one.
#[derive(Debug, Default)]
pub struct Bar(Option<MenuBar>);

impl Bar {
    /// Where the bar is in the menu.
    const NAME: &str = "ButtonHintBar_mc";

    /// Finds the bar, when the menu opens. `owner` answers what the movie calls meanwhile.
    pub fn open<E: BarHost>(menu: &str, root: &Object, owner: &mut dyn Menu<E>, reach: &mut Reach<'_, E>) -> Self {
        let colors = reach.engine.colors();
        let Some(clip) = Clip::new(reach.movie, root.clone()).part(reach.movie, Self::NAME) else {
            return Self(None);
        };
        let mut colored = Colored::new(reach.movie, clip, &colors);
        colored.paint(reach.movie, Tint::Hud, 1.0, &colors);
        let menu = Name::new(menu);
        Self(Some(reach.with_movie(owner, |movie, answers| MenuBar::new(movie, colored, menu, answers))))
    }

    /// Answers what the movie calls, if that is for the bar.
    pub fn call<E: BarHost>(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) {
        let request = self.0.as_mut().and_then(|bar| bar.call(reach.movie, function, arguments));
        request.into_iter().for_each(|request| reach.engine.ask_bar(request));
    }

    /// Says whether the buttons of this menu are shown now.
    pub fn set_on_top<E: BarHost>(&mut self, is_on_top: bool, reach: &mut Reach<'_, E>) {
        let request = self.0.as_mut().and_then(|bar| bar.set_on_top(reach.movie, is_on_top));
        request.into_iter().for_each(|request| reach.engine.ask_bar(request));
    }

    /// Tells the movie that somebody clicked a button.
    pub fn click<E: BarHost>(&self, index: u32, owner: &mut dyn Menu<E>, reach: &mut Reach<'_, E>) {
        if let Some(bar) = &self.0 {
            reach.with_movie(owner, |movie, answers| bar.click(movie, index as usize, answers));
        }
    }

    /// Gives the movie its bar back, when the menu closes.
    pub fn close<E: BarHost>(&mut self, reach: &mut Reach<'_, E>) {
        if let Some(bar) = self.0.take() {
            let request = bar.release(reach.movie);
            reach.engine.ask_bar(request);
        }
    }
}
