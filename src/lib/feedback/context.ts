import { getDashboardV2Store } from '$lib/stores/dashboardV2.svelte';
import { getSettingsStore } from '$lib/stores/settings.svelte';
import { resolveDisplayTimeZone } from '$lib/dashboard/timezone';
import type { FeedbackContextSnapshot } from '$lib/types/feedback';

export function captureScreenContext(route: string, appVersion: string): FeedbackContextSnapshot {
	const settings = getSettingsStore().current;
	const dash = getDashboardV2Store();
	const tz = resolveDisplayTimeZone(settings.timezone_mode, settings.pinned_timezone);

	const snapshot: FeedbackContextSnapshot = {
		route,
		theme: settings.theme,
		timezone: tz.zone,
		viewport:
			typeof window !== 'undefined' ? `${window.innerWidth}x${window.innerHeight}` : 'unknown',
		app_version: appVersion
	};

	if (route.startsWith('/dashboard')) {
		snapshot.dashboard_tab = dash.activeTab;
		snapshot.selected_date = dash.selectedDate;
		snapshot.right_rail_mode = dash.rightRailOpen ? dash.rightRailMode : 'collapsed';

		if (dash.selectedTagIds.length > 0 && dash.overview?.all_tags) {
			const idSet = new Set(dash.selectedTagIds);
			snapshot.active_tags = dash.overview.all_tags
				.filter((t) => idSet.has(t.id))
				.map((t) => `${t.namespace}:${t.slug}`);
		}

		if (dash.rightRailMode === 'inspector' && dash.eventDetail) {
			snapshot.inspected_event = {
				id: dash.eventDetail.id,
				title: dash.eventDetail.title
			};
		} else if (dash.rightRailMode === 'topic' && dash.topicDetail?.topic) {
			snapshot.inspected_topic = {
				id: dash.topicDetail.topic.id,
				name: dash.topicDetail.topic.title
			};
		}
	}

	return snapshot;
}
