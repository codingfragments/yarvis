import * as feedbackService from '$lib/services/feedback';
import { captureScreenContext } from '$lib/feedback/context';
import type { FeedbackContextSnapshot, FeedbackCounts } from '$lib/types/feedback';

let modalOpen = $state(false);
let capturedContext = $state<FeedbackContextSnapshot | null>(null);
let counts = $state<FeedbackCounts>({
	total: 0,
	new_count: 0,
	approved_count: 0,
	in_progress_count: 0,
	shipped_count: 0,
	dismissed_count: 0
});

export function getFeedbackStore() {
	return {
		get modalOpen() {
			return modalOpen;
		},
		get capturedContext() {
			return capturedContext;
		},
		get counts() {
			return counts;
		},

		openCapture(route: string, appVersion: string) {
			capturedContext = captureScreenContext(route, appVersion);
			modalOpen = true;
		},

		closeCapture() {
			modalOpen = false;
		},

		async refreshCounts(dbPath: string) {
			try {
				counts = await feedbackService.getFeedbackCounts(dbPath);
			} catch {
				// Non-fatal
			}
		}
	};
}
