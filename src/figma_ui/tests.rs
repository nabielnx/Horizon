#[test]
fn passive_indicator_follows_running_activity_and_never_offers_resume() {
    use super::{CompactActivity, CompactIndicator};
    let mut activity = CompactActivity::default();
    let mut track = crate::media::Track {
        title: "Fixture".into(),
        playing: true,
        ..Default::default()
    };
    activity.observe(true, false);
    assert_eq!(
        activity.indicator(false, &track, None, 2),
        CompactIndicator::Music
    );
    activity.observe(true, true);
    assert_eq!(
        activity.indicator(true, &track, None, 2),
        CompactIndicator::Focus
    );
    activity.observe(false, false);
    track.playing = false;
    assert_eq!(
        activity.indicator(false, &track, None, 2),
        CompactIndicator::None
    );
    activity.reset_focus();
    assert_eq!(
        activity.indicator(false, &track, None, 2),
        CompactIndicator::None
    );
    let alert = crate::Alert {
        text: "Fixture".into(),
        is_water: true,
        page: 3,
        url: String::new(),
        workspace: String::new(),
    };
    activity.observe_alert(Some(&alert));
    assert_eq!(
        activity.indicator(false, &track, Some(3), 2),
        CompactIndicator::Reminder
    );
}
#[test]
fn a_short_metadata_gap_during_focus_is_not_a_music_resume() {
    let mut state = super::CompactActivity::default();
    let mut track = crate::media::Track {
        title: "First track".into(),
        playing: true,
        updated: Some(std::time::Instant::now()),
        ..Default::default()
    };
    state.observe_track(&track, false);
    state.observe_track(&track, true);
    state.observe_track(&crate::media::Track::default(), true);
    track.title = "Automatically queued track".into();
    state.observe_track(&track, true);
    assert_eq!(state.page(None, true, true, 0), 1);
    track.playing = false;
    state.observe_track(&track, true);
    track.playing = true;
    state.observe_track(&track, true);
    assert_eq!(state.page(None, true, true, 0), 0);
}
#[test]
fn last_activated_activity_owns_the_icon_and_pauses_fall_back() {
    let mut state = super::CompactActivity::default();
    state.observe(true, false);
    assert_eq!(state.page(None, false, true, 2), 0);
    state.observe(true, true);
    assert_eq!(state.page(None, true, true, 2), 1);
    state.observe(true, true); // automatic song/metadata changes keep focus
    assert_eq!(state.page(None, true, true, 2), 1);
    state.observe(false, true);
    assert_eq!(state.page(None, true, false, 2), 1);
    state.observe(true, true);
    assert_eq!(state.page(None, true, true, 2), 0);
    state.observe(true, true); // metadata/next-track refresh is not activation
    assert_eq!(state.page(None, true, true, 2), 0);
    state.observe(true, false);
    state.observe(true, true);
    assert_eq!(state.page(None, true, true, 2), 1);
    let alert = crate::Alert {
        text: "Reminder fixture".into(),
        is_water: true,
        page: 3,
        url: String::new(),
        workspace: String::new(),
    };
    state.observe_alert(Some(&alert));
    assert_eq!(state.page(Some(3), true, true, 2), 3);
    state.observe(false, true);
    state.observe(true, true);
    state.observe_alert(Some(&alert)); // pending reminders do not lock ownership
    assert_eq!(state.page(Some(3), true, true, 2), 0);
    state.observe(false, false);
    assert_eq!(state.page(None, false, false, 2), 2);
}
#[test]
fn elastic_sidebar_fits_all_pages_without_scroll_or_overlap() {
    let count = super::SIDEBAR_ICONS.len();
    assert_eq!(crate::sidebar_max_scroll(count), 0.);
    let available = crate::sidebar_bottom() - crate::SIDEBAR_TOP;
    for active in 0..count {
        let mut selections = [0.; 8];
        selections[active] = 1.;
        let slots = super::sidebar_rail_slots(selections, [0.; 8], available);
        assert!((slots[0].0 - crate::SIDEBAR_TOP).abs() < 0.01);
        assert!((slots[active].1 - crate::SIDEBAR_ACTIVE).abs() < 0.01);
        for (i, &(_, h)) in slots.iter().enumerate() {
            let expected = if i == active {
                crate::SIDEBAR_ACTIVE
            } else {
                crate::SIDEBAR_INACTIVE
            };
            assert!((h - expected).abs() < 0.01);
        }
        for pair in slots.windows(2) {
            assert!(pair[0].0 + pair[0].1 < pair[1].0);
        }
        let last = slots[count - 1];
        assert!((last.0 + last.1 - crate::sidebar_bottom()).abs() < 0.01);
        assert!(
            last.0 + last.1 + crate::SIDEBAR_SETTINGS_GAP <= crate::sidebar_settings_y() + 0.01
        );

        let hover_idx = (active + 1) % count;
        let mut hovers = [0.; 8];
        hovers[hover_idx] = 1.;
        let hovered_slots = super::sidebar_rail_slots(selections, hovers, available);
        assert!(hovered_slots[hover_idx].1 > crate::SIDEBAR_INACTIVE);
        let last_hovered = hovered_slots[count - 1];
        assert!(last_hovered.0 + last_hovered.1 <= crate::sidebar_bottom() + 0.01);
    }
    assert_eq!(super::with_alpha(0x7ba4f2, 0.), None);
    assert_eq!(super::with_alpha(0x7ba4f2, 1.), Some(0xff7ba4f2));
}

#[test]
fn sidebar_solid_fills_meet_white_icon_contrast() {
    let contrast_with_white = |rgb: u32| (1.0 + 0.05) / (super::relative_luminance(rgb) + 0.05);
    let idle = crate::media::Track::default();
    for &(page, _) in &super::SIDEBAR_ICONS {
        let fill = super::sidebar_page_fill(page, &idle);
        let ratio = contrast_with_white(fill);
        assert!(
            ratio >= 3.4,
            "page {page} solid fill #{fill:06x} contrast {ratio:.2}:1 < 3.4:1"
        );
    }
    for raw in [0xffffff, 0xf5f5dc, 0x75e6ba, 0x000000, 0x090a0c] {
        let clamped = super::clamp_solid_badge_fill(raw);
        let ratio = contrast_with_white(clamped);
        assert!(
            ratio >= 3.8,
            "dynamic cover #{raw:06x} -> #{clamped:06x} contrast {ratio:.2}:1"
        );
        assert!(super::relative_luminance(clamped) >= 0.03);
    }
}
