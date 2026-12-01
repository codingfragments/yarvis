export type TimezoneMode = 'local' | 'pinned';
export type TagNamespace = 'deal' | 'topic' | 'person' | 'category' | 'custom';

export interface TableCounts {
	days: number;
	runs: number;
	tags: number;
	documents: number;
	calendar_events: number;
	event_updates: number;
	deep_briefs: number;
	action_items: number;
	questions: number;
	email_items: number;
	slack_channels: number;
	intel_items: number;
}

export interface DbStatus {
	db_path: string;
	exists: boolean;
	journal_mode: string;
	schema_version: number;
	file_size_bytes: number;
	latest_date: string | null;
	latest_run_at: string | null;
	counts: TableCounts;
}

export interface BriefingDayV2 {
	date: string;
	greeting: string;
	focus_text: string;
	calendar_summary: string;
	fun_fact: string | null;
	fun_joke: string | null;
	updated_at: string;
}

export interface BriefingRunV2 {
	id: number;
	date: string;
	run_type: 'morning' | 'update' | 'manual' | string;
	started_at: string;
	completed_at: string | null;
	status: 'running' | 'completed' | 'failed' | string;
	summary: string;
}

export interface TagBadgeV2 {
	id: number;
	namespace: TagNamespace | string;
	slug: string;
	label: string;
	color: string | null;
	pinned: boolean;
}

export interface TagRecordV2 {
	id: number;
	namespace: TagNamespace | string;
	slug: string;
	label: string;
	color: string | null;
	metadata_json: string;
	pinned: boolean;
	archived: boolean;
	day_item_count: number;
	total_item_count: number;
}

export interface TagSummaryV2 {
	id: number;
	namespace: TagNamespace | string;
	slug: string;
	label: string;
	color: string | null;
	pinned: boolean;
	item_count: number;
}

export interface CalendarEventPreviewV2 {
	id: number;
	title: string;
	start_at: string; // Canonical UTC RFC3339 (Z)
	end_at: string; // Canonical UTC RFC3339 (Z)
	event_type: string;
	urgency: string;
	attendee_count: number;
	external_attendee_count: number;
	has_prep: boolean;
	deep_brief_count: number;
	update_count: number;
	has_conflict: boolean;
	latest_update_summary: string | null;
	latest_update_at: string | null; // Canonical UTC RFC3339 (Z)
	tags: TagBadgeV2[];
}

export interface ActionItemPreviewV2 {
	id: number;
	title: string;
	source: string;
	urgency: string;
	status: string;
	due_date: string | null;
	first_seen_date: string;
	tags: TagBadgeV2[];
}

export interface QuestionPreviewV2 {
	id: number;
	title: string;
	context: string;
	status: string;
	answer: string | null;
	asked_date: string;
	tags: TagBadgeV2[];
}

export interface EmailPreviewV2 {
	id: number;
	bucket: 'act_today' | 'fyi' | string;
	subject: string;
	sender: string;
	summary: string;
	urgency: string;
	tags: TagBadgeV2[];
}

export interface SlackChannelPreviewV2 {
	id: number;
	channel_name: string;
	activity_level: string;
	summary: string;
	message_count: number;
	tags: TagBadgeV2[];
}

export interface IntelPreviewV2 {
	id: number;
	category_slug: string;
	category_label: string;
	title: string;
	summary: string;
	source_name: string | null;
	tags: TagBadgeV2[];
}

export interface DayCountsV2 {
	calendar: number;
	conflicts: number;
	email: number;
	email_act_today: number;
	slack_channels: number;
	slack_dms: number;
	research: number;
	open_actions: number;
	pending_questions: number;
	total_tags: number;
	active_day_tags: number;
}

export interface DayOverviewV2 {
	day: BriefingDayV2;
	runs: BriefingRunV2[];
	counts: DayCountsV2;
	active_tag_ids: number[];
	all_tags: TagRecordV2[];
	top_tags: TagSummaryV2[];
	calendar_events: CalendarEventPreviewV2[];
	open_actions: ActionItemPreviewV2[];
	questions: QuestionPreviewV2[];
	emails: EmailPreviewV2[];
	slack_channels: SlackChannelPreviewV2[];
	intel_items: IntelPreviewV2[];
}

export interface DayOverviewResponseV2 {
	status: DbStatus;
	available_dates: string[];
	selected_date: string | null;
	overview: DayOverviewV2 | null;
}

export interface SeedReportV2 {
	scenario: string;
	dates_seeded: string[];
	tags_ensured: number;
	events_inserted: number;
	updates_inserted: number;
	docs_written: number;
}

export interface DbUpdatedPayload {
	db_path: string;
	detected_at: string;
}
