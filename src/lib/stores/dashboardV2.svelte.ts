import * as v2Service from '$lib/services/dashboardV2';
import { isTauri } from '$lib/services/tauri';
import type {
	DayOverviewV2,
	DbStatus,
	DbUpdatedPayload
} from '$lib/types/dashboardV2';

export type V2TabKey = 'summary' | 'calendar' | 'email' | 'slack' | 'research';
export type RightRailMode = 'actions' | 'inspector';

export const V2_TAB_KEYS: readonly V2TabKey[] = [
	'summary',
	'calendar',
	'email',
	'slack',
	'research'
];

let status = $state<DbStatus | null>(null);
let availableDates = $state<string[]>([]);
let selectedDate = $state<string | null>(null);
let overview = $state<DayOverviewV2 | null>(null);
let loading = $state(false);
let seeding = $state(false);
let error = $state<string | null>(null);
let liveEventCount = $state(0);
let lastSyncAt = $state<string | null>(null);
let watcherActive = $state(false);

let activeTab = $state<V2TabKey>('summary');
let rightRailOpen = $state(true);
let rightRailMode = $state<RightRailMode>('actions');
let selectedEventId = $state<number | null>(null);

let activeDbPath = '';

const selectedDateIndex = $derived(
	selectedDate ? availableDates.indexOf(selectedDate) : -1
);
// availableDates is DESC (index 0 = newest, last = oldest)
const canGoPrev = $derived(
	selectedDateIndex >= 0 && selectedDateIndex < availableDates.length - 1
);
const canGoNext = $derived(selectedDateIndex > 0);
const isLatestDate = $derived(selectedDateIndex === 0);

const selectedEvent = $derived(
	selectedEventId !== null && overview
		? (overview.calendar_events.find((e) => e.id === selectedEventId) ?? null)
		: null
);

export function getDashboardV2Store() {
	return {
		get status() {
			return status;
		},
		get availableDates() {
			return availableDates;
		},
		get selectedDate() {
			return selectedDate;
		},
		get overview() {
			return overview;
		},
		get loading() {
			return loading;
		},
		get seeding() {
			return seeding;
		},
		get error() {
			return error;
		},
		get liveEventCount() {
			return liveEventCount;
		},
		get lastSyncAt() {
			return lastSyncAt;
		},
		get watcherActive() {
			return watcherActive;
		},
		get activeTab() {
			return activeTab;
		},
		set activeTab(v: V2TabKey) {
			activeTab = v;
		},
		get rightRailOpen() {
			return rightRailOpen;
		},
		get rightRailMode() {
			return rightRailMode;
		},
		get selectedEventId() {
			return selectedEventId;
		},
		get selectedEvent() {
			return selectedEvent;
		},
		get canGoPrev() {
			return canGoPrev;
		},
		get canGoNext() {
			return canGoNext;
		},
		get isLatestDate() {
			return isLatestDate;
		},

		toggleRightRail() {
			rightRailOpen = !rightRailOpen;
		},

		showActionsRail() {
			rightRailMode = 'actions';
			rightRailOpen = true;
		},

		inspectEvent(eventId: number) {
			selectedEventId = eventId;
			rightRailMode = 'inspector';
			rightRailOpen = true;
		},

		async load(dbPath: string, date?: string | null) {
			activeDbPath = dbPath;
			if (!isTauri()) {
				error = null;
				return;
			}
			loading = true;
			error = null;
			try {
				const res = await v2Service.getDayOverview(dbPath, date ?? selectedDate);
				status = res.status;
				availableDates = res.available_dates;
				selectedDate = res.selected_date;
				overview = res.overview;
				lastSyncAt = new Date().toISOString();
				// If inspected event is no longer in this day's list, fall back cleanly
				if (
					selectedEventId !== null &&
					(!overview || !overview.calendar_events.some((e) => e.id === selectedEventId))
				) {
					selectedEventId = null;
					if (rightRailMode === 'inspector') rightRailMode = 'actions';
				}
			} catch (e) {
				error = String(e);
			} finally {
				loading = false;
			}
		},

		async silentRefresh() {
			if (!activeDbPath || !isTauri()) return;
			try {
				const res = await v2Service.getDayOverview(activeDbPath, selectedDate);
				status = res.status;
				availableDates = res.available_dates;
				selectedDate = res.selected_date;
				overview = res.overview;
				lastSyncAt = new Date().toISOString();
			} catch (e) {
				error = String(e);
			}
		},

		async startWatching(dbPath: string): Promise<() => void> {
			activeDbPath = dbPath;
			if (!isTauri()) return () => {};
			try {
				await v2Service.startDbWatch(dbPath);
				watcherActive = true;
			} catch (e) {
				watcherActive = false;
				console.error('Failed to start SQLite WAL watcher:', e);
			}
			const unlisten = await v2Service.listenDashboardUpdated((payload: DbUpdatedPayload) => {
				liveEventCount += 1;
				lastSyncAt = payload.detected_at;
				void this.silentRefresh();
			});
			return () => {
				unlisten();
			};
		},

		async selectDate(date: string) {
			selectedDate = date;
			if (activeDbPath) {
				await this.load(activeDbPath, date);
			}
		},

		async prevDate() {
			if (!canGoPrev) return;
			await this.selectDate(availableDates[selectedDateIndex + 1]);
		},

		async nextDate() {
			if (!canGoNext) return;
			await this.selectDate(availableDates[selectedDateIndex - 1]);
		},

		async goToLatest() {
			if (availableDates.length === 0) return;
			await this.selectDate(availableDates[0]);
		},

		async seedDemo(dbPath: string, managedDocsDir: string, reset = false) {
			if (!isTauri()) return;
			seeding = true;
			error = null;
			try {
				await v2Service.seedDemoData(dbPath, managedDocsDir, reset);
				await this.load(dbPath, null);
			} catch (e) {
				error = String(e);
			} finally {
				seeding = false;
			}
		},

		async triggerMiddayUpdate(dbPath: string) {
			if (!isTauri()) return;
			seeding = true;
			error = null;
			try {
				await v2Service.seedMiddayUpdate(dbPath, selectedDate);
				// Watcher will also fire, but refresh immediately for crisp UX
				await this.silentRefresh();
			} catch (e) {
				error = String(e);
			} finally {
				seeding = false;
			}
		}
	};
}
