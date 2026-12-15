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
	tracked_topics: number;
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

export interface DocumentRecordV2 {
	id: number;
	kind: 'prep' | 'deep_brief' | 'memory' | 'note' | string;
	title: string;
	path: string;
	ownership: 'managed' | 'external' | string;
	summary: string;
	exists: boolean;
	updated_at: string;
}

export interface DocumentContentV2 {
	document: DocumentRecordV2;
	content: string;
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

export interface FilterPresetRecordV2 {
	id: number;
	name: string;
	tag_ids: number[];
	sort_order: number;
	created_at: string;
}

export interface CreateManualActionInputV2 {
	title: string;
	details?: string | null;
	source?: string | null;
	source_url?: string | null;
	source_label?: string | null;
	urgency?: 'low' | 'normal' | 'high' | 'critical' | string | null;
	due_date?: string | null;
	event_id?: number | null;
	first_seen_date?: string | null;
	tag_ids?: number[] | null;
}

export interface AttendeeRecordV2 {
	id: number;
	name: string;
	email: string | null;
	rsvp_status: 'accepted' | 'tentative' | 'declined' | 'needs_action' | string;
	is_external: boolean;
	is_organizer: boolean;
	role: string | null;
	company: string | null;
	notes: string | null;
}

export interface ConflictRecordV2 {
	id: number;
	date: string;
	event_a_id: number | null;
	event_b_id: number | null;
	event_a_title: string | null;
	event_b_title: string | null;
	conflict_time: string;
	description: string;
	action_needed: string | null;
	resolved: boolean;
}

export interface DeepBriefRecordV2 {
	id: number;
	subject_type: 'company' | 'candidate' | 'person' | string;
	subject_name: string;
	summary: string;
	doc_id: number | null;
	doc_path: string | null;
	doc_ownership: 'managed' | 'external' | string | null;
	doc_exists: boolean;
	docs: DocumentRecordV2[];
	external_url: string | null;
	updated_at: string;
}

export interface EventUpdateRecordV2 {
	id: number;
	event_id: number;
	run_id: number | null;
	source: 'slack' | 'email' | 'calendar' | 'note' | string;
	title: string;
	summary: string;
	link_url: string | null;
	created_at: string;
}

export interface CalendarEventPreviewV2 {
	id: number;
	title: string;
	start_at: string; // Canonical UTC RFC3339 (Z)
	end_at: string; // Canonical UTC RFC3339 (Z)
	event_type: string;
	urgency: string;
	location: string | null;
	meeting_url: string | null;
	attendee_count: number;
	external_attendee_count: number;
	rsvp_accepted: number;
	rsvp_tentative: number;
	rsvp_declined: number;
	rsvp_pending: number;
	has_prep: boolean;
	deep_brief_count: number;
	deep_brief_subjects: string[];
	update_count: number;
	has_conflict: boolean;
	latest_update_summary: string | null;
	latest_update_at: string | null; // Canonical UTC RFC3339 (Z)
	tags: TagBadgeV2[];
}

export interface CalendarEventDetailV2 {
	id: number;
	date: string;
	external_id: string;
	series_id: string | null;
	title: string;
	start_at: string;
	end_at: string;
	event_type: string;
	urgency: string;
	location: string | null;
	meeting_url: string | null;
	doc_url: string | null;
	calendar_url: string | null;
	objective: string | null;
	talking_points: string[];
	prior_recap: string | null;
	notes: string | null;
	updated_at: string;
	prep_doc: DocumentRecordV2 | null;
	attendees: AttendeeRecordV2[];
	conflicts: ConflictRecordV2[];
	deep_briefs: DeepBriefRecordV2[];
	updates: EventUpdateRecordV2[];
	tags: TagBadgeV2[];
	related_actions: ActionItemPreviewV2[];
	related_emails: EmailPreviewV2[];
	related_slack: SlackChannelPreviewV2[];
}

export interface ActionItemPreviewV2 {
	id: number;
	external_key?: string | null;
	title: string;
	details: string | null;
	source: string;
	source_url?: string | null;
	source_label?: string | null;
	urgency: string;
	status: 'open' | 'done' | 'dismissed' | string;
	due_date: string | null;
	completed_at: string | null;
	event_id: number | null;
	things_dedup_key: string | null;
	first_seen_date: string;
	tags: TagBadgeV2[];
}

export interface QuestionPreviewV2 {
	id: number;
	external_key?: string | null;
	title: string;
	context: string;
	status: 'pending' | 'answered' | 'processed' | 'dismissed' | 'expired' | string;
	answer: string | null;
	asked_date: string;
	answered_at: string | null;
	processed_at: string | null;
	tags: TagBadgeV2[];
}

export interface EmailPreviewV2 {
	id: number;
	bucket: 'act_today' | 'fyi' | string;
	subject: string;
	sender: string;
	summary: string;
	action_needed: string | null;
	urgency: string;
	link_url: string | null;
	received_at: string | null;
	tags: TagBadgeV2[];
}

export type SlackBucketV2 = 'recent' | 'rolling' | 'unanswered' | 'saved';

export interface SlackMessagePreviewV2 {
	id: number;
	external_ts: string;
	author: string;
	summary: string;
	urgency: string;
	bucket?: SlackBucketV2 | string;
	link_url: string | null;
	posted_at: string;
	tags: TagBadgeV2[];
}

export interface SlackChannelPreviewV2 {
	id: number;
	channel_name: string;
	activity_level: string;
	summary: string;
	message_count: number;
	link_url: string | null;
	tags: TagBadgeV2[];
	messages: SlackMessagePreviewV2[];
}

export interface SlackDmPreviewV2 {
	id: number;
	sender: string;
	summary: string;
	action_needed: string | null;
	urgency: string;
	bucket?: SlackBucketV2 | string;
	link_url: string | null;
	posted_at: string;
	tags: TagBadgeV2[];
}

export interface IntelPreviewV2 {
	id: number;
	category_slug: string;
	category_label: string;
	title: string;
	summary: string;
	source_name: string | null;
	link_url: string | null;
	published_at: string | null;
	tags: TagBadgeV2[];
}

export interface SlackMatcherV2 {
	matcher_type: 'name' | 'pattern' | 'id' | string;
	value: string;
}

export interface TopicSourceLinkV2 {
	label: string;
	url: string;
}

export interface TopicUpdateRecordV2 {
	id: number;
	topic_id: number;
	run_id: number | null;
	date: string;
	headline: string;
	delta_note: string;
	bullets: string[];
	signal_level: 'quiet' | 'notable' | 'action_needed' | string;
	sources: TopicSourceLinkV2[];
	created_at: string;
}

export interface TrackedTopicRecordV2 {
	id: number;
	slug: string;
	title: string;
	kind: 'deal' | 'project' | 'topic' | string;
	stage: string | null;
	description: string;
	search_guidance: string;
	keywords: string[];
	slack_channels: SlackMatcherV2[];
	key_contacts: string[];
	internal_leads: string[];
	show_in_lens: boolean;
	generate_brief: boolean;
	tag_id: number | null;
	tag: TagBadgeV2 | null;
	tracking_prompt: string;
	sources_json: string;
	cadence: 'every_run' | 'daily' | 'weekly' | 'on_demand' | string;
	active: boolean;
	sort_order: number;
	doc_ownership: 'managed' | 'external' | string;
	doc_path_override: string | null;
	doc_id: number | null;
	resolved_doc_path: string;
	doc_exists: boolean;
	update_count: number;
	latest_update: TopicUpdateRecordV2 | null;
	created_at: string;
	updated_at: string;
}

export interface TrackedTopicDetailV2 {
	topic: TrackedTopicRecordV2;
	updates: TopicUpdateRecordV2[];
}

export interface UpsertTrackedTopicInputV2 {
	id?: number | null;
	slug?: string | null;
	title: string;
	kind?: string | null;
	stage?: string | null;
	description?: string | null;
	search_guidance?: string | null;
	keywords?: string[] | null;
	slack_channels?: SlackMatcherV2[] | null;
	key_contacts?: string[] | null;
	internal_leads?: string[] | null;
	show_in_lens?: boolean | null;
	generate_brief?: boolean | null;
	color?: string | null;
	tag_id?: number | null;
	tracking_prompt?: string | null;
	sources_json?: string | null;
	cadence?: string | null;
	active?: boolean | null;
	sort_order?: number | null;
	doc_ownership?: string | null;
	doc_path_override?: string | null;
}

export interface SearchHitV2 {
	entity_type: string;
	entity_id: number;
	date: string | null;
	title: string;
	snippet: string;
	subtitle: string;
	link_url: string | null;
	doc_id: number | null;
	tab: 'summary' | 'calendar' | 'email' | 'slack' | 'research' | string;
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
	filter_presets: FilterPresetRecordV2[];
	top_tags: TagSummaryV2[];
	calendar_events: CalendarEventPreviewV2[];
	conflicts: ConflictRecordV2[];
	open_actions: ActionItemPreviewV2[];
	completed_actions: ActionItemPreviewV2[];
	questions: QuestionPreviewV2[];
	emails: EmailPreviewV2[];
	slack_channels: SlackChannelPreviewV2[];
	slack_dms: SlackDmPreviewV2[];
	intel_items: IntelPreviewV2[];
	tracked_topics: TrackedTopicRecordV2[];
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

export interface VipSlackChannelV2 {
	id: number;
	matcher_type: 'name' | 'pattern' | 'id' | string;
	matcher_value: string;
	priority: 'critical' | 'high' | 'normal' | 'low' | string;
	description: string;
	project_slug: string | null;
	active: boolean;
	sort_order: number;
	updated_at: string;
}

export interface UpsertVipChannelInputV2 {
	id?: number | null;
	matcher_type: string;
	matcher_value: string;
	priority?: string | null;
	description?: string | null;
	project_slug?: string | null;
	active?: boolean | null;
	sort_order?: number | null;
}

export interface UserProfileConfigV2 {
	name: string;
	email: string;
	role: string;
	company: string;
	timezone: string;
	slack_user_id?: string;
}

export interface BriefingScheduleConfigV2 {
	morning_generation_time: string;
	intraday_updates: boolean;
	email_lookback_hours: number;
	slack_lookback_hours: number;
	vip_slack_lookback_days: number;
	slack_carryover_max_days: number;
	intelligence_lookback_days: number;
}

export interface EmailAutoFilePatternV2 {
	pattern: string;
	category: string;
}

export interface CalendarClassificationConfigV2 {
	personal_block_keywords: string[];
	external_indicator_domains: string[];
	high_priority_attendees: string[];
}

export interface IntelSearchCategoryConfigV2 {
	slug: string;
	label: string;
	sort_order: number;
	search_terms: string[];
}

export interface HarnessRulesInputV2 {
	user_profile?: UserProfileConfigV2 | null;
	briefing_schedule?: BriefingScheduleConfigV2 | null;
	email_auto_file_patterns?: EmailAutoFilePatternV2[] | null;
	calendar_classification?: CalendarClassificationConfigV2 | null;
	intel_search_categories?: IntelSearchCategoryConfigV2[] | null;
}

export interface HarnessConfigV2 {
	user_profile: UserProfileConfigV2;
	briefing_schedule: BriefingScheduleConfigV2;
	watchlist: TrackedTopicRecordV2[];
	vip_slack_channels: VipSlackChannelV2[];
	email_auto_file_patterns: EmailAutoFilePatternV2[];
	calendar_classification: CalendarClassificationConfigV2;
	intel_search_categories: IntelSearchCategoryConfigV2[];
}

export interface YamlImportReportV2 {
	source_path: string;
	watchlist_imported: number;
	vip_channels_imported: number;
	intel_categories_imported: number;
	email_patterns_imported: number;
}

export interface PeriodReviewStatsV2 {
	days_covered: number;
	total_meetings: number;
	total_meeting_minutes: number;
	external_meetings: number;
	actions_completed: number;
	actions_open_carryover: number;
	questions_answered: number;
	topic_deltas_count: number;
	emails_act_today: number;
	conflicts_unresolved: number;
}

export interface TagBreakdownRowV2 {
	tag_id: number;
	namespace: string;
	slug: string;
	label: string;
	color: string | null;
	meeting_count: number;
	meeting_minutes: number;
	open_actions: number;
	completed_actions: number;
	topic_deltas: number;
}

export interface ReviewMeetingRowV2 {
	id: number;
	date: string;
	title: string;
	start_at: string;
	end_at: string;
	duration_minutes: number;
	event_type: string;
	external_attendee_count: number;
	deep_brief_subjects: string[];
	has_conflict: boolean;
	tags: TagBadgeV2[];
}

export interface ReviewTopicDeltaRowV2 {
	update_id: number;
	topic_id: number;
	topic_slug: string;
	topic_title: string;
	doc_id: number | null;
	doc_exists: boolean;
	date: string;
	headline: string;
	delta_note: string;
	bullets: string[];
	signal_level: 'quiet' | 'notable' | 'action_needed' | string;
	sources: TopicSourceLinkV2[];
	created_at: string;
}

export interface PeriodSummaryV2 {
	from_date: string;
	to_date: string;
	active_tag_ids: number[];
	all_tags: TagRecordV2[];
	stats: PeriodReviewStatsV2;
	by_tag: TagBreakdownRowV2[];
	completed_actions: ActionItemPreviewV2[];
	open_carryover_actions: ActionItemPreviewV2[];
	topic_deltas: ReviewTopicDeltaRowV2[];
	answered_questions: QuestionPreviewV2[];
	meetings: ReviewMeetingRowV2[];
}

export interface ResetDataReportV2 {
	days_deleted: number;
	actions_deleted: number;
	questions_deleted: number;
	topic_updates_deleted: number;
	deep_briefs_deleted: number;
	unlinked_tags_deleted: number;
	watchlist_preserved: number;
	vip_channels_preserved: number;
}

export interface BackupEntryV2 {
	filename: string;
	path: string;
	size_bytes: number;
	modified_at: string;
	schema_version?: number | null;
	app_version?: string | null;
	compressed: boolean;
	locked: boolean;
}

export interface BackupReportV2 {
	backup_path: string;
	size_bytes: number;
	uncompressed_size_bytes?: number | null;
	compressed: boolean;
	created_at: string;
	schema_version?: number;
}

export interface BackupPlanItemV2 {
	filename: string;
	path: string;
	size_bytes: number;
	modified_at: string;
	compressed: boolean;
	locked: boolean;
	action: 'keep' | 'compress' | 'delete' | string;
	reasons: string[];
}

export interface BackupMaintenanceReportV2 {
	dry_run: boolean;
	total_before: number;
	kept_count: number;
	compressed_count: number;
	deleted_count: number;
	locked_count: number;
	bytes_before: number;
	bytes_after: number;
	bytes_saved: number;
	items: BackupPlanItemV2[];
}

export interface CompressBackupReportV2 {
	source_path: string;
	compressed_path: string;
	size_before_bytes: number;
	size_after_bytes: number;
	bytes_saved: number;
}

export interface ActivityLogEvent {
	id: string;
	ts: string;
	session_id: string;
	source: 'mcp' | 'calendar_sync' | 'wal_watcher' | 'cli' | 'app' | string;
	client?: string | null;
	kind: string;
	name: string;
	category: 'write' | 'read' | 'sync' | 'system' | 'protocol' | string;
	status: 'ok' | 'error' | string;
	duration_ms?: number | null;
	summary?: string | null;
	args?: unknown;
	error?: string | null;
}

export interface ActivityLogQuery {
	source?: string | null;
	category?: string | null;
	status?: string | null;
	session_id?: string | null;
	search?: string | null;
	hide_protocol?: boolean;
	limit?: number;
}

export interface ActivityLogSession {
	session_id: string;
	source: string;
	client?: string | null;
	started_at: string;
	last_event_at: string;
	event_count: number;
	write_count: number;
	read_count: number;
	error_count: number;
	total_duration_ms: number;
	events: ActivityLogEvent[];
}

export interface ActivityLogStats {
	log_path: string;
	exists: boolean;
	size_bytes: number;
	total_entries: number;
	total_sessions: number;
	error_entries: number;
	oldest_ts?: string | null;
	newest_ts?: string | null;
}

export interface ActivityLogResponse {
	stats: ActivityLogStats;
	matched_entries: number;
	entries: ActivityLogEvent[];
	sessions: ActivityLogSession[];
}

export interface PruneLogOptions {
	older_than_days?: number | null;
	keep_last_entries?: number | null;
	clear_all?: boolean;
}

export interface PruneLogReport {
	log_path: string;
	entries_before: number;
	entries_after: number;
	entries_removed: number;
	bytes_before: number;
	bytes_after: number;
}

export interface RestoreReportV2 {
	restored_from: string;
	safety_backup_path: string | null;
	from_schema_version?: number;
	schema_version: number;
	migrated_steps?: number;
}

export interface ConfigExportReportV2 {
	export_path: string;
	watchlist_count: number;
	vip_channels_count: number;
	tags_count: number;
}

export interface ConfigImportReportV2 {
	source_path: string;
	watchlist_imported: number;
	vip_channels_imported: number;
	tags_imported: number;
}

export interface RelatedEventItemV2 {
	id: number;
	date: string;
	title: string;
	start_at: string;
	event_type: string;
	match_reason: string;
}

export interface RelatedEmailItemV2 {
	id: number;
	date: string;
	subject: string;
	sender: string;
	bucket: string;
	urgency: string;
	summary: string;
	received_at: string | null;
	link_url: string | null;
	match_reason: string;
}

export interface RelatedSlackItemV2 {
	id: number;
	channel_id: number;
	date: string;
	channel_name: string;
	author: string;
	summary: string;
	urgency: string;
	posted_at: string;
	link_url: string | null;
	match_reason: string;
}

export interface RelatedActionItemV2 {
	id: number;
	title: string;
	details: string | null;
	source: string;
	source_url?: string | null;
	source_label?: string | null;
	urgency: string;
	status: string;
	due_date: string | null;
	things_dedup_key: string | null;
	match_reason: string;
}

export interface RelatedTopicItemV2 {
	id: number;
	slug: string;
	title: string;
	kind: string;
	stage: string | null;
	latest_headline: string | null;
}

export interface RelatedContextV2 {
	entity_type: string;
	entity_id: number;
	related_events: RelatedEventItemV2[];
	related_emails: RelatedEmailItemV2[];
	related_slack_messages: RelatedSlackItemV2[];
	related_actions: RelatedActionItemV2[];
	related_topics: RelatedTopicItemV2[];
}

export type SlackInspectSelectionV2 =
	| { kind: 'channel'; channel: SlackChannelPreviewV2 }
	| { kind: 'message'; channel: SlackChannelPreviewV2; message: SlackMessagePreviewV2 }
	| { kind: 'dm'; dm: SlackDmPreviewV2 };

export type ClaudeInstructionEntityTypeV2 =
	| 'calendar_event'
	| 'email_item'
	| 'slack_channel'
	| 'slack_message'
	| 'slack_dm'
	| 'tracked_topic'
	| 'action_item'
	| 'global';

export interface ClaudeInstructionV2 {
	id: number;
	entity_type: ClaudeInstructionEntityTypeV2 | string;
	entity_id: number | null;
	entity_title: string;
	date: string | null;
	instruction: string;
	scope: 'next_run' | 'recurring' | string;
	status: 'pending' | 'applied' | 'dismissed' | string;
	applied_note: string;
	applied_at: string | null;
	created_at: string;
	updated_at: string;
}

export interface CreateClaudeInstructionInputV2 {
	entity_type: ClaudeInstructionEntityTypeV2;
	entity_id?: number | null;
	entity_title?: string;
	date?: string | null;
	instruction: string;
	scope?: 'next_run' | 'recurring';
}
