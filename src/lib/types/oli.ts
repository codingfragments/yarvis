export type OliAskState = 'open' | 'in_progress' | 'answered' | 'passed' | 'fyi';
export type OliGroup = 'corpdev' | 'product' | 'eng' | 'sales' | 'other';
export type OliPersonGroup = OliGroup | 'exec';
export type OliTriageState = 'snooze' | 'mute' | 'answered';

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

export interface OliResponseItem {
	who: string;
	group?: string | null;
	date: string;
	summary: string;
}

export interface OliAskRecord {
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
	owner_group: OliGroup | string;
	state: OliAskState | string;
	interest: 'high' | 'medium' | 'low' | string;
	reaction: string | null;
	next_step: string | null;
	first_seen: string;
	last_activity: string;
	last_changed: string;
	oli_seen_at: string | null;
	first_response_days: number | null;
	responses: OliResponseItem[];
	followups: string[];
	followup_notes: string[];
	aliases: string[];
	history: unknown[];
	thread: unknown;
	triage_state: OliTriageState | null;
	triage_snooze_until: string | null;
	triage_pinned: boolean;
	triage_note: string;
	triage_note_seen_at: string | null;
	triage_updated_at: string | null;
	updated_at: string;
}

export interface OliTopicTriageRecord {
	tracker_slug: string;
	topic: string;
	pinned: boolean;
	muted: boolean;
	note: string;
	note_seen_at: string | null;
	updated_at: string;
}

export interface OliUpdateRecord {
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

export interface OliPersonRecord {
	name: string;
	owner_group: OliPersonGroup | string;
	title: string | null;
	basis: string | null;
	notes: string;
	updated_at: string;
}

export interface OliRunRecord {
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

export interface OliDashboardState {
	tracker_slug: string | null;
	trackers: AskTrackerRecord[];
	asks: OliAskRecord[];
	topic_triage: OliTopicTriageRecord[];
	updates: OliUpdateRecord[];
	people: OliPersonRecord[];
	runs: OliRunRecord[];
	cursors: Record<string, string>;
	window: Record<string, unknown>;
	unknown_people: string[];
}

export interface OliImportReport {
	tracker_slug: string;
	source_dir: string;
	asks_imported: number;
	updates_imported: number;
	people_imported: number;
	runs_imported: number;
	triage_imported: number;
}

export interface OliExportReport {
	tracker_slug: string;
	export_path: string;
	asks_count: number;
	updates_count: number;
	people_count: number;
	runs_count: number;
}

export interface ResetOliReport {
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
	oli_asks: number;
	oli_updates: number;
	oli_people: number;
	feedback_items: number;
	claude_instructions: number;
}

export interface OliSetAskTriageInput {
	tracker_slug?: string | null;
	id: string;
	triage_state?: OliTriageState | null;
	triage_snooze_until?: string | null;
	triage_pinned?: boolean;
	triage_note?: string;
}

export interface OliSetTopicTriageInput {
	tracker_slug?: string | null;
	topic: string;
	pinned?: boolean;
	muted?: boolean;
	note?: string;
}

export interface OliPersonInput {
	name: string;
	group: OliPersonGroup;
	title?: string | null;
	basis?: string | null;
	notes?: string | null;
}
