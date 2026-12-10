use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use windows::{
    Foundation::TypedEventHandler,
    Media::Control::*,
    Storage::Streams::{DataReader, InputStreamOptions},
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::WinRT::*,
        UI::WindowsAndMessaging::{PostMessageW, WM_APP},
    },
};

mod cover;
mod session;
pub(crate) use cover::track_cover_key;
use cover::*;
#[derive(Clone, Default)]
pub struct Track {
    pub generation: u64,
    pub can_seek: bool,
    pub seek_start: f64,
    pub seek_feedback: Option<Instant>,
    pub source_app: String,
    pub album: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub position: f64,
    pub duration: f64,
    pub updated: Option<Instant>,
    pub playback_rate: Option<f64>,
    pub cover: Option<Arc<Vec<u8>>>,
    pub cover_revision: u64,
    pub cover_error: String,
    pub cover_attempts: u8,
    pub cover_failures: std::collections::VecDeque<String>,
    pub cover_source_url: Option<String>,
    pub palette: Option<[u32; 3]>,
    pub lyrics: Arc<Vec<crate::lyrics::Line>>,
    pub lyrics_loaded: bool,
    pub lyrics_retry: Option<Instant>,
    pub lyrics_status: crate::lyrics::Status,
    pub lyrics_started: Option<Instant>,
    pub lyrics_attempts: Vec<crate::lyrics::Attempt>,
    pub error: String,
    pub seek_guard: Option<(f64, Instant)>,
}

pub struct LyricFrame {
    pub active: Option<usize>,
    pub latest: Option<usize>,
    pub outgoing: Option<(usize, f32)>,
    pub entry: f32,
}

impl Track {
    fn finish_seek(&mut self, generation: u64, target: f64, accepted: bool, now: Instant) {
        if self.generation != generation {
            return;
        }
        if accepted {
            self.position = target;
            self.updated = Some(now);
            self.seek_guard = Some((target, now));
            self.seek_feedback = None;
        } else {
            self.seek_guard = None;
            self.seek_feedback = Some(now);
        }
    }

    fn clear_lyrics(&mut self) {
        self.lyrics = Arc::default();
        self.lyrics_loaded = false;
        self.lyrics_retry = None;
        self.lyrics_status = crate::lyrics::Status::Searching;
        self.lyrics_started = None;
        self.lyrics_attempts.clear();
    }

    pub fn lyrics_message(&self) -> &'static str {
        if self.title.is_empty() {
            return "";
        }
        crate::i18n::tr(crate::lyrics::status_message(
            self.lyrics_status,
            self.lyrics_started
                .map_or(Duration::ZERO, |at| at.elapsed()),
        ))
    }
    pub fn position_now(&self) -> f64 {
        let extra = if self.playing {
            self.updated
                .map(|t| t.elapsed().as_secs_f64())
                .unwrap_or(0.)
        } else {
            0.
        };
        (self.position + extra * self.playback_rate.unwrap_or(1.))
            .max(0.)
            .min(self.duration.max(0.))
    }
    pub fn lyric_index(&self) -> Option<usize> {
        self.lyric_index_at(self.position_now())
    }
    pub fn next_lyric_time(&self, index: usize) -> f64 {
        self.lyrics
            .get(index + 1)
            .map_or(self.duration, |line| line.at)
    }
    pub fn lyric_index_at(&self, at: f64) -> Option<usize> {
        let idx = self.lyrics.partition_point(|line| line.at <= at);
        let index = idx.checked_sub(1)?;
        let line = &self.lyrics[index];
        if at >= line.playback_end(self.next_lyric_time(index)) || line.text.is_empty() {
            None
        } else {
            Some(index)
        }
    }

    pub fn lyric_frame(&self, at: f64, animate: bool) -> LyricFrame {
        let started = self.lyrics.partition_point(|line| line.at <= at);
        let active = self.lyric_index_at(at);
        let latest = self.lyrics[..started]
            .iter()
            .rposition(|line| !line.text.is_empty());
        let mut frame = LyricFrame {
            active,
            latest,
            outgoing: None,
            entry: 1.,
        };
        if !animate {
            return frame;
        }

        let rate = self.playback_rate.unwrap_or(1.).max(0.01);
        let progress = |elapsed: f64, seconds: f64| {
            let t = (elapsed / (seconds * rate)).clamp(0., 1.) as f32;
            t * t * (3. - 2. * t)
        };
        if let Some(index) = active {
            frame.entry = progress(at - self.lyrics[index].at, 0.16);
        }
        let previous = match active {
            Some(index) if frame.entry < 1. => self.lyrics[..index]
                .iter()
                .rposition(|line| !line.text.is_empty()),
            Some(_) => None,
            None => latest,
        };
        if let Some(index) = previous {
            let end = self.lyrics[index].playback_end(self.next_lyric_time(index));
            let fade = progress(at - end, 0.18);
            if fade < 1. {
                frame.outgoing = Some((index, fade));
            }
        }
        frame
    }

    pub fn lyric_boundary_wait(&self, fallback: Duration) -> Duration {
        let position = self.position_now();
        let started = self.lyrics.partition_point(|line| line.at <= position);
        let mut boundary = self
            .lyrics
            .get(started)
            .map_or(f64::INFINITY, |line| line.at);
        if let Some(index) = started.checked_sub(1) {
            let line = &self.lyrics[index];
            let end = line.playback_end(self.next_lyric_time(index));
            if !line.text.is_empty() && end > position {
                boundary = boundary.min(end);
            }
        }
        let wait = (boundary - position) / self.playback_rate.unwrap_or(1.).max(0.01);
        Duration::from_secs_f64(wait.clamp(0.001, fallback.as_secs_f64()))
    }
}
pub enum Command {
    SessionChanged,
    Refresh,
    Playback,
    Timeline,
    LyricsChanged,
    CoverReady,
    Toggle,
    Previous,
    Next,
    Seek { fraction: f64, generation: u64 },
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum TransportCommand {
    Toggle,
    Previous,
    Next,
    Seek { fraction: f64, generation: u64 },
}
#[derive(Default)]
struct DrainedCommands {
    session_changed: bool,
    refresh: bool,
    playback: bool,
    timeline: bool,
    lyrics_changed: bool,
    transport: Vec<TransportCommand>,
}
impl DrainedCommands {
    fn push(&mut self, command: Command) {
        match command {
            Command::SessionChanged => self.session_changed = true,
            Command::Refresh => self.refresh = true,
            Command::Playback => self.playback = true,
            Command::Timeline => self.timeline = true,
            Command::LyricsChanged => self.lyrics_changed = true,
            Command::CoverReady => {}
            Command::Toggle => self.transport.push(TransportCommand::Toggle),
            Command::Previous => self.transport.push(TransportCommand::Previous),
            Command::Next => self.transport.push(TransportCommand::Next),
            Command::Seek {
                fraction,
                generation,
            } => {
                // Keep only the most recent scrub target so rapid drags never queue stale seeks.
                self.transport
                    .retain(|item| !matches!(item, TransportCommand::Seek { .. }));
                self.transport.push(TransportCommand::Seek {
                    fraction,
                    generation,
                });
            }
        }
    }
}
fn drain_commands(first: Command, receive: &mpsc::Receiver<Command>) -> DrainedCommands {
    let mut batch = DrainedCommands::default();
    batch.push(first);
    while let Ok(next) = receive.try_recv() {
        batch.push(next);
    }
    batch
}
struct PreviousCover {
    artist: String,
    album: String,
    bytes: Arc<Vec<u8>>,
}
fn is_likely_stale_cover(
    previous: Option<&PreviousCover>,
    artist: &str,
    album: &str,
    bytes: &[u8],
    since_change: Duration,
) -> bool {
    let Some(previous) = previous else {
        return false;
    };
    if since_change >= Duration::from_secs(3) || previous.bytes.as_slice() != bytes {
        return false;
    }
    let same_album = !album.is_empty() && album == previous.album;
    let same_artist_no_album = album.is_empty()
        && previous.album.is_empty()
        && !artist.is_empty()
        && artist == previous.artist;
    !(same_album || same_artist_no_album)
}
#[derive(Clone, Copy, Default)]
struct PreviousTimeline {
    duration: f64,
    position: f64,
    raw_updated: i64,
}
fn is_stale_timeline(
    previous: Option<PreviousTimeline>,
    incoming_duration: f64,
    incoming_position: f64,
    incoming_raw_updated: i64,
    since_change: Duration,
) -> bool {
    let Some(previous) = previous else {
        return false;
    };
    if since_change >= Duration::from_millis(1500) {
        return false;
    }
    if incoming_raw_updated != 0 && incoming_raw_updated == previous.raw_updated {
        return true;
    }
    previous.duration > 0.
        && (incoming_duration - previous.duration).abs() < 0.05
        && incoming_position > 5.
        && (incoming_position - previous.position).abs() < 3.
}
fn resolved_playing(
    status: GlobalSystemMediaTransportControlsSessionPlaybackStatus,
    was_playing: bool,
) -> bool {
    if status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Changing {
        was_playing
    } else {
        status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing
    }
}
fn session_active(
    session: &GlobalSystemMediaTransportControlsSession,
) -> Option<GlobalSystemMediaTransportControlsSessionPlaybackStatus> {
    let info = session.GetPlaybackInfo().ok()?;
    let status = info.PlaybackStatus().ok()?;
    (status != GlobalSystemMediaTransportControlsSessionPlaybackStatus::Closed
        && status != GlobalSystemMediaTransportControlsSessionPlaybackStatus::Stopped)
        .then_some(status)
}
fn select_session(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
) -> Option<GlobalSystemMediaTransportControlsSession> {
    let current = manager
        .GetCurrentSession()
        .ok()
        .and_then(|session| session_active(&session).map(|status| (session, status)));
    if let Some((session, status)) = current.as_ref()
        && (*status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing
            || *status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Changing)
    {
        return Some(session.clone());
    }
    let mut fallback = current.map(|(session, _)| session);
    if let Ok(sessions) = manager.GetSessions() {
        for session in sessions {
            let Some(status) = session_active(&session) else {
                continue;
            };
            if status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing
                || status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Changing
            {
                return Some(session);
            }
            if fallback.is_none() {
                fallback = Some(session);
            }
        }
    }
    fallback
}
pub struct Media {
    pub snapshot: Arc<Mutex<Track>>,
    pub send: mpsc::Sender<Command>,
    pub lyrics_enabled: Arc<AtomicBool>,
    pub cover_fallback_enabled: Arc<AtomicBool>,
    pub notify: Arc<AtomicUsize>,
}
pub fn notify(target: &AtomicUsize) {
    let handle = target.load(Ordering::Relaxed);
    if handle != 0 {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(handle as *mut _)),
                WM_APP + 9,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}
fn await_operation<T: windows::core::RuntimeType>(
    operation: windows_future::IAsyncOperation<T>,
    deadline: Instant,
    alive: &impl Fn() -> bool,
) -> windows::core::Result<T> {
    while operation.Status()?.0 == 0 {
        if !alive() || Instant::now() >= deadline {
            let _ = operation.Cancel();
            return Err(windows::core::Error::new(
                windows::core::HRESULT(0x800705B4u32 as i32),
                "Media request expired or was superseded",
            ));
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    if !alive() {
        return Err(windows::core::Error::new(
            windows::Win32::Foundation::E_ABORT,
            "Media request was superseded",
        ));
    }
    operation.GetResults()
}

fn lyric_request_due(data: &Track, requested: &Option<(String, f64)>, now: Instant) -> bool {
    let key = format!("{}|{}", data.title, data.artist);
    requested
        .as_ref()
        .is_none_or(|(old, duration)| old != &key || (data.duration - duration).abs() >= 2.)
        || data.lyrics_retry.is_some_and(|at| at <= now)
}

#[cfg(test)]
mod tests;
