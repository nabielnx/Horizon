//! Media session worker: SMTC subscription, commands and timeline polling.

use super::*;

impl Media {
    pub fn fixture(track: Track) -> Self {
        let (send, _) = mpsc::channel();
        Self {
            snapshot: Arc::new(Mutex::new(track)),
            send,
            lyrics_enabled: Arc::new(AtomicBool::new(true)),
            cover_fallback_enabled: Arc::new(AtomicBool::new(false)),
            notify: Arc::new(AtomicUsize::new(0)),
        }
    }

    pub fn start(lyrics_enabled: bool, artwork_fallback: bool) -> Self {
        let snapshot = Arc::new(Mutex::new(Track::default()));
        let enabled = Arc::new(AtomicBool::new(lyrics_enabled));
        let fallback_enabled = Arc::new(AtomicBool::new(artwork_fallback));
        let fallback_config = fallback_enabled.clone();
        let target = Arc::new(AtomicUsize::new(0));
        let lyric_jobs = crate::lyrics::worker(snapshot.clone(), enabled.clone(), target.clone());
        let (send, receive) = mpsc::channel();
        let state = snapshot.clone();
        let events = send.clone();
        let config = enabled.clone();
        let gui = target.clone();
        std::thread::spawn(move || {
            let result = (|| -> windows::core::Result<()> {
                unsafe {
                    RoInitialize(RO_INIT_MULTITHREADED)?;
                }
                // A no-delay logon task can run before Windows media services
                // are ready. Retry here on the worker instead of blocking the
                // first panel or permanently losing the media session.
                let mut manager_attempts = 0u8;
                let manager = loop {
                    let request = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
                        .and_then(|operation| {
                            await_operation(
                                operation,
                                Instant::now() + Duration::from_secs(3),
                                &|| true,
                            )
                        });
                    match request {
                        Ok(manager) => {
                            if let Ok(mut data) = state.lock() {
                                data.error.clear();
                            }
                            break manager;
                        }
                        Err(error) => {
                            if let Ok(mut data) = state.lock() {
                                data.error = format!("Media Windows belum tersedia: {error}");
                            }
                            notify(&gui);
                            manager_attempts = manager_attempts.saturating_add(1);
                            std::thread::sleep(Duration::from_millis(if manager_attempts < 4 {
                                500
                            } else {
                                2000
                            }));
                        }
                    }
                };
                let tx = events.clone();
                let _token =
                    manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
                        let _ = tx.send(Command::SessionChanged);
                        Ok(())
                    }))?;
                let tx_sess = events.clone();
                let _token_sess =
                    manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
                        let _ = tx_sess.send(Command::SessionChanged);
                        Ok(())
                    }))?;
                struct AttachedSession {
                    session: GlobalSystemMediaTransportControlsSession,
                    source_app: String,
                    media: i64,
                    play: i64,
                    timeline: Option<i64>,
                }
                let detach = |slot: &mut Option<AttachedSession>| {
                    if let Some(old) = slot.take() {
                        let _ = old.session.RemoveMediaPropertiesChanged(old.media);
                        let _ = old.session.RemovePlaybackInfoChanged(old.play);
                        if let Some(timeline) = old.timeline {
                            let _ = old.session.RemoveTimelinePropertiesChanged(timeline);
                        }
                    }
                };
                let attach = |manager: &GlobalSystemMediaTransportControlsSessionManager,
                              slot: &mut Option<AttachedSession>,
                              events: &mpsc::Sender<Command>,
                              force_reselect: bool|
                 -> windows::core::Result<bool> {
                    if !force_reselect
                        && let Some(current) = slot.as_ref()
                        && session_active(&current.session).is_some()
                    {
                        return Ok(false);
                    }
                    let Some(next) = select_session(manager) else {
                        detach(slot);
                        return Ok(false);
                    };
                    if slot.as_ref().is_some_and(|cur| cur.session == next) {
                        return Ok(false);
                    }
                    detach(slot);
                    let source_app = next
                        .SourceAppUserModelId()
                        .map(|s| s.to_string())
                        .unwrap_or_default();
                    let tx = events.clone();
                    let media =
                        next.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                            let _ = tx.send(Command::Refresh);
                            Ok(())
                        }))?;
                    let tx = events.clone();
                    let play = next.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                        let _ = tx.send(Command::Playback);
                        Ok(())
                    }))?;
                    let tx = events.clone();
                    let timeline = next
                        .TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                            let _ = tx.send(Command::Timeline);
                            Ok(())
                        }))
                        .ok();
                    *slot = Some(AttachedSession {
                        session: next,
                        source_app,
                        media,
                        play,
                        timeline,
                    });
                    Ok(true)
                };
                let mut attached: Option<AttachedSession> = None;
                let mut session_recheck = true;
                let mut refresh = true;
                let mut requested: Option<(String, f64)> = None;
                let mut cover_retries = 0u8;
                let mut next_cover = Instant::now();
                let mut next_metadata = Instant::now();
                let mut post_skip_recheck: Option<Instant> = None;
                let mut timeline_recheck_at: Option<Instant> = None;
                let mut cover_cache: std::collections::VecDeque<CachedCover> =
                    std::collections::VecDeque::with_capacity(6);
                let (cover_jobs, cover_results) = cover_worker(state.clone(), events.clone());
                let mut cover_in_flight: Option<u64> = None;
                let mut cover_refresh_requested = true;
                let mut cover_recheck_at: Option<Instant> = None;
                let mut previous_cover: Option<PreviousCover> = None;
                let mut previous_timeline: Option<PreviousTimeline> = None;
                let mut last_raw_timeline: i64 = 0;
                let mut track_changed_at = Instant::now();
                let mut missing_since: Option<Instant> = None;
                let (fallback_jobs, fallback_results) = crate::cover_fallback::worker(
                    state.clone(),
                    fallback_config.clone(),
                    events.clone(),
                );
                let mut fallback_in_flight: Option<u64> = None;
                let mut next_fallback = Instant::now() + Duration::from_millis(1500);
                let mut timeline_changed = false;
                loop {
                    let now = Instant::now();
                    let mut fresh_properties = None;
                    while let Ok(result) = fallback_results.try_recv() {
                        if fallback_in_flight == Some(result.generation) {
                            fallback_in_flight = None;
                        }
                        if let Ok(mut data) = state.lock()
                            && fallback_config.load(Ordering::Relaxed)
                            && data.generation == result.generation
                            && track_cover_key(&data) == result.key
                            && data.cover.is_none()
                        {
                            match result.image {
                                Ok(art) => {
                                    apply_fallback(&mut data, &result.key, art);
                                }
                                Err(error) => {
                                    if error == "Catalogue cooldown"
                                        || error == "Superseded cover request"
                                    {
                                        next_fallback = Instant::now() + Duration::from_secs(2);
                                    } else {
                                        remember_cover_failure(
                                            &mut data,
                                            &format!("Apple: {error}"),
                                        );
                                    }
                                }
                            }
                            notify(&gui);
                        }
                    }
                    while let Ok(result) = cover_results.try_recv() {
                        if cover_in_flight == Some(result.generation) {
                            cover_in_flight = None;
                        }
                        if let Ok(mut data) = state.lock()
                            && data.generation == result.generation
                            && track_cover_key(&data) == result.key
                        {
                            match result.image {
                                Ok((cover, palette)) => {
                                    if is_likely_stale_cover(
                                        previous_cover.as_ref(),
                                        &data.artist,
                                        &data.album,
                                        &cover,
                                        track_changed_at.elapsed(),
                                    ) {
                                        cover_refresh_requested = true;
                                        next_cover = Instant::now() + Duration::from_millis(200);
                                        continue;
                                    }
                                    previous_cover = None;
                                    let changed =
                                        data.cover.as_ref().is_none_or(|old| **old != *cover);
                                    cache_cover(
                                        &mut cover_cache,
                                        (result.key, cover.clone(), Some(palette)),
                                    );
                                    data.cover = Some(cover);
                                    data.cover_source_url = None;
                                    data.palette = Some(palette);
                                    if changed {
                                        data.cover_revision = data.cover_revision.wrapping_add(1);
                                    }
                                    data.cover_error.clear();
                                }
                                Err(error) => {
                                    if error.code() == windows::Win32::Foundation::E_ABORT {
                                        refresh = true;
                                    }
                                    data.cover_error = error.to_string();
                                    let error = data.cover_error.clone();
                                    remember_cover_failure(&mut data, &error);
                                }
                            }
                            notify(&gui);
                        }
                    }
                    if cover_recheck_at.is_some_and(|at| at <= now) {
                        cover_refresh_requested = true;
                        next_cover = now;
                        cover_recheck_at = None;
                    }
                    if post_skip_recheck.is_some_and(|at| at <= now) {
                        refresh = true;
                        post_skip_recheck = None;
                    }
                    if timeline_recheck_at.is_some_and(|at| at <= now) {
                        timeline_changed = true;
                        timeline_recheck_at = None;
                    }
                    if now >= next_metadata {
                        refresh = true;
                    }
                    if session_recheck || attached.is_none() {
                        if attach(&manager, &mut attached, &events, session_recheck)? {
                            refresh = true;
                        }
                        session_recheck = false;
                    }
                    if refresh {
                        next_metadata = Instant::now()
                            + Duration::from_secs(if state.lock().is_ok_and(|data| data.playing) {
                                5
                            } else {
                                15
                            });
                        if let Some(current) = &attached {
                            missing_since = None;
                            let source_app = current.source_app.clone();
                            if let Ok(op) = current.session.TryGetMediaPropertiesAsync()
                                && let Ok(props) = await_operation(
                                    op,
                                    Instant::now() + Duration::from_secs(2),
                                    &|| true,
                                )
                            {
                                let title =
                                    props.Title().map(|s| s.to_string()).unwrap_or_default();
                                let artist =
                                    props.Artist().map(|s| s.to_string()).unwrap_or_default();
                                if title.is_empty() {
                                    let same_player = keep_last_track(&state, &source_app);
                                    next_metadata = Instant::now() + Duration::from_millis(350);
                                    if !same_player {
                                        requested = None;
                                    }
                                    notify(&gui);
                                } else {
                                    let mut album = props
                                        .AlbumTitle()
                                        .map(|s| s.to_string())
                                        .unwrap_or_default();
                                    if album.is_empty()
                                        && let Ok(data) = state.lock()
                                        && same_song(&data, &source_app, &title, &artist)
                                    {
                                        album.clone_from(&data.album);
                                    }
                                    let track_key =
                                        format!("{}|{}|{}|{}", source_app, title, artist, album);
                                    let (changed, needs_cover) = state
                                        .lock()
                                        .map(|data| {
                                            (
                                                data.source_app != source_app
                                                    || data.album != album
                                                    || data.title != title
                                                    || data.artist != artist,
                                                data.cover.is_none(),
                                            )
                                        })
                                        .unwrap_or((true, true));
                                    if changed || needs_cover && Instant::now() >= next_cover {
                                        let cached_entry = cover_cache
                                            .iter()
                                            .find(|(k, _, _)| k == &track_key)
                                            .map(|(_, c, p)| (c.clone(), *p));
                                        let (cover, palette) = cached_entry
                                            .map_or((None, None), |(c, p)| (Some(c), p));
                                        let cached_hit = cover.is_some();
                                        let mut should_notify = false;
                                        let mut song_actually_changed = false;
                                        if let Ok(mut data) = state.lock() {
                                            if changed {
                                                let song_changed =
                                                    !same_song(&data, &source_app, &title, &artist)
                                                        || !data.album.is_empty()
                                                            && data.album != album;
                                                if !song_changed {
                                                    // Album metadata may arrive late or disappear
                                                    // briefly. Keep this song's validated image.
                                                    data.album = album.clone();
                                                    data.clear_lyrics();
                                                    if let Some(cover) = cover.clone() {
                                                        if data
                                                            .cover
                                                            .as_ref()
                                                            .is_none_or(|old| **old != *cover)
                                                        {
                                                            data.cover_revision =
                                                                data.cover_revision.wrapping_add(1);
                                                        }
                                                        data.cover = Some(cover);
                                                        data.cover_source_url = None;
                                                        data.palette = palette;
                                                    }
                                                } else {
                                                    song_actually_changed = true;
                                                    if let Some(prev_bytes) = data.cover.clone() {
                                                        previous_cover = Some(PreviousCover {
                                                            artist: data.artist.clone(),
                                                            album: data.album.clone(),
                                                            bytes: prev_bytes,
                                                        });
                                                    }
                                                    if !data.title.is_empty() {
                                                        previous_timeline =
                                                            Some(PreviousTimeline {
                                                                duration: data.duration,
                                                                position: data.position_now(),
                                                                raw_updated: last_raw_timeline,
                                                            });
                                                    } else {
                                                        previous_timeline = None;
                                                    }
                                                    track_changed_at = Instant::now();
                                                    data.generation =
                                                        data.generation.wrapping_add(1);
                                                    data.source_app = source_app;
                                                    data.album = album;
                                                    data.title = title;
                                                    data.artist = artist;
                                                    data.duration = 0.;
                                                    data.position = 0.;
                                                    data.updated = None;
                                                    data.seek_guard = None;
                                                    data.seek_feedback = None;
                                                    data.cover = cover;
                                                    data.cover_source_url = None;
                                                    data.cover_revision =
                                                        data.cover_revision.wrapping_add(1);
                                                    data.palette = palette;
                                                    data.cover_error.clear();
                                                    data.cover_attempts = 0;
                                                    data.clear_lyrics();
                                                    data.error.clear();
                                                }
                                                should_notify = true;
                                            } else if cover.is_some() {
                                                data.cover = cover;
                                                data.cover_revision =
                                                    data.cover_revision.wrapping_add(1);
                                                data.palette = palette;
                                                should_notify = true;
                                            }
                                        }
                                        if changed {
                                            requested = None;
                                            cover_retries = 0;
                                            next_cover = Instant::now();
                                            cover_refresh_requested = !cached_hit;
                                            if song_actually_changed {
                                                next_fallback =
                                                    Instant::now() + Duration::from_millis(1500);
                                                cover_recheck_at = (!cached_hit).then(|| {
                                                    Instant::now() + Duration::from_millis(2200)
                                                });
                                                timeline_recheck_at = Some(
                                                    Instant::now() + Duration::from_millis(200),
                                                );
                                            }
                                        }
                                        if should_notify {
                                            notify(&gui);
                                        }
                                    }
                                    fresh_properties = Some(props);
                                }
                            } else {
                                // Preserve the last good snapshot on a transient
                                // property failure from the same media player.
                                let same_player = keep_last_track(&state, &source_app);
                                next_metadata = Instant::now() + Duration::from_millis(350);
                                if !same_player {
                                    requested = None;
                                }
                                notify(&gui);
                            }
                        } else {
                            next_metadata = Instant::now() + Duration::from_millis(250);
                            if let Ok(mut data) = state.lock()
                                && missing_since.get_or_insert_with(Instant::now).elapsed()
                                    >= Duration::from_millis(1500)
                                && !data.title.is_empty()
                            {
                                *data = Track {
                                    generation: data.generation.wrapping_add(1),
                                    ..Track::default()
                                };
                                previous_cover = None;
                                previous_timeline = None;
                            }
                            requested = None;
                            notify(&gui);
                        }
                        refresh = false;
                    }
                    if let Some(current) = &attached {
                        let session = &current.session;
                        let mut alive = false;
                        if let (Ok(play), Ok(time)) =
                            (session.GetPlaybackInfo(), session.GetTimelineProperties())
                            && let Ok(status) = play.PlaybackStatus()
                            && status
                                != GlobalSystemMediaTransportControlsSessionPlaybackStatus::Closed
                            && status
                                != GlobalSystemMediaTransportControlsSessionPlaybackStatus::Stopped
                        {
                            alive = true;
                            if let Ok(mut data) = state.lock() {
                                let playing = resolved_playing(status, data.playing);
                                let changed = data.playing != playing;
                                data.playing = playing;
                                data.playback_rate = play
                                    .PlaybackRate()
                                    .ok()
                                    .and_then(|rate| rate.Value().ok())
                                    .filter(|rate| rate.is_finite() && *rate > 0.);
                                let raw_time =
                                    time.LastUpdatedTime().map(|t| t.UniversalTime).unwrap_or(0);
                                let since = if raw_time > 116_444_736_000_000_000 {
                                    let now_dur = std::time::SystemTime::now()
                                        .duration_since(std::time::SystemTime::UNIX_EPOCH)
                                        .unwrap_or_default();
                                    let now_ticks = 116_444_736_000_000_000i64
                                        + (now_dur.as_secs() as i64 * 10_000_000)
                                        + (now_dur.subsec_nanos() as i64 / 100);
                                    let diff_ticks = now_ticks - raw_time;
                                    let s = diff_ticks as f64 / 10_000_000.0;
                                    if (0.0..=3600.0).contains(&s) { s } else { 0.0 }
                                } else {
                                    0.0
                                };
                                let (incoming_start, incoming_duration) = if let (
                                    Ok(end),
                                    Ok(start),
                                ) =
                                    (time.EndTime(), time.StartTime())
                                {
                                    (
                                        start.Duration as f64 / 10_000_000.,
                                        (end.Duration - start.Duration) as f64 / 10_000_000.,
                                    )
                                } else {
                                    (data.seek_start, data.duration)
                                };
                                let incoming_pos = time.Position().ok().map(|pos| {
                                    (pos.Duration as f64 / 10_000_000. - incoming_start
                                        + if playing {
                                            since * data.playback_rate.unwrap_or(1.)
                                        } else {
                                            0.
                                        })
                                    .clamp(0., incoming_duration.max(0.))
                                });
                                let stale = incoming_pos.is_some_and(|pos| {
                                    is_stale_timeline(
                                        previous_timeline,
                                        incoming_duration,
                                        pos,
                                        raw_time,
                                        track_changed_at.elapsed(),
                                    )
                                });
                                if stale {
                                    timeline_recheck_at =
                                        Some(Instant::now() + Duration::from_millis(200));
                                } else {
                                    previous_timeline = None;
                                    if raw_time != 0 {
                                        last_raw_timeline = raw_time;
                                    }
                                    data.seek_start = incoming_start;
                                    data.duration = incoming_duration;
                                    data.can_seek = data.duration > 0.
                                        && play
                                            .Controls()
                                            .and_then(|controls| {
                                                controls.IsPlaybackPositionEnabled()
                                            })
                                            .unwrap_or(false);
                                    if let Some(incoming) = incoming_pos {
                                        let should_update = match data.seek_guard {
                                            Some((target, t)) => {
                                                if t.elapsed().as_millis() < 800 {
                                                    let delta = (incoming - target).abs();
                                                    if delta <= 2.0 {
                                                        data.seek_guard = None;
                                                        true
                                                    } else {
                                                        false
                                                    }
                                                } else {
                                                    data.seek_guard = None;
                                                    true
                                                }
                                            }
                                            None => true,
                                        };
                                        if should_update {
                                            data.position = incoming;
                                            data.updated = Some(Instant::now());
                                        }
                                    }
                                }
                                if changed || timeline_changed {
                                    notify(&gui);
                                }
                                let key = format!("{}|{}", data.title, data.artist);
                                let wait_for_duration = data.duration <= 0.
                                    && track_changed_at.elapsed() < Duration::from_millis(600);
                                if config.load(Ordering::Relaxed)
                                    && !data.title.is_empty()
                                    && !wait_for_duration
                                    && lyric_request_due(&data, &requested, Instant::now())
                                {
                                    if requested.as_ref().is_some_and(|(_, duration)| {
                                        (data.duration - duration).abs() >= 2.
                                    }) {
                                        data.clear_lyrics();
                                    }
                                    data.lyrics_retry = None;
                                    if let Some(lines) = crate::lyrics::cached(
                                        &data.title,
                                        &data.artist,
                                        data.duration,
                                        &data.album,
                                    )
                                    .filter(|lines| !lines.is_empty())
                                    {
                                        data.lyrics = lines;
                                        data.lyrics_loaded = true;
                                        data.lyrics_status = crate::lyrics::Status::Ready;
                                        notify(&gui);
                                    }
                                    if data.lyrics.is_empty() {
                                        data.lyrics_status = crate::lyrics::Status::Searching;
                                        data.lyrics_started = Some(Instant::now());
                                        let _ = lyric_jobs.send(crate::lyrics::Job {
                                            generation: data.generation,
                                            title: data.title.clone(),
                                            artist: data.artist.clone(),
                                            album: data.album.clone(),
                                            duration: data.duration,
                                        });
                                    }
                                    requested = Some((key, data.duration));
                                }
                            }
                        }
                        if !alive {
                            session_recheck = true;
                            refresh = true;
                        } else {
                            let job = state
                                .lock()
                                .ok()
                                .filter(|data| {
                                    !data.title.is_empty()
                                        && (data.cover.is_none() || cover_refresh_requested)
                                        && cover_in_flight != Some(data.generation)
                                        && (Instant::now() >= next_cover
                                            || fresh_properties.is_some())
                                })
                                .map(|data| CoverJob {
                                    key: track_cover_key(&data),
                                    generation: data.generation,
                                    session: session.clone(),
                                    properties: fresh_properties,
                                });
                            if let Some(job) = job {
                                cover_in_flight = Some(job.generation);
                                cover_jobs.replace(job);
                                cover_refresh_requested = false;
                                cover_retries = cover_retries.saturating_add(1);
                                next_cover = Instant::now() + cover_retry_delay(cover_retries);
                                if let Ok(mut data) = state.lock() {
                                    data.cover_attempts = cover_retries;
                                }
                            }
                            if fallback_config.load(Ordering::Relaxed)
                                && cover_retries >= 2
                                && Instant::now() >= next_fallback
                            {
                                let fb_job = state
                                    .lock()
                                    .ok()
                                    .filter(|data| {
                                        data.cover.is_none()
                                            && !data.title.is_empty()
                                            && !data.artist.is_empty()
                                            && fallback_in_flight != Some(data.generation)
                                    })
                                    .map(|data| crate::cover_fallback::Job {
                                        key: track_cover_key(&data),
                                        generation: data.generation,
                                        title: data.title.clone(),
                                        artist: data.artist.clone(),
                                        album: data.album.clone(),
                                        duration: data.duration,
                                    });
                                if let Some(fb_job) = fb_job {
                                    fallback_in_flight = Some(fb_job.generation);
                                    fallback_jobs.replace(fb_job);
                                    next_fallback = Instant::now() + Duration::from_secs(20);
                                }
                            }
                        }
                    }
                    timeline_changed = false;
                    let wait_now = Instant::now();
                    let mut next_wake = wait_now + Duration::from_secs(1);
                    if let Ok(data) = state.lock()
                        && !data.title.is_empty()
                    {
                        if data.cover.is_none() || cover_refresh_requested {
                            next_wake = next_wake.min(next_cover);
                        }
                        if data.cover.is_none() && fallback_config.load(Ordering::Relaxed) {
                            next_wake = next_wake.min(next_fallback);
                        }
                    }
                    if let Some(at) = post_skip_recheck {
                        next_wake = next_wake.min(at);
                    }
                    if let Some(at) = timeline_recheck_at {
                        next_wake = next_wake.min(at);
                    }
                    if let Some(at) = cover_recheck_at {
                        next_wake = next_wake.min(at);
                    }
                    let poll_timeout = next_wake
                        .saturating_duration_since(wait_now)
                        .clamp(Duration::from_millis(50), Duration::from_secs(1));
                    match receive.recv_timeout(poll_timeout) {
                        Ok(first) => {
                            let batch = drain_commands(first, &receive);
                            if batch.session_changed {
                                session_recheck = true;
                                refresh = true;
                                cover_refresh_requested = true;
                                next_cover = Instant::now();
                                cover_retries = 0;
                            }
                            if batch.refresh {
                                refresh = true;
                                cover_refresh_requested = true;
                                next_cover = Instant::now();
                                cover_retries = 0;
                            }
                            if batch.timeline {
                                timeline_changed = true;
                            }
                            if batch.playback {
                                timeline_changed = true;
                                if state
                                    .lock()
                                    .is_ok_and(|data| data.title.is_empty() || data.cover.is_none())
                                {
                                    refresh = true;
                                    next_cover = Instant::now();
                                }
                            }
                            if batch.lyrics_changed {
                                requested = None;
                                if !config.load(Ordering::Relaxed)
                                    && let Ok(mut data) = state.lock()
                                {
                                    data.clear_lyrics();
                                }
                            }
                            if !batch.transport.is_empty() {
                                if attached.is_none() {
                                    let _ = attach(&manager, &mut attached, &events, true);
                                }
                                if let Some(current) = &attached {
                                    let session = &current.session;
                                    for command in batch.transport {
                                        let deadline = Instant::now() + Duration::from_millis(1200);
                                        let action = match command {
                                            TransportCommand::Toggle => {
                                                timeline_changed = true;
                                                session.TryTogglePlayPauseAsync().and_then(
                                                    |operation| {
                                                        await_operation(
                                                            operation,
                                                            deadline,
                                                            &|| true,
                                                        )
                                                    },
                                                )
                                            }
                                            TransportCommand::Previous => {
                                                refresh = true;
                                                cover_refresh_requested = true;
                                                next_cover = Instant::now();
                                                post_skip_recheck = Some(
                                                    Instant::now() + Duration::from_millis(180),
                                                );
                                                session.TrySkipPreviousAsync().and_then(
                                                    |operation| {
                                                        await_operation(
                                                            operation,
                                                            deadline,
                                                            &|| true,
                                                        )
                                                    },
                                                )
                                            }
                                            TransportCommand::Next => {
                                                refresh = true;
                                                cover_refresh_requested = true;
                                                next_cover = Instant::now();
                                                post_skip_recheck = Some(
                                                    Instant::now() + Duration::from_millis(180),
                                                );
                                                session.TrySkipNextAsync().and_then(|operation| {
                                                    await_operation(operation, deadline, &|| true)
                                                })
                                            }
                                            TransportCommand::Seek {
                                                fraction,
                                                generation,
                                            } => {
                                                let Some((target, start)) = state
                                                    .lock()
                                                    .ok()
                                                    .filter(|track| {
                                                        track.generation == generation
                                                            && track.can_seek
                                                    })
                                                    .map(|track| {
                                                        (
                                                            fraction.clamp(0., 1.) * track.duration,
                                                            track.seek_start,
                                                        )
                                                    })
                                                else {
                                                    continue;
                                                };
                                                let result = session
                                                    .TryChangePlaybackPositionAsync(
                                                        ((start + target) * 10_000_000.) as i64,
                                                    )
                                                    .and_then(|operation| {
                                                        await_operation(
                                                            operation,
                                                            deadline,
                                                            &|| true,
                                                        )
                                                    });
                                                if let Ok(mut track) = state.lock() {
                                                    track.finish_seek(
                                                        generation,
                                                        target,
                                                        matches!(result, Ok(true)),
                                                        Instant::now(),
                                                    );
                                                }
                                                timeline_changed = true;
                                                result
                                            }
                                        };
                                        if let Err(error) = action {
                                            session_recheck = true;
                                            refresh = true;
                                            if let Ok(mut data) = state.lock() {
                                                data.error = error.to_string();
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            if attached.is_none() {
                                session_recheck = true;
                                refresh = true;
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => {
                            detach(&mut attached);
                            cover_jobs.close();
                            fallback_jobs.close();
                            break;
                        }
                    }
                }
                Ok(())
            })();
            if let Err(e) = result
                && let Ok(mut data) = state.lock()
            {
                data.error = format!("Media Windows belum tersedia: {e}");
                notify(&gui);
            }
        });
        Self {
            snapshot,
            send,
            lyrics_enabled: enabled,
            cover_fallback_enabled: fallback_enabled,
            notify: target,
        }
    }
}
