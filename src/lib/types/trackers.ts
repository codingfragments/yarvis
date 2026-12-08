export type TrackerAskState = 'open' | 'in_progress' | 'answered' | 'passed' | 'fyi';
export type TrackerGroup = 'corpdev' | 'product' | 'eng' | 'sales' | 'other';
export type TrackerPersonGroup = TrackerGroup | 'exec';
export type TrackerTriageState = 'snooze' | 'mute' | 'answered';

export interface AskTrackerRecord {
	slug: string;
	display_name: string;
	person_name: string;
	role_label: string;
	email: string;
	slack_user_id: string;
	aliases: string[];
	exclude_names: string[];
	accent_color: string;
	show_on_home: boolean;
	sort_order: number;
	active: boolean;
	updated_at: string;
	ask_count: number;
	open_count: number;
}

export interface UpsertAskTrackerInput {
	slug: string;
	display_name: string;
	person_name: string;
	role_label?: string;
	email?: string;
	slack_user_id?: string;
	aliases?: string[];
	exclude_names?: string[];
	accent_color?: string;
	show_on_home?: boolean;
	sort_order?: number;
	active?: boolean;
}

export interface TrackerResponseItem {
	who: string;
	group?: string | null;
	date: string;
	summary: string;
}

export interface TrackerAskRecord {
	seq_id: number;
	tracker_slug: string;
	id: string;
	source: string;
	source_id: string;
	url: string | null;
	also: unknown;
	subject: string;
	topic: string;
	theme: string;
	company: string | null;
	ask_date: string;
	ask_type: string;
	summary: string;
	quote: string;
	to: string[];
	owner: string;
	owner_title: string | null;
	owner_group: TrackerGroup | string;
	state: TrackerAskState | string;
	interest: 'high' | 'medium' | 'low' | string;
	reaction: string | null;
	next_step: string | null;
	first_seen: string;
	last_activity: string;
	last_changed: string;
	principal_seen_at: string | null;
	first_response_days: number | null;
	responses: TrackerResponseItem[];
	followups: string[];
	followup_notes: string[];
	aliases: string[];
	history: unknown[];
	thread: unknown;
	triage_state: TrackerTriageState | null;
	triage_snooze_until: string | null;
	triage_pinned: boolean;
	triage_note: string;
	triage_note_seen_at: string | null;
	triage_updated_at: string | null;
	updated_at: string;
}

export interface TrackerTopicTriageRecord {
	tracker_slug: string;
	topic: string;
	pinned: boolean;
	muted: boolean;
	note: string;
	note_seen_at: string | null;
	updated_at: string;
}

export interface TrackerUpdateRecord {
	id: number;
	tracker_slug: string;
	dedup_key: string;
	topic: string;
	company: string | null;
	update_date: string;
	who: string;
	owner_group: string;
	summary: string;
	url: string | null;
	source: string;
	meeting: string | null;
	first_seen: string;
}

export interface TrackerPersonRecord {
	name: string;
	owner_group: TrackerPersonGroup | string;
	title: string | null;
	basis: string | null;
	notes: string;
	updated_at: string;
}

export interface TrackerRunRecord {
	id: number;
	tracker_slug: string;
	run_at: string;
	kind: string;
	added: number;
	changed: number;
	updates_added: number;
	problems: string[];
	cursors: Record<string, string>;
}

export interface TrackerDashboardState {
	tracker_slug: string | null;
	trackers: AskTrackerRecord[];
	asks: TrackerAskRecord[];
	topic_triage: TrackerTopicTriageRecord[];
	updates: TrackerUpdateRecord[];
	people: TrackerPersonRecord[];
	runs: TrackerRunRecord[];
	cursors: Record<string, string>;
	window: Record<string, unknown>;
	unknown_people: string[];
}

export interface TrackerImportReport {
	tracker_slug: string;
	source_dir: string;
	asks_imported: number;
	updates_imported: number;
	people_imported: number;
	runs_imported: number;
	triage_imported: number;
}

export interface TrackerExportReport {
	tracker_slug: string;
	export_path: string;
	asks_count: number;
	updates_count: number;
	people_count: number;
	runs_count: number;
}

export interface ResetTrackersReport {
	asks_deleted: number;
	updates_deleted: number;
	people_deleted: number;
	runs_deleted: number;
}

export interface DbDomainCounts {
	briefing_days: number;
	calendar_events: number;
	open_actions: number;
	watchlist_items: number;
	vip_slack_channels: number;
	tracker_asks: number;
	tracker_updates: number;
	tracker_people: number;
	feedback_items: number;
	claude_instructions: number;
}

export interface SchemaChangelogEntry {
	id: number;
	schema_version: number;
	migration_name: string;
	domain: string;
	app_version: string;
	event_kind: string;
	summary: string;
	checksum: string;
	applied_at: string;
}

export interface DbMetadataAndChangelog {
	latest_schema_version: number;
	metadata: Record<string, string>;
	changelog: SchemaChangelogEntry[];
}

export interface SetTrackerAskTriageInput {
	tracker_slug?: string | null;
	id: string;
	triage_state?: TrackerTriageState | null;
	triage_snooze_until?: string | null;
	triage_pinned?: boolean;
	triage_note?: string;
}

export interface SetTrackerTopicTriageInput {
	tracker_slug?: string | null;
	topic: string;
	pinned?: boolean;
	muted?: boolean;
	note?: string;
}

export interface TrackerPersonInput {
	name: string;
	group: TrackerPersonGroup;
	title?: string | null;
	basis?: string | null;
	notes?: string | null;
}
