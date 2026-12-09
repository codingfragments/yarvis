<script lang="ts">
	import {
		ArrowLeft,
		BarChart3,
		BookOpen,
		Calendar,
		CheckCircle2,
		ChevronLeft,
		ChevronRight,
		Clock,
		ExternalLink,
		FileText,
		HelpCircle,
		Radar,
		Square,
		SquareCheck
	} from 'lucide-svelte';
	import { getSettingsStore } from '$lib/stores/settings.svelte';
	import { isTauri, openUrl } from '$lib/services/tauri';
	import * as v2Service from '$lib/services/dashboardV2';
	import {
		formatLogicalDate,
		formatUtcClockWithZone,
		formatUtcTime,
		resolveDisplayTimeZone
	} from '$lib/dashboard/timezone';
	import MarkdownViewer from '$lib/components/dashboard/MarkdownViewer.svelte';
	import { stripMarkdown } from '$lib/dashboard/markdown';
	import { openActionSource, resolveActionSource } from '$lib/dashboard/actionSource';
	import V2TagFilterBar from '$lib/components/dashboard/v2/V2TagFilterBar.svelte';
	import V2TagPills from '$lib/components/dashboard/v2/V2TagPills.svelte';
	import type { PeriodSummaryV2 } from '$lib/types/dashboardV2';

	const settings = getSettingsStore();
	const inTauri = isTauri();

	const dbPath = $derived(settings.current.db_path || '~/.yarvis/yarvis.db');
	const docsDir = $derived(settings.current.managed_docs_dir || '~/.yarvis/docs');
	const displayTz = $derived(
		resolveDisplayTimeZone(settings.current.timezone_mode, settings.current.pinned_timezone)
	);

	function toIsoDate(d: Date): string {
		const y = d.getFullYear();
		const m = String(d.getMonth() + 1).padStart(2, '0');
		const day = String(d.getDate()).padStart(2, '0');
		return `${y}-${m}-${day}`;
	}

	function addDays(iso: string, delta: number): string {
		const [y, m, d] = iso.split('-').map(Number);
		const dt = new Date(Date.UTC(y, m - 1, d + delta, 12, 0, 0));
		return dt.toISOString().slice(0, 10);
	}

	function startOfWeek(iso: string): string {
		const [y, m, d] = iso.split('-').map(Number);
		const dt = new Date(Date.UTC(y, m - 1, d, 12, 0, 0));
		const dow = dt.getUTCDay(); // 0=Sun..6=Sat
		const mondayOffset = dow === 0 ? -6 : 1 - dow;
		return addDays(iso, mondayOffset);
	}

	const todayIso = toIsoDate(new Date());
	let activePreset = $state<'week' | '7d' | '14d' | '30d' | 'custom'>('7d');
	let fromDate = $state(addDays(todayIso, -6));
	let toDate = $state(todayIso);
	let selectedTagIds = $state<number[]>([]);

	let summary = $state<PeriodSummaryV2 | null>(null);
	let loading = $state(false);
	let error = $state<string | null>(null);

	let docViewer = $state<{
		open: boolean;
		docId: number | null;
		title: string;
		subtitle: string | null;
		content: string | null;
		loading: boolean;
		error: string | null;
	}>({
		open: false,
		docId: null,
		title: '',
		subtitle: null,
		content: null,
		loading: false,
		error: null
	});

	function applyPreset(preset: 'week' | '7d' | '14d' | '30d') {
		activePreset = preset;
		if (preset === 'week') {
			const mon = startOfWeek(todayIso);
			fromDate = mon;
			toDate = addDays(mon, 6);
		} else if (preset === '7d') {
			fromDate = addDays(todayIso, -6);
			toDate = todayIso;
		} else if (preset === '14d') {
			fromDate = addDays(todayIso, -13);
			toDate = todayIso;
		} else {
			fromDate = addDays(todayIso, -29);
			toDate = todayIso;
		}
	}

	function stepRange(direction: -1 | 1) {
		const [fy, fm, fd] = fromDate.split('-').map(Number);
		const [ty, tm, td] = toDate.split('-').map(Number);
		const span =
			Math.max(
				1,
				Math.round(
					(Date.UTC(ty, tm - 1, td) - Date.UTC(fy, fm - 1, fd)) / 86_400_000
				) + 1
			);
		activePreset = 'custom';
		fromDate = addDays(fromDate, direction * span);
		toDate = addDays(toDate, direction * span);
	}

	async function loadSummary() {
		if (!inTauri || !settings.loaded) return;
		loading = true;
		error = null;
		try {
			summary = await v2Service.getPeriodSummary(
				dbPath,
				docsDir,
				fromDate,
				toDate,
				selectedTagIds
			);
		} catch (e) {
			error = String(e);
		} finally {
			loading = false;
		}
	}

	$effect(() => {
		if (!settings.loaded || !inTauri) return;
		// Track dependencies explicitly
		void fromDate;
		void toDate;
		void selectedTagIds;
		void loadSummary();
	});

	function toggleTag(id: number) {
		if (selectedTagIds.includes(id)) {
			selectedTagIds = selectedTagIds.filter((t) => t !== id);
		} else {
			selectedTagIds = [...selectedTagIds, id];
		}
	}

	async function togglePinTag(id: number, currentPinned: boolean) {
		await v2Service.setTagPinned(dbPath, id, !currentPinned);
		await loadSummary();
	}

	async function toggleActionDone(actionId: number, currentStatus: string) {
		await v2Service.setActionStatus(dbPath, actionId, currentStatus === 'done' ? 'open' : 'done');
		await loadSummary();
	}

	async function openDoc(docId: number, title: string) {
		docViewer = {
			open: true,
			docId,
			title,
			subtitle: null,
			content: null,
			loading: true,
			error: null
		};
		try {
			const res = await v2Service.readDocument(dbPath, docId);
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
			docViewer = { ...docViewer, loading: false, error: String(e) };
		}
	}

	function fmtHours(mins: number): string {
		const h = mins / 60;
		return h >= 10 ? `${h.toFixed(0)}h` : `${h.toFixed(1)}h`;
	}

	const maxTagMinutes = $derived(
		Math.max(1, ...(summary?.by_tag.map((r) => r.meeting_minutes) ?? [1]))
	);

	const meetingsByDate = $derived.by(() => {
		const map = new Map<string, typeof summary extends null ? never : NonNullable<typeof summary>['meetings']>();
		for (const m of summary?.meetings ?? []) {
			const arr = map.get(m.date) ?? [];
			arr.push(m);
			map.set(m.date, arr);
		}
		return Array.from(map.entries());
	});
</script>

<div class="h-[calc(100vh-6rem)] flex flex-col px-4 w-full">
	<!-- Header -->
	<header class="shrink-0 flex items-center justify-between gap-3 py-3 border-b border-base-content/10 flex-wrap">
		<div class="flex items-center gap-3">
			<a
				href="/dashboard"
				class="btn btn-xs btn-ghost border border-base-content/15 gap-1 text-base-content/75"
			>
				<ArrowLeft class="w-3.5 h-3.5" />
				<span>Dashboard</span>
			</a>
			<div>
				<h1 class="text-sm font-semibold text-base-content flex items-center gap-1.5">
					<BarChart3 class="w-4 h-4 text-primary" />
					<span>Multi-Day &amp; Weekly Review</span>
				</h1>
				<p class="text-xs text-base-content/50">
					{formatLogicalDate(fromDate)} – {formatLogicalDate(toDate)} · {displayTz.shortName}
				</p>
			</div>
		</div>

		<!-- Range presets + stepping + custom dates -->
		<div class="flex items-center gap-2 flex-wrap">
			<div class="join">
				<button
					type="button"
					class="btn btn-xs join-item {activePreset === 'week' ? 'btn-primary' : 'btn-ghost border border-base-content/15'}"
					onclick={() => applyPreset('week')}
				>
					This Week
				</button>
				<button
					type="button"
					class="btn btn-xs join-item {activePreset === '7d' ? 'btn-primary' : 'btn-ghost border border-base-content/15'}"
					onclick={() => applyPreset('7d')}
				>
					7d
				</button>
				<button
					type="button"
					class="btn btn-xs join-item {activePreset === '14d' ? 'btn-primary' : 'btn-ghost border border-base-content/15'}"
					onclick={() => applyPreset('14d')}
				>
					14d
				</button>
				<button
					type="button"
					class="btn btn-xs join-item {activePreset === '30d' ? 'btn-primary' : 'btn-ghost border border-base-content/15'}"
					onclick={() => applyPreset('30d')}
				>
					30d
				</button>
			</div>

			<div class="join">
				<button
					type="button"
					class="btn btn-xs btn-ghost join-item border border-base-content/15"
					onclick={() => stepRange(-1)}
					title="Previous period"
					aria-label="Previous period"
				>
					<ChevronLeft class="w-3.5 h-3.5" />
				</button>
				<button
					type="button"
					class="btn btn-xs btn-ghost join-item border border-base-content/15"
					onclick={() => stepRange(1)}
					title="Next period"
					aria-label="Next period"
				>
					<ChevronRight class="w-3.5 h-3.5" />
				</button>
			</div>

			<div class="flex items-center gap-1 text-xs font-mono">
				<input
					type="date"
					class="input input-xs input-bordered font-mono w-32"
					bind:value={fromDate}
					onchange={() => (activePreset = 'custom')}
				/>
				<span class="text-base-content/40">→</span>
				<input
					type="date"
					class="input input-xs input-bordered font-mono w-32"
					bind:value={toDate}
					onchange={() => (activePreset = 'custom')}
				/>
			</div>
		</div>
	</header>

	{#if summary}
		<div class="shrink-0">
			<V2TagFilterBar
				allTags={summary.all_tags}
				{selectedTagIds}
				activeDayTags={summary.by_tag.length}
				totalTags={summary.all_tags.length}
				onToggleTag={toggleTag}
				onClearTags={() => (selectedTagIds = [])}
				onTogglePin={(id, cur) => void togglePinTag(id, cur)}
			/>
		</div>
	{/if}

	<main class="flex-1 min-h-0 overflow-y-auto overscroll-contain py-4 flex flex-col gap-5">
		{#if !inTauri}
			<div class="rounded-xl bg-base-200/50 border border-base-content/10 p-5 text-xs text-base-content/65">
				Run <code>mise run dev</code> to load multi-day reviews from SQLite.
			</div>
		{:else if error}
			<div class="rounded-xl bg-error/10 border border-error/30 p-4 text-xs text-error font-mono">
				{error}
			</div>
		{:else if loading && !summary}
			<div class="py-12 text-center text-xs text-base-content/50">Aggregating period summary…</div>
		{:else if summary}
			{@const st = summary.stats}

			<!-- KPI Strip -->
			<section class="grid grid-cols-2 sm:grid-cols-5 gap-2.5">
				<div class="rounded-xl bg-base-200/50 border border-base-content/10 px-3.5 py-3">
					<div class="text-[11px] uppercase tracking-wider text-base-content/50 font-semibold flex items-center gap-1">
						<Calendar class="w-3.5 h-3.5 text-primary" />
						<span>Meetings</span>
					</div>
					<div class="mt-1 flex items-baseline gap-1.5">
						<span class="text-lg font-semibold text-base-content">{st.total_meetings}</span>
						<span class="text-xs font-mono text-base-content/55">
							{fmtHours(st.total_meeting_minutes)} · {st.external_meetings} ext
						</span>
					</div>
				</div>

				<div class="rounded-xl bg-base-200/50 border border-base-content/10 px-3.5 py-3">
					<div class="text-[11px] uppercase tracking-wider text-base-content/50 font-semibold flex items-center gap-1">
						<CheckCircle2 class="w-3.5 h-3.5 text-success" />
						<span>Closed Actions</span>
					</div>
					<div class="mt-1 flex items-baseline gap-1.5">
						<span class="text-lg font-semibold text-success">{st.actions_completed}</span>
						<span class="text-xs text-base-content/50">done in range</span>
					</div>
				</div>

				<div class="rounded-xl bg-base-200/50 border border-base-content/10 px-3.5 py-3">
					<div class="text-[11px] uppercase tracking-wider text-base-content/50 font-semibold flex items-center gap-1">
						<Clock class="w-3.5 h-3.5 text-warning" />
						<span>Carryover</span>
					</div>
					<div class="mt-1 flex items-baseline gap-1.5">
						<span class="text-lg font-semibold text-warning">{st.actions_open_carryover}</span>
						<span class="text-xs text-base-content/50">still open</span>
					</div>
				</div>

				<div class="rounded-xl bg-base-200/50 border border-base-content/10 px-3.5 py-3">
					<div class="text-[11px] uppercase tracking-wider text-base-content/50 font-semibold flex items-center gap-1">
						<Radar class="w-3.5 h-3.5 text-info" />
						<span>Deltas</span>
					</div>
					<div class="mt-1 flex items-baseline gap-1.5">
						<span class="text-lg font-semibold text-info">{st.topic_deltas_count}</span>
						<span class="text-xs text-base-content/50">topic updates</span>
					</div>
				</div>

				<div class="rounded-xl bg-base-200/50 border border-base-content/10 px-3.5 py-3">
					<div class="text-[11px] uppercase tracking-wider text-base-content/50 font-semibold flex items-center gap-1">
						<HelpCircle class="w-3.5 h-3.5 text-secondary" />
						<span>Questions</span>
					</div>
					<div class="mt-1 flex items-baseline gap-1.5">
						<span class="text-lg font-semibold text-base-content">{st.questions_answered}</span>
						<span class="text-xs text-base-content/50">answered · {st.days_covered}d</span>
					</div>
				</div>
			</section>

			<!-- By Deal / Project / Topic Breakdown -->
			{#if summary.by_tag.length > 0}
				<section class="rounded-xl bg-base-200/40 border border-base-content/10 p-4 flex flex-col gap-2.5">
					<div class="flex items-center justify-between">
						<h2 class="text-xs uppercase tracking-wider font-semibold text-base-content/55">
							Activity by Deal / Project / Topic
						</h2>
						<span class="text-[11px] text-base-content/45">Click any row to filter</span>
					</div>
					<div class="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-2">
						{#each summary.by_tag as row (row.tag_id)}
							{@const active = selectedTagIds.includes(row.tag_id)}
							{@const barPct = Math.min(100, Math.round((row.meeting_minutes / maxTagMinutes) * 100))}
							<button
								type="button"
								class="text-left rounded-lg border px-3 py-2 flex flex-col gap-1.5 transition-colors cursor-pointer {active
									? 'bg-primary/15 border-primary/45'
									: 'bg-base-200/55 border-base-content/10 hover:bg-base-200'}"
								onclick={() => toggleTag(row.tag_id)}
							>
								<div class="flex items-center justify-between gap-2 text-xs">
									<div class="flex items-center gap-1.5 min-w-0">
										<span
											class="w-2 h-2 rounded-full shrink-0"
											style:background-color={row.color ?? 'oklch(var(--p))'}
										></span>
										<span class="font-mono text-[11px] text-base-content/45">{row.namespace}:</span>
										<span class="font-medium text-base-content/95 truncate">{row.label}</span>
									</div>
									<div class="font-mono text-[11px] text-base-content/60 shrink-0">
										{row.meeting_count}m ({fmtHours(row.meeting_minutes)}) · {row.open_actions} open · {row.completed_actions}✓
									</div>
								</div>
								<div class="h-1.5 w-full rounded-full bg-base-300/80 overflow-hidden">
									<div
										class="h-full rounded-full transition-all"
										style:width="{barPct}%"
										style:background-color={row.color ?? 'oklch(var(--p))'}
									></div>
								</div>
							</button>
						{/each}
					</div>
				</section>
			{/if}

			<!-- Two-Column Detail Body -->
			<div class="grid grid-cols-1 lg:grid-cols-12 gap-5">
				<!-- Left 7 cols: Watchlist Delta Timeline + Meetings Held -->
				<div class="lg:col-span-7 flex flex-col gap-5">
					<!-- Watchlist Executive Delta Timeline -->
					<section class="flex flex-col gap-2">
						<h2 class="text-sm font-semibold text-base-content flex items-center gap-1.5">
							<Radar class="w-4 h-4 text-primary" />
							<span>Watchlist Executive Deltas ({summary.topic_deltas.length})</span>
						</h2>
						{#if summary.topic_deltas.length === 0}
							<div class="rounded-lg bg-base-200/35 border border-base-content/10 px-4 py-4 text-xs text-base-content/50">
								No scheduled topic updates in this date range.
							</div>
						{:else}
							<div class="flex flex-col gap-2">
								{#each summary.topic_deltas as d (d.update_id)}
									<article class="rounded-xl bg-base-200/45 border border-base-content/10 px-3.5 py-2.5 flex flex-col gap-1.5">
										<div class="flex items-center justify-between gap-2 flex-wrap">
											<div class="flex items-center gap-2">
												<span class="text-xs font-semibold text-base-content/95">{d.topic_title}</span>
												<span
													class="badge badge-xs font-mono {d.signal_level === 'action_needed'
														? 'badge-warning badge-soft'
														: d.signal_level === 'notable'
															? 'badge-info badge-soft'
															: 'badge-ghost'}"
												>
													{d.signal_level}
												</span>
											</div>
											<span class="font-mono text-[11px] text-base-content/45">
												{d.date} · {formatUtcClockWithZone(d.created_at, displayTz.zone)}
											</span>
										</div>
										<div class="text-xs font-medium text-primary/90">
											{d.delta_note ? `Δ ${stripMarkdown(d.delta_note)}` : d.headline}
										</div>
										{#if d.bullets.length > 0}
											<ul class="flex flex-col gap-0.5">
												{#each d.bullets.slice(0, 4) as b}
													<li class="text-xs text-base-content/75 flex items-start gap-1.5">
														<span class="text-base-content/40">•</span>
														<span>{b}</span>
													</li>
												{/each}
											</ul>
										{/if}
										<div class="flex items-center justify-between gap-2 pt-1">
											{#if d.doc_id && d.doc_exists}
												<button
													type="button"
													class="btn btn-xs btn-primary btn-soft gap-1"
													onclick={() => void openDoc(d.doc_id!, d.topic_title)}
												>
													<FileText class="w-3 h-3" />
													<span>Open rolling summary</span>
												</button>
											{:else}
												<span></span>
											{/if}
											{#if d.sources.length > 0}
												<div class="flex items-center gap-2 flex-wrap">
													{#each d.sources.slice(0, 2) as src}
														<button
															type="button"
															class="inline-flex items-center gap-1 text-[11px] text-primary hover:underline cursor-pointer"
															onclick={() => void openUrl(src.url)}
														>
															<ExternalLink class="w-3 h-3" />
															<span>{src.label}</span>
														</button>
													{/each}
												</div>
											{/if}
										</div>
									</article>
								{/each}
							</div>
						{/if}
					</section>

					<!-- Meetings Held Grouped by Date -->
					<section class="flex flex-col gap-2">
						<h2 class="text-sm font-semibold text-base-content flex items-center gap-1.5">
							<Calendar class="w-4 h-4 text-primary" />
							<span>Meetings ({summary.meetings.length})</span>
						</h2>
						{#if meetingsByDate.length === 0}
							<div class="rounded-lg bg-base-200/35 border border-base-content/10 px-4 py-4 text-xs text-base-content/50">
								No meetings recorded in this period.
							</div>
						{:else}
							{#each meetingsByDate as [dateStr, dayMeetings] (dateStr)}
								<div class="flex flex-col gap-1">
									<div class="text-xs font-mono font-semibold text-base-content/55 pt-1">
										{formatLogicalDate(dateStr)} ({dateStr})
									</div>
									{#each dayMeetings as m (m.id)}
										<div class="rounded-lg bg-base-200/40 border border-base-content/10 px-3 py-2 flex items-start justify-between gap-3">
											<div class="min-w-0 flex flex-col gap-1">
												<div class="flex items-center gap-2 flex-wrap">
													<span class="font-mono text-[11px] text-base-content/55">
														{formatUtcTime(m.start_at, displayTz.zone)}–{formatUtcTime(m.end_at, displayTz.zone)}
													</span>
													<span class="text-xs font-medium text-base-content/90">{m.title}</span>
													{#if m.deep_brief_subjects.length > 0}
														<span class="inline-flex items-center gap-0.5 text-[11px] text-secondary">
															<BookOpen class="w-3 h-3" />
															{m.deep_brief_subjects.join(', ')}
														</span>
													{/if}
												</div>
												<V2TagPills tags={m.tags} {selectedTagIds} onToggleTag={toggleTag} max={4} />
											</div>
											<span class="font-mono text-[11px] text-base-content/45 shrink-0">
												{m.duration_minutes}m
											</span>
										</div>
									{/each}
								</div>
							{/each}
						{/if}
					</section>
				</div>

				<!-- Right 5 cols: Actions (Carryover + Completed) & Answered Questions -->
				<div class="lg:col-span-5 flex flex-col gap-5">
					<!-- Open Carryover Actions -->
					<section class="flex flex-col gap-2">
						<h2 class="text-sm font-semibold text-base-content flex items-center gap-1.5">
							<Clock class="w-4 h-4 text-warning" />
							<span>Open Carryover ({summary.open_carryover_actions.length})</span>
						</h2>
						{#if summary.open_carryover_actions.length === 0}
							<div class="rounded-lg bg-base-200/35 border border-base-content/10 px-3.5 py-3 text-xs text-base-content/50">
								No open carryover actions.
							</div>
						{:else}
							<div class="flex flex-col gap-1.5">
								{#each summary.open_carryover_actions as act (act.id)}
									{@const srcLink = resolveActionSource(act)}
									<div class="rounded-lg bg-base-200/50 border border-base-content/10 px-3 py-2 flex items-start gap-2">
										<button
											type="button"
											class="mt-0.5 text-base-content/45 hover:text-success cursor-pointer shrink-0"
											onclick={() => void toggleActionDone(act.id, act.status)}
											title="Mark done"
											aria-label="Mark action done"
										>
											<Square class="w-3.5 h-3.5" />
										</button>
										<div class="min-w-0 flex-1 flex flex-col gap-1">
											<div class="flex items-start justify-between gap-2">
												<span class="text-xs font-medium text-base-content/90 leading-snug">
													{act.title}
												</span>
												{#if srcLink}
													<button
														type="button"
														class="btn btn-xs btn-ghost h-5 min-h-5 px-1 text-[10px] font-mono text-primary/85 hover:text-primary gap-0.5 shrink-0"
														onclick={() => void openActionSource(srcLink)}
														title="Open source ({srcLink.url})"
													>
														<ExternalLink class="w-2.5 h-2.5" />
														<span>{srcLink.label}</span>
													</button>
												{/if}
											</div>
											<div class="text-[11px] font-mono text-base-content/45">
												since {act.first_seen_date} · {act.urgency}
											</div>
										</div>
									</div>
								{/each}
							</div>
						{/if}
					</section>

					<!-- Completed Actions -->
					<section class="flex flex-col gap-2">
						<h2 class="text-sm font-semibold text-base-content flex items-center gap-1.5">
							<CheckCircle2 class="w-4 h-4 text-success" />
							<span>Completed ({summary.completed_actions.length})</span>
						</h2>
						{#if summary.completed_actions.length === 0}
							<div class="rounded-lg bg-base-200/35 border border-base-content/10 px-3.5 py-3 text-xs text-base-content/50">
								No actions completed in this period.
							</div>
						{:else}
							<div class="flex flex-col gap-1.5">
								{#each summary.completed_actions as act (act.id)}
									<div class="rounded-lg bg-base-200/35 border border-base-content/10 px-3 py-2 flex items-start gap-2 opacity-80">
										<button
											type="button"
											class="mt-0.5 text-success cursor-pointer shrink-0"
											onclick={() => void toggleActionDone(act.id, act.status)}
											title="Reopen action"
											aria-label="Reopen action"
										>
											<SquareCheck class="w-3.5 h-3.5" />
										</button>
										<div class="min-w-0 flex-1">
											<span class="text-xs text-base-content/80 line-through leading-snug">
												{act.title}
											</span>
											{#if act.completed_at}
												<div class="text-[11px] font-mono text-base-content/40 mt-0.5">
													done {act.completed_at.slice(0, 10)}
												</div>
											{/if}
										</div>
									</div>
								{/each}
							</div>
						{/if}
					</section>

					<!-- Answered Questions -->
					<section class="flex flex-col gap-2">
						<h2 class="text-sm font-semibold text-base-content flex items-center gap-1.5">
							<HelpCircle class="w-4 h-4 text-secondary" />
							<span>Answered Questions ({summary.answered_questions.length})</span>
						</h2>
						{#if summary.answered_questions.length === 0}
							<div class="rounded-lg bg-base-200/35 border border-base-content/10 px-3.5 py-3 text-xs text-base-content/50">
								No answered questions in this range.
							</div>
						{:else}
							<div class="flex flex-col gap-2">
								{#each summary.answered_questions as q (q.id)}
									<div class="rounded-lg bg-base-200/45 border border-base-content/10 px-3 py-2 flex flex-col gap-1">
										<div class="text-xs font-medium text-base-content/90">{q.title}</div>
										{#if q.answer}
											<div class="text-xs text-success/90 leading-snug">→ {q.answer}</div>
										{/if}
										<div class="text-[11px] font-mono text-base-content/40">
											{q.asked_date} · {q.status}
										</div>
									</div>
								{/each}
							</div>
						{/if}
					</section>
				</div>
			</div>
		{/if}
	</main>
</div>

<MarkdownViewer
	open={docViewer.open}
	title={docViewer.title}
	subtitle={docViewer.subtitle}
	content={docViewer.content}
	loading={docViewer.loading}
	error={docViewer.error}
	onClose={() => (docViewer = { ...docViewer, open: false })}
	onOpenSource={docViewer.docId !== null
		? () => void v2Service.openDocumentExternal(dbPath, docViewer.docId!, false)
		: undefined}
	onRevealSource={docViewer.docId !== null
		? () => void v2Service.openDocumentExternal(dbPath, docViewer.docId!, true)
		: undefined}
/>
