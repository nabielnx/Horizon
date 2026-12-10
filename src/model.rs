use chrono::{Local, Timelike};
use serde::{Deserialize, Serialize};
use std::{fs, io, path::PathBuf};

pub const ASSISTANT_OPACITY: usize = 9;
pub const MONITOR_OPACITY: usize = 10;
pub const OPACITY_SURFACES: usize = 11;
pub const OPACITY_SETTING_START: usize = 21;
pub const SETTINGS_COUNT: usize = OPACITY_SETTING_START + OPACITY_SURFACES;

fn deserialize_opacity_overrides<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<[Option<u8>; OPACITY_SURFACES], D::Error> {
    let values = Vec::<Option<u8>>::deserialize(deserializer)?;
    let mut overrides = [None; OPACITY_SURFACES];
    for (slot, value) in overrides.iter_mut().zip(values) {
        *slot = value;
    }
    Ok(overrides)
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(default)]
    pub design_revision: u32,
    pub width: i32,
    pub opacity: u8,
    #[serde(deserialize_with = "deserialize_opacity_overrides")]
    pub opacity_overrides: [Option<u8>; OPACITY_SURFACES],
    pub language: crate::i18n::Language,
    pub radius: i32,
    pub motion: bool,
    pub sound: bool,
    pub startup: bool,
    pub taskbar_layout: bool,
    pub dynamic_island: bool,
    pub monitor_in_compact: bool,
    pub cover_fallback: bool,
    pub theme: usize,
    pub album_colors: bool,
    pub show_lyrics: bool,
    pub spotify_client_id: String,
    pub ai_model: usize,
    pub ai_provider: usize,
    pub ai_models: [String; crate::assistant::PROVIDERS.len()],
    pub ai_endpoint: String,
    pub focus_minutes: u32,
    pub focus_break_minutes: u32,
    pub water_goal: u32,
    pub cup: u32,
    pub water_interval: u32,
    pub water_enabled: bool,
    pub water_start_hour: u8,
    pub water_end_hour: u8,
    pub event_lead_minutes: u32,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            design_revision: 2,
            width: 680,
            opacity: 255,
            opacity_overrides: [None; OPACITY_SURFACES],
            language: crate::i18n::Language::default(),
            radius: 21,
            motion: true,
            sound: true,
            startup: false,
            taskbar_layout: false,
            dynamic_island: false,
            monitor_in_compact: false,
            cover_fallback: false,
            theme: 0,
            album_colors: true,
            show_lyrics: true,
            spotify_client_id: String::new(),
            ai_model: 0,
            ai_provider: 0,
            ai_models: Default::default(),
            ai_endpoint: String::new(),
            focus_minutes: 25,
            focus_break_minutes: 5,
            water_goal: 2000,
            cup: 250,
            water_interval: 60,
            water_enabled: true,
            water_start_hour: 8,
            water_end_hour: 22,
            event_lead_minutes: 5,
        }
    }
}
impl Settings {
    pub fn adjust(&mut self, key: usize, delta: i32) -> Result<(), String> {
        match key {
            0 => self.width = self.width.saturating_add(delta),
            1 => {
                self.opacity = (self.opacity as i32 + delta).clamp(51, 255) as u8;
                self.opacity_overrides = [None; OPACITY_SURFACES];
            }
            2 => self.radius = self.radius.saturating_add(delta),
            3 => self.theme = (self.theme as i32 + delta).rem_euclid(3) as usize,
            4 => self.motion = !self.motion,
            5 => self.startup = !self.startup,
            6 => self.focus_minutes = (self.focus_minutes as i32 + delta).clamp(1, 180) as u32,
            7 => self.water_goal = (self.water_goal as i32 + delta).clamp(250, 10000) as u32,
            8 => self.cup = (self.cup as i32 + delta).clamp(50, 1000) as u32,
            9 => self.water_interval = (self.water_interval as i32 + delta).clamp(1, 240) as u32,
            10 => self.sound = !self.sound,
            11 => self.water_enabled = !self.water_enabled,
            12 => self.water_start_hour = (self.water_start_hour as i32 + delta).clamp(0, 23) as u8,
            13 => self.water_end_hour = (self.water_end_hour as i32 + delta).clamp(0, 23) as u8,
            14 => {
                self.event_lead_minutes =
                    (self.event_lead_minutes as i32 + delta).clamp(0, 60) as u32
            }
            15 => self.album_colors = !self.album_colors,
            16 => self.show_lyrics = !self.show_lyrics,
            17 => self.taskbar_layout = !self.taskbar_layout,
            18 => self.cover_fallback = !self.cover_fallback,
            19 => self.dynamic_island = delta > 0,
            20 => {
                self.language = if delta > 0 {
                    crate::i18n::Language::English
                } else {
                    crate::i18n::Language::Indonesian
                }
            }
            OPACITY_SETTING_START..SETTINGS_COUNT => {
                let surface = key - OPACITY_SETTING_START;
                self.opacity_overrides[surface] =
                    Some((self.opacity_for(surface) as i32 + delta).clamp(51, 255) as u8)
            }
            _ => return Err("Pengaturan tidak dikenal.".into()),
        }
        self.normalize();
        Ok(())
    }
    pub fn normalize(&mut self) {
        if ![3, 5, 10].contains(&self.focus_break_minutes) {
            self.focus_break_minutes = 5;
        }
        if self.design_revision == 0 {
            self.width = 591;
            self.design_revision = 1;
        }
        if self.design_revision == 1 {
            if self.width == 591 {
                self.width = 680;
            }
            self.design_revision = 2;
        }
        self.width = self.width.clamp(360, 680);
        self.ai_model = self.ai_model.min(1);
        self.ai_provider = self.ai_provider.min(crate::assistant::CUSTOM);
        self.opacity = self.opacity.max(51);
        for value in self.opacity_overrides.iter_mut().flatten() {
            *value = (*value).max(51);
        }
        self.radius = self.radius.clamp(8, 32);
        self.theme %= 3;
        self.focus_minutes = self.focus_minutes.clamp(1, 180);
        self.water_goal = self.water_goal.clamp(250, 10000);
        self.cup = self.cup.clamp(50, 1000);
        self.water_interval = self.water_interval.clamp(1, 240);
        self.water_start_hour = self.water_start_hour.min(23);
        self.water_end_hour = self.water_end_hour.min(23);
        self.event_lead_minutes = self.event_lead_minutes.min(60);
    }
}
impl Settings {
    pub fn opacity_for(&self, surface: usize) -> u8 {
        self.opacity_overrides
            .get(surface)
            .copied()
            .flatten()
            .unwrap_or(self.opacity)
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Task {
    pub text: String,
    pub done: bool,
    #[serde(default)]
    pub due: Option<i64>,
    #[serde(default)]
    pub notified: bool,
    #[serde(default)]
    pub priority: u8,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub workspace: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remind_minutes: Option<u32>,
    #[serde(default)]
    pub lead_notified: bool,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Event {
    pub title: String,
    pub at: i64,
    pub notified: bool,
    #[serde(default)]
    pub lead_minutes: Option<u32>,
    #[serde(default)]
    pub url: String,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct ShelfFile {
    pub path: String,
    pub name: String,
    pub size: u64,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Data {
    pub focus_history: std::collections::BTreeMap<String, u64>,
    pub focus: crate::focus::Session,
    pub reminders: crate::reminders::Queue,
    pub focus_remaining: Option<u64>,
    pub settings: Settings,
    pub tasks: Vec<Task>,
    #[serde(default)]
    pub task_workspaces: Vec<String>,
    pub events: Vec<Event>,
    pub water: u32,
    pub day: String,
    pub water_due: i64,
    pub favorites: Vec<String>,
    #[serde(default)]
    pub shelf_files: Vec<ShelfFile>,
}
impl Data {
    pub fn path() -> PathBuf {
        PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default())
            .join("Horizon")
            .join("data.json")
    }
    pub fn load(path: &std::path::Path) -> io::Result<Self> {
        let mut data: Self = if path.exists() {
            serde_json::from_slice(&fs::read(path)?).map_err(io::Error::other)?
        } else {
            Self::default()
        };
        data.settings.normalize();
        data.normalize_workspaces();
        data.focus.task = data.focus.task.filter(|&i| i < data.tasks.len());
        data.reset_day();
        Ok(data)
    }
    pub fn normalize_workspaces(&mut self) {
        let mut clean = Vec::new();
        for raw in std::mem::take(&mut self.task_workspaces) {
            let trimmed: String = raw.trim().chars().take(24).collect();
            if trimmed.is_empty()
                || trimmed.eq_ignore_ascii_case("utama")
                || trimmed.eq_ignore_ascii_case("general")
                || clean
                    .iter()
                    .any(|existing: &String| existing.eq_ignore_ascii_case(&trimmed))
            {
                continue;
            }
            if clean.len() < 16 {
                clean.push(trimmed);
            }
        }
        for task in &mut self.tasks {
            let trimmed: String = task.workspace.trim().chars().take(24).collect();
            if trimmed.is_empty()
                || trimmed.eq_ignore_ascii_case("utama")
                || trimmed.eq_ignore_ascii_case("general")
            {
                task.workspace.clear();
                continue;
            }
            if let Some(existing) = clean
                .iter()
                .find(|existing| existing.eq_ignore_ascii_case(&trimmed))
            {
                task.workspace.clone_from(existing);
            } else if clean.len() < 16 {
                clean.push(trimmed.clone());
                task.workspace = trimmed;
            } else {
                task.workspace.clear();
            }
        }
        self.task_workspaces = clean;
    }
    pub fn workspace_key(&self, index: usize) -> &str {
        index
            .checked_sub(1)
            .and_then(|i| self.task_workspaces.get(i))
            .map_or("", String::as_str)
    }
    pub fn workspace_task_indices(&self, index: usize) -> Vec<usize> {
        let key = self.workspace_key(index);
        self.tasks
            .iter()
            .enumerate()
            .filter(|(_, task)| task.workspace == key)
            .map(|(i, _)| i)
            .collect()
    }
    pub fn add_task_workspace(&mut self, raw: &str) -> Option<usize> {
        let trimmed: String = raw.trim().chars().take(24).collect();
        if trimmed.is_empty() {
            return None;
        }
        if trimmed.eq_ignore_ascii_case("utama") || trimmed.eq_ignore_ascii_case("general") {
            return Some(0);
        }
        if let Some(pos) = self
            .task_workspaces
            .iter()
            .position(|existing| existing.eq_ignore_ascii_case(&trimmed))
        {
            return Some(pos + 1);
        }
        if self.task_workspaces.len() >= 16 {
            return None;
        }
        self.task_workspaces.push(trimmed);
        Some(self.task_workspaces.len())
    }
    pub fn rename_task_workspace(&mut self, index: usize, raw: &str) -> Option<usize> {
        let pos = index.checked_sub(1)?;
        if pos >= self.task_workspaces.len() {
            return None;
        }
        let trimmed: String = raw.trim().chars().take(24).collect();
        if trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("utama")
            || trimmed.eq_ignore_ascii_case("general")
        {
            return None;
        }
        if self
            .task_workspaces
            .iter()
            .enumerate()
            .any(|(i, existing)| i != pos && existing.eq_ignore_ascii_case(&trimmed))
        {
            return None;
        }
        let old = std::mem::replace(&mut self.task_workspaces[pos], trimmed.clone());
        for task in &mut self.tasks {
            if task.workspace == old {
                task.workspace.clone_from(&trimmed);
            }
        }
        Some(index)
    }
    pub fn remove_task_workspace(&mut self, index: usize) -> bool {
        let Some(pos) = index.checked_sub(1) else {
            return false;
        };
        if pos >= self.task_workspaces.len() {
            return false;
        }
        let removed = self.task_workspaces.remove(pos);
        for task in &mut self.tasks {
            if task.workspace == removed {
                task.workspace.clear();
            }
        }
        true
    }
    pub fn reset_day(&mut self) {
        let today = Local::now().format("%Y-%m-%d").to_string();
        if self.day != today {
            self.day = today;
            self.water = 0;
        }
        if self.water_due == 0 {
            self.water_due = Local::now().timestamp() + self.settings.water_interval as i64 * 60;
        }
    }
    pub fn save(&self, path: &std::path::Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let temporary = path.with_extension("tmp");
        let bytes = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        use std::io::Write;
        let mut file = fs::File::create(&temporary)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        if path.exists() {
            fs::copy(path, path.with_extension("bak"))?;
        }
        // MoveFileEx provides replace semantics on Windows without deleting the original first.
        #[cfg(windows)]
        unsafe {
            use std::os::windows::ffi::OsStrExt;
            use windows::{
                Win32::Storage::FileSystem::{
                    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
                },
                core::PCWSTR,
            };
            let a: Vec<u16> = temporary.as_os_str().encode_wide().chain(Some(0)).collect();
            let b: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            MoveFileExW(
                PCWSTR(a.as_ptr()),
                PCWSTR(b.as_ptr()),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
            .map_err(io::Error::other)?;
        }
        Ok(())
    }
    pub fn water_tick(&mut self) -> bool {
        let now = Local::now();
        if self.settings.water_enabled
            && self.water < self.settings.water_goal
            && active_hours(
                now.hour() as u8,
                self.settings.water_start_hour,
                self.settings.water_end_hour,
            )
            && now.timestamp() >= self.water_due
        {
            self.water_due = now.timestamp() + self.settings.water_interval as i64 * 60;
            true
        } else {
            false
        }
    }
    pub fn add_shelf_file(&mut self, path: String) {
        let p = std::path::Path::new(&path);
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.clone());
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        if !self.shelf_files.iter().any(|f| f.path == path) {
            self.shelf_files.push(ShelfFile { path, name, size });
        }
    }
}
pub fn active_hours(hour: u8, start: u8, end: u8) -> bool {
    start == end
        || if start < end {
            hour >= start && hour < end
        } else {
            hour >= start || hour < end
        }
}
#[cfg(test)]
mod tests {
    #[test]
    fn taskbar_layout_is_opt_in_for_legacy_settings_and_persists() {
        let mut settings: super::Settings = serde_json::from_str("{}").unwrap();
        assert!(!settings.taskbar_layout);
        settings.adjust(17, 1).unwrap();
        let loaded: super::Settings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert!(loaded.taskbar_layout);
    }
    use super::*;
    #[test]
    fn bounds_are_safe() {
        let mut s = Settings {
            width: 1,
            water_interval: 0,
            theme: 99,
            ..Default::default()
        };
        s.normalize();
        assert_eq!(s.width, 360);
        assert_eq!(s.water_interval, 1);
        assert_eq!(s.theme, 0);
    }
    #[test]
    fn damaged_data_is_not_replaced() {
        let p = std::env::temp_dir().join(format!("horizon-corrupt-{}.json", std::process::id()));
        fs::write(&p, b"broken").expect("fixture");
        assert!(Data::load(&p).is_err());
        assert_eq!(fs::read(&p).expect("fixture"), b"broken");
        fs::remove_file(p).expect("cleanup");
    }
    #[test]
    fn data_round_trip() {
        let p = std::env::temp_dir().join(format!("horizon-roundtrip-{}.json", std::process::id()));
        let mut d = Data::default();
        d.reset_day();
        d.settings.water_interval = 1;
        d.tasks.push(Task {
            text: "Keep me".into(),
            done: false,
            due: Some(1_800_000_000),
            notified: false,
            priority: 0,
            workspace: String::new(),
            remind_minutes: Some(15),
            lead_notified: false,
        });
        d.save(&p).expect("save");
        let r = Data::load(&p).expect("load");
        assert_eq!(r.settings.water_interval, 1);
        assert_eq!(r.tasks[0].text, "Keep me");
        assert_eq!(r.tasks[0].remind_minutes, Some(15));
        fs::remove_file(p).expect("cleanup");
    }

    #[test]
    fn task_workspaces_isolate_deduplicate_and_safely_reassign_on_delete() {
        let mut d = Data::default();
        assert_eq!(d.add_task_workspace("  Utama "), Some(0));
        assert_eq!(d.add_task_workspace("Kuliah"), Some(1));
        assert_eq!(d.add_task_workspace("kuliah"), Some(1));
        assert_eq!(d.add_task_workspace("Kerja"), Some(2));
        assert_eq!(d.task_workspaces, vec!["Kuliah", "Kerja"]);

        d.tasks.push(Task {
            text: "Default item".into(),
            done: false,
            due: None,
            notified: false,
            priority: 0,
            workspace: String::new(),
            remind_minutes: None,
            lead_notified: false,
        });
        d.tasks.push(Task {
            text: "Bab 3".into(),
            done: false,
            due: None,
            notified: false,
            priority: 2,
            workspace: d.workspace_key(1).into(),
            remind_minutes: None,
            lead_notified: false,
        });
        d.tasks.push(Task {
            text: "PR review".into(),
            done: false,
            due: None,
            notified: false,
            priority: 1,
            workspace: d.workspace_key(2).into(),
            remind_minutes: None,
            lead_notified: false,
        });

        assert_eq!(d.workspace_task_indices(0), vec![0]);
        assert_eq!(d.workspace_task_indices(1), vec![1]);
        assert_eq!(d.workspace_task_indices(2), vec![2]);

        assert_eq!(d.rename_task_workspace(0, "Baru"), None);
        assert_eq!(d.rename_task_workspace(1, "kerja"), None);
        assert_eq!(d.rename_task_workspace(1, "Kampus"), Some(1));
        assert_eq!(d.task_workspaces, vec!["Kampus", "Kerja"]);
        assert_eq!(d.tasks[1].workspace, "Kampus");
        assert_eq!(d.workspace_task_indices(1), vec![1]);

        assert!(!d.remove_task_workspace(0));
        assert!(d.remove_task_workspace(1));
        assert_eq!(d.task_workspaces, vec!["Kerja"]);
        assert_eq!(d.tasks[1].workspace, "");
        assert_eq!(d.workspace_task_indices(0), vec![0, 1]);
        assert_eq!(d.workspace_task_indices(1), vec![2]);
    }
}
