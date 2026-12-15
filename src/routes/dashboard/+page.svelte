<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { Database, Keyboard, Sparkles, X } from 'lucide-svelte';
	import { getDashboardV2Store, V2_TAB_KEYS, type V2TabKey } from '$lib/stores/dashboardV2.svelte';
	import { getSettingsStore } from '$lib/stores/settings.svelte';
	import { isTauri, openUrl } from '$lib/services/tauri';
	import { resolveDisplayTimeZone, todayDateInZone } from '$lib/dashboard/timezone';
	import type { SearchHitV2 } from '$lib/types/dashboardV2';
	import MarkdownViewer from '$lib/components/dashboard/MarkdownViewer.svelte';
	import V2Header from '$lib/components/dashboard/v2/V2Header.svelte';
	import V2TabStrip from '$lib/components/dashboard/v2/V2TabStrip.svelte';
	import V2TagFilterBar from '$lib/components/dashboard/v2/V2TagFilterBar.svelte';
	import V2SummaryTab from '$lib/components/dashboard/v2/V2SummaryTab.svelte';
	import V2CalendarTab from '$lib/components/dashboard/v2/V2CalendarTab.svelte';
	import V2EmailTab from '$lib/components/dashboard/v2/V2EmailTab.svelte';
	import V2SlackTab from '$lib/components/dashboard/v2/V2SlackTab.svelte';
	import V2ResearchTab from '$lib/components/dashboard/v2/V2ResearchTab.svelte';
	import V2TasksTab from '$lib/components/dashboard/v2/V2TasksTab.svelte';
	import V2RightRail from '$lib/components/dashboard/v2/V2RightRail.svelte';
	import V2QuestionEditor from '$lib/components/dashboard/v2/V2QuestionEditor.svelte';
	import V2CommandPalette from '$lib/components/dashboard/v2/V2CommandPalette.svelte';

	const store = getDashboardV2Store();
	const settings = getSettingsStore();
	const inTauri = isTauri();

	let nowTick = $state(Date.now());
	const displayTz = $derived(
		resolveDisplayTimeZone(settings.current.timezone_mode, settings.current.pinned_timezone)
	);
	const todayStr = $derived(todayDateInZone(displayTz.zone, new Date(nowTick)));
	const isTodayDate = $derived(store.selectedDate === todayStr);

	const latestRun = $derived(store.overview?.runs[0] ?? null);

	let paletteOpen = $state(false);
	let shortcutsOpen = $state(false);
	let stopWatch: (() => void) | null = null;
	let watchedPath = '';
	let prevTodayStr = '';

	function handleGoToToday() {
		nowTick = Date.now();
		const freshToday = todayDateInZone(displayTz.zone, new Date(nowTick));
		prevTodayStr = freshToday;
		void store.goToToday(freshToday);
	}

	$effect(() => {
		if (store.lastSyncAt) {
			nowTick = Date.now();
		}
	});

	function syncOnWakeOrRollover(force = false) {
		nowTick = Date.now();
		if (!inTauri || !watchedPath) return;
		const freshToday = todayDateInZone(displayTz.zone, new Date(nowTick));
		const lastMs = store.lastSyncAt ? Date.parse(store.lastSyncAt) : 0;
		const stale = Number.isNaN(lastMs) || Date.now() - lastMs > 15_000;
		const dayRolled = Boolean(prevTodayStr && freshToday !== prevTodayStr);
		if (force || dayRolled || stale) {
			prevTodayStr = freshToday;
			void store.silentRefresh(freshToday);
		}
	}

	onMount(() => {
		const h = window.location.hash.slice(1);
		if ((V2_TAB_KEYS as readonly string[]).includes(h)) {
			store.activeTab = h as V2TabKey;
		}
		store.setTodayProvider(() => todayDateInZone(displayTz.zone));
		prevTodayStr = todayDateInZone(displayTz.zone);

		// Keep `todayStr` reactive across midnight and recover cleanly from macOS overnight sleep
		const clockTimer = window.setInterval(() => {
			const nextNow = Date.now();
			nowTick = nextNow;
			const freshToday = todayDateInZone(displayTz.zone, new Date(nextNow));
			if (prevTodayStr && freshToday !== prevTodayStr) {
				prevTodayStr = freshToday;
				if (inTauri && watchedPath) {
					void store.silentRefresh(freshToday);
				}
			}
		}, 60_000);

		const onFocus = () => syncOnWakeOrRollover(false);
		const onVisibility = () => {
			if (!document.hidden) syncOnWakeOrRollover(false);
		};
		window.addEventListener('focus', onFocus);
		document.addEventListener('visibilitychange', onVisibility);

		const onKey = (e: KeyboardEvent) => {
			if ((e.metaKey || e.ctrlKey) && (e.key === 'k' || e.key === 'K')) {
				// Defer to MarkdownViewer or QuestionEditor when a modal is already open
				if (store.docViewer.open || store.questionEditor.open) return;
				e.preventDefault();
				shortcutsOpen = false;
				paletteOpen = !paletteOpen;
				return;
			}

			if (e.key === 'Escape' && shortcutsOpen) {
				e.preventDefault();
				shortcutsOpen = false;
				return;
			}

			// Single-key dashboard shortcuts: ignore when modifiers are held, typing, or a modal is open
			if (e.metaKey || e.ctrlKey || e.altKey) return;
			if (paletteOpen || shortcutsOpen || store.docViewer.open || store.questionEditor.open) {
				return;
			}
			const target = e.target as HTMLElement | null;
			const tag = target?.tagName;
			if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || target?.isContentEditable) {
				return;
			}

			if (e.key >= '1' && e.key <= '6') {
				const idx = Number(e.key) - 1;
				const next = V2_TAB_KEYS[idx];
				if (next) {
					e.preventDefault();
					store.activeTab = next;
				}
			} else if (e.key === '[' && store.canGoPrev) {
				e.preventDefault();
				void store.prevDate();
			} else if (e.key === ']' && store.canGoNext) {
				e.preventDefault();
				void store.nextDate();
			} else if (e.key === 't' || e.key === 'T') {
				e.preventDefault();
				handleGoToToday();
			} else if (e.key === 'r' || e.key === 'R') {
				e.preventDefault();
				void handleRefresh();
			} else if (e.key === 'a' || e.key === 'A') {
				e.preventDefault();
				store.toggleRightRail();
			} else if (e.key === '?') {
				e.preventDefault();
				shortcutsOpen = true;
			}
		};
		window.addEventListener('keydown', onKey);

		return () => {
			window.clearInterval(clockTimer);
			window.removeEventListener('focus', onFocus);
			document.removeEventListener('visibilitychange', onVisibility);
			window.removeEventListener('keydown', onKey);
			store.setTodayProvider(null);
			stopWatch?.();
			stopWatch = null;
		};
	});

	$effect(() => {
		if (!settings.loaded || !inTauri) return;
		const dbPath = settings.current.db_path || '~/.yarvis/yarvis.db';
		const docsDir = settings.current.managed_docs_dir || '~/.yarvis/docs';
		if (dbPath === watchedPath) return;
		watchedPath = dbPath;

		const initialToday = todayDateInZone(displayTz.zone);
		prevTodayStr = initialToday;
		void store.load(dbPath, initialToday, docsDir, true);
		stopWatch?.();
		void store.startWatching(dbPath).then((unsub) => {
			stopWatch = unsub;
		});
	});

	$effect(() => {
		if (!store.overview) return;
		if (store.pendingTab) {
			const nextTab = store.pendingTab;
			store.setPendingTab(null);
			store.activeTab = nextTab;
		}
		if (store.pendingSearchHit) {
			const hit = store.pendingSearchHit;
			store.setPendingSearchHit(null);
			void handleSearchSelect(hit, false);
		}
	});

	let railWasOpenBeforeTasks: boolean | null = null;
	let prevTab: V2TabKey | null = null;

	$effect(() => {
		const currentTab = store.activeTab;
		if (currentTab !== prevTab) {
			if (currentTab === 'tasks') {
				railWasOpenBeforeTasks = store.rightRailOpen;
				if (store.rightRailOpen) {
					store.toggleRightRail();
				}
			} else if (prevTab === 'tasks' && railWasOpenBeforeTasks !== null) {
				if (railWasOpenBeforeTasks && !store.rightRailOpen) {
					store.toggleRightRail();
				}
				railWasOpenBeforeTasks = null;
			}
			prevTab = currentTab;
		}
		if (currentTab === 'tasks' && store.overview) {
			void store.loadAllQuestions();
		}
	});

	async function toggleTimezoneMode() {
		const nextMode = displayTz.mode === 'pinned' ? 'local' : 'pinned';
		settings.update({ timezone_mode: nextMode });
		await settings.save();
	}

	async function handleRefresh() {
		nowTick = Date.now();
		const freshToday = todayDateInZone(displayTz.zone, new Date(nowTick));
		prevTodayStr = freshToday;
		const dbPath = settings.current.db_path || '~/.yarvis/yarvis.db';
		const docsDir = settings.current.managed_docs_dir || '~/.yarvis/docs';
		const targetDate = store.followingToday ? freshToday : store.selectedDate;
		await store.load(dbPath, targetDate, docsDir);
	}

	async function handleSeedDemo() {
		const dbPath = settings.current.db_path || '~/.yarvis/yarvis.db';
		const docsDir = settings.current.managed_docs_dir || '~/.yarvis/docs';
		await store.seedDemo(dbPath, docsDir, true);
	}

	async function handleMiddayUpdate() {
		const dbPath = settings.current.db_path || '~/.yarvis/yarvis.db';
		await store.triggerMiddayUpdate(dbPath);
	}

	async function handleSearchSelect(hit: SearchHitV2, openExternal: boolean) {
		paletteOpen = false;

		if (openExternal && hit.link_url) {
			void openUrl(hit.link_url);
			return;
		}

		// Open registered markdown documents directly in MarkdownViewer
		if ((hit.entity_type === 'document' || hit.entity_type === 'deep_brief') && hit.doc_id) {
			await store.openDocument(hit.doc_id, hit.title);
			return;
		}

		// Switch date if the hit belongs to another briefing day
		if (hit.date && hit.date !== store.selectedDate && store.availableDates.includes(hit.date)) {
			await store.selectDate(hit.date);
		}

		if (hit.entity_type === 'calendar_event') {
			store.activeTab = 'calendar';
			await store.inspectEvent(hit.entity_id);
			await store.highlightItem(hit.entity_type, hit.entity_id);
			return;
		}

		if (hit.entity_type === 'tracked_topic') {
			store.activeTab = 'research';
			await store.inspectTopic(hit.entity_id);
			await store.highlightItem(hit.entity_type, hit.entity_id);
			return;
		}

		if (hit.entity_type === 'action_item') {
			store.showActionsRail();
			await store.highlightItem(hit.entity_type, hit.entity_id);
			return;
		}

		if (hit.entity_type === 'tracker_ask') {
			const dest = hit.tab.startsWith('trackers/') ? `/${hit.tab}` : '/trackers';
			await goto(dest);
			return;
		}

		if (hit.entity_type === 'question') {
			store.activeTab = 'summary';
			const match = store.overview?.questions.find((q) => q.id === hit.entity_id);
			if (match) store.openQuestionEditor(match);
			return;
		}

		if ((V2_TAB_KEYS as readonly string[]).includes(hit.tab)) {
			store.activeTab = hit.tab as V2TabKey;
			await store.highlightItem(hit.entity_type, hit.entity_id);
		}
	}
</script>

<!-- Locked to exact viewport minus layout fixed top bar (3.5rem) + bottom status bar (2.5rem) -->
<div class="h-[calc(100vh-6rem)] flex flex-col px-4">
	<div class="shrink-0">
		<V2Header
			selectedDate={store.selectedDate}
			canGoPrev={store.canGoPrev}
			canGoNext={store.canGoNext}
			{isTodayDate}
			{latestRun}
			status={store.status}
			{displayTz}
			watcherActive={store.watcherActive}
			liveEventCount={store.liveEventCount}
			loading={store.loading}
			rightRailOpen={store.rightRailOpen}
			onPrevDate={() => void store.prevDate()}
			onNextDate={() => void store.nextDate()}
			onGoToToday={handleGoToToday}
			onToggleTimezoneMode={() => void toggleTimezoneMode()}
			onOpenSearch={() => (paletteOpen = true)}
			onOpenMemory={() => void store.openMemoryDocument(settings.current.managed_docs_dir)}
			onOpenShortcuts={() => (shortcutsOpen = true)}
			onRefresh={() => void handleRefresh()}
			onToggleRightRail={() => store.toggleRightRail()}
		/>
	</div>

	{#if !inTauri}
		<div class="my-6 rounded-xl bg-base-200/60 border border-base-content/10 p-5 max-w-xl">
			<div class="flex items-center gap-2 text-sm font-semibold text-base-content">
				<Database class="w-4 h-4 text-primary" />
				<span>Browser preview mode</span>
			</div>
			<p class="mt-1.5 text-xs text-base-content/65 leading-relaxed">
				Dashboard v2 reads directly from SQLite WAL via Tauri commands. Run
				<code class="px-1 py-0.5 rounded bg-base-300 font-mono">mise run dev</code> to test live
				SQLite queries, high-scale tag filtering, Calendar Inspector, FTS5 search, and WAL push
				updates.
			</p>
		</div>
	{:else if store.error}
		<div class="my-4 rounded-xl bg-error/10 border border-error/30 p-4 text-xs text-error shrink-0">
			<div class="font-semibold">Failed to read SQLite dashboard database</div>
			<div class="mt-1 font-mono opacity-85">{store.error}</div>
		</div>
	{:else if !store.overview && !store.loading}
		<div class="my-8 mx-auto max-w-lg rounded-xl bg-base-200/50 border border-base-content/10 p-6 flex flex-col gap-3">
			<div class="flex items-center gap-2 text-sm font-semibold text-base-content">
				<Database class="w-4 h-4 text-primary" />
				<span>SQLite database initialized — no briefings yet</span>
			</div>
			<p class="text-xs text-base-content/65 leading-relaxed">
				Your WAL database at
				<code class="font-mono text-base-content/85">{store.status?.db_path ?? settings.current.db_path}</code>
				is ready (schema v{store.status?.schema_version ?? 1}). Seed 5 days of realistic v2-native
				demo fixtures:
			</p>
			<div class="flex items-center gap-2">
				<button
					type="button"
					class="btn btn-sm btn-primary gap-1.5"
					disabled={store.seeding}
					onclick={() => void handleSeedDemo()}
				>
					<Sparkles class="w-3.5 h-3.5" />
					<span>{store.seeding ? 'Seeding…' : 'Seed demo fixtures (5 days, 40 tags)'}</span>
				</button>
			</div>
			<div class="pt-1 border-t border-base-content/10 text-xs text-base-content/50">
				Or run from your terminal:
				<pre class="mt-1 p-2 rounded bg-base-300/70 font-mono text-xs text-base-content/80 overflow-x-auto">mise run db:seed</pre>
			</div>
		</div>
	{:else if store.overview}
		{@const ov = store.overview}

		<div class="shrink-0">
			<V2TabStrip
				activeTab={store.activeTab}
				counts={ov.counts}
				onSelect={(k) => (store.activeTab = k)}
			/>

			<V2TagFilterBar
				allTags={ov.all_tags}
				presets={ov.filter_presets}
				selectedTagIds={store.selectedTagIds}
				activeDayTags={ov.counts.active_day_tags}
				totalTags={ov.counts.total_tags}
				onToggleTag={(id) => void store.toggleTag(id)}
				onClearTags={() => void store.clearTags()}
				onTogglePin={(id, cur) => void store.togglePinTag(id, cur)}
				onApplyPreset={(ids) => void store.applyTagPreset(ids)}
				onSavePreset={(name) => void store.saveFilterPreset(name)}
				onDeletePreset={(id) => void store.deleteFilterPreset(id)}
			/>
		</div>

		<!-- Independent scroll panes: Main Tab Canvas + Right Rail -->
		<div class="flex flex-1 min-h-0 overflow-hidden -mx-4">
			<main class="flex-1 min-w-0 overflow-y-auto overscroll-contain px-4 py-4">
				{#if store.activeTab === 'summary'}
					<V2SummaryTab
						day={ov.day}
						runs={ov.runs}
						counts={ov.counts}
						questions={ov.questions}
						selectedTagIds={store.selectedTagIds}
						hasActiveFilters={store.hasActiveFilters}
						displayZone={displayTz.zone}
						seeding={store.seeding}
						onSelectTab={(t) => (store.activeTab = t)}
						onOpenQuestion={(q) => store.openQuestionEditor(q)}
						onDismissQuestion={(id) => void store.dismissQuestion(id)}
						onToggleTag={(id) => void store.toggleTag(id)}
						onClearTags={() => void store.clearTags()}
						onSimulateMiddayUpdate={() => void handleMiddayUpdate()}
					/>
				{:else if store.activeTab === 'calendar'}
					<V2CalendarTab
						calendarSummary={ov.day.calendar_summary}
						selectedDate={ov.day.date}
						events={ov.calendar_events}
						conflicts={ov.conflicts}
						selectedEventId={store.selectedEventId}
						inspectorOpen={store.rightRailOpen && store.rightRailMode === 'inspector'}
						highlightedItem={store.highlightedItem}
						selectedTagIds={store.selectedTagIds}
						hasActiveFilters={store.hasActiveFilters}
						displayZone={displayTz.zone}
						displayZoneShort={displayTz.shortName}
						onInspectEvent={(id) => void store.inspectEvent(id)}
						onToggleConflictResolved={(id, cur) => void store.toggleConflictResolved(id, cur)}
						onToggleTag={(id) => void store.toggleTag(id)}
						onClearTags={() => void store.clearTags()}
					/>
				{:else if store.activeTab === 'email'}
					<V2EmailTab
						emails={ov.emails}
						selectedEmailId={store.rightRailOpen && store.rightRailMode === 'email' ? (store.inspectedEmail?.id ?? null) : null}
						highlightedItem={store.highlightedItem}
						selectedTagIds={store.selectedTagIds}
						hasActiveFilters={store.hasActiveFilters}
						displayZone={displayTz.zone}
						onInspectEmail={(em) => void store.inspectEmail(em)}
						onToggleTag={(id) => void store.toggleTag(id)}
						onClearTags={() => void store.clearTags()}
					/>
				{:else if store.activeTab === 'slack'}
					<V2SlackTab
						channels={ov.slack_channels}
						dms={ov.slack_dms}
						allTags={ov.all_tags}
						briefingDate={ov.day.date}
						selectedSlack={store.rightRailOpen && store.rightRailMode === 'slack' ? store.inspectedSlack : null}
						highlightedItem={store.highlightedItem}
						selectedTagIds={store.selectedTagIds}
						hasActiveFilters={store.hasActiveFilters}
						displayZone={displayTz.zone}
						onInspectSlack={(sel) => void store.inspectSlack(sel)}
						onToggleTag={(id) => void store.toggleTag(id)}
						onClearTags={() => void store.clearTags()}
					/>
				{:else if store.activeTab === 'research'}
					<V2ResearchTab
						topics={ov.tracked_topics}
						items={ov.intel_items}
						selectedTopicId={store.selectedTopicId}
						topicInspectorOpen={store.rightRailOpen && store.rightRailMode === 'topic'}
						highlightedItem={store.highlightedItem}
						selectedTagIds={store.selectedTagIds}
						hasActiveFilters={store.hasActiveFilters}
						displayZone={displayTz.zone}
						onInspectTopic={(id) => void store.inspectTopic(id)}
						onOpenDocument={(docId, title) => void store.openDocument(docId, title)}
						onToggleTag={(id) => void store.toggleTag(id)}
						onClearTags={() => void store.clearTags()}
					/>
				{:else if store.activeTab === 'tasks'}
					<V2TasksTab
						openActions={ov.open_actions}
						completedActions={ov.completed_actions}
						questions={ov.questions}
						allQuestions={store.allQuestions}
						selectedTagIds={store.selectedTagIds}
						hasActiveFilters={store.hasActiveFilters}
						onToggleTag={(id) => void store.toggleTag(id)}
						onClearTags={() => void store.clearTags()}
						onCreateAction={(input) => store.createManualAction(input)}
						onToggleActionDone={(id, cur) => void store.toggleActionDone(id, cur)}
						onDismissAction={(id) => void store.dismissAction(id)}
						onSendActionToThings={(action) => store.sendActionToThings(action)}
						onOpenQuestion={(q) => store.openQuestionEditor(q)}
						onDismissQuestion={(id) => void store.dismissQuestion(id)}
					/>
				{/if}
			</main>

			<!-- Resizable Collapsible Right Rail (Actions <-> Event <-> Topic <-> Email <-> Slack) -->
			{#if store.rightRailOpen}
				<V2RightRail
					mode={store.rightRailMode}
					openActions={ov.open_actions}
					completedActions={ov.completed_actions}
					highlightedItem={store.highlightedItem}
					eventDetail={store.eventDetail}
					detailLoading={store.detailLoading}
					detailError={store.detailError}
					topicDetail={store.topicDetail}
					topicDetailLoading={store.topicDetailLoading}
					topicDetailError={store.topicDetailError}
					inspectedEmail={store.inspectedEmail}
					inspectedSlack={store.inspectedSlack}
					relatedContext={store.relatedContext}
					relatedLoading={store.relatedLoading}
					relatedError={store.relatedError}
					selectedTagIds={store.selectedTagIds}
					hasActiveFilters={store.hasActiveFilters}
					displayZone={displayTz.zone}
					briefingDate={ov.day.date}
					onShowActions={() => store.showActionsRail()}
					onInspectEvent={(id) => void store.inspectEvent(id)}
					onInspectTopic={(id) => void store.inspectTopic(id)}
					onRefreshRelated={async () => {
						if (store.rightRailMode === 'email' && store.inspectedEmail) {
							await store.loadRelatedContext('email_item', store.inspectedEmail.id);
						} else if (store.rightRailMode === 'slack' && store.inspectedSlack) {
							const s = store.inspectedSlack;
							await store.loadRelatedContext(
								s.kind === 'message' ? 'slack_message' : s.kind === 'dm' ? 'slack_dm' : 'slack_channel',
								s.kind === 'message' ? s.message.id : s.kind === 'dm' ? s.dm.id : s.channel.id
							);
						}
					}}
					onToggleTag={(id) => void store.toggleTag(id)}
					onClearTags={() => void store.clearTags()}
					onToggleConflictResolved={(id, cur) => void store.toggleConflictResolved(id, cur)}
					onCreateAction={(input) => store.createManualAction(input)}
					onToggleActionDone={(id, cur) => void store.toggleActionDone(id, cur)}
					onDismissAction={(id) => void store.dismissAction(id)}
					onSendActionToThings={(action) => store.sendActionToThings(action)}
					onOpenDocument={(docId, title) => void store.openDocument(docId, title)}
					onOpenDocumentExternal={(docId, reveal) => void store.openDocumentExternal(docId, reveal)}
				/>
			{/if}
		</div>
	{/if}
</div>

<!-- Hybrid Managed / External Markdown Document Viewer (Meeting Preps & Deep Briefs) -->
<MarkdownViewer
	open={store.docViewer.open}
	title={store.docViewer.title}
	subtitle={store.docViewer.subtitle}
	content={store.docViewer.content}
	loading={store.docViewer.loading}
	error={store.docViewer.error}
	onClose={() => store.closeDocument()}
	onOpenSource={store.docViewer.docId !== null
		? () => void store.openDocumentExternal(store.docViewer.docId!, false)
		: undefined}
	onRevealSource={store.docViewer.docId !== null
		? () => void store.openDocumentExternal(store.docViewer.docId!, true)
		: undefined}
/>

<!-- Interactive Question Answer Modal -->
<V2QuestionEditor
	open={store.questionEditor.open}
	question={store.questionEditor.question}
	saving={store.questionEditor.saving}
	error={store.questionEditor.error}
	onSave={(ans) => void store.saveQuestionAnswer(ans)}
	onClose={() => store.closeQuestionEditor()}
/>

<!-- SQLite FTS5 Command Palette (⌘K) -->
<V2CommandPalette
	open={paletteOpen}
	selectedDate={store.selectedDate}
	onSearch={(q, all) => store.search(q, all)}
	onSelect={(hit, ext) => void handleSearchSelect(hit, ext)}
	onClose={() => (paletteOpen = false)}
/>

<!-- Keyboard Shortcuts Cheat Sheet (?) -->
{#if shortcutsOpen}
	<div class="fixed inset-0 z-50 flex items-center justify-center p-4">
		<button
			type="button"
			class="absolute inset-0 bg-base-300/65 backdrop-blur-xs cursor-default"
			aria-label="Close shortcuts dialog"
			onclick={() => (shortcutsOpen = false)}
		></button>
		<div
			role="dialog"
			aria-modal="true"
			aria-label="Dashboard keyboard shortcuts"
			class="relative w-full max-w-md rounded-xl bg-base-100 border border-base-content/15 shadow-2xl overflow-hidden"
		>
			<div class="flex items-center justify-between px-4 py-3 border-b border-base-content/10 bg-base-200/40">
				<div class="flex items-center gap-2 text-sm font-semibold text-base-content">
					<Keyboard class="w-4 h-4 text-primary" />
					<span>Keyboard Shortcuts</span>
				</div>
				<button
					type="button"
					class="btn btn-ghost btn-xs btn-square"
					aria-label="Close"
					onclick={() => (shortcutsOpen = false)}
				>
					<X class="w-4 h-4" />
				</button>
			</div>
			<div class="p-4 flex flex-col gap-2 text-xs">
				{#each [
					['1 – 6', 'Switch tabs (Summary, Calendar, Email, Slack, Research, Tasks & Qs)'],
					['[ / ]', 'Previous / Next briefing day'],
					['T', 'Jump to Today'],
					['R', 'Refresh Dashboard from SQLite'],
					['A', 'Toggle Right Rail (Actions & Event Inspector)'],
					['F', 'Toggle Tag Filter dropdown'],
					['⌘K', 'Open FTS5 Search Command Palette'],
					['⌘⇧F', 'Capture contextual feedback'],
					['?', 'Show this shortcut guide']
				] as [key, desc] (key)}
					<div class="flex items-center justify-between gap-3 py-1 border-b border-base-content/5 last:border-b-0">
						<span class="text-base-content/75">{desc}</span>
						<kbd class="kbd kbd-xs font-mono shrink-0">{key}</kbd>
					</div>
				{/each}
			</div>
		</div>
	</div>
{/if}
