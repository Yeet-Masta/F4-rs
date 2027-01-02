//! The bar with buttons in the movie of a menu.

use std::mem;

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
pub struct Bar {
    bar: Option<MenuBar>,
    /// What the movie called for the bar while it was told of a click, which it has to end before.
    missed: Option<Vec<(String, Vec<Value>)>>,
}

impl Bar {
    /// Where the bar is in the menu.
    const NAME: &str = "ButtonHintBar_mc";

    /// Finds the bar, when the menu opens, and gives it the color of the HUD. `owner` answers what the movie calls
    /// meanwhile.
    pub fn open<E: BarHost>(menu: &str, root: &Object, owner: &mut dyn Menu<E>, reach: &mut Reach<'_, E>) -> Self {
        Self::open_with(Some(Tint::Hud), menu, root, owner, reach)
    }

    /// The same for a bar that has another color than the HUD.
    pub fn open_in<E: BarHost>(
        tint: Tint,
        menu: &str,
        root: &Object,
        owner: &mut dyn Menu<E>,
        reach: &mut Reach<'_, E>,
    ) -> Self {
        Self::open_with(Some(tint), menu, root, owner, reach)
    }

    /// The same for a bar in a menu that is colored as a whole.
    pub fn open_without_color<E: BarHost>(
        menu: &str,
        root: &Object,
        owner: &mut dyn Menu<E>,
        reach: &mut Reach<'_, E>,
    ) -> Self {
        Self::open_with(None, menu, root, owner, reach)
    }

    fn open_with<E: BarHost>(
        tint: Option<Tint>,
        menu: &str,
        root: &Object,
        owner: &mut dyn Menu<E>,
        reach: &mut Reach<'_, E>,
    ) -> Self {
        let colors = reach.engine.colors();
        let Some(clip) = Clip::new(reach.movie, root.clone()).part(reach.movie, Self::NAME) else {
            return Self::default();
        };
        let mut colored = Colored::new(reach.movie, clip, &colors);
        if let Some(tint) = tint {
            colored.paint(reach.movie, tint, 1.0, &colors);
        }
        let menu = Name::new(menu);
        let bar = reach.with_movie(owner, |movie, answers| MenuBar::new(movie, colored, menu, answers));
        Self { bar: Some(bar), missed: None }
    }

    /// Answers what the movie calls, if that is for the bar.
    pub fn call<E: BarHost>(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) {
        if let Some(missed) = &mut self.missed {
            missed.push((function.to_owned(), arguments.to_vec()));
            return;
        }
        let request = self.bar.as_mut().and_then(|bar| bar.call(reach.movie, function, arguments));
        request.into_iter().for_each(|request| reach.engine.ask_bar(request));
    }

    /// Says whether the buttons of this menu are shown now.
    pub fn set_on_top<E: BarHost>(&mut self, is_on_top: bool, reach: &mut Reach<'_, E>) {
        let request = self.bar.as_mut().and_then(|bar| bar.set_on_top(reach.movie, is_on_top));
        request.into_iter().for_each(|request| reach.engine.ask_bar(request));
    }

    /// Tells the movie that somebody clicked a button of `menu`, whose bar `bar_of` finds.
    pub fn click<E: BarHost, M: Menu<E>>(
        index: u32,
        menu: &mut M,
        bar_of: impl Fn(&mut M) -> &mut Self,
        reach: &mut Reach<'_, E>,
    ) {
        let waiting = Self { bar: None, missed: Some(Vec::new()) };
        let mut this = mem::replace(bar_of(menu), waiting);
        if let Some(bar) = &this.bar {
            reach.with_movie(menu, |movie, answers| bar.click(movie, index as usize, answers));
        }
        for (function, arguments) in mem::take(bar_of(menu)).missed.into_iter().flatten() {
            this.call(&function, &arguments, reach);
        }
        *bar_of(menu) = this;
    }

    /// The bar itself, for the renderer.
    pub fn colored(&self) -> Option<&Colored> {
        self.bar.as_ref().map(|bar| &bar.colored)
    }

    /// Takes over new colors of the game.
    pub fn recolor<E: BarHost>(&mut self, reach: &mut Reach<'_, E>) {
        if let Some(bar) = &mut self.bar {
            bar.colored.recolor(reach.movie, &reach.engine.colors());
        }
    }

    /// Gives the movie its bar back, when the menu closes.
    pub fn close<E: BarHost>(&mut self, reach: &mut Reach<'_, E>) {
        if let Some(bar) = self.bar.take() {
            let request = bar.release(reach.movie);
            reach.engine.ask_bar(request);
        }
    }
}
