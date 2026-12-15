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
    pub tracked_topics: i64,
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
pub struct DocumentRecord {
    pub id: i64,
    pub kind: String,
    pub title: String,
    pub path: String,
    pub ownership: String,
    pub summary: String,
    pub exists: bool,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentContent {
    pub document: DocumentRecord,
    pub content: String,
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
pub struct FilterPresetRecord {
    pub id: i64,
    pub name: String,
    pub tag_ids: Vec<i64>,
    pub sort_order: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttendeeRecord {
    pub id: i64,
    pub name: String,
    pub email: Option<String>,
    pub rsvp_status: String,
    pub is_external: bool,
    pub is_organizer: bool,
    pub role: Option<String>,
    pub company: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConflictRecord {
    pub id: i64,
    pub date: String,
    pub event_a_id: Option<i64>,
    pub event_b_id: Option<i64>,
    pub event_a_title: Option<String>,
    pub event_b_title: Option<String>,
    pub conflict_time: String,
    pub description: String,
    pub action_needed: Option<String>,
    pub resolved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeepBriefRecord {
    pub id: i64,
    pub subject_type: String,
    pub subject_name: String,
    pub summary: String,
    pub doc_id: Option<i64>,
    pub doc_path: Option<String>,
    pub doc_ownership: Option<String>,
    pub doc_exists: bool,
    pub docs: Vec<DocumentRecord>,
    pub external_url: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventUpdateRecord {
    pub id: i64,
    pub event_id: i64,
    pub run_id: Option<i64>,
    pub source: String,
    pub title: String,
    pub summary: String,
    pub link_url: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalendarEventPreview {
    pub id: i64,
    pub title: String,
    pub start_at: String,
    pub end_at: String,
    pub event_type: String,
    pub urgency: String,
    pub location: Option<String>,
    pub meeting_url: Option<String>,
    pub attendee_count: i64,
    pub external_attendee_count: i64,
    pub rsvp_accepted: i64,
    pub rsvp_tentative: i64,
    pub rsvp_declined: i64,
    pub rsvp_pending: i64,
    pub has_prep: bool,
    pub deep_brief_count: i64,
    pub deep_brief_subjects: Vec<String>,
    pub update_count: i64,
    pub has_conflict: bool,
    pub latest_update_summary: Option<String>,
    pub latest_update_at: Option<String>,
    pub tags: Vec<TagBadge>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalendarEventDetail {
    pub id: i64,
    pub date: String,
    pub external_id: String,
    pub series_id: Option<String>,
    pub title: String,
    pub start_at: String,
    pub end_at: String,
    pub event_type: String,
    pub urgency: String,
    pub location: Option<String>,
    pub meeting_url: Option<String>,
    pub doc_url: Option<String>,
    pub calendar_url: Option<String>,
    pub objective: Option<String>,
    pub talking_points: Vec<String>,
    pub prior_recap: Option<String>,
    pub notes: Option<String>,
    pub updated_at: String,
    pub prep_doc: Option<DocumentRecord>,
    pub attendees: Vec<AttendeeRecord>,
    pub conflicts: Vec<ConflictRecord>,
    pub deep_briefs: Vec<DeepBriefRecord>,
    pub updates: Vec<EventUpdateRecord>,
    pub tags: Vec<TagBadge>,
    pub related_actions: Vec<ActionItemPreview>,
    pub related_emails: Vec<EmailPreview>,
    pub related_slack: Vec<SlackChannelPreview>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionItemPreview {
    pub id: i64,
    pub external_key: Option<String>,
    pub title: String,
    pub details: Option<String>,
    pub source: String,
    pub source_url: Option<String>,
    pub source_label: Option<String>,
    pub urgency: String,
    pub status: String,
    pub due_date: Option<String>,
    pub completed_at: Option<String>,
    pub event_id: Option<i64>,
    pub things_dedup_key: Option<String>,
    pub first_seen_date: String,
    pub tags: Vec<TagBadge>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuestionPreview {
    pub id: i64,
    pub external_key: Option<String>,
    pub title: String,
    pub context: String,
    pub status: String,
    pub answer: Option<String>,
    pub asked_date: String,
    pub answered_at: Option<String>,
    pub processed_at: Option<String>,
    pub tags: Vec<TagBadge>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmailPreview {
    pub id: i64,
    pub bucket: String,
    pub subject: String,
    pub sender: String,
    pub summary: String,
    pub action_needed: Option<String>,
    pub urgency: String,
    pub link_url: Option<String>,
    pub received_at: Option<String>,
    pub tags: Vec<TagBadge>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlackMessagePreview {
    pub id: i64,
    pub external_ts: String,
    pub author: String,
    pub summary: String,
    pub urgency: String,
    pub bucket: String,
    pub link_url: Option<String>,
    pub posted_at: String,
    pub tags: Vec<TagBadge>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlackChannelPreview {
    pub id: i64,
    pub channel_name: String,
    pub activity_level: String,
    pub summary: String,
    pub message_count: i64,
    pub link_url: Option<String>,
    pub tags: Vec<TagBadge>,
    pub messages: Vec<SlackMessagePreview>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlackDmPreview {
    pub id: i64,
    pub sender: String,
    pub summary: String,
    pub action_needed: Option<String>,
    pub urgency: String,
    pub bucket: String,
    pub link_url: Option<String>,
    pub posted_at: String,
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
    pub link_url: Option<String>,
    pub published_at: Option<String>,
    pub tags: Vec<TagBadge>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SlackMatcher {
    /// "name" | "pattern" | "id"
    pub matcher_type: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopicSourceLink {
    pub label: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopicUpdateRecord {
    pub id: i64,
    pub topic_id: i64,
    pub run_id: Option<i64>,
    pub date: String,
    pub headline: String,
    pub delta_note: String,
    pub bullets: Vec<String>,
    pub signal_level: String,
    pub sources: Vec<TopicSourceLink>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackedTopicRecord {
    pub id: i64,
    pub slug: String,
    pub title: String,
    pub kind: String, // "deal" | "project" | "topic"
    pub stage: Option<String>,
    pub description: String,
    pub search_guidance: String,
    pub keywords: Vec<String>,
    pub slack_channels: Vec<SlackMatcher>,
    pub key_contacts: Vec<String>,
    pub internal_leads: Vec<String>,
    pub show_in_lens: bool,
    pub generate_brief: bool,
    pub tag_id: Option<i64>,
    pub tag: Option<TagBadge>,
    pub tracking_prompt: String,
    pub sources_json: String,
    pub cadence: String,
    pub active: bool,
    pub sort_order: i64,
    pub doc_ownership: String,
    pub doc_path_override: Option<String>,
    pub doc_id: Option<i64>,
    pub resolved_doc_path: String,
    pub doc_exists: bool,
    pub update_count: i64,
    pub latest_update: Option<TopicUpdateRecord>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackedTopicDetail {
    pub topic: TrackedTopicRecord,
    pub updates: Vec<TopicUpdateRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub entity_type: String,
    pub entity_id: i64,
    pub date: Option<String>,
    pub title: String,
    pub snippet: String,
    pub subtitle: String,
    pub link_url: Option<String>,
    pub doc_id: Option<i64>,
    pub tab: String,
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
    pub filter_presets: Vec<FilterPresetRecord>,
    pub top_tags: Vec<TagSummary>,
    pub calendar_events: Vec<CalendarEventPreview>,
    pub conflicts: Vec<ConflictRecord>,
    pub open_actions: Vec<ActionItemPreview>,
    pub completed_actions: Vec<ActionItemPreview>,
    pub questions: Vec<QuestionPreview>,
    pub emails: Vec<EmailPreview>,
    pub slack_channels: Vec<SlackChannelPreview>,
    pub slack_dms: Vec<SlackDmPreview>,
    pub intel_items: Vec<IntelPreview>,
    pub tracked_topics: Vec<TrackedTopicRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DayOverviewResponse {
    pub status: DbStatus,
    pub available_dates: Vec<String>,
    pub selected_date: Option<String>,
    pub overview: Option<DayOverview>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeriodReviewStats {
    pub days_covered: i64,
    pub total_meetings: i64,
    pub total_meeting_minutes: i64,
    pub external_meetings: i64,
    pub actions_completed: i64,
    pub actions_open_carryover: i64,
    pub questions_answered: i64,
    pub topic_deltas_count: i64,
    pub emails_act_today: i64,
    pub conflicts_unresolved: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagBreakdownRow {
    pub tag_id: i64,
    pub namespace: String,
    pub slug: String,
    pub label: String,
    pub color: Option<String>,
    pub meeting_count: i64,
    pub meeting_minutes: i64,
    pub open_actions: i64,
    pub completed_actions: i64,
    pub topic_deltas: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewMeetingRow {
    pub id: i64,
    pub date: String,
    pub title: String,
    pub start_at: String,
    pub end_at: String,
    pub duration_minutes: i64,
    pub event_type: String,
    pub external_attendee_count: i64,
    pub deep_brief_subjects: Vec<String>,
    pub has_conflict: bool,
    pub tags: Vec<TagBadge>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewTopicDeltaRow {
    pub update_id: i64,
    pub topic_id: i64,
    pub topic_slug: String,
    pub topic_title: String,
    pub doc_id: Option<i64>,
    pub doc_exists: bool,
    pub date: String,
    pub headline: String,
    pub delta_note: String,
    pub bullets: Vec<String>,
    pub signal_level: String,
    pub sources: Vec<TopicSourceLink>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeriodSummary {
    pub from_date: String,
    pub to_date: String,
    pub active_tag_ids: Vec<i64>,
    pub all_tags: Vec<TagRecord>,
    pub stats: PeriodReviewStats,
    pub by_tag: Vec<TagBreakdownRow>,
    pub completed_actions: Vec<ActionItemPreview>,
    pub open_carryover_actions: Vec<ActionItemPreview>,
    pub topic_deltas: Vec<ReviewTopicDeltaRow>,
    pub answered_questions: Vec<QuestionPreview>,
    pub meetings: Vec<ReviewMeetingRow>,
}
