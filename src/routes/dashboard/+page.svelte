<script lang="ts">
	import { onMount } from 'svelte';
	import { Database, Sparkles } from 'lucide-svelte';
	import { getDashboardV2Store, V2_TAB_KEYS, type V2TabKey } from '$lib/stores/dashboardV2.svelte';
	import { getSettingsStore } from '$lib/stores/settings.svelte';
	import { isTauri } from '$lib/services/tauri';
	import { resolveDisplayTimeZone } from '$lib/dashboard/timezone';
	import MarkdownViewer from '$lib/components/dashboard/MarkdownViewer.svelte';
	import V2Header from '$lib/components/dashboard/v2/V2Header.svelte';
	import V2TabStrip from '$lib/components/dashboard/v2/V2TabStrip.svelte';
	import V2TagFilterBar from '$lib/components/dashboard/v2/V2TagFilterBar.svelte';
	import V2TagPills from '$lib/components/dashboard/v2/V2TagPills.svelte';
	import V2SummaryTab from '$lib/components/dashboard/v2/V2SummaryTab.svelte';
	import V2CalendarTab from '$lib/components/dashboard/v2/V2CalendarTab.svelte';
	import V2RightRail from '$lib/components/dashboard/v2/V2RightRail.svelte';
	import V2QuestionEditor from '$lib/components/dashboard/v2/V2QuestionEditor.svelte';

	const store = getDashboardV2Store();
	const settings = getSettingsStore();
	const inTauri = isTauri();

	const displayTz = $derived(
		resolveDisplayTimeZone(settings.current.timezone_mode, settings.current.pinned_timezone)
	);

	const latestRun = $derived(store.overview?.runs[0] ?? null);

	let stopWatch: (() => void) | null = null;
	let watchedPath = '';

	onMount(() => {
		const h = window.location.hash.slice(1);
		if ((V2_TAB_KEYS as readonly string[]).includes(h)) {
			store.activeTab = h as V2TabKey;
		}
		return () => {
			stopWatch?.();
			stopWatch = null;
		};
	});

	$effect(() => {
		if (!settings.loaded || !inTauri) return;
		const dbPath = settings.current.db_path || '~/.yarvis/yarvis.db';
		if (dbPath === watchedPath) return;
		watchedPath = dbPath;

		void store.load(dbPath);
		stopWatch?.();
		void store.startWatching(dbPath).then((unsub) => {
			stopWatch = unsub;
		});
	});

	async function toggleTimezoneMode() {
		const nextMode = displayTz.mode === 'pinned' ? 'local' : 'pinned';
		settings.update({ timezone_mode: nextMode });
		await settings.save();
	}

	async function handleRefresh() {
		const dbPath = settings.current.db_path || '~/.yarvis/yarvis.db';
		await store.load(dbPath, store.selectedDate);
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
</script>

<!-- Locked to exact viewport minus layout fixed top bar (3.5rem) + bottom status bar (2.5rem) -->
<div class="h-[calc(100vh-6rem)] flex flex-col px-4">
	<div class="shrink-0">
		<V2Header
			selectedDate={store.selectedDate}
			canGoPrev={store.canGoPrev}
			canGoNext={store.canGoNext}
			isLatestDate={store.isLatestDate}
			{latestRun}
			status={store.status}
			{displayTz}
			watcherActive={store.watcherActive}
			liveEventCount={store.liveEventCount}
			loading={store.loading}
			rightRailOpen={store.rightRailOpen}
			onPrevDate={() => void store.prevDate()}
			onNextDate={() => void store.nextDate()}
			onGoToLatest={() => void store.goToLatest()}
			onToggleTimezoneMode={() => void toggleTimezoneMode()}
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
				SQLite queries, high-scale tag filtering, Calendar Inspector, Actions, and WAL push updates.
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
				selectedTagIds={store.selectedTagIds}
				activeDayTags={ov.counts.active_day_tags}
				totalTags={ov.counts.total_tags}
				onToggleTag={(id) => void store.toggleTag(id)}
				onClearTags={() => void store.clearTags()}
				onTogglePin={(id, cur) => void store.togglePinTag(id, cur)}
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
					<div class="flex flex-col gap-2 max-w-4xl">
						{#if ov.emails.length === 0}
							<div class="rounded-lg bg-base-200/35 border border-base-content/10 px-4 py-6 text-xs text-base-content/55 flex items-center justify-between">
								<span>
									{store.hasActiveFilters
										? 'No emails match the active tag filters.'
										: 'No emails for this day.'}
								</span>
								{#if store.hasActiveFilters}
									<button
										type="button"
										class="btn btn-xs btn-ghost text-primary"
										onclick={() => void store.clearTags()}
									>
										Clear filters
									</button>
								{/if}
							</div>
						{:else}
							{#each ov.emails as em (em.id)}
								<div class="rounded-lg bg-base-200/45 border border-base-content/10 px-3.5 py-2.5 flex flex-col gap-1.5">
									<div class="flex items-center justify-between gap-2">
										<span class="text-sm font-medium text-base-content/95">{em.subject}</span>
										<span
											class="badge badge-xs font-mono {em.bucket === 'act_today'
												? 'badge-warning badge-soft'
												: 'badge-ghost'}"
										>
											{em.bucket}
										</span>
									</div>
									<div class="text-xs text-base-content/50">{em.sender}</div>
									<p class="text-xs text-base-content/75 leading-relaxed">{em.summary}</p>
									<V2TagPills
										tags={em.tags}
										selectedTagIds={store.selectedTagIds}
										onToggleTag={(id) => void store.toggleTag(id)}
									/>
								</div>
							{/each}
						{/if}
					</div>
				{:else if store.activeTab === 'slack'}
					<div class="flex flex-col gap-2 max-w-4xl">
						{#if ov.slack_channels.length === 0}
							<div class="rounded-lg bg-base-200/35 border border-base-content/10 px-4 py-6 text-xs text-base-content/55 flex items-center justify-between">
								<span>
									{store.hasActiveFilters
										? 'No Slack channels match the active tag filters.'
										: 'No Slack updates for this day.'}
								</span>
								{#if store.hasActiveFilters}
									<button
										type="button"
										class="btn btn-xs btn-ghost text-primary"
										onclick={() => void store.clearTags()}
									>
										Clear filters
									</button>
								{/if}
							</div>
						{:else}
							{#each ov.slack_channels as ch (ch.id)}
								<div class="rounded-lg bg-base-200/45 border border-base-content/10 px-3.5 py-2.5 flex flex-col gap-1.5">
									<div class="flex items-center justify-between gap-2">
										<span class="text-sm font-medium font-mono text-base-content/95">
											{ch.channel_name}
										</span>
										<span class="text-xs font-mono text-base-content/55">
											{ch.activity_level} · {ch.message_count} msgs
										</span>
									</div>
									<p class="text-xs text-base-content/75 leading-relaxed">{ch.summary}</p>
									<V2TagPills
										tags={ch.tags}
										selectedTagIds={store.selectedTagIds}
										onToggleTag={(id) => void store.toggleTag(id)}
									/>
								</div>
							{/each}
						{/if}
					</div>
				{:else if store.activeTab === 'research'}
					<div class="flex flex-col gap-2 max-w-4xl">
						{#if ov.intel_items.length === 0}
							<div class="rounded-lg bg-base-200/35 border border-base-content/10 px-4 py-6 text-xs text-base-content/55 flex items-center justify-between">
								<span>
									{store.hasActiveFilters
										? 'No research items match the active tag filters.'
										: 'No research items for this day.'}
								</span>
								{#if store.hasActiveFilters}
									<button
										type="button"
										class="btn btn-xs btn-ghost text-primary"
										onclick={() => void store.clearTags()}
									>
										Clear filters
									</button>
								{/if}
							</div>
						{:else}
							{#each ov.intel_items as item (item.id)}
								<div class="rounded-lg bg-base-200/45 border border-base-content/10 px-3.5 py-2.5 flex flex-col gap-1.5">
									<div class="flex items-center justify-between gap-2">
										<span class="text-sm font-medium text-base-content/95">{item.title}</span>
										<span class="badge badge-xs badge-ghost font-mono">{item.category_label}</span>
									</div>
									<p class="text-xs text-base-content/75 leading-relaxed">{item.summary}</p>
									<div class="flex items-center justify-between gap-2 flex-wrap">
										<V2TagPills
											tags={item.tags}
											selectedTagIds={store.selectedTagIds}
											onToggleTag={(id) => void store.toggleTag(id)}
										/>
										{#if item.source_name}
											<span class="text-xs text-base-content/45">{item.source_name}</span>
										{/if}
									</div>
								</div>
							{/each}
						{/if}
					</div>
				{/if}
			</main>

			<!-- Resizable Collapsible Right Rail (Actions <-> Event Inspector) -->
			{#if store.rightRailOpen}
				<V2RightRail
					mode={store.rightRailMode}
					openActions={ov.open_actions}
					completedActions={ov.completed_actions}
					eventDetail={store.eventDetail}
					detailLoading={store.detailLoading}
					detailError={store.detailError}
					selectedTagIds={store.selectedTagIds}
					hasActiveFilters={store.hasActiveFilters}
					displayZone={displayTz.zone}
					onShowActions={() => store.showActionsRail()}
					onInspectEvent={(id) => void store.inspectEvent(id)}
					onToggleTag={(id) => void store.toggleTag(id)}
					onClearTags={() => void store.clearTags()}
					onToggleConflictResolved={(id, cur) => void store.toggleConflictResolved(id, cur)}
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
