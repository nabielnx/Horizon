//! Album art: thumbnail reading, cover worker, retry and cache.

use super::*;

pub(super) fn thumbnail_error(stage: &str, error: windows::core::Error) -> windows::core::Error {
    let (code, detail) = if error.code().is_ok() {
        (
            windows::Win32::Foundation::E_FAIL,
            "Player returned no thumbnail object".to_owned(),
        )
    } else {
        (error.code(), error.to_string())
    };
    windows::core::Error::new(code, format!("{stage}: {detail}"))
}

pub(super) fn read_thumbnail(
    props: &GlobalSystemMediaTransportControlsSessionMediaProperties,
    alive: &impl Fn() -> bool,
) -> windows::core::Result<(Arc<Vec<u8>>, [u32; 3])> {
    let deadline = Instant::now() + Duration::from_secs(4);
    let reference = props
        .Thumbnail()
        .map_err(|e| thumbnail_error("Thumbnail metadata", e))?;
    let operation = reference
        .OpenReadAsync()
        .map_err(|e| thumbnail_error("Open thumbnail", e))?;
    let stream = await_operation(operation, deadline, alive)
        .map_err(|e| thumbnail_error("Read thumbnail", e))?;
    let bytes = read_cover_stream(&windows::core::Interface::cast(&stream)?, deadline, alive);
    let _ = stream.Close();
    validated_thumbnail(bytes?).ok_or_else(|| {
        windows::core::Error::new(
            windows::Win32::Foundation::E_FAIL,
            "Empty or undecodable media thumbnail",
        )
    })
}

pub(super) fn read_cover_stream(
    stream: &windows::Storage::Streams::IRandomAccessStream,
    deadline: Instant,
    alive: &impl Fn() -> bool,
) -> windows::core::Result<Vec<u8>> {
    const LIMIT: usize = 25_000_000;
    let size = stream.Size().unwrap_or(0) as usize;
    if size > LIMIT {
        return Err(windows::core::Error::new(
            windows::Win32::Foundation::E_INVALIDARG,
            "Media thumbnail exceeds byte limit",
        ));
    }
    let input = stream.GetInputStreamAt(0)?;
    let reader = DataReader::CreateDataReader(&input)?;
    let result = (|| {
        reader.SetInputStreamOptions(InputStreamOptions::Partial)?;
        let mut bytes = Vec::with_capacity(size.min(512 * 1024));
        loop {
            // Some players expose a stream before a useful Size is known.
            // Read actual partial chunks, keeping both time and bytes bounded.
            let to_read = if size > 0 {
                if bytes.len() >= size {
                    break;
                }
                (size - bytes.len()).min(64 * 1024)
            } else {
                (LIMIT + 1 - bytes.len()).min(64 * 1024)
            };
            let loaded =
                await_operation(reader.LoadAsync(to_read as u32)?, deadline, alive)? as usize;
            if loaded == 0 {
                break;
            }
            if bytes.len() + loaded > LIMIT {
                return Err(windows::core::Error::new(
                    windows::Win32::Foundation::E_INVALIDARG,
                    "Media thumbnail exceeds byte limit",
                ));
            }
            let offset = bytes.len();
            bytes.resize(offset + loaded, 0);
            reader.ReadBytes(&mut bytes[offset..])?;
        }
        Ok(bytes)
    })();
    let _ = reader.Close();
    result
}

pub(crate) fn track_cover_key(track: &Track) -> String {
    format!(
        "{}|{}|{}|{}",
        track.source_app, track.title, track.artist, track.album
    )
}
pub(super) fn keep_last_track(state: &Mutex<Track>, source_app: &str) -> bool {
    let Ok(mut data) = state.lock() else {
        return false;
    };
    if data.source_app == source_app {
        return true;
    }
    *data = Track {
        generation: data.generation.wrapping_add(1),
        ..Track::default()
    };
    false
}
pub(super) fn same_song(data: &Track, source: &str, title: &str, artist: &str) -> bool {
    data.source_app == source && data.title == title && data.artist == artist
}
pub(super) fn remember_cover_failure(data: &mut Track, error: &str) {
    if data.cover_failures.len() >= 12 {
        data.cover_failures.pop_front();
    }
    data.cover_failures.push_back(format!(
        "{} / {} / {:.3}s | attempt {} | {} | {}",
        data.title.chars().take(128).collect::<String>(),
        data.album.chars().take(128).collect::<String>(),
        data.duration,
        data.cover_attempts,
        chrono::Local::now().format("%H:%M:%S"),
        error.chars().take(512).collect::<String>()
    ));
}
pub(super) fn apply_fallback(
    data: &mut Track,
    key: &str,
    art: crate::cover_fallback::Artwork,
) -> bool {
    if data.cover.is_some() || track_cover_key(data) != key {
        return false;
    }
    data.cover = Some(art.bytes);
    data.palette = Some(art.palette);
    data.cover_source_url = Some(art.link);
    data.cover_revision = data.cover_revision.wrapping_add(1);
    true
}
pub(super) struct CoverJob {
    pub(super) key: String,
    pub(super) generation: u64,
    pub(super) session: GlobalSystemMediaTransportControlsSession,
    pub(super) properties: Option<GlobalSystemMediaTransportControlsSessionMediaProperties>,
}
pub(super) struct CoverResult {
    pub(super) key: String,
    pub(super) generation: u64,
    pub(super) image: windows::core::Result<(Arc<Vec<u8>>, [u32; 3])>,
}
pub(super) struct CoverMailbox {
    pub(super) slot: Mutex<(Option<CoverJob>, bool)>,
    pub(super) wake: std::sync::Condvar,
}
impl CoverMailbox {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self {
            slot: Mutex::new((None, false)),
            wake: std::sync::Condvar::new(),
        })
    }
    pub(super) fn replace(&self, job: CoverJob) {
        if let Ok(mut guard) = self.slot.lock() {
            guard.0 = Some(job);
            self.wake.notify_one();
        }
    }
    pub(super) fn recv(&self) -> Option<CoverJob> {
        let mut guard = self.slot.lock().ok()?;
        loop {
            if let Some(job) = guard.0.take() {
                return Some(job);
            }
            if guard.1 {
                return None;
            }
            guard = self.wake.wait(guard).ok()?;
        }
    }
    pub(super) fn close(&self) {
        if let Ok(mut guard) = self.slot.lock() {
            guard.1 = true;
            self.wake.notify_all();
        }
    }
}
pub(super) fn cover_worker(
    state: Arc<Mutex<Track>>,
    wake: mpsc::Sender<Command>,
) -> (Arc<CoverMailbox>, mpsc::Receiver<CoverResult>) {
    let mailbox = CoverMailbox::new();
    let worker_box = mailbox.clone();
    let (results, completed) = mpsc::channel();
    std::thread::spawn(move || {
        if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
            return;
        }
        while let Some(job) = worker_box.recv() {
            let alive = || {
                state.lock().is_ok_and(|track| {
                    track.generation == job.generation && track_cover_key(&track) == job.key
                })
            };
            let image = (|| {
                if let Some(props) = job.properties.as_ref() {
                    return read_thumbnail(props, &alive);
                }
                let props = await_operation(
                    job.session.TryGetMediaPropertiesAsync()?,
                    Instant::now() + Duration::from_secs(2),
                    &alive,
                )?;
                let source = job.session.SourceAppUserModelId()?.to_string();
                let title = props.Title()?.to_string();
                let artist = props.Artist()?.to_string();
                let album = props.AlbumTitle().unwrap_or_default();
                if !state.lock().is_ok_and(|track| {
                    track.generation == job.generation
                        && same_song(&track, &source, &title, &artist)
                        && (album.is_empty()
                            || track.album.is_empty()
                            || album == track.album.as_str())
                }) {
                    return Err(windows::core::Error::new(
                        windows::Win32::Foundation::E_ABORT,
                        "Cover belongs to a newer track",
                    ));
                }
                read_thumbnail(&props, &alive)
            })();
            if results
                .send(CoverResult {
                    key: job.key,
                    generation: job.generation,
                    image,
                })
                .is_err()
            {
                break;
            }
            let _ = wake.send(Command::CoverReady);
        }
    });
    (mailbox, completed)
}

pub(super) fn validated_thumbnail(bytes: Vec<u8>) -> Option<(Arc<Vec<u8>>, [u32; 3])> {
    crate::artwork::palette(&bytes).map(|palette| (Arc::new(bytes), palette))
}

pub(super) fn cover_retry_delay(attempt: u8) -> std::time::Duration {
    std::time::Duration::from_millis(match attempt {
        0..=10 => 250,
        11..=20 => 1000,
        21..=35 => 2500,
        _ => 5000,
    })
}

pub(super) type CachedCover = (String, Arc<Vec<u8>>, Option<[u32; 3]>);

pub(super) fn cache_cover(cache: &mut std::collections::VecDeque<CachedCover>, entry: CachedCover) {
    const LIMIT: usize = 4 * 1024 * 1024;
    cache.retain(|(key, _, _)| key != &entry.0);
    if entry.1.len() > LIMIT {
        return;
    }
    while cache.len() >= 4
        || cache.iter().map(|(_, bytes, _)| bytes.len()).sum::<usize>() + entry.1.len() > LIMIT
    {
        cache.pop_front();
    }
    cache.push_back(entry);
}
