use super::*;
#[test]
fn thumbnail_reads_start_at_zero_even_if_provider_cursor_is_at_eof() {
    use windows::core::Interface;
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
    let fixture = include_bytes!("../../assets/fixtures/cover.png");
    let stream = windows::Storage::Streams::InMemoryRandomAccessStream::new().unwrap();
    let writer = windows::Storage::Streams::DataWriter::CreateDataWriter(&stream).unwrap();
    writer.WriteBytes(fixture).unwrap();
    writer.StoreAsync().unwrap().join().unwrap();
    writer.DetachStream().unwrap();
    stream.Seek(fixture.len() as u64).unwrap();
    let bytes = read_cover_stream(
        &stream.cast().unwrap(),
        Instant::now() + Duration::from_secs(2),
        &|| true,
    )
    .unwrap();
    assert_eq!(bytes, fixture);
    assert!(validated_thumbnail(bytes).is_some());
}
#[test]
fn null_thumbnail_errors_report_missing_metadata_instead_of_success() {
    let error = thumbnail_error("Thumbnail metadata", windows::core::Error::empty());
    assert!(error.code().is_err());
    assert!(
        error
            .to_string()
            .contains("Player returned no thumbnail object")
    );
    let denied = thumbnail_error(
        "Open thumbnail",
        windows::core::Error::from_hresult(windows::Win32::Foundation::E_ACCESSDENIED),
    );
    assert_eq!(denied.code(), windows::Win32::Foundation::E_ACCESSDENIED);
}
#[test]
fn fallback_cannot_replace_native_artwork_or_cross_a_track_boundary() {
    let mut data = Track {
        source_app: "player".into(),
        title: "A".into(),
        artist: "Artist".into(),
        ..Default::default()
    };
    let key = track_cover_key(&data);
    let art = crate::cover_fallback::Artwork {
        bytes: Arc::new(vec![1, 2]),
        palette: [0; 3],
        link: "https://music.apple.com/fixture".into(),
    };
    data.title = "B".into();
    assert!(!apply_fallback(&mut data, &key, art.clone()));
    data.title = "A".into();
    data.cover = Some(Arc::new(vec![9]));
    assert!(!apply_fallback(&mut data, &key, art.clone()));
    assert_eq!(**data.cover.as_ref().unwrap(), vec![9]);
    data.cover = None;
    assert!(apply_fallback(&mut data, &key, art));
    assert!(data.cover_source_url.is_some());
    assert_eq!(data.cover_revision, 1);
    for _ in 0..50 {
        remember_cover_failure(&mut data, "fixture");
    }
    assert_eq!(data.cover_failures.len(), 12);
    assert!(same_song(&data, "player", "A", "Artist"));
    assert!(!same_song(&data, "player", "B", "Artist"));
}
#[test]
fn no_track_has_no_lyrics_status_message() {
    let track = Track {
        lyrics_status: crate::lyrics::Status::Searching,
        ..Default::default()
    };
    assert!(track.lyrics_message().is_empty());
}

#[test]
fn lyric_selection_respects_exact_starts_ends_pause_and_seek() {
    let mut track = Track {
        duration: 10.,
        position: 0.95,
        lyrics: Arc::new(vec![
            crate::lyrics::Line {
                at: 1.,
                end: Some(2.),
                text: "First".into(),
                ..Default::default()
            },
            crate::lyrics::Line {
                at: 3.,
                text: "Next".into(),
                ..Default::default()
            },
        ]),
        ..Default::default()
    };
    assert_eq!(track.lyric_index(), None);
    track.position = 1.;
    assert_eq!(track.lyric_index(), Some(0));
    track.position = 2.;
    assert_eq!(track.lyric_index(), None);
    track.position = 3.;
    assert_eq!(track.lyric_index(), Some(1));
    track.position = 1.5;
    assert_eq!(track.lyric_index(), Some(0));
    assert_eq!(track.position_now(), 1.5);
}
#[test]
fn lyric_exit_fades_without_delaying_the_next_timestamp() {
    let mut track = Track {
        duration: 12.,
        lyrics: Arc::new(vec![
            crate::lyrics::Line {
                at: 1.,
                text: "First".into(),
                ..Default::default()
            },
            crate::lyrics::Line {
                at: 2.,
                end: Some(3.),
                text: "Second".into(),
                ..Default::default()
            },
            crate::lyrics::Line {
                at: 3.,
                ..Default::default()
            },
            crate::lyrics::Line {
                at: 5.,
                text: "Third".into(),
                ..Default::default()
            },
        ]),
        ..Default::default()
    };
    assert_eq!(track.lyric_frame(1.999, true).active, Some(0));
    let switch = track.lyric_frame(2., true);
    assert_eq!(switch.active, Some(1));
    assert_eq!(switch.outgoing, Some((0, 0.)));
    assert_eq!(switch.entry, 0.);
    let gap = track.lyric_frame(3.08, true);
    assert_eq!(gap.active, None);
    assert_eq!(gap.latest, Some(1));
    assert!(
        gap.outgoing
            .is_some_and(|(index, fade)| { index == 1 && fade > 0. && fade < 1. })
    );
    assert_eq!(track.lyric_frame(3.5, true).outgoing, None);
    assert_eq!(track.lyric_frame(2., false).outgoing, None);
    assert_eq!(track.lyric_frame(2., false).active, Some(1));
    track.position = 4.96;
    assert_eq!(
        track.lyric_boundary_wait(Duration::from_millis(250)),
        Duration::from_millis(40)
    );
    assert_eq!(track.lyric_frame(5., true).active, Some(3));
}
#[test]
fn temporary_metadata_failure_keeps_the_same_players_cover_and_lyrics() {
    let state = Mutex::new(Track {
        source_app: "Player A".into(),
        title: "Fixture".into(),
        cover: Some(Arc::new(vec![1, 2, 3])),
        lyrics: Arc::new(vec![crate::lyrics::Line {
            at: 0.,
            text: "Fixture line".into(),
            ..Default::default()
        }]),
        ..Default::default()
    });
    assert!(keep_last_track(&state, "Player A"));
    assert!(state.lock().unwrap().cover.is_some());
    assert_eq!(state.lock().unwrap().lyrics.len(), 1);
    assert!(!keep_last_track(&state, "Player B"));
    assert!(state.lock().unwrap().cover.is_none());
    assert!(state.lock().unwrap().lyrics.is_empty());
}
#[test]
fn a_stalled_media_operation_does_not_wait_past_its_deadline() {
    let (release, blocked) = mpsc::channel();
    let operation = windows_future::IAsyncOperation::<u32>::spawn(move || {
        blocked
            .recv()
            .map_err(|_| windows::core::Error::from_hresult(windows::Win32::Foundation::E_ABORT))?;
        Ok(7)
    });
    let result = await_operation(
        operation,
        Instant::now() + Duration::from_millis(20),
        &|| true,
    );
    let _ = release.send(());
    assert_eq!(
        result.unwrap_err().code(),
        windows::core::HRESULT(0x800705B4u32 as i32)
    );
}
#[test]
fn duration_correction_and_expired_lyrics_retry_trigger_new_requests() {
    let now = Instant::now();
    let mut track = Track {
        title: "Track".into(),
        artist: "Artist".into(),
        duration: 233.,
        ..Default::default()
    };
    assert!(lyric_request_due(
        &track,
        &Some(("Track|Artist".into(), 210.)),
        now
    ));
    assert!(lyric_request_due(
        &track,
        &Some(("Track|Artist".into(), 0.)),
        now
    ));
    let requested = Some(("Track|Artist".into(), 233.));
    assert!(!lyric_request_due(&track, &requested, now));
    track.lyrics_retry = Some(now + std::time::Duration::from_secs(300));
    assert!(!lyric_request_due(&track, &requested, now));
    assert!(lyric_request_due(
        &track,
        &requested,
        now + std::time::Duration::from_secs(301)
    ));
}
#[test]
fn late_cover_retries_continue_slowly_and_invalid_images_are_rejected() {
    assert_eq!(cover_retry_delay(36).as_secs(), 5);
    assert_eq!(cover_retry_delay(255).as_secs(), 5);
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_MULTITHREADED,
        );
    }
    assert!(validated_thumbnail(vec![1, 2, 3, 4]).is_none());
    assert!(
        validated_thumbnail(include_bytes!("../../assets/fixtures/cover.png").to_vec()).is_some()
    );
}
#[test]
fn cover_cache_replaces_duplicates_and_obeys_byte_budget() {
    let mut cache = std::collections::VecDeque::new();
    let cover = Arc::new(vec![0; 2 * 1024 * 1024]);
    for key in ["one", "two", "three"] {
        cache_cover(&mut cache, (key.into(), cover.clone(), None));
    }
    assert_eq!(cache.len(), 2);
    assert_eq!(cache[0].0, "two");
    cache_cover(&mut cache, ("three".into(), cover, None));
    assert_eq!(cache.len(), 2);
    cache_cover(
        &mut cache,
        ("large".into(), Arc::new(vec![0; 4 * 1024 * 1024 + 1]), None),
    );
    assert_eq!(cache.len(), 2);
}
#[test]
fn failed_or_stale_seek_cannot_reposition_the_lyrics_clock() {
    let now = Instant::now();
    let mut track = Track {
        generation: 12,
        duration: 180.,
        position: 20.,
        ..Default::default()
    };
    track.finish_seek(11, 80., true, now);
    assert_eq!(track.position_now(), 20.);
    track.finish_seek(12, 80., false, now);
    assert_eq!(track.position_now(), 20.);
    assert_eq!(track.seek_feedback, Some(now));
    track.finish_seek(12, 80., true, now);
    assert_eq!(track.position_now(), 80.);
    assert!(track.seek_feedback.is_none());
}

#[test]
fn paused_track_position_and_lyrics_stay_frozen() {
    let t = Track {
        position: 12.,
        duration: 120.,
        updated: Instant::now().checked_sub(std::time::Duration::from_secs(30)),
        lyrics: Arc::new(crate::lyrics::parse("[00:00]A\n[00:10]B\n[00:20]C")),
        ..Default::default()
    };
    assert_eq!(t.position_now(), 12.);
    assert_eq!(t.lyric_index(), Some(1));
}

#[test]
fn drain_coalesces_refreshes_and_keeps_latest_seek() {
    let (tx, rx) = mpsc::channel();
    tx.send(Command::Refresh).unwrap();
    tx.send(Command::Playback).unwrap();
    tx.send(Command::Seek {
        fraction: 0.2,
        generation: 5,
    })
    .unwrap();
    tx.send(Command::Next).unwrap();
    tx.send(Command::Seek {
        fraction: 0.8,
        generation: 5,
    })
    .unwrap();
    let batch = drain_commands(Command::Refresh, &rx);
    assert!(batch.refresh);
    assert!(batch.playback);
    assert_eq!(
        batch.transport,
        vec![
            TransportCommand::Next,
            TransportCommand::Seek {
                fraction: 0.8,
                generation: 5
            }
        ]
    );
}

#[test]
fn stale_previous_cover_is_deferred_only_for_different_album_window() {
    let prev = PreviousCover {
        artist: "Artist A".into(),
        album: "Album A".into(),
        bytes: Arc::new(vec![10, 20, 30]),
    };
    assert!(is_likely_stale_cover(
        Some(&prev),
        "Artist B",
        "Album B",
        &[10, 20, 30],
        Duration::from_millis(500),
    ));
    assert!(!is_likely_stale_cover(
        Some(&prev),
        "Artist A",
        "Album A",
        &[10, 20, 30],
        Duration::from_millis(500),
    ));
    assert!(!is_likely_stale_cover(
        Some(&prev),
        "Artist B",
        "Album B",
        &[99, 88, 77],
        Duration::from_millis(500),
    ));
    assert!(!is_likely_stale_cover(
        Some(&prev),
        "Artist B",
        "Album B",
        &[10, 20, 30],
        Duration::from_secs(3),
    ));
}

#[test]
fn stale_previous_timeline_is_rejected_briefly_after_track_change() {
    let prev = PreviousTimeline {
        duration: 210.,
        position: 145.,
        raw_updated: 133_500_000_000_000_000,
    };
    assert!(is_stale_timeline(
        Some(prev),
        210.,
        145.4,
        133_500_000_000_000_000,
        Duration::from_millis(200),
    ));
    assert!(is_stale_timeline(
        Some(prev),
        210.,
        146.,
        133_500_000_010_000_000,
        Duration::from_millis(400),
    ));
    assert!(!is_stale_timeline(
        Some(prev),
        195.,
        0.5,
        133_500_000_010_000_000,
        Duration::from_millis(200),
    ));
    assert!(!is_stale_timeline(
        Some(prev),
        210.,
        146.,
        133_500_000_000_000_000,
        Duration::from_secs(2),
    ));
}

#[test]
fn changing_playback_status_preserves_playing_state() {
    let changing = GlobalSystemMediaTransportControlsSessionPlaybackStatus::Changing;
    let playing = GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    let paused = GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused;
    assert!(resolved_playing(changing, true));
    assert!(!resolved_playing(changing, false));
    assert!(resolved_playing(playing, false));
    assert!(!resolved_playing(paused, true));
}
