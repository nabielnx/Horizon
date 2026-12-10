//! Dispatch of UI actions produced by hit testing.
use super::*;

pub(crate) unsafe fn action(hwnd: HWND, w: &mut Window, a: Action) {
    if matches!(
        a,
        Action::Focus | Action::Reset | Action::SetFocusMinutes(_)
    ) {
        record_focus(&mut w.shared.borrow_mut());
    }
    if let Some(hit) = w
        .hits
        .iter()
        .find(|h| {
            h.action == a
                && w.pointer.0 >= h.x
                && w.pointer.0 < h.x + h.w
                && w.pointer.1 >= h.y
                && w.pointer.1 < h.y + h.h
        })
        .or_else(|| w.hits.iter().find(|h| h.action == a))
        && let Some(canvas) = &w.canvas
    {
        let (scale, offset) = if w.settings {
            (1., 0.)
        } else {
            w.figma_transform()
        };
        canvas.pulse((
            ((hit.x as f32 - offset) / scale).round() as i32,
            hit.y,
            (hit.w as f32 / scale).round() as i32,
            hit.h,
        ));
    }
    if !w.settings
        && matches!(
            a,
            Action::Month(_)
                | Action::Today
                | Action::Date(_)
                | Action::AgendaPage(_)
                | Action::EventForm
                | Action::EditEvent(_)
                | Action::CancelEditEvent
                | Action::AddEvent
                | Action::DeleteEvent(_)
                | Action::Focus
                | Action::Reset
                | Action::SetFocusMinutes(_)
                | Action::DeleteTask(_)
                | Action::EditTask(_)
                | Action::AddTask
                | Action::TaskPriorityMenu
                | Action::SetTaskPriority(_)
                | Action::SelectTaskWorkspace(_)
                | Action::StartNewWorkspace
                | Action::StartRenameWorkspace(_)
                | Action::CancelTaskComposer
                | Action::DeleteTaskWorkspace(_)
                | Action::SelectShelfFile(_)
                | Action::ToggleShelfPreview(_)
                | Action::ShelfList
                | Action::RemoveShelfFile(_)
                | Action::ClearShelfFiles
        )
    {
        begin_transition(w, false, motion::CONTENT);
    }
    match a {
        Action::CoverSource => {
            let link = w.shared.borrow().media.as_ref().and_then(|m| {
                m.snapshot
                    .lock()
                    .ok()
                    .and_then(|t| t.cover_source_url.clone())
            });
            if let Some(link) = link {
                let _ = calendar::open_url(hwnd, &link);
            }
        }
        Action::Settings => {
            let _ = create(w.shared.clone(), true, w.offscreen);
        }
        Action::SettingsAt(page) => {
            if let Ok(dialog) = create(w.shared.clone(), true, w.offscreen) {
                let p = GetWindowLongPtrW(dialog, GWLP_USERDATA) as *mut Window;
                if !p.is_null() {
                    (*p).page = page;
                    (*p).focused = None;
                    sync_inputs(dialog, &mut *p);
                    let _ = InvalidateRect(Some(dialog), None, false);
                }
            }
        }
        Action::TestSound => {
            if w.shared.borrow().data.settings.sound && !w.offscreen {
                let _ = MessageBeep(MB_ICONASTERISK);
            }
            return;
        }
        Action::PetMascot => {
            w.companion.pet();
            return;
        }
        Action::Exit => {
            persist(w);
            let _ = PostMessageW(None, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        Action::Page(p) => {
            let order = |page| {
                if w.settings {
                    page
                } else {
                    figma_ui::sidebar_index(page)
                }
            };
            if w.page != p {
                let direction = if order(p) > order(w.page) { -1. } else { 1. };
                begin_transition(w, false, motion::PAGE);
                if let Some(overlay) = &mut w.overlay {
                    overlay.direction = direction;
                }
            }
            if w.page == 5 && p != 5 {
                w.preview_worker = None;
                if let Some(canvas) = &w.canvas {
                    canvas.release_preview();
                }
            }
            w.page = p;
            w.focus_task_menu = false;
            w.focus_task_offset = 0;
            w.focused = None;
            w.list_offset = 0;
            w.priority_open = false;
            w.deadline_open = false;
            w.task_composer = TaskComposer::Add;
            w.task_due = None;
            w.shelf_detail = false;
            w.tooltip.hide(hwnd);
            w.shelf_preview_open = false;
            if !w.settings {
                let max_scroll = sidebar_max_scroll(figma_ui::SIDEBAR_ICONS.len());
                let top = figma_ui::sidebar_index(p) as f32 * SIDEBAR_STEP;
                let viewport = sidebar_bottom() - SIDEBAR_TOP;
                w.sidebar_target_scroll = w
                    .sidebar_target_scroll
                    .clamp(top + SIDEBAR_ACTIVE - viewport, top)
                    .clamp(0., max_scroll);
                if !w.shared.borrow().data.settings.motion {
                    w.sidebar_scroll = w.sidebar_target_scroll;
                }
            }
        }
        Action::ToggleMonitorCompact => {
            let enabled = w.shared.borrow().data.settings.monitor_in_compact;
            w.shared.borrow_mut().data.settings.monitor_in_compact = !enabled;
            if !persist(w) {
                w.shared.borrow_mut().data.settings.monitor_in_compact = enabled;
            }
        }
        Action::OpenTaskManager if !w.offscreen => {
            w.monitor.notice = monitor::open_task_manager().is_err();
        }
        Action::OpenTaskManager => {}
        Action::SpotifySearchPanel => {
            if !w.settings && w.expanded && w.page == 0 {
                w.spotify_search
                    .restore(&w.shared.borrow().data.settings.spotify_client_id);
                w.set_spotify_search_open(!w.spotify_search.open);
                sync_inputs(hwnd, w);
            }
            let _ = InvalidateRect(Some(hwnd), None, false);
            return;
        }
        Action::SpotifySearchSubmit
        | Action::SpotifySearchWeb
        | Action::SpotifySearchSetup
        | Action::SpotifySearchPlay(_)
        | Action::SpotifySearchLink(_)
        | Action::SpotifySearchScroll(_)
        | Action::SpotifySearchDisconnect
        | Action::SpotifySearchCopyRedirect
        | Action::SpotifySearchHelp => {
            if !w.settings && w.expanded && w.page == 0 && w.spotify_search.open {
                spotify_search_action(hwnd, w, a);
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            return;
        }
        Action::AiVoice if !w.settings && w.page == assistant::PAGE && !w.offscreen => {
            if w.ai_input_visible && !w.assistant.waiting() && w.assistant.dictation.is_none() {
                match assistant_voice::start(hwnd) {
                    Ok(dictation) => {
                        w.assistant.dictation = Some(dictation);
                        w.assistant.notice = "";
                    }
                    Err(_) => w.assistant.notice = "Dikte belum bisa dimulai.",
                }
                w.assistant.scroll_to_end = true;
            }
        }
        Action::AiHistory if !w.settings && w.page == assistant::PAGE => {
            w.assistant.history_open = !w.assistant.history_open;
            w.assistant.history_offset = 0;
        }
        Action::AiOpenChat(index) if !w.settings && w.page == assistant::PAGE => {
            if w.assistant.open_chat(index) && !w.ai_input.is_invalid() {
                let _ = SetWindowTextW(w.ai_input, w!(""));
            }
        }
        Action::AiDeleteChat(index) if !w.settings && w.page == assistant::PAGE => {
            if !w.assistant.waiting()
                && w.assistant
                    .chats
                    .as_ref()
                    .is_some_and(|chats| index < chats.len())
            {
                let selected = w.assistant.selected_chat;
                w.assistant.chats.as_mut().unwrap().remove(index);
                if selected == Some(index) {
                    w.assistant.clear_chat();
                    w.assistant.history_open = true;
                    let _ = SetWindowTextW(w.ai_input, w!(""));
                } else if let Some(selected) = selected.filter(|selected| *selected > index) {
                    w.assistant.selected_chat = Some(selected - 1);
                }
                let path = w
                    .shared
                    .borrow()
                    .store
                    .with_file_name("assistant-chats.json");
                w.assistant.save_history(&path);
            }
        }
        Action::AiSend if !w.settings && w.page == assistant::PAGE => {
            if w.offscreen
                || w.assistant.waiting()
                || w.assistant.dictation.is_some()
                || w.ai_input.is_invalid()
            {
                return;
            }
            let prompt = text_input(w.ai_input);
            let prompt = prompt.trim();
            if prompt.is_empty() && w.assistant.attachment_name().is_none() {
                return;
            }
            w.assistant.history_open = false;
            let prompt = if prompt.is_empty() {
                i18n::tr("Jelaskan lampiran ini.")
            } else {
                prompt
            };
            let settings = w.shared.borrow().data.settings.clone();
            match w.assistant.start(prompt.to_owned(), &settings, hwnd) {
                Ok(()) => {
                    let _ = SetWindowTextW(w.ai_input, w!(""));
                }
                Err(message) => w.assistant.notice = message,
            }
        }
        Action::AiAttach if !w.settings && w.page == assistant::PAGE => {
            if !w.offscreen && !w.assistant.waiting() {
                w.assistant.choosing_file = true;
                let files = assistant_ui::choose_files(hwnd);
                w.assistant.choosing_file = false;
                if !files.is_empty() {
                    w.assistant
                        .attach(files.into_iter().map(assistant::Attachment::File));
                }
            }
        }
        Action::AiFromShelf(index) if !w.settings && w.page == 5 && !w.assistant.waiting() => {
            let path = w
                .shared
                .borrow()
                .data
                .shelf_files
                .get(index)
                .map(|file| std::path::PathBuf::from(&file.path));
            if let Some(path) = path.filter(|path| assistant::supports_file(path)) {
                w.assistant.attach([assistant::Attachment::File(path)]);
                action(hwnd, w, Action::Page(assistant::PAGE));
                return;
            }
        }
        Action::AiDetach(index) if !w.assistant.waiting() => {
            if index < w.assistant.attachments.len() {
                w.assistant.attachments.remove(index);
                w.assistant.attachment_revision = w.assistant.attachment_revision.wrapping_add(1);
            }
        }
        Action::AiScrollAttachments(delta) => {
            w.assistant.attachment_offset = w
                .assistant
                .attachment_offset
                .saturating_add_signed(delta as isize);
        }
        Action::AiClear => {
            if !w.assistant.waiting() && w.assistant.dictation.is_none() {
                w.assistant.clear_chat();
                let _ = SetWindowTextW(w.ai_input, w!(""));
            }
        }
        Action::AiCopy => {
            if let Some(answer) = &w.assistant.latest {
                copy_to_clipboard(&answer.reply);
            }
        }
        Action::AiAddTask if !w.settings && w.page == assistant::PAGE => {
            let task = w
                .assistant
                .latest
                .as_ref()
                .and_then(|answer| answer.task.clone());
            if let Some(text) = task {
                let mut state = w.shared.borrow_mut();
                let workspace = state.data.workspace_key(w.task_workspace).to_owned();
                state.data.tasks.push(Task {
                    text,
                    done: false,
                    due: None,
                    notified: false,
                    priority: 0,
                    workspace,
                    remind_minutes: None,
                    lead_notified: false,
                });
                drop(state);
                if persist(w) {
                    w.assistant.mark_task_saved();
                    let path = w
                        .shared
                        .borrow()
                        .store
                        .with_file_name("assistant-chats.json");
                    w.assistant.save_history(&path);
                    w.assistant.notice = "Tugas ditambahkan.";
                } else {
                    w.shared.borrow_mut().data.tasks.pop();
                    w.assistant.notice = "Tugas belum tersimpan.";
                }
            }
        }
        Action::AiSaveKey | Action::AiDeleteKey
            if w.settings && w.page == assistant::SETTINGS_PAGE =>
        {
            if w.offscreen || w.ai_input.is_invalid() || w.ai_model_input.is_invalid() {
                return;
            }
            let save = a == Action::AiSaveKey;
            let previous = w.shared.borrow().data.settings.clone();
            let mut next = previous.clone();
            let key = text_input(w.ai_input);
            let result = (|| {
                if save {
                    let model = text_input(w.ai_model_input);
                    next.ai_models[next.ai_provider] = model.trim().to_owned();
                    if next.ai_provider == assistant::CUSTOM {
                        next.ai_endpoint = text_input(w.ai_url_input).trim().to_owned();
                    }
                    assistant::Connection::new(&next)?;
                }
                let target = assistant::Connection::credential(&next)
                    .ok_or("Masukkan URL dasar HTTPS yang valid.")?;
                if !save {
                    assistant::delete_key(&target)?;
                } else {
                    if !key.trim().is_empty() {
                        assistant::save_key(&target, &key)?;
                    }
                    w.shared.borrow_mut().data.settings = next;
                    if !persist(w) {
                        w.shared.borrow_mut().data.settings = previous;
                        return Err("Konfigurasi AI belum tersimpan.");
                    }
                }
                Ok(())
            })();
            match result {
                Ok(()) => {
                    let _ = SetWindowTextW(w.ai_input, w!(""));
                    w.assistant.configured = None;
                    w.assistant.notice = if save {
                        "Konfigurasi AI tersimpan."
                    } else {
                        "API key dihapus."
                    };
                    let root = w.shared.borrow().notch;
                    if !root.is_invalid() {
                        let _ =
                            PostMessageW(Some(root), assistant::READY + 1, WPARAM(0), LPARAM(0));
                    }
                }
                Err(message) => w.assistant.notice = message,
            }
        }
        Action::AiProvider(provider)
            if w.settings
                && w.page == assistant::SETTINGS_PAGE
                && provider < assistant::PROVIDERS.len() =>
        {
            let previous = w.shared.borrow().data.settings.ai_provider;
            if previous != provider {
                w.shared.borrow_mut().data.settings.ai_provider = provider;
                if !persist(w) {
                    w.shared.borrow_mut().data.settings.ai_provider = previous;
                    w.assistant.notice = "Konfigurasi AI belum tersimpan.";
                } else {
                    w.assistant.notice = "";
                    w.assistant.configured = None;
                    assistant_ui::refresh_provider(w);
                    let root = w.shared.borrow().notch;
                    if !root.is_invalid() {
                        let _ =
                            PostMessageW(Some(root), assistant::READY + 1, WPARAM(0), LPARAM(0));
                    }
                }
            }
        }
        Action::AiSend
        | Action::AiVoice
        | Action::AiHistory
        | Action::AiOpenChat(_)
        | Action::AiDeleteChat(_)
        | Action::AiAttach
        | Action::AiFromShelf(_)
        | Action::AiDetach(_)
        | Action::AiAddTask
        | Action::AiSaveKey
        | Action::AiDeleteKey
        | Action::AiProvider(_) => return,
        Action::Month(delta) => w.calendar.move_month(delta),
        Action::CalendarAgenda => w.calendar.target_scroll = 202.,
        Action::AgendaPage(delta) => {
            let count = w
                .shared
                .borrow()
                .data
                .events
                .iter()
                .filter(|event| {
                    Local
                        .timestamp_opt(event.at, 0)
                        .single()
                        .is_some_and(|date| date.date_naive() == w.calendar.selected)
                })
                .count();
            w.calendar.agenda_offset = if delta < 0 {
                w.calendar.agenda_offset.saturating_sub(AGENDA_PAGE_SIZE)
            } else {
                (w.calendar.agenda_offset + AGENDA_PAGE_SIZE)
                    .min(count.saturating_sub(1) / AGENDA_PAGE_SIZE * AGENDA_PAGE_SIZE)
            };
        }
        Action::Date(day) => {
            if let Some(date) = chrono::NaiveDate::from_num_days_from_ce_opt(day) {
                w.calendar.select(date);
                if w.calendar.editing.is_some() {
                    w.calendar.editing = None;
                    let _ = SetWindowTextW(w.event_inputs[0], w!(""));
                    let _ = SetWindowTextW(w.event_inputs[1], w!(""));
                    let lead = w
                        .shared
                        .borrow()
                        .data
                        .settings
                        .event_lead_minutes
                        .to_string();
                    let _ = SetWindowTextW(w.event_inputs[2], &HSTRING::from(lead));
                    let _ = SetWindowTextW(w.event_inputs[3], w!(""));
                    w.calendar.status.clear();
                }
            }
        }
        Action::Today => {
            w.calendar = calendar::Calendar::default();
        }
        Action::EventForm => {
            if w.calendar.editing.is_some() {
                w.calendar.editing = None;
                let _ = SetWindowTextW(w.event_inputs[0], w!(""));
                let _ = SetWindowTextW(w.event_inputs[1], w!(""));
                let lead = w
                    .shared
                    .borrow()
                    .data
                    .settings
                    .event_lead_minutes
                    .to_string();
                let _ = SetWindowTextW(w.event_inputs[2], &HSTRING::from(lead));
                let _ = SetWindowTextW(w.event_inputs[3], w!(""));
                w.calendar.status.clear();
                w.calendar.form = true;
                w.calendar.target_scroll = (w.calendar.form_y - 26.).max(0.);
            } else {
                w.calendar.form = !w.calendar.form;
                if w.calendar.form {
                    let lead = w
                        .shared
                        .borrow()
                        .data
                        .settings
                        .event_lead_minutes
                        .to_string();
                    let _ = SetWindowTextW(w.event_inputs[2], &HSTRING::from(lead));
                    w.calendar.target_scroll = (w.calendar.form_y - 26.).max(0.);
                } else {
                    w.calendar.target_scroll = 0.;
                }
            }
        }
        Action::EditEvent(index) => {
            let state = w.shared.borrow();
            if let Some(event) = state.data.events.get(index) {
                let _ = SetWindowTextW(w.event_inputs[0], &HSTRING::from(&event.title));
                let time_str = Local
                    .timestamp_opt(event.at, 0)
                    .single()
                    .map(|d| d.format("%H:%M").to_string())
                    .unwrap_or_default();
                let _ = SetWindowTextW(w.event_inputs[1], &HSTRING::from(time_str));
                let lead = event
                    .lead_minutes
                    .unwrap_or(state.data.settings.event_lead_minutes)
                    .to_string();
                let _ = SetWindowTextW(w.event_inputs[2], &HSTRING::from(lead));
                let _ = SetWindowTextW(w.event_inputs[3], &HSTRING::from(&event.url));
                drop(state);
                w.calendar.editing = Some(index);
                w.calendar.form = true;
                w.calendar.status = "Ubah detail acara lalu klik Perbarui acara.".into();
                w.calendar.target_scroll = (w.calendar.form_y - 26.).max(0.);
            }
        }
        Action::CancelEditEvent => {
            w.calendar.form = false;
            w.calendar.target_scroll = 0.;
            w.calendar.editing = None;
            let _ = SetWindowTextW(w.event_inputs[0], w!(""));
            let _ = SetWindowTextW(w.event_inputs[1], w!(""));
            let lead = w
                .shared
                .borrow()
                .data
                .settings
                .event_lead_minutes
                .to_string();
            let _ = SetWindowTextW(w.event_inputs[2], &HSTRING::from(lead));
            let _ = SetWindowTextW(w.event_inputs[3], w!(""));
            w.calendar.status.clear();
        }
        Action::DeleteEvent(index) => {
            let mut state = w.shared.borrow_mut();
            if index < state.data.events.len() {
                state.data.events.remove(index);
                drop(state);
                if let Some(editing_idx) = w.calendar.editing {
                    if editing_idx == index {
                        w.calendar.editing = None;
                        let _ = SetWindowTextW(w.event_inputs[0], w!(""));
                        let _ = SetWindowTextW(w.event_inputs[1], w!(""));
                        let lead = w
                            .shared
                            .borrow()
                            .data
                            .settings
                            .event_lead_minutes
                            .to_string();
                        let _ = SetWindowTextW(w.event_inputs[2], &HSTRING::from(lead));
                        let _ = SetWindowTextW(w.event_inputs[3], w!(""));
                        w.calendar.status.clear();
                    } else if index < editing_idx {
                        w.calendar.editing = Some(editing_idx - 1);
                    }
                }
                let _ = persist(w);
            }
        }
        Action::EventLink(index) => {
            if index == 999 {
                if let Some(url) = w.shared.borrow().alert.as_ref().map(|a| a.url.clone())
                    && !w.offscreen
                    && !url.is_empty()
                {
                    let _ = calendar::open_url(hwnd, &url);
                }
                return;
            }
            let state = w.shared.borrow();
            if let Some(event) = state.data.events.get(index)
                && !w.offscreen
                && !calendar::open_url(hwnd, &event.url)
            {
                w.calendar.status = "Link belum bisa dibuka.".into();
            }
        }
        Action::Focus => {
            w.focus_task_menu = false;
            let mut s = w.shared.borrow_mut();
            if let Some(message) = focus::complete_if_due(&mut s) {
                focus::notify_completion(&mut s, message, w.expanded && w.page == 1);
                if s.data.settings.sound && !w.offscreen {
                    let _ = MessageBeep(MB_OK);
                }
            } else if s.running.is_some() {
                s.focus_left = remaining(&s);
                s.running = None;
                s.focus_accounted = None;
            } else if focus::finished(s.data.focus.phase) || s.focus_left == 0 {
                focus::begin(&mut s, focus::Phase::Work);
            } else {
                s.running = Some(Instant::now());
            }
        }
        Action::FocusTaskMenu => {
            if focus::can_configure(&w.shared.borrow()) {
                w.focus_task_menu = !w.focus_task_menu;
                w.focus_task_offset = 0;
                w.focused = None;
            }
        }
        Action::FocusTaskScroll(delta) => {
            if w.focus_task_menu {
                let count = w
                    .shared
                    .borrow()
                    .data
                    .tasks
                    .iter()
                    .filter(|task| !task.done)
                    .count();
                w.focus_task_offset = w
                    .focus_task_offset
                    .saturating_add_signed(delta as isize)
                    .min(count.saturating_sub(3));
                w.focused = None;
            }
        }
        Action::FocusTask(index) => {
            let mut s = w.shared.borrow_mut();
            if focus::can_configure(&s)
                && index.is_none_or(|i| s.data.tasks.get(i).is_some_and(|task| !task.done))
            {
                s.data.focus.task = index;
            }
            w.focus_task_menu = false;
            w.focused = None;
        }
        Action::SetBreakMinutes(minutes) => {
            let mut s = w.shared.borrow_mut();
            if focus::can_configure(&s) && [3, 5, 10].contains(&minutes) {
                s.data.settings.focus_break_minutes = minutes;
            }
        }
        Action::StartFocusBreak | Action::ExtendFocus => {
            let mut s = w.shared.borrow_mut();
            if s.data.focus.phase == focus::Phase::Finished {
                let phase = if a == Action::StartFocusBreak {
                    focus::Phase::Break
                } else {
                    focus::Phase::Extension
                };
                focus::begin(&mut s, phase);
            }
        }
        Action::FinishFocusTask => {
            let index = {
                let mut s = w.shared.borrow_mut();
                if s.data.focus.phase == focus::Phase::Finished {
                    s.data
                        .focus
                        .task
                        .filter(|&i| s.data.tasks.get(i).is_some_and(|task| !task.done))
                        .inspect(|&i| s.data.tasks[i].done = true)
                } else {
                    None
                }
            };
            if let Some(index) = index
                && !persist(w)
            {
                w.shared.borrow_mut().data.tasks[index].done = false;
            }
        }
        Action::Seek | Action::SpotifyVolume => return,
        Action::SpotifyMute => {
            if let Some(volume) = &w.shared.borrow().spotify_volume {
                volume.toggle_mute();
            }
        }
        Action::Favorite => {
            let mut s = w.shared.borrow_mut();
            let track = s
                .media
                .as_ref()
                .and_then(|m| m.snapshot.lock().ok().map(|t| t.clone()))
                .unwrap_or_default();
            if !track.title.is_empty() {
                let key = format!("{}|{}", track.title, track.artist);
                if let Some(pos) = s.data.favorites.iter().position(|f| f == &key) {
                    s.data.favorites.remove(pos);
                } else {
                    s.data.favorites.push(key);
                }
                let _ = s.data.save(&s.store);
            }
        }
        Action::Media(command) => {
            if let Some(m) = &w.shared.borrow().media {
                let _ = m.send.send(match command {
                    1 => media::Command::Previous,
                    2 => media::Command::Next,
                    _ => media::Command::Toggle,
                });
            }
        }
        Action::Reset => {
            w.compact_activity.reset_focus();
            w.focus_task_menu = false;
            let mut s = w.shared.borrow_mut();
            focus::reset(&mut s);
        }
        Action::Drink => {
            let mut s = w.shared.borrow_mut();
            s.data.water = s.data.water.saturating_add(s.data.settings.cup);
            s.data.water_due =
                Local::now().timestamp() + s.data.settings.water_interval as i64 * 60;
            s.clear_water_alerts();
            w.feedback = Some((3, Instant::now()));
        }
        Action::DrinkAmount(amt) => {
            let mut s = w.shared.borrow_mut();
            s.data.water = s.data.water.saturating_add(amt);
            s.data.water_due =
                Local::now().timestamp() + s.data.settings.water_interval as i64 * 60;
            s.clear_water_alerts();
            w.feedback = Some((3, Instant::now()));
        }
        Action::SubtractWater(amt) => {
            let mut s = w.shared.borrow_mut();
            s.data.water = s.data.water.saturating_sub(amt);
            w.feedback = Some((3, Instant::now()));
        }
        Action::ResetWater => {
            let mut s = w.shared.borrow_mut();
            s.data.water = 0;
            s.clear_water_alerts();
            w.feedback = Some((3, Instant::now()));
        }
        Action::SetFocusMinutes(minutes) => {
            w.compact_activity.reset_focus();
            let mut s = w.shared.borrow_mut();
            if focus::can_configure(&s) {
                s.data.settings.focus_minutes = minutes;
                focus::reset(&mut s);
            }
        }
        Action::DismissAlert => {
            w.shared.borrow_mut().dismiss_alert();
            persist(w);
        }
        Action::OpenAlert => {
            let has_music = w
                .shared
                .borrow()
                .media
                .as_ref()
                .is_some_and(|m| m.snapshot.lock().is_ok_and(|s| s.playing));
            let default_page = if has_music { 0 } else { 2 };
            let (page, alert_ws) = w
                .shared
                .borrow()
                .alert
                .as_ref()
                .map(|a| (a.page, a.workspace.clone()))
                .unwrap_or((default_page, String::new()));
            w.page = page;
            if page == 4 {
                w.task_composer = TaskComposer::Add;
                w.deadline_open = false;
                w.priority_open = false;
                w.list_offset = 0;
                if alert_ws.is_empty() {
                    w.task_workspace = 0;
                } else if let Some(pos) = w
                    .shared
                    .borrow()
                    .data
                    .task_workspaces
                    .iter()
                    .position(|ws| ws == &alert_ws)
                {
                    w.task_workspace = pos + 1;
                }
                w.workspace_reveal = true;
            }
            w.shared.borrow_mut().dismiss_alert();
            persist(w);
            w.expanded = true;
            set_mode(w, shell_policy::Mode::Expanded);
            animate(hwnd, w);
            apply_frame(hwnd, w);
        }
        Action::DeleteTask(i) => {
            let mut s = w.shared.borrow_mut();
            if i < s.data.tasks.len() {
                s.data.tasks.remove(i);
                focus::task_deleted(&mut s.data.focus, i);
            }
            let count = s.data.workspace_task_indices(w.task_workspace).len();
            drop(s);
            if let TaskComposer::EditTask(edit_idx) = w.task_composer {
                if edit_idx == i {
                    w.task_composer = TaskComposer::Add;
                    w.task_due = None;
                    w.deadline_open = false;
                    let _ = SetWindowTextW(w.input, w!(""));
                    sync_inputs(hwnd, w);
                } else if i < edit_idx {
                    w.task_composer = TaskComposer::EditTask(edit_idx - 1);
                }
            }
            w.list_offset = w.list_offset.min(count.saturating_sub(4));
        }
        Action::PickShelfFiles => {
            if !w.offscreen {
                let paths = shelf::ui::choose_files(hwnd);
                if !paths.is_empty() {
                    let mut s = w.shared.borrow_mut();
                    for path in paths {
                        s.data.add_shelf_file(path.to_string_lossy().into_owned());
                    }
                    let count = s.data.shelf_files.len();
                    s.status = "Siap".into();
                    drop(s);
                    if count > 0 {
                        w.shelf_selected = count - 1;
                        w.list_offset = count.saturating_sub(4);
                        w.shelf_preview_open = false;
                    }
                    w.feedback = Some((5, Instant::now()));
                }
            }
        }
        Action::RemoveShelfFile(i) => {
            w.shelf_preview_open = false;
            let mut s = w.shared.borrow_mut();
            if i < s.data.shelf_files.len() {
                s.data.shelf_files.remove(i);
            }
            drop(s);
            let count = w.shared.borrow().data.shelf_files.len();
            w.list_offset = w.list_offset.min(count.saturating_sub(4));
            w.shelf_selected = w.shelf_selected.min(count.saturating_sub(1));
        }
        Action::ClearShelfFiles => {
            w.shelf_detail = false;
            w.shelf_preview_open = false;
            w.shared.borrow_mut().data.shelf_files.clear();
            w.list_offset = 0;
            w.shelf_selected = 0;
        }
        Action::OpenShelfFile(i) => {
            let state = w.shared.borrow();
            if let Some(f) = state.data.shelf_files.get(i) {
                let path = f.path.clone();
                drop(state);
                if !w.offscreen && !calendar::open_file(hwnd, &path) {
                    w.shared.borrow_mut().status = "Berkas tidak tersedia".into();
                }
            }
        }
        Action::SelectShelfFile(i) => {
            if w.shelf_selected != i {
                w.shelf_preview_open = false;
            }
            w.shelf_selected = i;
            w.shelf_detail = w.shared.borrow().data.settings.width < 488;
            w.shared.borrow_mut().status = "Siap".into();
        }
        Action::ToggleShelfPreview(i) => {
            if w.expanded
                && w.page == 5
                && w.shared
                    .borrow()
                    .data
                    .shelf_files
                    .get(i)
                    .is_some_and(|file| shelf::supports_preview(&file.path))
            {
                w.shelf_preview_open = !w.shelf_preview_open;
            }
        }
        Action::ShelfList => {
            w.shelf_detail = false;
            w.shelf_preview_open = false;
        }
        Action::OpenFileFolder(i) => {
            let state = w.shared.borrow();
            if let Some(f) = state.data.shelf_files.get(i) {
                let path = f.path.clone();
                drop(state);
                let _ = std::process::Command::new("explorer")
                    .arg(format!("/select,\"{path}\""))
                    .spawn();
            }
        }
        Action::CopyFilePath(i) => {
            let state = w.shared.borrow();
            if let Some(f) = state.data.shelf_files.get(i) {
                let path = f.path.clone();
                drop(state);
                copy_to_clipboard(&path);
            }
        }
        Action::ToggleTask(i) => {
            let mut s = w.shared.borrow_mut();
            let configurable = focus::can_configure(&s);
            if let Some(t) = s.data.tasks.get_mut(i) {
                t.done = !t.done;
                if t.done && configurable && s.data.focus.task == Some(i) {
                    s.data.focus.task = None;
                }
            }
            w.feedback = Some((4, Instant::now()));
        }
        Action::TaskPriorityMenu => {
            let keyboard = w.focused.is_some();
            w.deadline_open = false;
            w.priority_open = !w.priority_open;
            w.focused = if keyboard && w.priority_open {
                Some(match w.task_priority {
                    1 => 0,
                    2 => 2,
                    _ => 1,
                })
            } else {
                None
            };
        }
        Action::SetTaskPriority(p) => {
            w.task_priority = p;
            w.priority_open = false;
            w.focused = None;
        }
        Action::TaskDeadlineMenu => {
            w.deadline_open = !w.deadline_open;
            w.priority_open = false;
            w.focused = None;
            if w.deadline_open {
                use chrono::Datelike;
                w.deadline_tab = 0;
                let anchor = w
                    .task_due
                    .and_then(|ts| Local.timestamp_opt(ts, 0).single())
                    .map(|dt| dt.date_naive())
                    .unwrap_or_else(|| Local::now().date_naive());
                if let Some(first) = anchor.with_day(1) {
                    w.deadline_month = first;
                }
            }
        }
        Action::TaskDeadlineMonth(delta) => {
            use chrono::Datelike;
            let next = if delta < 0 {
                w.deadline_month
                    .checked_sub_months(chrono::Months::new(delta.unsigned_abs()))
            } else {
                w.deadline_month
                    .checked_add_months(chrono::Months::new(delta as u32))
            };
            if let Some(month) = next.filter(|d| (1900..=9998).contains(&d.year())) {
                w.deadline_month = month;
            }
        }
        Action::PickTaskDeadlineDate(days_ce) => {
            use chrono::Datelike;
            if let Some(date) = chrono::NaiveDate::from_num_days_from_ce_opt(days_ce) {
                let now = Local::now();
                let today = now.date_naive();
                if date >= today {
                    let time = w
                        .task_due
                        .and_then(|ts| Local.timestamp_opt(ts, 0).single())
                        .map(|dt| dt.time())
                        .unwrap_or_else(|| {
                            if date == today {
                                Local
                                    .timestamp_opt(default_deadline_ts(now.timestamp()), 0)
                                    .single()
                                    .map_or_else(
                                        || chrono::NaiveTime::from_hms_opt(23, 59, 0).unwrap(),
                                        |dt| dt.time(),
                                    )
                            } else {
                                chrono::NaiveTime::from_hms_opt(9, 0, 0).unwrap()
                            }
                        });
                    let chosen = Local
                        .from_local_datetime(&date.and_time(time))
                        .single()
                        .map(|dt| dt.timestamp());
                    let next_ts = match chosen {
                        Some(ts) if ts > now.timestamp() + 60 => ts,
                        _ if date == today => default_deadline_ts(now.timestamp()),
                        Some(ts) => ts,
                        None => default_deadline_ts(now.timestamp()),
                    };
                    w.task_due = Some(next_ts);
                    if let Some(first) = date.with_day(1) {
                        w.deadline_month = first;
                    }
                    sync_inputs(hwnd, w);
                }
            }
        }
        Action::SetDeadlineTab(tab) => {
            w.deadline_tab = tab.min(1);
        }
        Action::SetTaskDeadlinePreset(preset) => {
            use chrono::Datelike;
            let ts = deadline_preset_ts(preset, Local::now().timestamp());
            w.task_due = Some(ts);
            if let Some(first) = Local
                .timestamp_opt(ts, 0)
                .single()
                .and_then(|dt| dt.date_naive().with_day(1))
            {
                w.deadline_month = first;
            }
            sync_inputs(hwnd, w);
        }
        Action::AdjustTaskDeadline(delta_min) => {
            use chrono::Datelike;
            let now = Local::now().timestamp();
            let base = w.task_due.unwrap_or_else(|| default_deadline_ts(now));
            let next = (base + delta_min as i64 * 60).max(now + 60);
            w.task_due = Some(next);
            if let Some(first) = Local
                .timestamp_opt(next, 0)
                .single()
                .and_then(|dt| dt.date_naive().with_day(1))
            {
                w.deadline_month = first;
            }
            sync_inputs(hwnd, w);
        }
        Action::SetTaskRemindMinutes(mins) => {
            w.task_remind_minutes = mins;
            if w.task_due.is_none() {
                w.task_due = Some(default_deadline_ts(Local::now().timestamp()));
                sync_inputs(hwnd, w);
            }
        }
        Action::ClearTaskDeadline => {
            w.task_due = None;
            sync_inputs(hwnd, w);
        }
        Action::EditTask(index) => {
            let snapshot = w.shared.borrow().data.tasks.get(index).cloned();
            if let Some(task) = snapshot {
                w.task_composer = TaskComposer::EditTask(index);
                w.task_priority = task.priority;
                w.task_due = task.due;
                w.task_remind_minutes = task.remind_minutes.unwrap_or(15);
                w.priority_open = false;
                w.deadline_open = false;
                w.focused = None;
                let _ = SetWindowTextW(w.input, &HSTRING::from(&task.text));
                sync_inputs(hwnd, w);
                if !w.offscreen && !w.input.is_invalid() {
                    let _ = SetFocus(Some(w.input));
                    let _ = SendMessageW(
                        w.input,
                        windows::Win32::UI::Controls::EM_SETSEL,
                        Some(WPARAM(0)),
                        Some(LPARAM(-1)),
                    );
                }
            }
        }
        Action::SelectTaskWorkspace(idx) => {
            let max_idx = w.shared.borrow().data.task_workspaces.len();
            w.task_workspace = idx.min(max_idx);
            w.list_offset = 0;
            w.task_composer = TaskComposer::Add;
            w.task_due = None;
            w.deadline_open = false;
            w.workspace_reveal = true;
            w.priority_open = false;
            w.focused = None;
            let _ = SetWindowTextW(w.input, w!(""));
            sync_inputs(hwnd, w);
        }
        Action::StartNewWorkspace => {
            w.task_composer = if w.task_composer == TaskComposer::NewWorkspace {
                TaskComposer::Add
            } else {
                TaskComposer::NewWorkspace
            };
            w.priority_open = false;
            w.deadline_open = false;
            w.task_due = None;
            w.focused = None;
            let _ = SetWindowTextW(w.input, w!(""));
            sync_inputs(hwnd, w);
            if w.task_composer == TaskComposer::NewWorkspace
                && !w.offscreen
                && !w.input.is_invalid()
            {
                let _ = SetFocus(Some(w.input));
            }
        }
        Action::StartRenameWorkspace(idx) => {
            let existing = idx
                .checked_sub(1)
                .and_then(|pos| w.shared.borrow().data.task_workspaces.get(pos).cloned());
            if let Some(name) = existing {
                w.task_composer = TaskComposer::RenameWorkspace(idx);
                w.priority_open = false;
                w.deadline_open = false;
                w.task_due = None;
                w.focused = None;
                let _ = SetWindowTextW(w.input, &HSTRING::from(&name));
                sync_inputs(hwnd, w);
                if !w.offscreen && !w.input.is_invalid() {
                    let _ = SetFocus(Some(w.input));
                    let _ = SendMessageW(
                        w.input,
                        windows::Win32::UI::Controls::EM_SETSEL,
                        Some(WPARAM(0)),
                        Some(LPARAM(-1)),
                    );
                }
            }
        }
        Action::CancelTaskComposer => {
            w.task_composer = TaskComposer::Add;
            w.priority_open = false;
            w.deadline_open = false;
            w.task_due = None;
            w.focused = None;
            let _ = SetWindowTextW(w.input, w!(""));
            sync_inputs(hwnd, w);
        }
        Action::DeleteTaskWorkspace(idx) => {
            if w.shared.borrow_mut().data.remove_task_workspace(idx) {
                w.task_workspace = 0;
                w.list_offset = 0;
                w.workspace_scroll = 0.;
                w.task_composer = TaskComposer::Add;
                w.task_due = None;
                w.deadline_open = false;
                w.priority_open = false;
                w.focused = None;
                let _ = SetWindowTextW(w.input, w!(""));
                sync_inputs(hwnd, w);
            }
        }
        Action::ScrollTaskWorkspaces(dir) => {
            let step = dir as f32 * 120.;
            w.workspace_scroll = (w.workspace_scroll + step).clamp(0., w.workspace_scroll_max);
        }
        Action::AddTask => {
            let input = text_input(w.input);
            match w.task_composer {
                TaskComposer::NewWorkspace => {
                    let added = w.shared.borrow_mut().data.add_task_workspace(&input);
                    w.task_composer = TaskComposer::Add;
                    let _ = SetWindowTextW(w.input, w!(""));
                    if let Some(idx) = added {
                        w.task_workspace = idx;
                        w.list_offset = 0;
                        w.workspace_reveal = true;
                        sync_inputs(hwnd, w);
                        if !w.offscreen && !w.input.is_invalid() {
                            let _ = SetFocus(Some(w.input));
                        }
                    } else {
                        sync_inputs(hwnd, w);
                    }
                }
                TaskComposer::RenameWorkspace(idx) => {
                    let _ = w
                        .shared
                        .borrow_mut()
                        .data
                        .rename_task_workspace(idx, &input);
                    w.task_composer = TaskComposer::Add;
                    w.workspace_reveal = true;
                    let _ = SetWindowTextW(w.input, w!(""));
                    sync_inputs(hwnd, w);
                }
                TaskComposer::EditTask(idx) => {
                    if !input.trim().is_empty() {
                        let (text, parsed_due) = parse_task(&input);
                        if text.is_empty() {
                            return;
                        }
                        let final_due = parsed_due.or(w.task_due);
                        let remind_minutes = final_due.map(|_| w.task_remind_minutes);
                        let mut s = w.shared.borrow_mut();
                        if let Some(task) = s.data.tasks.get_mut(idx) {
                            let timing_changed =
                                task.due != final_due || task.remind_minutes != remind_minutes;
                            task.text = text;
                            task.priority = w.task_priority;
                            task.due = final_due;
                            task.remind_minutes = remind_minutes;
                            if timing_changed {
                                task.notified = false;
                                task.lead_notified = false;
                            }
                        }
                        drop(s);
                    }
                    w.task_composer = TaskComposer::Add;
                    w.task_due = None;
                    w.deadline_open = false;
                    w.priority_open = false;
                    let _ = SetWindowTextW(w.input, w!(""));
                    sync_inputs(hwnd, w);
                }
                TaskComposer::Add => {
                    if !input.trim().is_empty() {
                        let (text, parsed_due) = parse_task(&input);
                        if text.is_empty() {
                            return;
                        }
                        let final_due = parsed_due.or(w.task_due);
                        let remind_minutes = final_due.map(|_| w.task_remind_minutes);
                        let mut s = w.shared.borrow_mut();
                        let workspace = s.data.workspace_key(w.task_workspace).to_owned();
                        s.data.tasks.push(Task {
                            text,
                            done: false,
                            due: final_due,
                            notified: false,
                            priority: w.task_priority,
                            workspace,
                            remind_minutes,
                            lead_notified: false,
                        });
                        drop(s);
                        w.task_due = None;
                        w.deadline_open = false;
                        let _ = SetWindowTextW(w.input, w!(""));
                        sync_inputs(hwnd, w);
                    }
                }
            }
        }
        Action::AddEvent => {
            let fields = w.event_inputs.map(|h| text_input(h));
            let existing_at = w
                .calendar
                .editing
                .and_then(|idx| w.shared.borrow().data.events.get(idx).map(|e| e.at));
            match calendar::make_event_for_edit(
                w.calendar.selected,
                &fields[0],
                &fields[1],
                &fields[2],
                &fields[3],
                existing_at,
                Local::now().timestamp(),
            ) {
                Ok(mut event) => {
                    let mut state = w.shared.borrow_mut();
                    let was_editing = w.calendar.editing;
                    let prev_event = if let Some(idx) = was_editing {
                        if idx < state.data.events.len() {
                            let old = state.data.events[idx].clone();
                            if old.at != event.at {
                                event.notified = false;
                            } else {
                                event.notified = old.notified;
                            }
                            state.data.events[idx] = event;
                            Some((idx, old))
                        } else {
                            state.data.events.push(event);
                            None
                        }
                    } else {
                        state.data.events.push(event);
                        None
                    };
                    drop(state);
                    if !persist(w) {
                        let mut state = w.shared.borrow_mut();
                        if let Some((idx, old)) = prev_event {
                            state.data.events[idx] = old;
                        } else {
                            state.data.events.pop();
                        }
                        w.calendar.status = state.status.clone();
                        let _ = InvalidateRect(Some(hwnd), None, false);
                        return;
                    }
                    w.calendar.editing = None;
                    let _ = SetWindowTextW(w.event_inputs[0], w!(""));
                    let _ = SetWindowTextW(w.event_inputs[1], w!(""));
                    let lead = w
                        .shared
                        .borrow()
                        .data
                        .settings
                        .event_lead_minutes
                        .to_string();
                    let _ = SetWindowTextW(w.event_inputs[2], &HSTRING::from(lead));
                    let _ = SetWindowTextW(w.event_inputs[3], w!(""));
                    w.calendar.status = if was_editing.is_some() {
                        "Perubahan acara berhasil disimpan.".into()
                    } else {
                        "Acara tersimpan. Pengingat aktif selama Horizon berjalan.".into()
                    };
                }
                Err(error) => {
                    w.calendar.status = error;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                    return;
                }
            }
        }
        Action::Setting(k, d) => {
            let mut state = w.shared.borrow_mut();
            let original = (
                state.data.settings.clone(),
                state.focus_left,
                state.running,
                state.data.water_due,
                state.focus_accounted,
            );
            let result = update_setting(&mut state, k, d, |enabled| {
                if w.offscreen {
                    Ok(())
                } else {
                    startup::apply(enabled)
                }
            });
            if let Err(error) = result {
                state.status = format!("Pengaturan belum diubah: {error}");
                drop(state);
                apply_frame(hwnd, w);
                return;
            }
            drop(state);
            if !persist(w) {
                let error = w.shared.borrow().status.clone();
                let rollback = if k == 5 && !w.offscreen {
                    startup::apply(original.0.startup)
                } else {
                    Ok(())
                };
                let mut state = w.shared.borrow_mut();
                state.data.settings = original.0;
                state.focus_left = original.1;
                state.running = original.2;
                state.data.water_due = original.3;
                state.focus_accounted = original.4;
                state.status = if let Err(e) = rollback {
                    format!("{error}; startup belum dipulihkan: {e}")
                } else {
                    error
                };
                drop(state);
                apply_frame(hwnd, w);
                return;
            }
            if k == 16
                && let Some(m) = &w.shared.borrow().media
            {
                m.lyrics_enabled.store(
                    w.shared.borrow().data.settings.show_lyrics,
                    std::sync::atomic::Ordering::Relaxed,
                );
                let _ = m.send.send(media::Command::LyricsChanged);
            }
            if k == 4 {
                // Motion changes also wake the main shell.
                let root = w.shared.borrow().notch;
                if !root.is_invalid() {
                    let _ = PostMessageW(Some(root), WM_APP + 8, WPARAM(0), LPARAM(0));
                }
            }
            if k == 18
                && let Some(media) = &w.shared.borrow().media
            {
                media.cover_fallback_enabled.store(
                    w.shared.borrow().data.settings.cover_fallback,
                    std::sync::atomic::Ordering::Relaxed,
                );
                let _ = media.send.send(media::Command::Refresh);
            }
        }
    }
    if matches!(
        a,
        Action::Focus
            | Action::Reset
            | Action::SetFocusMinutes(_)
            | Action::SetBreakMinutes(_)
            | Action::FocusTask(_)
            | Action::StartFocusBreak
            | Action::ExtendFocus
            | Action::Drink
            | Action::DrinkAmount(_)
            | Action::SubtractWater(_)
            | Action::ResetWater
            | Action::ToggleTask(_)
            | Action::DeleteTask(_)
            | Action::AddTask
            | Action::DeleteTaskWorkspace(_)
            | Action::DeleteEvent(_)
            | Action::PickShelfFiles
            | Action::RemoveShelfFile(_)
            | Action::ClearShelfFiles
    ) {
        persist(w);
    }
    let root = w.shared.borrow().notch;
    sync_compact_activity(w);
    if w.settings && !root.is_invalid() {
        let _ = PostMessageW(Some(root), WM_APP + 5, WPARAM(0), LPARAM(0));
    }
    update_policy(hwnd, w);
    apply_frame(hwnd, w);
}
