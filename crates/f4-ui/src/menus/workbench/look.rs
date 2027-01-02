//! What a workbench shows in colors of the game.

use crate::{
    menu::{Display, Menu, Reach},
    menus::lock::{Bar, BarHost},
    movie::{Movie, Object},
    names::{GameMenu, Named},
    objects::{
        Clip,
        color::{Backdrop, Colored, GameColors, Tint},
    },
};

/// See the module.
#[derive(Debug, Default)]
pub(super) struct Look {
    pub(super) bar: Bar,
    /// The whole menu, with its parts.
    menu: Option<Colored>,
    colors: GameColors,
}

impl Look {
    /// Gives the menu and its bar their colors. `owner` answers what the movie calls meanwhile.
    pub(super) fn new<E: BarHost>(
        menu: GameMenu,
        root: &Object,
        owner: &mut dyn Menu<E>,
        reach: &mut Reach<'_, E>,
    ) -> Self {
        /// It shows special things in its own movie, which not all workbenches do.
        const VAULT_BOY: &str = "VaultBoySafeRectGroup_mc.FeaturedItemVaultboy_mc";

        let colors = reach.engine.colors();
        let clip = Clip::new(reach.movie, root.clone());
        let colored = with_parts(reach.movie, &clip, &colors);
        if let Some(vault_boy) = clip.part(reach.movie, VAULT_BOY) {
            reach.movie.set_member(vault_boy.object(), "visible", false.into());
        }
        let bar = Bar::open(menu.text(), root, owner, reach);
        Self { bar, menu: Some(colored), colors }
    }

    /// Takes over the colors of the game if they are new.
    pub(super) fn update<E: BarHost>(&mut self, reach: &mut Reach<'_, E>) {
        let colors = reach.engine.colors();
        if colors == self.colors {
            return;
        }
        self.colors = colors;
        if let Some(menu) = &mut self.menu {
            menu.recolor(reach.movie, &colors);
        }
        self.bar.recolor(reach);
    }

    /// Learns whether the bar of this menu is the one that is shown.
    pub(super) fn redisplay<E: BarHost>(&mut self, display: Display, reach: &mut Reach<'_, E>) {
        self.bar.set_on_top(display.is_shown && display.has_buttons, reach);
    }

    /// What the movie shows in colors, for whoever draws it.
    pub(super) fn colored(&self) -> impl Iterator<Item = &Colored> {
        self.menu.iter().chain(self.bar.colored())
    }
}

/// The menu in the color of the HUD, with something dark behind its lists and perks.
fn with_parts(movie: &mut dyn Movie, clip: &Clip, colors: &GameColors) -> Colored {
    const SHADED: [&str; 2] = ["PerkPanel0_mc", "PerkPanel1_mc"];
    const OTHERS: [&str; 7] = [
        "ItemName_tf",
        "LegendaryItemDescription_tf",
        "InventoryBracketBase_mc",
        "ModSlotBracketBase_mc",
        "ModBracketBase_mc",
        "ItemCardList_mc",
        "CurrentModsBase_mc",
    ];
    let mut part = |path: &str, is_shaded: bool| {
        let clip = clip.part(movie, path)?;
        let mut part = Colored::new(movie, clip, colors);
        if is_shaded {
            part.shade(Backdrop::Hud, 1.0, colors);
        }
        Some(part)
    };
    let mut parts = Vec::new();
    if let Some(mut list) = part("InventoryBase_mc", false) {
        list.parts.extend(part("InventoryBase_mc.Brackets_mc", true));
        parts.push(list);
    }
    parts.extend(SHADED.iter().filter_map(|path| part(path, true)));
    parts.extend(OTHERS.iter().filter_map(|path| part(path, false)));
    let mut menu = Colored::new(movie, clip.clone(), colors);
    menu.parts = parts;
    menu.paint(movie, Tint::Hud, 1.0, colors);
    menu
}
