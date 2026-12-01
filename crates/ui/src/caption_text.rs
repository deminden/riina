use crate::CaptionText;
use i_slint_core::textlayout::sharedparley;
use slint::private_unstable_api::re_exports::{
    ItemRc, LogicalLength, SimpleText, TextWrap, WindowInner,
};
use slint::{ComponentHandle, Global, SharedString};
use std::pin::pin;
use unicode_segmentation::UnicodeSegmentation;

const ELLIPSIS: &str = "…";

/// Fit media captions using the owning window's font and scale.
pub fn bind_caption_text<T: ComponentHandle + 'static>(component: &T)
where
    for<'a> CaptionText<'a>: Global<'a, T>,
{
    let weak = component.as_weak();
    component
        .global::<CaptionText>()
        .on_fit(move |caption, width, font_size, font_weight| {
            let Some(component) = weak.upgrade() else {
                return caption;
            };
            if caption.is_empty() || width <= 0. {
                return SharedString::default();
            }
            let window = WindowInner::from_pub(component.window());
            let Some(component) = window.try_component() else {
                return caption;
            };
            let window_item = ItemRc::new_root(component);
            let adapter = window.window_adapter();
            let text = pin!(SimpleText::default());
            text.font_size.set(LogicalLength::new(font_size));
            text.font_weight.set(font_weight);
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
