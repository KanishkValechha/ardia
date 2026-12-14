use std::sync::Arc;

use ardia_state::TabId;
use ardia_state::tabs::Tab;
use ardia_theme::tokens::radius;
use gpui::{
    AnyElement, App, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, prelude::*,
};

use crate::HostCommand;
use crate::host::UiHost;
use crate::host_data::MediaCapture;
use crate::icon_picker::symbols::{SymbolWeight, symbol};
use crate::media::call::{CallControl, CallMute};
use crate::media::compact::{Hold, focusable};
use crate::media::mini_player::{mute_title, muted, toggle_mute};
use crate::media::session::NowPlaying;
use crate::primitives::a11y::Accessible;
use crate::primitives::controls::tooltip;
use crate::primitives::{hover_fill::pressed_scale, tokens::press_scale};
use crate::scale::px;
use crate::window::chrome::Chrome;

const GLYPH: f32 = 11.0;
const CAPTURE_DOT: f32 = 7.0;
const RING: f32 = 1.5;
const LEGIBLE_RED_ON_DARK: f32 = 0.7;
const LEGIBLE_RED_ON_LIGHT: f32 = 0.42;
const LIVE_WASH: f32 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallButton {
    pub control: CallControl,
    pub slot: &'static str,
    pub icon: &'static str,
    pub tip: &'static str,
    pub off: bool,
}

pub fn device_buttons(capture: MediaCapture, mute: CallMute) -> Vec<CallButton> {
    let camera = (capture.camera || mute.camera).then_some(CallButton {
        control: CallControl::Camera,
        slot: "call-camera",
        icon: if mute.camera {
            "video.slash.fill"
        } else {
            "video.fill"
        },
        tip: if mute.camera {
            "Turn On Camera"
        } else {
            "Turn Off Camera"
        },
        off: mute.camera,
    });
    let microphone = (capture.microphone || mute.microphone).then_some(CallButton {
        control: CallControl::Microphone,
        slot: "call-microphone",
        icon: if mute.microphone {
            "mic.slash.fill"
        } else {
            "mic.fill"
        },
        tip: if mute.microphone {
            "Unmute Microphone"
        } else {
            "Mute Microphone"
        },
        off: mute.microphone,
    });
    [camera, microphone].into_iter().flatten().collect()
}

pub fn leave_button(now: &NowPlaying) -> Option<CallButton> {
    now.can_hang_up().then_some(CallButton {
        control: CallControl::HangUp,
        slot: "call-hang-up",
        icon: "phone.down.fill",
        tip: "Leave Call",
        off: false,
    })
}

pub fn call_buttons(capture: MediaCapture, mute: CallMute, now: &NowPlaying) -> Vec<CallButton> {
    leave_button(now)
        .into_iter()
        .chain(device_buttons(capture, mute))
        .collect()
}

pub fn press_count(control: CallControl) -> &'static str {
    match control {
        CallControl::Microphone => "media_card_call_microphone_mutes",
        CallControl::Camera => "media_card_call_camera_mutes",
        CallControl::HangUp => "media_card_call_hang_ups",
    }
}

fn off_note(control: CallControl) -> Option<&'static str> {
    match control {
        CallControl::Microphone => Some("Muted by Ardia. The site still sees the microphone on."),
        CallControl::Camera => Some("Turned off by Ardia. The site still sees the camera on."),
        CallControl::HangUp => None,
    }
}

pub fn capturing(capture: MediaCapture, mute: CallMute) -> bool {
    (capture.microphone && !mute.microphone) || (capture.camera && !mute.camera)
}

pub fn capture_label(capture: MediaCapture, mute: CallMute) -> &'static str {
    let microphone = capture.microphone && !mute.microphone;
    let camera = capture.camera && !mute.camera;
    match (microphone, camera, capture.microphone, capture.camera) {
        (true, true, _, _) => "Using Your Microphone and Camera",
        (true, false, _, _) => "Using Your Microphone",
        (false, true, _, _) => "Using Your Camera",
        (false, false, true, true) => "Microphone and Camera Muted by Ardia",
        (false, false, true, false) => "Microphone Muted by Ardia",
        (false, false, false, true) => "Camera Turned Off by Ardia",
        (false, false, false, false) => "On a Call",
    }
}

pub fn call_status(mute: CallMute, sound_off: bool) -> Option<&'static str> {
    match (mute.microphone, mute.camera, sound_off) {
        (false, false, false) => None,
        (true, false, false) => Some("Mic off"),
        (false, true, false) => Some("Cam off"),
        (false, false, true) => Some("Sound off"),
        (true, true, false) => Some("Mic & cam off"),
        (true, false, true) => Some("Mic & sound off"),
        (false, true, true) => Some("Cam & sound off"),
        (true, true, true) => Some("All muted"),
    }
}

fn press(
    host: &Arc<dyn UiHost>,
    tab: &TabId,
    control: CallControl,
) -> impl Fn(&mut Window, &mut App) + 'static {
    let host = Arc::clone(host);
    let tab = tab.clone();
    move |_, _| {
        ardia_telemetry::counts::count(press_count(control));
        host.send(HostCommand::Call(tab.clone(), control));
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Ink {
    Live,
    Off,
    Alert,
}

struct Fills {
    rest: Hsla,
    hover: Hsla,
    pressed: Hsla,
}

fn grey(lightness: f32) -> Hsla {
    gpui::hsla(0.0, 0.0, lightness, 1.0)
}

fn shade(color: Hsla, by: f32) -> Hsla {
    Hsla {
        l: color.l * by,
        ..color
    }
}

fn legible_red(c: &Chrome) -> Hsla {
    let red = c.p.destructive;
    Hsla {
        l: if c.p.dark {
            red.l.max(LEGIBLE_RED_ON_DARK)
        } else {
            red.l.min(LEGIBLE_RED_ON_LIGHT)
        },
        a: 1.0,
        ..red
    }
}

impl Ink {
    fn of(button: CallButton) -> Ink {
        match (button.control, button.off) {
            (CallControl::HangUp, _) => Ink::Alert,
            (_, true) => Ink::Off,
            (_, false) => Ink::Live,
        }
    }

    fn glyph(self, c: &Chrome) -> Hsla {
        match self {
            Ink::Live => c.p.icon,
            Ink::Off if c.p.dark => grey(0.16),
            Ink::Off => grey(0.98),
            Ink::Alert => gpui::white(),
        }
    }

    fn fills(self, c: &Chrome) -> Fills {
        match self {
            Ink::Live => Fills {
                rest: c.p.toolbar_hover.opacity(LIVE_WASH),
                hover: c.p.toolbar_hover,
                pressed: c.p.toolbar_pressed,
            },
            Ink::Off if c.p.dark => Fills {
                rest: grey(0.82),
                hover: grey(0.88),
                pressed: grey(0.74),
            },
            Ink::Off => Fills {
                rest: grey(0.42),
                hover: grey(0.48),
                pressed: grey(0.34),
            },
            Ink::Alert => {
                let red = Hsla {
                    a: 1.0,
                    ..c.p.destructive
                };
                Fills {
                    rest: red,
                    hover: shade(red, 0.92),
                    pressed: shade(red, 0.84),
                }
            }
        }
    }
}

struct Face {
    pub icon: &'static str,
    pub tip: &'static str,
    pub note: Option<&'static str>,
    pub side: f32,
    pub ink: Ink,
}

fn card_button(
    c: &Chrome,
    id: String,
    face: Face,
    enabled: bool,
    hold: Option<Hold>,
    run: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let Fills {
        rest,
        hover,
        pressed,
    } = face.ink.fills(c);
    let selector = id.clone();
    let tip = face.tip;
    let id = gpui::ElementId::from(gpui::SharedString::from(id));
    let element = div()
        .id(id.clone())
        .a11y_button(tip)
        .aria_disabled(!enabled)
        .when_some(face.note, |this, note| {
            this.aria_description(crate::i18n::shared(note.into()))
        })
        .debug_selector(move || selector)
        .relative()
        .flex_none()
        .size(px(face.side))
        .rounded(px(radius::control()))
        .bg(rest)
        .flex()
        .items_center()
        .justify_center()
        .when(enabled, |this| {
            this.hover(move |s| s.bg(hover))
                .active(move |s| pressed_scale(s.bg(pressed), press_scale::ICON))
                .tooltip(tooltip(tip.into(), c.p))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    run(window, cx);
                    window.refresh();
                })
        })
        .child(symbol(
            c.host.as_ref(),
            face.icon,
            GLYPH,
            face.side,
            SymbolWeight::Regular,
            face.ink.glyph(c),
        ));
    focusable(c, id, element, enabled, radius::control(), hold)
}

pub struct Press<'a> {
    pub key: &'a str,
    pub tab: &'a Tab,
    pub side: f32,
    pub enabled: bool,
    pub hold: Option<Hold>,
}

pub fn call_button(c: &Chrome, button: CallButton, press_on: Press) -> AnyElement {
    let Press {
        key,
        tab,
        side,
        enabled,
        hold,
    } = press_on;
    card_button(
        c,
        format!("{key}:{}", button.slot),
        Face {
            icon: button.icon,
            tip: button.tip,
            note: if button.off {
                off_note(button.control)
            } else {
                None
            },
            side,
            ink: Ink::of(button),
        },
        enabled,
        hold,
        press(c.host, &tab.id, button.control),
    )
}

pub fn call_mute_button(c: &Chrome, press_on: Press) -> AnyElement {
    let Press {
        key,
        tab,
        side,
        enabled,
        hold,
    } = press_on;
    let host = Arc::clone(c.host);
    let toggled = tab.clone();
    let off = muted(c, tab);
    card_button(
        c,
        format!("{key}:call-mute"),
        Face {
            icon: if off {
                "speaker.slash.fill"
            } else {
                "speaker.wave.2.fill"
            },
            tip: mute_title(c, tab),
            note: None,
            side,
            ink: if off { Ink::Off } else { Ink::Live },
        },
        enabled,
        hold,
        move |_, _| {
            ardia_telemetry::counts::count("media_card_call_mutes");
            toggle_mute(&host, &toggled)
        },
    )
}

pub fn capture_dot(c: &Chrome, tab: &Tab) -> AnyElement {
    let capture = c.host.media_access(&tab.id);
    let mute = c.host.call_mute(&tab.id);
    let red = legible_red(c);
    let label = capture_label(capture, mute);
    div()
        .id("capture")
        .a11y(crate::primitives::a11y::Role::Group, label)
        .flex_none()
        .size(px(CAPTURE_DOT))
        .rounded_full()
        .map(|this| {
            if capturing(capture, mute) {
                this.bg(red)
            } else {
                this.border(px(RING)).border_color(red)
            }
        })
        .tooltip(tooltip(label.into(), c.p))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn live(actions: &[&str]) -> NowPlaying {
        NowPlaying::sanitized(&json!({
            "playbackState": "playing",
            "actions": actions,
            "controllable": true,
        }))
        .unwrap()
    }

    fn both() -> MediaCapture {
        MediaCapture {
            camera: true,
            microphone: true,
            screen: false,
        }
    }

    fn mic_only() -> MediaCapture {
        MediaCapture {
            microphone: true,
            ..MediaCapture::default()
        }
    }

    fn controls(buttons: &[CallButton]) -> Vec<CallControl> {
        buttons.iter().map(|button| button.control).collect()
    }

    #[test]
    fn the_camera_sits_left_of_the_mic_and_leave_call_comes_first() {
        let none = CallMute::default();
        assert_eq!(
            controls(&device_buttons(both(), none)),
            [CallControl::Camera, CallControl::Microphone]
        );
        assert_eq!(
            controls(&device_buttons(mic_only(), none)),
            [CallControl::Microphone]
        );
        assert_eq!(
            controls(&call_buttons(both(), none, &live(&["hangup"]))),
            [
                CallControl::HangUp,
                CallControl::Camera,
                CallControl::Microphone
            ],
            "Leave Call sits after the speaker and before the devices"
        );
        assert_eq!(
            controls(&call_buttons(MediaCapture::default(), none, &live(&[]))),
            []
        );
    }

    #[test]
    fn leave_call_needs_the_pages_hang_up_action() {
        assert_eq!(leave_button(&live(&[])), None);
        assert_eq!(
            leave_button(&live(&["hangup"])).map(|button| button.tip),
            Some("Leave Call")
        );
    }

    #[test]
    fn a_muted_device_shows_off_and_stays_while_the_page_reopens_it() {
        let mute = CallMute {
            microphone: true,
            camera: true,
        };
        let buttons = device_buttons(MediaCapture::default(), mute);
        assert_eq!(
            controls(&buttons),
            [CallControl::Camera, CallControl::Microphone]
        );
        assert!(buttons.iter().all(|button| button.off));
        assert_eq!(buttons[1].icon, "mic.slash.fill");
        assert_eq!(buttons[1].tip, "Unmute Microphone");
        assert_eq!(buttons[0].icon, "video.slash.fill");
        assert_eq!(buttons[0].tip, "Turn On Camera");
    }

    #[test]
    fn only_leave_call_is_red_a_muted_device_is_solid_neutral_and_a_live_one_washed() {
        let mute = CallMute {
            microphone: true,
            camera: false,
        };
        let mut buttons = device_buttons(both(), mute);
        buttons.extend(leave_button(&live(&["hangup"])));
        let inks: Vec<Ink> = buttons.iter().map(|b| Ink::of(*b)).collect();
        assert_eq!(inks, vec![Ink::Live, Ink::Off, Ink::Alert]);
    }

    #[test]
    fn the_dot_rings_only_once_everything_the_tab_captures_is_muted() {
        let mic_muted = CallMute {
            microphone: true,
            camera: false,
        };
        assert!(capturing(both(), mic_muted), "the camera still sends");
        assert!(!capturing(mic_only(), mic_muted));
        assert_eq!(
            capture_label(both(), CallMute::default()),
            "Using Your Microphone and Camera"
        );
        assert_eq!(
            capture_label(mic_only(), mic_muted),
            "Microphone Muted by Ardia"
        );
        assert_eq!(
            capture_label(both(), mic_muted),
            "Using Your Camera",
            "with the mic muted, only the camera is named as live"
        );
    }

    #[test]
    fn the_status_names_what_is_off_in_one_vocabulary() {
        assert_eq!(call_status(CallMute::default(), false), None);
        assert_eq!(call_status(CallMute::default(), true), Some("Sound off"));
        let camera = CallMute {
            microphone: false,
            camera: true,
        };
        assert_eq!(call_status(camera, true), Some("Cam & sound off"));
        let both = CallMute {
            microphone: true,
            camera: true,
        };
        assert_eq!(call_status(both, false), Some("Mic & cam off"));
        assert_eq!(call_status(both, true), Some("All muted"));
    }
}
