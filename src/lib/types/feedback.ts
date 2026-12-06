export type FeedbackKind = 'feature' | 'bug' | 'polish' | 'idea';
export type FeedbackStatus = 'new' | 'approved' | 'in_progress' | 'shipped' | 'dismissed';
export type FeedbackPriority = 'low' | 'normal' | 'high';

export interface FeedbackContextSnapshot {
	route: string;
	dashboard_tab?: string;
	selected_date?: string | null;
	active_tags?: string[];
	right_rail_mode?: string;
	inspected_event?: { id: number; title: string } | null;
	inspected_topic?: { id: number; name: string } | null;
	theme: string;
	timezone: string;
	viewport: string;
	app_version: string;
}

export interface FeedbackItem {
	id: number;
	kind: FeedbackKind;
	status: FeedbackStatus;
	priority: FeedbackPriority;
	title: string;
	notes: string;
	route: string;
	context_json: string;
	screenshot_path: string | null;
	app_version: string;
	resolution_note: string;
	created_at: string;
	updated_at: string;
}

export interface FeedbackCounts {
	total: number;
	new_count: number;
	approved_count: number;
	in_progress_count: number;
	shipped_count: number;
	dismissed_count: number;
}

export interface CreateFeedbackInput {
	kind?: FeedbackKind;
	priority?: FeedbackPriority;
	title: string;
	notes?: string;
	route?: string;
	context_json?: string;
	screenshot_path?: string | null;
	app_version?: string;
}

export interface UpdateFeedbackInput {
	status?: FeedbackStatus;
	kind?: FeedbackKind;
	priority?: FeedbackPriority;
	title?: string;
	notes?: string;
	resolution_note?: string;
}
