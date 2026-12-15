import { tick } from 'svelte';
import * as v2Service from '$lib/services/dashboardV2';
import { isTauri } from '$lib/services/tauri';
import type {
	ActionItemPreviewV2,
	CalendarEventDetailV2,
	CreateManualActionInputV2,
	DayOverviewV2,
	DbStatus,
	DbUpdatedPayload,
	EmailPreviewV2,
	QuestionPreviewV2,
	RelatedContextV2,
	SearchHitV2,
	SlackInspectSelectionV2,
	TrackedTopicDetailV2
} from '$lib/types/dashboardV2';

export type V2TabKey = 'summary' | 'calendar' | 'email' | 'slack' | 'research' | 'tasks';
export type RightRailMode = 'actions' | 'inspector' | 'topic' | 'email' | 'slack';

export const V2_TAB_KEYS: readonly V2TabKey[] = [
	'summary',
	'calendar',
	'email',
	'slack',
	'research',
	'tasks'
];

export interface DocViewerState {
	open: boolean;
	docId: number | null;
	title: string;
	subtitle: string | null;
	content: string | null;
	loading: boolean;
	error: string | null;
}

export interface QuestionEditorState {
	open: boolean;
	question: QuestionPreviewV2 | null;
	saving: boolean;
	error: string | null;
}

let status = $state<DbStatus | null>(null);
let availableDates = $state<string[]>([]);
let selectedDate = $state<string | null>(null);
let selectedTagIds = $state<number[]>([]);
let overview = $state<DayOverviewV2 | null>(null);
let loading = $state(false);
let seeding = $state(false);
let error = $state<string | null>(null);
let liveEventCount = $state(0);
let lastSyncAt = $state<string | null>(null);
let watcherActive = $state(false);

let activeTab = $state<V2TabKey>('summary');
let pendingTab = $state<V2TabKey | null>(null);
let pendingSearchHit = $state<SearchHitV2 | null>(null);
let rightRailOpen = $state(true);
let rightRailMode = $state<RightRailMode>('actions');
let selectedEventId = $state<number | null>(null);
let eventDetail = $state<CalendarEventDetailV2 | null>(null);
let detailLoading = $state(false);
let detailError = $state<string | null>(null);

let selectedTopicId = $state<number | null>(null);
let topicDetail = $state<TrackedTopicDetailV2 | null>(null);
let topicDetailLoading = $state(false);
let topicDetailError = $state<string | null>(null);

let inspectedEmail = $state<EmailPreviewV2 | null>(null);
let inspectedSlack = $state<SlackInspectSelectionV2 | null>(null);
let relatedContext = $state<RelatedContextV2 | null>(null);
let relatedLoading = $state(false);
let relatedError = $state<string | null>(null);

let allQuestions = $state<QuestionPreviewV2[]>([]);
let allQuestionsLoading = $state(false);

let docViewer = $state<DocViewerState>({
	open: false,
	docId: null,
	title: '',
	subtitle: null,
	content: null,
	loading: false,
	error: null
});

let questionEditor = $state<QuestionEditorState>({
	open: false,
	question: null,
	saving: false,
	error: null
});

let highlightedItem = $state<{ entityType: string; entityId: number } | null>(null);
let highlightTimer: ReturnType<typeof setTimeout> | null = null;

let activeDbPath = '';
let activeDocsDir = '';
let followingToday = $state(true);
let todayProvider: (() => string | null) | null = null;
let refreshInFlight = false;
let refreshQueued = false;

const selectedDateIndex = $derived(
	selectedDate ? availableDates.indexOf(selectedDate) : -1
);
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

const hasActiveFilters = $derived(selectedTagIds.length > 0);

async function fetchEventDetail(eventId: number, silent = false) {
	if (!activeDbPath || !isTauri()) return;
	if (!silent) {
		detailLoading = true;
		detailError = null;
	}
	try {
		const detail = await v2Service.getEventDetail(activeDbPath, eventId);
		if (selectedEventId === eventId) {
			eventDetail = detail;
			detailError = null;
		}
	} catch (e) {
		if (selectedEventId === eventId) {
			detailError = String(e);
		}
	} finally {
		if (!silent) detailLoading = false;
	}
}

async function fetchTopicDetail(topicId: number, silent = false) {
	if (!activeDbPath || !isTauri()) return;
	if (!silent) {
		topicDetailLoading = true;
		topicDetailError = null;
	}
	try {
		const detail = await v2Service.getTopicDetail(activeDbPath, activeDocsDir || null, topicId);
		if (selectedTopicId === topicId) {
			topicDetail = detail;
			topicDetailError = null;
		}
	} catch (e) {
		if (selectedTopicId === topicId) {
			topicDetailError = String(e);
		}
	} finally {
		if (!silent) topicDetailLoading = false;
	}
}

export function getDashboardV2Store() {
	function reconcileInspectedSlack() {
		const cur = inspectedSlack;
		if (!cur) return;
		if (!overview) {
			inspectedSlack = null;
			if (rightRailMode === 'slack') rightRailMode = 'actions';
			return;
		}
		if (cur.kind === 'dm') {
			const fresh = overview.slack_dms.find((d) => d.id === cur.dm.id);
			if (fresh) {
				inspectedSlack = { kind: 'dm', dm: fresh };
			} else {
				inspectedSlack = null;
				if (rightRailMode === 'slack') rightRailMode = 'actions';
			}
			return;
		}
		if (cur.kind === 'channel') {
			const fresh = overview.slack_channels.find((c) => c.id === cur.channel.id);
			if (fresh) {
				inspectedSlack = { kind: 'channel', channel: fresh };
			} else {
				inspectedSlack = null;
				if (rightRailMode === 'slack') rightRailMode = 'actions';
			}
			return;
		}
		const freshCh = overview.slack_channels.find((c) => c.id === cur.channel.id);
		const freshMsg = freshCh?.messages.find((m) => m.id === cur.message.id);
		if (freshCh && freshMsg) {
			inspectedSlack = { kind: 'message', channel: freshCh, message: freshMsg };
		} else {
			inspectedSlack = null;
			if (rightRailMode === 'slack') rightRailMode = 'actions';
		}
	}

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
		get selectedTagIds() {
			return selectedTagIds;
		},
		get hasActiveFilters() {
			return hasActiveFilters;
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
		get eventDetail() {
			return eventDetail;
		},
		get detailLoading() {
			return detailLoading;
		},
		get detailError() {
			return detailError;
		},
		get selectedTopicId() {
			return selectedTopicId;
		},
		get topicDetail() {
			return topicDetail;
		},
		get topicDetailLoading() {
			return topicDetailLoading;
		},
		get topicDetailError() {
			return topicDetailError;
		},
		get inspectedEmail() {
			return inspectedEmail;
		},
		get inspectedSlack() {
			return inspectedSlack;
		},
		get relatedContext() {
			return relatedContext;
		},
		get relatedLoading() {
			return relatedLoading;
		},
		get relatedError() {
			return relatedError;
		},
		get allQuestions() {
			return allQuestions;
		},
		get allQuestionsLoading() {
			return allQuestionsLoading;
		},
		get docViewer() {
			return docViewer;
		},
		get questionEditor() {
			return questionEditor;
		},
		get highlightedItem() {
			return highlightedItem;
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
		get followingToday() {
			return followingToday;
		},

		setTodayProvider(fn: (() => string | null) | null) {
			todayProvider = fn;
		},

		toggleRightRail() {
			rightRailOpen = !rightRailOpen;
		},

		showActionsRail() {
			rightRailMode = 'actions';
			rightRailOpen = true;
		},

		async inspectEvent(eventId: number) {
			const changed = selectedEventId !== eventId;
			selectedEventId = eventId;
			rightRailMode = 'inspector';
			rightRailOpen = true;
			if (changed) {
				eventDetail = null;
			}
			await fetchEventDetail(eventId, !changed && eventDetail !== null);
		},

		async inspectTopic(topicId: number) {
			const changed = selectedTopicId !== topicId;
			selectedTopicId = topicId;
			rightRailMode = 'topic';
			rightRailOpen = true;
			if (changed) {
				topicDetail = null;
			}
			await fetchTopicDetail(topicId, !changed && topicDetail !== null);
		},

		async loadRelatedContext(entityType: string, entityId: number) {
			if (!activeDbPath || !isTauri()) return;
			relatedLoading = true;
			relatedError = null;
			try {
				relatedContext = await v2Service.getRelatedContext(activeDbPath, entityType, entityId);
			} catch (e) {
				relatedError = String(e);
			} finally {
				relatedLoading = false;
			}
		},

		async inspectEmail(email: EmailPreviewV2) {
			inspectedEmail = email;
			rightRailMode = 'email';
			rightRailOpen = true;
			relatedContext = null;
			await this.loadRelatedContext('email_item', email.id);
		},

		async inspectSlack(sel: SlackInspectSelectionV2) {
			inspectedSlack = sel;
			rightRailMode = 'slack';
			rightRailOpen = true;
			relatedContext = null;
			if (sel.kind === 'message') {
				await this.loadRelatedContext('slack_message', sel.message.id);
			} else if (sel.kind === 'dm') {
				await this.loadRelatedContext('slack_dm', sel.dm.id);
			} else {
				await this.loadRelatedContext('slack_channel', sel.channel.id);
			}
		},

		async loadAllQuestions() {
			if (!activeDbPath || !isTauri()) return;
			allQuestionsLoading = true;
			try {
				allQuestions = await v2Service.listAllQuestions(activeDbPath);
			} catch {
				// Non-fatal
			} finally {
				allQuestionsLoading = false;
			}
		},

		async toggleConflictResolved(conflictId: number, currentResolved: boolean) {
			if (!activeDbPath || !isTauri()) return;
			try {
				await v2Service.setConflictResolved(activeDbPath, conflictId, !currentResolved);
				await this.silentRefresh();
			} catch (e) {
				error = String(e);
			}
		},

		async createManualAction(input: CreateManualActionInputV2) {
			if (!activeDbPath || !isTauri()) return null;
			try {
				const created = await v2Service.createAction(activeDbPath, {
					...input,
					first_seen_date: input.first_seen_date ?? selectedDate
				});
				await this.silentRefresh();
				return created;
			} catch (e) {
				error = String(e);
				return null;
			}
		},

		async applyTagPreset(tagIds: number[]) {
			selectedTagIds = [...tagIds];
			await this.silentRefresh();
		},

		async saveFilterPreset(name: string) {
			if (!activeDbPath || !isTauri() || selectedTagIds.length === 0) return;
			try {
				await v2Service.saveFilterPreset(activeDbPath, name, selectedTagIds);
				await this.silentRefresh();
			} catch (e) {
				error = String(e);
			}
		},

		async deleteFilterPreset(id: number) {
			if (!activeDbPath || !isTauri()) return;
			try {
				await v2Service.deleteFilterPreset(activeDbPath, id);
				await this.silentRefresh();
			} catch (e) {
				error = String(e);
			}
		},

		async toggleActionDone(actionId: number, currentStatus: string) {
			if (!activeDbPath || !isTauri()) return;
			const nextStatus = currentStatus === 'done' ? 'open' : 'done';
			try {
				await v2Service.setActionStatus(activeDbPath, actionId, nextStatus);
				await this.silentRefresh();
			} catch (e) {
				error = String(e);
			}
		},

		async dismissAction(actionId: number) {
			if (!activeDbPath || !isTauri()) return;
			try {
				await v2Service.setActionStatus(activeDbPath, actionId, 'dismissed');
				await this.silentRefresh();
			} catch (e) {
				error = String(e);
			}
		},

		async sendActionToThings(action: ActionItemPreviewV2) {
			if (!activeDbPath || !isTauri()) return null;
			try {
				const res = await v2Service.sendV2ActionToThings(activeDbPath, action);
				await this.silentRefresh();
				return res;
			} catch (e) {
				error = String(e);
				return null;
			}
		},

		openQuestionEditor(q: QuestionPreviewV2) {
			questionEditor = {
				open: true,
				question: q,
				saving: false,
				error: null
			};
		},

		closeQuestionEditor() {
			questionEditor = {
				...questionEditor,
				open: false
			};
		},

		async saveQuestionAnswer(answer: string) {
			const target = questionEditor.question;
			if (!activeDbPath || !isTauri() || !target) return;
			questionEditor = { ...questionEditor, saving: true, error: null };
			try {
				await v2Service.answerQuestion(activeDbPath, target.id, answer);
				questionEditor = { open: false, question: null, saving: false, error: null };
				await this.silentRefresh();
				if (allQuestions.length > 0) {
					void this.loadAllQuestions();
				}
			} catch (e) {
				questionEditor = { ...questionEditor, saving: false, error: String(e) };
			}
		},

		async dismissQuestion(questionId: number) {
			if (!activeDbPath || !isTauri()) return;
			try {
				await v2Service.closeQuestion(activeDbPath, questionId, 'dismissed');
				await this.silentRefresh();
				if (allQuestions.length > 0) {
					void this.loadAllQuestions();
				}
			} catch (e) {
				error = String(e);
			}
		},

		async search(query: string, allHistory = false): Promise<SearchHitV2[]> {
			if (!activeDbPath || !isTauri()) return [];
			return v2Service.searchFts(
				activeDbPath,
				query,
				allHistory ? null : selectedDate,
				30
			);
		},

		async highlightItem(entityType: string, entityId: number) {
			if (highlightTimer) clearTimeout(highlightTimer);
			highlightedItem = { entityType, entityId };
			await tick();
			// Give DOM one animation frame after tab/date switch before scrolling
			requestAnimationFrame(() => {
				const el = document.querySelector(
					`[data-v2-item="${entityType}-${entityId}"]`
				) as HTMLElement | null;
				el?.scrollIntoView({ behavior: 'smooth', block: 'center' });
			});
			highlightTimer = setTimeout(() => {
				highlightedItem = null;
				highlightTimer = null;
			}, 3000);
		},

		async openDocument(docId: number, fallbackTitle = 'Document') {
			if (!activeDbPath || !isTauri()) return;
			docViewer = {
				open: true,
				docId,
				title: fallbackTitle,
				subtitle: null,
				content: null,
				loading: true,
				error: null
			};
			try {
				const res = await v2Service.readDocument(activeDbPath, docId);
				docViewer = {
					open: true,
					docId: res.document.id,
					title: res.document.title,
					subtitle: `${res.document.ownership} · ${res.document.path}`,
					content: res.content,
					loading: false,
					error: null
				};
			} catch (e) {
				docViewer = {
					...docViewer,
					loading: false,
					error: String(e)
				};
			}
		},

		async openMemoryDocument(docsDir?: string | null) {
			if (!activeDbPath || !isTauri()) return;
			docViewer = {
				open: true,
				docId: null,
				title: 'Yarvis Memory (memory.md)',
				subtitle: null,
				content: null,
				loading: true,
				error: null
			};
			try {
				const res = await v2Service.readMemoryDocument(activeDbPath, docsDir);
				docViewer = {
					open: true,
					docId: res.document.id,
					title: res.document.title,
					subtitle: `${res.document.ownership} · ${res.document.path}`,
					content: res.content,
					loading: false,
					error: null
				};
			} catch (e) {
				docViewer = {
					...docViewer,
					loading: false,
					error: String(e)
				};
			}
		},

		async openDocumentExternal(docId: number, reveal = false) {
			if (!activeDbPath || !isTauri()) return;
			try {
				await v2Service.openDocumentExternal(activeDbPath, docId, reveal);
			} catch (e) {
				error = String(e);
			}
		},

		closeDocument() {
			docViewer = {
				...docViewer,
				open: false
			};
		},

		async load(
			dbPath: string,
			date?: string | null,
			managedDocsDir?: string | null,
			followToday?: boolean
		) {
			activeDbPath = dbPath;
			if (managedDocsDir !== undefined) activeDocsDir = managedDocsDir ?? '';
			if (followToday !== undefined) {
				followingToday = followToday;
			}
			if (!isTauri()) {
				error = null;
				return;
			}
			loading = true;
			error = null;
			try {
				const liveToday = todayProvider?.() ?? null;
				const requestedDate =
					date !== undefined
						? date
						: followingToday && liveToday
							? liveToday
							: selectedDate;
				const res = await v2Service.getDayOverview(
					dbPath,
					requestedDate,
					selectedTagIds,
					activeDocsDir || null
				);
				status = res.status;
				availableDates = res.available_dates;
				selectedDate = res.selected_date;
				overview = res.overview;
				lastSyncAt = new Date().toISOString();
				if (
					selectedEventId !== null &&
					(!overview || !overview.calendar_events.some((e) => e.id === selectedEventId))
				) {
					selectedEventId = null;
					eventDetail = null;
					if (rightRailMode === 'inspector') rightRailMode = 'actions';
				} else if (selectedEventId !== null && rightRailMode === 'inspector') {
					void fetchEventDetail(selectedEventId, true);
				}
				if (selectedTopicId !== null && rightRailMode === 'topic') {
					void fetchTopicDetail(selectedTopicId, true);
				}
				if (
					inspectedEmail !== null &&
					(!overview || !overview.emails.some((e) => e.id === inspectedEmail!.id))
				) {
					inspectedEmail = null;
					if (rightRailMode === 'email') rightRailMode = 'actions';
				}
				reconcileInspectedSlack();
			} catch (e) {
				error = String(e);
			} finally {
				loading = false;
			}
		},

		async silentRefresh(todayOverride?: string | null) {
			if (!activeDbPath || !isTauri()) return;
			if (refreshInFlight) {
				refreshQueued = true;
				return;
			}
			refreshInFlight = true;
			try {
				do {
					refreshQueued = false;
					const liveToday = todayOverride ?? todayProvider?.() ?? null;
					const targetDate = followingToday && liveToday ? liveToday : selectedDate;
					const res = await v2Service.getDayOverview(
						activeDbPath,
						targetDate,
						selectedTagIds,
						activeDocsDir || null
					);
					status = res.status;
					availableDates = res.available_dates;
					selectedDate = res.selected_date;
					overview = res.overview;
					lastSyncAt = new Date().toISOString();
					if (
						selectedEventId !== null &&
						(!overview || !overview.calendar_events.some((e) => e.id === selectedEventId))
					) {
						selectedEventId = null;
						eventDetail = null;
						if (rightRailMode === 'inspector') rightRailMode = 'actions';
					} else if (selectedEventId !== null && rightRailMode === 'inspector') {
						await fetchEventDetail(selectedEventId, true);
					}
					if (selectedTopicId !== null && rightRailMode === 'topic') {
						await fetchTopicDetail(selectedTopicId, true);
					}
					if (
						inspectedEmail !== null &&
						(!overview || !overview.emails.some((e) => e.id === inspectedEmail!.id))
					) {
						inspectedEmail = null;
						if (rightRailMode === 'email') rightRailMode = 'actions';
					}
					reconcileInspectedSlack();
				} while (refreshQueued);
			} catch (e) {
				error = String(e);
			} finally {
				refreshInFlight = false;
			}
		},

		async toggleTag(tagId: number) {
			if (selectedTagIds.includes(tagId)) {
				selectedTagIds = selectedTagIds.filter((id) => id !== tagId);
			} else {
				selectedTagIds = [...selectedTagIds, tagId];
			}
			await this.silentRefresh();
		},

		async clearTags() {
			if (selectedTagIds.length === 0) return;
			selectedTagIds = [];
			await this.silentRefresh();
		},

		async togglePinTag(tagId: number, currentPinned: boolean) {
			if (!activeDbPath || !isTauri()) return;
			try {
				await v2Service.setTagPinned(activeDbPath, tagId, !currentPinned);
				await this.silentRefresh();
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
			const liveToday = todayProvider?.() ?? null;
			followingToday = Boolean(liveToday && date === liveToday);
			selectedDate = date;
			if (activeDbPath) {
				await this.load(activeDbPath, date, undefined, followingToday);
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

		async goToToday(todayStr: string) {
			followingToday = true;
			if (!activeDbPath) return;
			await this.load(activeDbPath, todayStr, activeDocsDir, true);
		},

		async seedDemo(dbPath: string, managedDocsDir: string, reset = false) {
			if (!isTauri()) return;
			seeding = true;
			error = null;
			try {
				await v2Service.seedDemoData(dbPath, managedDocsDir, reset);
				selectedTagIds = [];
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
				await this.silentRefresh();
			} catch (e) {
				error = String(e);
			} finally {
				seeding = false;
			}
		},

		async triggerTagStress(dbPath: string, tagCount = 80) {
			if (!isTauri()) return;
			seeding = true;
			error = null;
			try {
				await v2Service.seedTagStress(dbPath, tagCount);
				await this.silentRefresh();
			} catch (e) {
				error = String(e);
			} finally {
				seeding = false;
			}
		},

		get pendingTab() {
			return pendingTab;
		},
		setPendingTab(tab: V2TabKey | null) {
			pendingTab = tab;
		},
		get pendingSearchHit() {
			return pendingSearchHit;
		},
		setPendingSearchHit(hit: SearchHitV2 | null) {
			pendingSearchHit = hit;
		}
	};
}
