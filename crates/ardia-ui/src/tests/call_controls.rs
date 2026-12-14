use std::time::Duration;

use ardia_state::model::TabPin;
use ardia_state::{Action, TabId};
use gpui::TestAppContext;

use super::a11y_labels::spoken;
use super::media_sessions::set_sidebar_width;
use super::support::{Browser, SteppedClock, leaked};
use crate::UiHost;
use crate::host_data::MediaCapture;
use crate::media::call::{CallControl, CallMute};
use crate::media::mini_player::now_ms;
use crate::media::session::NowPlaying;
use crate::mock::HostCall;

fn capture(camera: bool, microphone: bool) -> MediaCapture {
    MediaCapture {
        camera,
        microphone,
        screen: false,
    }
}

fn report(json: serde_json::Value) -> Option<NowPlaying> {
    Some(NowPlaying::sanitized(&json).expect("a report"))
}

fn song() -> Option<NowPlaying> {
    report(serde_json::json!({
        "title": "A Song",
        "playbackState": "playing",
        "position": 30.0,
        "duration": 240.0,
        "playbackRate": 1.0,
        "timestamp": now_ms(),
        "actions": ["play", "pause"],
        "controllable": true,
    }))
}

fn card_key(browser: &Browser) -> String {
    let profile = browser
        .state()
        .window(browser.window.as_str())
        .expect("window")
        .profile_id
        .clone();
    format!("sidebar-player:{}:{}", browser.window, profile)
}

fn call_in_background(
    cx: &mut TestAppContext,
    browser: &Browser,
    access: MediaCapture,
    page: Option<NowPlaying>,
) -> TabId {
    let first = browser.active();
    let tab = browser.new_tab(cx, "https://chat.example.com/voice");
    browser.act(cx, Action::ActivateTab { tab: tab.clone() });
    browser.host.set_media_access(&tab, access);
    browser.host.set_now_playing(&tab, page, now_ms());
    browser.act(cx, Action::ActivateTab { tab: first });
    browser.redraw(cx);
    tab
}

fn open_card(browser: &Browser, cx: &mut TestAppContext) {
    let card = browser.bounds(cx, "sidebar-player").expect("the card");
    let mut visual = gpui::VisualTestContext::from_window(browser.handle.into(), cx);
    visual.simulate_mouse_move(card.center(), None, gpui::Modifiers::none());
    visual.run_until_parked();
    for _ in 0..4 {
        crate::sidebar::motion_clock::advance(Duration::from_millis(200));
        browser.redraw(cx);
    }
}

fn shown(browser: &Browser, cx: &mut TestAppContext, key: &str, slot: &str) -> bool {
    browser
        .bounds(cx, leaked(format!("{key}:{slot}")))
        .is_some()
}

fn says(browser: &Browser, cx: &mut TestAppContext, label: &str) -> bool {
    spoken(cx, browser.handle.into())
        .iter()
        .any(|node| node.label == label)
}

fn call_presses(browser: &Browser) -> Vec<(TabId, CallControl)> {
    browser
        .host
        .calls()
        .into_iter()
        .filter_map(|call| match call {
            HostCall::Call(tab, control) => Some((tab, control)),
            _ => None,
        })
        .collect()
}

#[gpui::test]
fn a_tab_using_the_mic_with_nothing_playing_gets_a_call_card(cx: &mut TestAppContext) {
    let browser = Browser::open(cx);
    call_in_background(cx, &browser, capture(false, true), None);
    assert!(
        browser.bounds(cx, "sidebar-player").is_some(),
        "a voice channel with nothing playing still gets a card"
    );
    let key = card_key(&browser);
    assert!(shown(&browser, cx, &key, "call-microphone"));
    assert!(shown(&browser, cx, &key, "call-mute"));
    for gone in ["call-camera", "call-hang-up", "back", "ahead", "play"] {
        assert!(!shown(&browser, cx, &key, gone), "no {gone} button");
    }
}

#[gpui::test]
fn the_mic_and_camera_buttons_mute_in_the_browser_and_show_off(cx: &mut TestAppContext) {
    crate::sidebar::motion_clock::step_by_hand();
    let sharing = super::page_chrome_counts::sharing_on("call-buttons");
    let browser = Browser::open(cx);
    let tab = call_in_background(cx, &browser, capture(true, true), None);
    open_card(&browser, cx);
    let key = card_key(&browser);
    assert!(says(&browser, cx, "Mute Microphone"));
    assert!(says(&browser, cx, "Turn Off Camera"));

    browser.click(cx, leaked(format!("{key}:call-microphone")));
    browser.redraw(cx);
    assert_eq!(
        browser.host.call_mute(&tab),
        CallMute {
            microphone: true,
            camera: false
        }
    );
    assert!(says(&browser, cx, "Unmute Microphone"), "the mic shows off");

    browser.click(cx, leaked(format!("{key}:call-camera")));
    browser.redraw(cx);
    assert!(browser.host.call_mute(&tab).camera);
    assert!(says(&browser, cx, "Turn On Camera"), "the camera shows off");

    browser.click(cx, leaked(format!("{key}:call-microphone")));
    browser.redraw(cx);
    assert!(!browser.host.call_mute(&tab).microphone);
    assert!(says(&browser, cx, "Mute Microphone"));
    assert_eq!(
        call_presses(&browser),
        vec![
            (tab.clone(), CallControl::Microphone),
            (tab.clone(), CallControl::Camera),
            (tab.clone(), CallControl::Microphone),
        ]
    );
    let state = browser.state();
    assert!(
        !ardia_state::mute::silenced(&state, state.tab(tab.as_str()).expect("the tab")),
        "the mic button never mutes what you hear"
    );
    assert!(
        !browser
            .host
            .calls()
            .iter()
            .any(|call| matches!(call, HostCall::MediaAction { .. })),
        "the call is never paused or skipped"
    );
    let taken = super::page_chrome_counts::taken(&sharing);
    assert_eq!(taken("media_card_call_microphone_mutes"), 2);
    assert_eq!(taken("media_card_call_camera_mutes"), 1);
    crate::sidebar::motion_clock::run_freely();
}

#[gpui::test]
fn leave_call_shows_only_when_the_page_offers_it(cx: &mut TestAppContext) {
    crate::sidebar::motion_clock::step_by_hand();
    let browser = Browser::open(cx);
    let tab = call_in_background(cx, &browser, capture(false, true), None);
    let key = card_key(&browser);
    assert!(!shown(&browser, cx, &key, "call-hang-up"));

    let meet = report(serde_json::json!({
        "title": "Standup",
        "playbackState": "none",
        "actions": ["hangup"],
        "controllable": false,
    }));
    browser.host.set_now_playing(&tab, meet, now_ms());
    browser.redraw(cx);
    open_card(&browser, cx);
    assert!(says(&browser, cx, "Leave Call"));
    browser.click(cx, leaked(format!("{key}:call-hang-up")));
    assert_eq!(
        call_presses(&browser),
        vec![(tab.clone(), CallControl::HangUp)]
    );
    assert_eq!(
        browser.host.call_mute(&tab),
        CallMute::default(),
        "hanging up mutes nothing"
    );
    crate::sidebar::motion_clock::run_freely();
}

#[gpui::test]
fn an_open_call_card_keeps_its_height_and_names_what_it_captures(cx: &mut TestAppContext) {
    crate::sidebar::motion_clock::step_by_hand();
    let browser = Browser::open(cx);
    call_in_background(cx, &browser, capture(true, true), None);
    let resting = browser.bounds(cx, "sidebar-player").expect("the card");
    open_card(&browser, cx);
    let card = browser.bounds(cx, "sidebar-player").expect("the card");
    assert_eq!(
        card.size.height, resting.size.height,
        "a call card opens in place like any other card"
    );
    assert!(says(&browser, cx, "Using Your Microphone and Camera"));
    let key = card_key(&browser);
    let mic = browser
        .bounds(cx, leaked(format!("{key}:call-microphone")))
        .expect("the mic");
    let camera = browser
        .bounds(cx, leaked(format!("{key}:call-camera")))
        .expect("the camera");
    assert!(
        camera.origin.x < mic.origin.x,
        "the camera sits left of the mic"
    );
    assert!(
        browser.bounds(cx, "media-call-subtitle").is_some(),
        "the lower line carries the site and the call time"
    );
    crate::sidebar::motion_clock::run_freely();
}

#[gpui::test]
fn the_call_buttons_keep_their_order_and_never_overlap_at_minimum_width(cx: &mut TestAppContext) {
    crate::sidebar::motion_clock::step_by_hand();
    let browser = Browser::open(cx);
    let hang_up = report(serde_json::json!({
        "title": "Standup",
        "playbackState": "none",
        "actions": ["hangup"],
        "controllable": false,
    }));
    call_in_background(cx, &browser, capture(true, true), hang_up);
    let key = card_key(&browser);
    for width in [
        ardia_theme::layout::DEFAULT_SIDEBAR_WIDTH,
        ardia_theme::layout::SIDEBAR_MIN_WIDTH,
    ] {
        set_sidebar_width(&browser, cx, width);
        open_card(&browser, cx);
        let card = browser.bounds(cx, "sidebar-player").expect("the card");
        let buttons = [
            "call-mute",
            "call-hang-up",
            "call-camera",
            "call-microphone",
        ]
        .map(|slot| {
            browser
                .bounds(cx, leaked(format!("{key}:{slot}")))
                .unwrap_or_else(|| panic!("width {width}: {slot}"))
        });
        for pair in buttons.windows(2) {
            assert!(
                pair[0].origin.x + pair[0].size.width <= pair[1].origin.x,
                "width {width}: {:?} overlaps {:?}",
                pair[0],
                pair[1]
            );
        }
        let last = buttons[3];
        assert!(
            last.origin.x + last.size.width <= card.origin.x + card.size.width,
            "width {width}: the mic stays on the card"
        );
    }
    crate::sidebar::motion_clock::run_freely();
}

#[gpui::test]
fn a_song_in_a_tab_using_the_mic_keeps_its_playback_controls(cx: &mut TestAppContext) {
    let browser = Browser::open(cx);
    call_in_background(cx, &browser, capture(false, true), song());
    let key = card_key(&browser);
    for kept in ["back", "ahead"] {
        assert!(shown(&browser, cx, &key, kept), "a song keeps its {kept}");
    }
    for gone in ["call-microphone", "call-mute"] {
        assert!(!shown(&browser, cx, &key, gone), "a song has no {gone}");
    }
}

fn tick(browser: &Browser, cx: &mut TestAppContext, millis: u64) {
    cx.executor().advance_clock(Duration::from_millis(millis));
    crate::sidebar::motion_clock::advance(Duration::from_millis(millis));
    cx.run_until_parked();
    browser.redraw(cx);
}

fn move_to(browser: &Browser, cx: &mut TestAppContext, at: gpui::Point<gpui::Pixels>) {
    let mut visual = gpui::VisualTestContext::from_window(browser.handle.into(), cx);
    visual.simulate_mouse_move(at, None, gpui::Modifiers::none());
    visual.run_until_parked();
}

#[gpui::test]
fn a_pinned_tab_on_a_call_shows_its_mic_in_the_hover_player(cx: &mut TestAppContext) {
    let _clock = SteppedClock::start();
    let browser = Browser::open(cx);
    let call = browser.new_tab(cx, "https://chat.example.com/voice");
    browser.new_tab(cx, "https://example.org/");
    browser.act(
        cx,
        Action::SetPin {
            tab: call.clone(),
            pin: Some(TabPin::TILE),
        },
    );
    browser.host.set_media_access(&call, capture(true, true));
    browser.host.set_now_playing(&call, None, now_ms());
    assert!(browser.host.shows_mini_player(&call));
    browser.settle_rows(cx);
    let tile = browser
        .bounds(cx, leaked(format!("tile:{}", call.as_str())))
        .expect("the tile");
    move_to(&browser, cx, tile.center());
    move_to(
        &browser,
        cx,
        tile.center() + gpui::point(gpui::px(2.), gpui::px(0.)),
    );
    let mut waited = 0;
    let player = loop {
        tick(&browser, cx, 10);
        waited += 10;
        if let Some(player) = browser.bounds(cx, "mini-player") {
            break player;
        }
        assert!(
            waited < 3000,
            "the hover player shows once the pointer rests"
        );
    };
    move_to(
        &browser,
        cx,
        player.origin + gpui::point(gpui::px(3.), gpui::px(3.)),
    );
    for _ in 0..20 {
        tick(&browser, cx, 16);
    }
    let key = format!("mini:{}:{}", browser.window, call);
    for slot in ["call-microphone", "call-camera", "call-mute"] {
        assert!(
            browser
                .bounds(cx, leaked(format!("{key}:{slot}")))
                .is_some(),
            "the hover player offers {slot}"
        );
    }
    browser.click(cx, leaked(format!("{key}:call-microphone")));
    browser.redraw(cx);
    assert!(browser.host.call_mute(&call).microphone);
    assert!(
        browser.bounds(cx, "media-call-status").is_some(),
        "the hover player says what is muted"
    );
}
