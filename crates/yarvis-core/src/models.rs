use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableCounts {
    pub days: i64,
    pub runs: i64,
    pub tags: i64,
    pub documents: i64,
    pub calendar_events: i64,
    pub event_updates: i64,
    pub deep_briefs: i64,
    pub action_items: i64,
    pub questions: i64,
    pub email_items: i64,
    pub slack_channels: i64,
    pub intel_items: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbStatus {
    pub db_path: String,
    pub exists: bool,
    pub journal_mode: String,
    pub schema_version: i64,
    pub file_size_bytes: u64,
    pub latest_date: Option<String>,
    pub latest_run_at: Option<String>,
    pub counts: TableCounts,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BriefingDay {
    pub date: String,
    pub greeting: String,
    pub focus_text: String,
    pub calendar_summary: String,
    pub fun_fact: Option<String>,
    pub fun_joke: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BriefingRun {
    pub id: i64,
    pub date: String,
    pub run_type: String,
    pub started_at: String,
    pub completed_at: Option<String>,
    pub status: String,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagBadge {
    pub id: i64,
    pub namespace: String,
    pub slug: String,
    pub label: String,
    pub color: Option<String>,
    pub pinned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagRecord {
    pub id: i64,
    pub namespace: String,
    pub slug: String,
    pub label: String,
    pub color: Option<String>,
    pub metadata_json: String,
    pub pinned: bool,
    pub archived: bool,
    pub day_item_count: i64,
    pub total_item_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagSummary {
    pub id: i64,
    pub namespace: String,
    pub slug: String,
    pub label: String,
    pub color: Option<String>,
    pub pinned: bool,
    pub item_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalendarEventPreview {
    pub id: i64,
    pub title: String,
    pub start_at: String,
    pub end_at: String,
    pub event_type: String,
    pub urgency: String,
    pub attendee_count: i64,
    pub external_attendee_count: i64,
    pub has_prep: bool,
    pub deep_brief_count: i64,
    pub update_count: i64,
    pub has_conflict: bool,
    pub latest_update_summary: Option<String>,
    pub latest_update_at: Option<String>,
    pub tags: Vec<TagBadge>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionItemPreview {
    pub id: i64,
    pub title: String,
    pub source: String,
    pub urgency: String,
    pub status: String,
    pub due_date: Option<String>,
    pub first_seen_date: String,
    pub tags: Vec<TagBadge>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuestionPreview {
    pub id: i64,
    pub title: String,
    pub context: String,
    pub status: String,
    pub answer: Option<String>,
    pub asked_date: String,
    pub tags: Vec<TagBadge>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmailPreview {
    pub id: i64,
    pub bucket: String,
    pub subject: String,
    pub sender: String,
    pub summary: String,
    pub urgency: String,
    pub tags: Vec<TagBadge>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlackChannelPreview {
    pub id: i64,
    pub channel_name: String,
    pub activity_level: String,
    pub summary: String,
    pub message_count: i64,
    pub tags: Vec<TagBadge>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntelPreview {
    pub id: i64,
    pub category_slug: String,
    pub category_label: String,
    pub title: String,
    pub summary: String,
    pub source_name: Option<String>,
    pub tags: Vec<TagBadge>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DayCounts {
    pub calendar: i64,
    pub conflicts: i64,
    pub email: i64,
    pub email_act_today: i64,
    pub slack_channels: i64,
    pub slack_dms: i64,
    pub research: i64,
    pub open_actions: i64,
    pub pending_questions: i64,
    pub total_tags: i64,
    pub active_day_tags: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DayOverview {
    pub day: BriefingDay,
    pub runs: Vec<BriefingRun>,
    pub counts: DayCounts,
    pub active_tag_ids: Vec<i64>,
    pub all_tags: Vec<TagRecord>,
    pub top_tags: Vec<TagSummary>,
    pub calendar_events: Vec<CalendarEventPreview>,
    pub open_actions: Vec<ActionItemPreview>,
    pub questions: Vec<QuestionPreview>,
    pub emails: Vec<EmailPreview>,
    pub slack_channels: Vec<SlackChannelPreview>,
    pub intel_items: Vec<IntelPreview>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DayOverviewResponse {
    pub status: DbStatus,
    pub available_dates: Vec<String>,
    pub selected_date: Option<String>,
    pub overview: Option<DayOverview>,
}
