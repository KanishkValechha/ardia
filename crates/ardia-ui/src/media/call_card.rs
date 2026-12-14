use ardia_state::tabs::Tab;
use gpui::{AnyElement, Hsla, IntoElement, ParentElement, Styled, div, prelude::*};

use crate::media::call_controls::call_status;
use crate::media::mini_player::{media_tokens, muted, next_elapsed_tick_ms, now_ms};
use crate::media::rail::tabular_label;
use crate::media::session::{NowPlaying, Session, format_time};
use crate::primitives::tokens::{line_height, type_size};
use crate::scale::px;
use crate::window::chrome::Chrome;

pub fn call_subtitle(tab: &Tab, session: &Session, color: Hsla) -> AnyElement {
    let host = ardia_state::omnibox::url::host_of(&tab.url);
    let elapsed = format_time(session.now.position_at(now_ms()));
    div()
        .min_w_0()
        .flex()
        .flex_row()
        .items_center()
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(type_size::caption()))
                .line_height(px(line_height::caption()))
                .text_color(color)
                .child(host),
        )
        .child(div().flex_none().pl(px(3.0)).child(tabular_label(
            format!("\u{b7}\u{2009}{elapsed}"),
            type_size::caption(),
            line_height::caption(),
            color,
        )))
        .into_any_element()
}

pub fn call_tick_ms(ticking: bool, now: &NowPlaying) -> Option<u64> {
    ticking
        .then(|| next_elapsed_tick_ms(now.position_at(now_ms()), None, now.rate, false))
        .flatten()
}

pub fn call_lower(c: &Chrome, tab: &Tab, session: &Session, reveal: f32) -> AnyElement {
    let color = media_tokens(c).secondary;
    let status = call_status(c.host.call_mute(&tab.id), muted(c, tab));
    let shown = if status.is_some() { reveal } else { 0.0 };
    let line = || div().absolute().inset_0().flex().items_center();
    div()
        .debug_selector(|| "media-call-subtitle".into())
        .relative()
        .size_full()
        .child(
            line()
                .opacity(1.0 - shown)
                .child(call_subtitle(tab, session, color)),
        )
        .children(status.map(|status| {
            line().opacity(shown).child(
                div()
                    .debug_selector(|| "media-call-status".into())
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(type_size::caption()))
                    .line_height(px(line_height::caption()))
                    .text_color(color)
                    .child(crate::i18n::t(status)),
            )
        }))
        .into_any_element()
}

pub fn call_marks(c: &Chrome, tab: &Tab) -> Vec<&'static str> {
    let capture = c.host.media_access(&tab.id);
    let mute = c.host.call_mute(&tab.id);
    let mut marks = Vec::new();
    if capture.microphone && capture.camera && mute.camera && !mute.microphone {
        marks.push("video.slash.fill");
    }
    if muted(c, tab) {
        marks.push("speaker.slash.fill");
    }
    marks
}
