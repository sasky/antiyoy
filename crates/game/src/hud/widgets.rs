//! Shared HUD builders: the theme context, text and icon nodes, glass surfaces and
//! the headless button base with its hover / pressed / disabled look.

use bevy::picking::Pickable;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::{LetterSpacing, LineHeight};
use bevy::ui::{InteractionDisabled, Pressed};
use bevy::ui_widgets::{Activate, Button, observe};

use super::Layout;
use super::theme::{self, Fonts};
use crate::board::UiCommand;

/// What every builder needs: the layout it builds for, the fonts, the asset server
/// (icons) and the pixel ratio (icon density).
pub struct Ctx<'a> {
    pub layout: Layout,
    pub fonts: &'a Fonts,
    pub assets: &'a AssetServer,
    pub dpr: f32,
}

/// The three faces the HUD uses (asset-spec §HUD "Type").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    /// Numbers, titles, button labels.
    Michroma,
    /// Saira 600: caps labels.
    SairaSemibold,
    /// Saira 400: body.
    Saira,
}

/// A single-line text node. `track_em` is the letter spacing in em (CSS
/// `letter-spacing`), applied as `LetterSpacing::Px(track_em × size)`.
pub fn label(
    ctx: &Ctx,
    face: Face,
    size: f32,
    track_em: f32,
    color: Color,
    text: impl Into<String>,
) -> impl Bundle {
    let (font, weight) = match face {
        Face::Michroma => (ctx.fonts.michroma.clone(), FontWeight::NORMAL),
        Face::SairaSemibold => (ctx.fonts.saira.clone(), FontWeight::SEMIBOLD),
        Face::Saira => (ctx.fonts.saira.clone(), FontWeight::NORMAL),
    };
    (
        Text::new(text),
        TextFont {
            font: font.into(),
            font_size: FontSize::Px(size),
            weight,
            ..default()
        },
        TextColor(color),
        LetterSpacing::Px(track_em * size),
        // CSS `line-height: 1` in the sheets.
        LineHeight::RelativeToFont(1.0),
        TextLayout::no_wrap(),
        // Hits land on the widget, not on its text.
        Pickable::IGNORE,
    )
}

/// A square icon (white PNG, tinted by `color`).
pub fn icon(ctx: &Ctx, name: &str, size: f32, color: Color) -> impl Bundle {
    (
        ImageNode {
            image: ctx.assets.load(theme::icon(name, ctx.dpr)),
            color,
            ..default()
        },
        Node {
            width: px(size),
            height: px(size),
            flex_shrink: 0.0,
            ..default()
        },
        Pickable::IGNORE,
    )
}

/// A layout-only container (rows, corners): it never takes a hit itself, so the
/// board still gets taps in its gaps.
pub fn container(node: Node) -> impl Bundle {
    (node, Pickable::IGNORE)
}

/// Background colours of a button by state; `style_buttons` applies them.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct ButtonLook {
    pub normal: Color,
    pub hover: Color,
    pub pressed: Color,
    pub disabled: Color,
}

impl ButtonLook {
    /// The glass button of a layout: brighter while hovered (desktop) and pressed.
    pub fn glass(layout: Layout) -> Self {
        let normal = theme::glass(layout).0.0;
        Self {
            normal,
            hover: theme::css_white(0.08),
            pressed: theme::css_white(0.14),
            disabled: normal,
        }
    }

    /// The colour for a state; disabled wins, then pressed, then hovered.
    pub fn pick(&self, disabled: bool, pressed: bool, hovered: bool) -> Color {
        if disabled {
            self.disabled
        } else if pressed {
            self.pressed
        } else if hovered {
            self.hover
        } else {
            self.normal
        }
    }
}

/// The headless button base: `Button`, `Hovered` (also read by the board's
/// `PointerOverUi` gate) and the look. `node` carries size, padding and radius.
pub fn button_base(node: Node, look: ButtonLook) -> impl Bundle {
    (
        Button,
        Hovered::default(),
        node,
        BackgroundColor(look.normal),
        look,
    )
}

/// An observer that sends `cmd` when the button activates and logs `ui: button {name}`
/// (`apply_ui_commands` then logs the command itself).
pub fn sends(name: &'static str, cmd: UiCommand) -> impl Bundle {
    observe(move |_: On<Activate>, mut out: MessageWriter<UiCommand>| {
        info!("ui: button {name}");
        out.write(cmd);
    })
}

/// Applies `ButtonLook` from the `Pressed` / `Hovered` / `InteractionDisabled` state.
#[allow(clippy::type_complexity)]
pub fn style_buttons(
    mut buttons: Query<(
        &ButtonLook,
        &Hovered,
        Has<Pressed>,
        Has<InteractionDisabled>,
        &mut BackgroundColor,
    )>,
) {
    for (look, hovered, pressed, disabled, mut bg) in &mut buttons {
        let c = look.pick(disabled, pressed, hovered.get());
        if bg.0 != c {
            bg.0 = c;
        }
    }
}

/// Inserts or removes `InteractionDisabled` so it matches `disabled`.
pub fn set_disabled(commands: &mut Commands, entity: Entity, has: bool, disabled: bool) {
    match (has, disabled) {
        (false, true) => {
            commands.entity(entity).insert(InteractionDisabled);
        }
        (true, false) => {
            commands.entity(entity).remove::<InteractionDisabled>();
        }
        _ => {}
    }
}

/// A text or icon inside a button that fades with it: `base` is its full colour, and
/// [`fade_children`] sets `base` at a multiple of its alpha (CSS `opacity` on the
/// button, which Bevy UI does not have).
#[derive(Component, Clone, Copy, Debug)]
pub struct Tint(pub Color);

/// Sets every [`Tint`]ed text or icon under `root` to its base colour × `alpha`.
pub fn fade_children(
    root: Entity,
    alpha: f32,
    children: &Query<&Children>,
    tinted: &mut Query<(&Tint, Option<&mut TextColor>, Option<&mut ImageNode>)>,
) {
    for e in children.iter_descendants(root) {
        let Ok((tint, text, image)) = tinted.get_mut(e) else {
            continue;
        };
        let c = tint.0.with_alpha(tint.0.alpha() * alpha);
        if let Some(mut t) = text
            && t.0 != c
        {
            t.0 = c;
        }
        if let Some(mut i) = image
            && i.color != c
        {
            i.color = c;
        }
    }
}

/// Replaces a button's look and border when they differ (state changes). Takes the
/// `Mut`s themselves: a `&mut T` taken from a `Mut<T>` would mark it changed before the
/// comparison, re-running UI layout every frame.
pub fn set_look(
    look: &mut Mut<ButtonLook>,
    border: &mut Mut<BorderColor>,
    want: ButtonLook,
    edge: Color,
) {
    look.set_if_neq(want);
    border.set_if_neq(BorderColor::all(edge));
}

/// Shows or hides a node (`Display::None` also removes it from picking). Reads through
/// `Deref` and writes only on a change, so an unchanged node is not marked changed.
pub fn set_shown(node: &mut Mut<Node>, shown: bool) {
    let display = if shown { Display::Flex } else { Display::None };
    if node.display != display {
        node.display = display;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_look_precedence() {
        let look = ButtonLook {
            normal: Color::BLACK,
            hover: Color::WHITE,
            pressed: Color::srgb(1.0, 0.0, 0.0),
            disabled: Color::srgb(0.0, 0.0, 1.0),
        };
        assert_eq!(look.pick(false, false, false), look.normal);
        assert_eq!(look.pick(false, false, true), look.hover);
        assert_eq!(look.pick(false, true, true), look.pressed);
        assert_eq!(look.pick(true, true, true), look.disabled);
    }
}
