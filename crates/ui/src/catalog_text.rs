use crate::{PlayerSidebarActions, PlayerWindow};
use i_slint_core::textlayout::sharedparley;
use slint::private_unstable_api::re_exports::{
    ItemRc, LogicalLength, SimpleText, TextWrap, WindowInner,
};
use slint::{ComponentHandle, SharedString};
use std::pin::pin;
use unicode_segmentation::UnicodeSegmentation;

const ELLIPSIS: &str = "…";

/// Fit catalog captions to the width left by the row's other controls.
pub fn bind_catalog_text(player: &PlayerWindow) {
    let player_ref = player.as_weak();
    player
        .global::<PlayerSidebarActions>()
        .on_fit_catalog_caption(move |caption, width, font_size| {
            let Some(player) = player_ref.upgrade() else {
                return caption;
            };
            if caption.is_empty() || width <= 0. {
                return SharedString::default();
            }
            let window = WindowInner::from_pub(player.window());
            let Some(component) = window.try_component() else {
                return caption;
            };
            let window_item = ItemRc::new_root(component);
            let adapter = window.window_adapter();
            let text = pin!(SimpleText::default());
            text.font_size.set(LogicalLength::new(font_size));
            let measure = |value: &str| {
                text.text.set(value.into());
                // The measurement uses the window's font and scale. The scratch
                // text must not occupy the renderer cache slot of the window item.
                sharedparley::text_size(
                    adapter.renderer(),
                    text.as_ref(),
                    &window_item,
                    None,
                    TextWrap::NoWrap,
                    None,
                )
                .map_or(0., |size| size.width)
            };
            if measure(&caption) <= width {
                return caption;
            }
            middle_elide(&caption, width, measure).into()
        });
}

fn middle_elide(caption: &str, width: f32, measure: impl Fn(&str) -> f32) -> String {
    if measure(ELLIPSIS) > width {
        return String::new();
    }

    let boundaries: Vec<_> = caption
        .grapheme_indices(true)
        .map(|(index, _)| index)
        .chain(std::iter::once(caption.len()))
        .collect();
    let graphemes = boundaries.len() - 1;
    let mut fitted = ELLIPSIS.to_owned();
    let mut low = 1;
    let mut high = graphemes;
    while low < high {
        let kept = usize::midpoint(low, high);
        let prefix_end = boundaries[kept.div_ceil(2)];
        let suffix_start = boundaries[graphemes - kept / 2];
        let candidate = format!(
            "{}{ELLIPSIS}{}",
            &caption[..prefix_end],
            &caption[suffix_start..]
        );
        if measure(&candidate) <= width {
            fitted = candidate;
            low = kept + 1;
        } else {
            high = kept;
        }
    }
    fitted
}
