use crate::{Alert, model::Data};
use chrono::{Local, TimeZone};
use std::collections::VecDeque;

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Queue {
    pending: VecDeque<Alert>,
}
impl Queue {
    pub fn push(&mut self, alert: Alert) {
        self.pending.push_back(alert);
    }
    pub fn next(&mut self) -> Option<Alert> {
        self.pending.pop_front()
    }
    pub fn current(&self) -> Option<Alert> {
        self.pending.front().cloned()
    }
    pub fn remove_water(&mut self) {
        self.pending.retain(|alert| !alert.is_water);
    }
}

fn format_lead(minutes: u32) -> String {
    if minutes >= 60 && minutes.is_multiple_of(60) {
        let hours = minutes / 60;
        crate::i18n::format!("{} jam lagi", "{} hr left", hours)
    } else {
        crate::i18n::format!("{} mnt lagi", "{} min left", minutes)
    }
}

pub fn collect(data: &mut Data, now: i64) -> Vec<Alert> {
    let mut due = Vec::new();
    for task in &mut data.tasks {
        if task.done {
            continue;
        }
        let Some(at) = task.due else {
            continue;
        };
        if !task.notified && at <= now {
            task.notified = true;
            task.lead_notified = true;
            let text = if task.workspace.is_empty() {
                task.text.clone()
            } else {
                format!("{} · {}", task.workspace, task.text)
            };
            due.push(Alert {
                text,
                is_water: false,
                page: 4,
                url: String::new(),
                workspace: task.workspace.clone(),
            });
        } else if !task.lead_notified
            && let Some(lead) = task.remind_minutes.filter(|&m| m > 0)
            && at.saturating_sub(lead as i64 * 60) <= now
        {
            task.lead_notified = true;
            let prefix = format_lead(lead);
            let text = if task.workspace.is_empty() {
                format!("{prefix} · {}", task.text)
            } else {
                format!("{prefix} · {}: {}", task.workspace, task.text)
            };
            due.push(Alert {
                text,
                is_water: false,
                page: 4,
                url: String::new(),
                workspace: task.workspace.clone(),
            });
        }
    }
    for event in &mut data.events {
        if !event.notified
            && event.at.saturating_sub(
                event
                    .lead_minutes
                    .unwrap_or(data.settings.event_lead_minutes) as i64
                    * 60,
            ) <= now
        {
            event.notified = true;
            let time = Local
                .timestamp_opt(event.at, 0)
                .single()
                .map(|t| t.format("%H:%M").to_string())
                .unwrap_or_default();
            due.push(Alert {
                text: format!("{} · {}", time, event.title),
                is_water: false,
                page: 2,
                url: event.url.clone(),
                workspace: String::new(),
            });
        }
    }
    due
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Event, Task};
    #[test]
    fn simultaneous_reminders_are_delivered_once_in_order() {
        let mut data = Data::default();
        for text in ["First", "Second"] {
            data.tasks.push(Task {
                text: text.into(),
                done: false,
                due: Some(100),
                notified: false,
                priority: 0,
                workspace: String::new(),
                remind_minutes: None,
                lead_notified: false,
            });
        }
        data.events.push(Event {
            title: "Meeting".into(),
            at: 120,
            notified: false,
            lead_minutes: Some(1),
            url: String::new(),
        });
        let mut queue = Queue::default();
        for alert in collect(&mut data, 100) {
            queue.push(alert);
        }
        let bytes = serde_json::to_vec(&queue).unwrap();
        queue = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(queue.next().unwrap().text, "First");
        assert_eq!(queue.next().unwrap().text, "Second");
        assert_eq!(queue.next().unwrap().page, 2);
        assert!(queue.next().is_none());
        assert!(collect(&mut data, 100).is_empty());
    }

    #[test]
    fn lead_time_and_deadline_reminders_fire_in_order_without_duplicates() {
        let mut data = Data::default();
        data.tasks.push(Task {
            text: "Kumpul laporan".into(),
            done: false,
            due: Some(1000),
            notified: false,
            priority: 1,
            workspace: "Kuliah".into(),
            remind_minutes: Some(15),
            lead_notified: false,
        });
        assert!(collect(&mut data, 99).is_empty());
        let early = collect(&mut data, 100);
        assert_eq!(early.len(), 1);
        assert!(early[0].text.contains("Kuliah: Kumpul laporan"));
        assert_eq!(early[0].workspace, "Kuliah");
        assert!(collect(&mut data, 500).is_empty());
        let at_due = collect(&mut data, 1000);
        assert_eq!(at_due.len(), 1);
        assert_eq!(at_due[0].text, "Kuliah · Kumpul laporan");
        assert_eq!(at_due[0].workspace, "Kuliah");
        assert!(collect(&mut data, 1500).is_empty());
    }
}
