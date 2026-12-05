import { invoke, isTauri } from './tauri';
import type {
	CreateFeedbackInput,
	FeedbackCounts,
	FeedbackItem,
	UpdateFeedbackInput
} from '$lib/types/feedback';

export async function createFeedback(
	dbPath: string,
	input: CreateFeedbackInput
): Promise<FeedbackItem> {
	return invoke<FeedbackItem>('feedback_create', { dbPath, input });
}

export async function listFeedback(
	dbPath: string,
	status?: string | null,
	kind?: string | null,
	limit?: number
): Promise<FeedbackItem[]> {
	if (!isTauri()) return [];
	return invoke<FeedbackItem[]>('feedback_list', {
		dbPath,
		status: status ?? null,
		kind: kind ?? null,
		limit: limit ?? null
	});
}

export async function getFeedbackCounts(dbPath: string): Promise<FeedbackCounts> {
	if (!isTauri()) {
		return {
			total: 0,
			new_count: 0,
			approved_count: 0,
			in_progress_count: 0,
			shipped_count: 0,
			dismissed_count: 0
		};
	}
	return invoke<FeedbackCounts>('feedback_counts_cmd', { dbPath });
}

export async function updateFeedback(
	dbPath: string,
	id: number,
	input: UpdateFeedbackInput
): Promise<FeedbackItem> {
	return invoke<FeedbackItem>('feedback_update', { dbPath, id, input });
}

export async function deleteFeedback(dbPath: string, id: number): Promise<boolean> {
	return invoke<boolean>('feedback_delete', { dbPath, id });
}

export async function exportFeedbackMarkdown(
	dbPath: string,
	status?: string | null,
	kind?: string | null
): Promise<string> {
	if (!isTauri()) return '';
	return invoke<string>('feedback_export_md', {
		dbPath,
		status: status ?? null,
		kind: kind ?? null
	});
}

export async function captureFeedbackScreenshot(): Promise<string> {
	return invoke<string>('feedback_capture_screenshot');
}

export async function readScreenshotDataUrl(path: string): Promise<string> {
	return invoke<string>('feedback_read_screenshot_data_url', { path });
}

export async function discardScreenshot(path: string): Promise<void> {
	if (!isTauri()) return;
	await invoke<void>('feedback_discard_screenshot', { path });
}
