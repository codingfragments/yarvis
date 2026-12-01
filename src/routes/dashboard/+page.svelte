<script lang="ts">
	import { onMount } from 'svelte';
	import {
		AlertTriangle,
		BookOpen,
		Database,
		FileText,
		HelpCircle,
		MessageSquare,
		Sparkles,
		Users,
		Zap
	} from 'lucide-svelte';
	import { getDashboardV2Store, V2_TAB_KEYS, type V2TabKey } from '$lib/stores/dashboardV2.svelte';
	import { getSettingsStore } from '$lib/stores/settings.svelte';
	import { isTauri } from '$lib/services/tauri';
	import {
		formatUtcClockWithZone,
		formatUtcTime,
		resolveDisplayTimeZone
	} from '$lib/dashboard/timezone';
	import V2Header from '$lib/components/dashboard/v2/V2Header.svelte';
	import V2TabStrip from '$lib/components/dashboard/v2/V2TabStrip.svelte';
	import V2TagFilterBar from '$lib/components/dashboard/v2/V2TagFilterBar.svelte';
	import V2TagPills from '$lib/components/dashboard/v2/V2TagPills.svelte';
	import V2RightRail from '$lib/components/dashboard/v2/V2RightRail.svelte';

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

<div class="flex flex-col h-full min-h-0 px-4">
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

	{#if !inTauri}
		<div class="my-6 rounded-xl bg-base-200/60 border border-base-content/10 p-5 max-w-xl">
			<div class="flex items-center gap-2 text-sm font-semibold text-base-content">
				<Database class="w-4 h-4 text-primary" />
				<span>Browser preview mode</span>
			</div>
			<p class="mt-1.5 text-xs text-base-content/65 leading-relaxed">
				Dashboard v2 reads directly from SQLite WAL via Tauri commands. Run
				<code class="px-1 py-0.5 rounded bg-base-300 font-mono">mise run dev</code> to test live
				SQLite queries, high-scale tag filtering, timezone switching, and WAL push updates.
			</p>
		</div>
	{:else if store.error}
		<div class="my-4 rounded-xl bg-error/10 border border-error/30 p-4 text-xs text-error">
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

		<div class="flex flex-1 min-h-0 overflow-hidden -mx-4">
			<!-- Main Full-Width Tab Canvas -->
			<main class="flex-1 min-w-0 overflow-y-auto px-4 py-4">
				{#if store.activeTab === 'summary'}
					<div class="flex flex-col gap-4 max-w-4xl">
						<!-- Greeting & Focus -->
						<section class="rounded-xl bg-base-200/50 border border-base-content/10 p-4 flex flex-col gap-2">
							<div class="flex items-center justify-between gap-2 flex-wrap">
								<span class="text-xs uppercase tracking-wider font-semibold text-primary">
									Today’s Focus
								</span>
								<button
									type="button"
									class="btn btn-xs btn-ghost border border-base-content/15 gap-1 text-base-content/70"
									disabled={store.seeding}
									onclick={() => void handleMiddayUpdate()}
									title="Simulate a midday MCP update run to verify live SQLite WAL push"
								>
									<Zap class="w-3 h-3 text-info" />
									<span>Simulate midday update</span>
								</button>
							</div>
							<p class="text-sm font-medium text-base-content leading-relaxed">
								{ov.day.focus_text}
							</p>
							{#if ov.day.greeting}
								<p class="text-xs text-base-content/65">{ov.day.greeting}</p>
							{/if}
						</section>

						<!-- Questions Preview -->
						<section class="flex flex-col gap-2">
							<div class="flex items-center justify-between">
								<h2 class="text-sm font-semibold text-base-content flex items-center gap-1.5">
									<HelpCircle class="w-4 h-4 text-primary" />
									<span>Questions</span>
								</h2>
								<span class="text-xs font-mono text-base-content/50">
									{ov.counts.pending_questions} pending / {ov.questions.length} total
								</span>
							</div>
							{#if ov.questions.length === 0}
								<div class="rounded-lg bg-base-200/35 border border-base-content/10 px-4 py-5 text-xs text-base-content/50 flex items-center justify-between">
									<span>
										{store.hasActiveFilters
											? 'No questions match the active tag filters.'
											: 'No questions for this day.'}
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
								<div class="flex flex-col gap-2">
									{#each ov.questions as q (q.id)}
										<div class="rounded-lg bg-base-200/45 border border-base-content/10 px-3.5 py-2.5 flex flex-col gap-1.5">
											<div class="flex items-center justify-between gap-2">
												<span class="text-sm font-medium text-base-content/90">{q.title}</span>
												<span
													class="badge badge-xs font-mono {q.status === 'pending'
														? 'badge-warning badge-soft'
														: 'badge-success badge-soft'}"
												>
													{q.status}
												</span>
											</div>
											{#if q.context}
												<p class="text-xs text-base-content/60">{q.context}</p>
											{/if}
											{#if q.answer}
												<p class="text-xs text-success/90">→ {q.answer}</p>
											{/if}
											<V2TagPills
												tags={q.tags}
												selectedTagIds={store.selectedTagIds}
												onToggleTag={(id) => void store.toggleTag(id)}
											/>
										</div>
									{/each}
								</div>
							{/if}
						</section>

						<!-- Run History (UTC -> active display TZ) -->
						<section class="flex flex-col gap-2">
							<div class="flex items-center justify-between">
								<h2 class="text-sm font-semibold text-base-content">Briefing Runs</h2>
								<span class="text-xs font-mono text-base-content/50">
									Display TZ: {displayTz.zone}
								</span>
							</div>
							<div class="flex flex-col gap-1.5">
								{#each ov.runs as run (run.id)}
									<div class="rounded-lg bg-base-200/40 border border-base-content/10 px-3 py-2 flex items-center justify-between gap-3 text-xs">
										<div class="flex items-center gap-2 min-w-0">
											<span class="badge badge-xs badge-ghost font-mono uppercase">{run.run_type}</span>
											<span class="text-base-content/80 truncate">{run.summary}</span>
										</div>
										<span class="font-mono text-base-content/55 shrink-0">
											{formatUtcClockWithZone(run.completed_at ?? run.started_at, displayTz.zone)}
										</span>
									</div>
								{/each}
							</div>
						</section>

						<!-- Compact Fun Card -->
						{#if ov.day.fun_fact || ov.day.fun_joke}
							<section class="rounded-xl bg-base-200/35 border border-base-content/10 px-3.5 py-2.5 flex flex-col gap-1 text-xs text-base-content/65">
								{#if ov.day.fun_fact}
									<div><span class="font-semibold text-base-content/80">Fun fact:</span> {ov.day.fun_fact}</div>
								{/if}
								{#if ov.day.fun_joke}
									<div><span class="font-semibold text-base-content/80">Note:</span> {ov.day.fun_joke}</div>
								{/if}
							</section>
						{/if}
					</div>
				{:else if store.activeTab === 'calendar'}
					<div class="flex flex-col gap-3 max-w-4xl">
						{#if ov.day.calendar_summary && !store.hasActiveFilters}
							<div class="rounded-lg bg-base-200/45 border border-base-content/10 px-3.5 py-2 text-xs text-base-content/70 flex items-center justify-between gap-2">
								<span>{ov.day.calendar_summary}</span>
								<span class="font-mono text-base-content/50 shrink-0">{displayTz.shortName}</span>
							</div>
						{/if}

						{#if ov.calendar_events.length === 0}
							<div class="rounded-lg bg-base-200/35 border border-base-content/10 px-4 py-6 text-xs text-base-content/55 flex items-center justify-between">
								<span>
									{store.hasActiveFilters
										? 'No calendar events match the active tag filters.'
										: 'No events scheduled for this day.'}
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
							<div class="flex flex-col gap-1.5">
								{#each ov.calendar_events as ev (ev.id)}
									{@const isSelected = store.selectedEventId === ev.id && store.rightRailMode === 'inspector'}
									<!-- svelte-ignore a11y_no_static_element_interactions -->
									<div
										role="button"
										tabindex="0"
										class="text-left rounded-lg border px-3.5 py-2.5 transition-colors flex items-start justify-between gap-3 cursor-pointer {isSelected
											? 'bg-primary/10 border-primary/40'
											: 'bg-base-200/40 border-base-content/10 hover:bg-base-200/70'}"
										onclick={() => store.inspectEvent(ev.id)}
										onkeydown={(e) => {
											if (e.key === 'Enter' || e.key === ' ') {
												e.preventDefault();
												store.inspectEvent(ev.id);
											}
										}}
									>
										<div class="flex items-start gap-3 min-w-0">
											<div class="font-mono text-xs text-base-content/65 w-24 shrink-0 pt-0.5">
												{formatUtcTime(ev.start_at, displayTz.zone)}–{formatUtcTime(ev.end_at, displayTz.zone)}
											</div>
											<div class="flex flex-col gap-1.5 min-w-0">
												<div class="flex items-center gap-2 flex-wrap">
													<span class="text-sm font-medium text-base-content/95">{ev.title}</span>
													{#if ev.has_conflict}
														<span class="inline-flex items-center gap-1 px-1.5 py-0.5 rounded bg-warning/15 text-warning text-xs font-medium">
															<AlertTriangle class="w-3 h-3" />
															Conflict
														</span>
													{/if}
												</div>
												<div class="flex items-center gap-3 text-xs text-base-content/55 flex-wrap">
													{#if ev.attendee_count > 0}
														<span class="inline-flex items-center gap-1">
															<Users class="w-3 h-3" />
															{ev.attendee_count}{#if ev.external_attendee_count > 0} · {ev.external_attendee_count} ext{/if}
														</span>
													{/if}
													{#if ev.has_prep}
														<span class="inline-flex items-center gap-1 text-primary/85">
															<FileText class="w-3 h-3" />
															Prep
														</span>
													{/if}
													{#if ev.deep_brief_count > 0}
														<span class="inline-flex items-center gap-1 text-secondary">
															<BookOpen class="w-3 h-3" />
															Deep Brief ({ev.deep_brief_count})
														</span>
													{/if}
													{#if ev.update_count > 0}
														<span class="inline-flex items-center gap-1 text-info">
															<MessageSquare class="w-3 h-3" />
															{ev.update_count} update{ev.update_count === 1 ? '' : 's'}
														</span>
													{/if}
												</div>
												<V2TagPills
													tags={ev.tags}
													selectedTagIds={store.selectedTagIds}
													onToggleTag={(id) => void store.toggleTag(id)}
												/>
											</div>
										</div>
										<span class="text-xs text-base-content/40 shrink-0 pt-0.5">Inspect →</span>
									</div>
								{/each}
							</div>
						{/if}
					</div>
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

			<!-- Collapsible Right Rail (Actions <-> Inspector) -->
			{#if store.rightRailOpen}
				<V2RightRail
					mode={store.rightRailMode}
					openActions={ov.open_actions}
					selectedEvent={store.selectedEvent}
					selectedTagIds={store.selectedTagIds}
					hasActiveFilters={store.hasActiveFilters}
					displayZone={displayTz.zone}
					onShowActions={() => store.showActionsRail()}
					onToggleTag={(id) => void store.toggleTag(id)}
					onClearTags={() => void store.clearTags()}
				/>
			{/if}
		</div>
	{/if}
</div>
