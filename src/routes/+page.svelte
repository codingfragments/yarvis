<script lang="ts">
	import { onMount } from 'svelte';
	import {
		AlertTriangle,
		Calendar,
		Check,
		CheckSquare,
		HelpCircle,
		Radar,
		RefreshCw,
		Send,
		Sparkles,
		Square,
		SquareCheck,
		Target,
		Zap
	} from 'lucide-svelte';
	import AppLauncher from '$lib/components/AppLauncher.svelte';
	import V2TagPills from '$lib/components/dashboard/v2/V2TagPills.svelte';
	import { getSettingsStore } from '$lib/stores/settings.svelte';
	import { getRefreshStore } from '$lib/stores/refresh.svelte';
	import * as v2Service from '$lib/services/dashboardV2';
	import { isTauri } from '$lib/services/tauri';
	import { fmtMinutesAway, liveMinutesAway, staleness } from '$lib/dashboard/format';
	import { formatUtcTime, resolveDisplayTimeZone, todayDateInZone } from '$lib/dashboard/timezone';
	import { stripMarkdown } from '$lib/dashboard/markdown';
	import type { ActionItemPreviewV2, DayOverviewV2 } from '$lib/types/dashboardV2';

	const settings = getSettingsStore();
	const refresh = getRefreshStore();

	let overview = $state<DayOverviewV2 | null>(null);
	let loaded = $state(false);
	let loadError = $state<string | null>(null);
	let now = $state(new Date());
	let funShowJoke = $state(false);
	let sendingThingsId = $state<number | null>(null);

	// Grace-period buffer so a mistakenly ticked action can be undone before vanishing
	const recentlyCompleted = new Map<number, ActionItemPreviewV2>();
	const hideTimers = new Map<number, ReturnType<typeof setTimeout>>();
	let graceVersion = $state(0);

	const dbPath = $derived(settings.current.db_path || '~/.yarvis/yarvis.db');
	const docsDir = $derived(settings.current.managed_docs_dir || '~/.yarvis/docs');
	const displayTz = $derived(
		resolveDisplayTimeZone(settings.current.timezone_mode, settings.current.pinned_timezone)
	);

	onMount(() => {
		if (!isTauri()) return;
		const tick = setInterval(() => (now = new Date()), 30_000);
		let stopWal: (() => void) | null = null;

		void (async () => {
			await new Promise<void>((resolve) => {
				const check = () => (settings.loaded ? resolve() : setTimeout(check, 50));
				check();
			});
			await loadHome();
			try {
				await v2Service.startDbWatch(dbPath);
				stopWal = await v2Service.listenDashboardUpdated(() => {
					void softRefreshHome();
				});
			} catch {
				// Fallback to periodic refresh if watch fails
			}
		})();

		const unregister = refresh.register({
			id: 'home',
			softRefresh: softRefreshHome
		});

		return () => {
			clearInterval(tick);
			stopWal?.();
			unregister();
			for (const t of hideTimers.values()) clearTimeout(t);
			hideTimers.clear();
		};
	});

	async function loadHome() {
		try {
			const res = await v2Service.getDayOverview(
				dbPath,
				todayDateInZone(displayTz.zone),
				[],
				docsDir
			);
			overview = res.overview;
			loadError = null;
		} catch (e) {
			loadError = String(e);
		} finally {
			loaded = true;
		}
	}

	async function softRefreshHome() {
		if (!isTauri() || !settings.loaded) return;
		try {
			const res = await v2Service.getDayOverview(
				dbPath,
				todayDateInZone(displayTz.zone),
				[],
				docsDir
			);
			overview = res.overview;
			loadError = null;
		} catch {
			// Keep last good state on soft refresh failure
		}
	}

	async function toggleAction(action: ActionItemPreviewV2) {
		const isCurrentlyDone = action.status === 'done' || recentlyCompleted.has(action.id);
		const nextStatus: 'open' | 'done' = isCurrentlyDone ? 'open' : 'done';
		const existingTimer = hideTimers.get(action.id);
		if (existingTimer !== undefined) {
			clearTimeout(existingTimer);
			hideTimers.delete(action.id);
		}

		const graceMs = settings.current.action_done_grace_seconds * 1000;
		if (nextStatus === 'done' && graceMs > 0) {
			recentlyCompleted.set(action.id, { ...action, status: 'done' });
			graceVersion++;
			hideTimers.set(
				action.id,
				setTimeout(() => {
					recentlyCompleted.delete(action.id);
					hideTimers.delete(action.id);
					graceVersion++;
				}, graceMs)
			);
		} else {
			recentlyCompleted.delete(action.id);
			graceVersion++;
		}

		try {
			await v2Service.setActionStatus(dbPath, action.id, nextStatus);
			await softRefreshHome();
		} catch (e) {
			loadError = String(e);
		}
	}

	async function sendToThings(action: ActionItemPreviewV2) {
		if (sendingThingsId !== null) return;
		sendingThingsId = action.id;
		try {
			await v2Service.sendV2ActionToThings(dbPath, action);
			await softRefreshHome();
		} finally {
			sendingThingsId = null;
		}
	}

	const nextMeeting = $derived.by(() => {
		if (!overview) return null;
		const nowMs = now.getTime();
		const upcoming = overview.calendar_events.find((e) => {
			const endMs = Date.parse(e.end_at);
			return !Number.isNaN(endMs) && endMs > nowMs;
		});
		return upcoming ?? null;
	});

	const nextMeetingMins = $derived(
		nextMeeting ? liveMinutesAway(nextMeeting.start_at, now.getTime()) : null
	);

	const latestRun = $derived(overview?.runs[0] ?? null);

	const topActions = $derived.by((): ActionItemPreviewV2[] => {
		if (!overview) return [];
		// eslint-disable-next-line @typescript-eslint/no-unused-expressions
		graceVersion;
		const combined: ActionItemPreviewV2[] = [];
		const seen = new Set<number>();
		for (const a of overview.open_actions) {
			combined.push(a);
			seen.add(a.id);
		}
		for (const [id, a] of recentlyCompleted.entries()) {
			if (!seen.has(id)) combined.push(a);
		}
		return combined.slice(0, 4);
	});
</script>

<div class="flex flex-col items-center min-h-[calc(100vh-6rem)] gap-6 px-4 py-6">
	<!-- Brand -->
	<div class="text-center">
		<h1 class="font-pixel text-lg tracking-wider text-primary retro-glow mb-1">YARVIS</h1>
		<p class="text-xs text-base-content/40">
			<span class="text-primary/70 font-semibold">Y</span>our
			<span class="text-primary/70 font-semibold">A</span>utonomous
			<span class="text-primary/70 font-semibold">R</span>esource
			<span class="text-primary/70 font-semibold">V</span>ault &amp;
			<span class="text-primary/70 font-semibold">I</span>ntelligence
			<span class="text-primary/70 font-semibold">S</span>uite
		</p>
	</div>

	<AppLauncher />

	<!-- Today panel (SQLite WAL-backed) -->
	<div class="w-full max-w-6xl flex flex-col gap-3">
		{#if overview}
			{@const ov = overview}
			{@const runTs = latestRun?.completed_at ?? latestRun?.started_at ?? ov.day.updated_at}
			{@const stale = staleness(runTs, now.getTime())}

			<!-- Greeting Banner -->
			{#if ov.day.greeting}
				<section
					class="rounded-2xl bg-gradient-to-br from-primary/10 via-base-200/40 to-secondary/10 border border-base-content/10 px-5 py-4"
				>
					<h2 class="text-base font-semibold text-base-content leading-snug">
						{ov.day.greeting}
					</h2>
					<div class="mt-1.5 flex items-center gap-2 text-xs font-mono text-base-content/50">
						<span>{ov.day.date}</span>
						<span>· {displayTz.shortName}</span>
						{#if latestRun}
							<span>· {latestRun.run_type} run ({stale.label} ago)</span>
						{/if}
					</div>
				</section>
			{/if}

			<!-- Next Meeting + Day Pulse + Questions Strip -->
			<div class="grid grid-cols-1 sm:grid-cols-3 gap-3">
				<!-- Next Meeting -->
				<a
					href="/dashboard#calendar"
					class="rounded-xl bg-base-200/45 border border-base-content/10 p-3 flex flex-col gap-1 hover:bg-base-200/75 transition-colors no-underline"
				>
					<div class="text-xs uppercase tracking-wider text-base-content/45 font-semibold flex items-center gap-1.5">
						<Calendar class="w-3.5 h-3.5 text-primary" />
						<span>Next meeting</span>
					</div>
					{#if nextMeeting && nextMeetingMins !== null}
						<div class="text-sm font-medium text-base-content truncate">{nextMeeting.title}</div>
						<div class="flex items-baseline gap-1.5">
							<span
								class="text-base font-mono"
								class:text-error={nextMeetingMins <= 5 && nextMeetingMins > 0}
								class:text-warning={nextMeetingMins > 5 && nextMeetingMins <= 15}
								class:text-success={nextMeetingMins > 15}
							>
								{fmtMinutesAway(nextMeetingMins)}
							</span>
							<span class="text-xs font-mono text-base-content/45">
								· {formatUtcTime(nextMeeting.start_at, displayTz.zone)} {displayTz.shortName}
							</span>
						</div>
					{:else}
						<p class="text-xs text-base-content/45 italic">No more meetings on this day.</p>
					{/if}
				</a>

				<!-- Day Pulse -->
				<a
					href="/dashboard"
					class="rounded-xl bg-base-200/45 border border-base-content/10 p-3 flex flex-col gap-1 hover:bg-base-200/75 transition-colors no-underline"
				>
					<div class="text-xs uppercase tracking-wider text-base-content/45 font-semibold flex items-center gap-1.5">
						<Zap class="w-3.5 h-3.5 text-warning" />
						<span>Day pulse</span>
					</div>
					<div class="flex items-center gap-3 text-xs font-mono mt-1 text-base-content/85">
						<span class="inline-flex items-center gap-1" title="Events">
							<Calendar class="w-3.5 h-3.5 text-primary" />
							{ov.counts.calendar}
						</span>
						<span class="inline-flex items-center gap-1" title="Unresolved conflicts">
							<AlertTriangle class="w-3.5 h-3.5 {ov.counts.conflicts > 0 ? 'text-warning' : 'text-base-content/35'}" />
							{ov.counts.conflicts}
						</span>
						<span class="inline-flex items-center gap-1" title="Open actions">
							<CheckSquare class="w-3.5 h-3.5 text-success" />
							{ov.counts.open_actions}
						</span>
						<span class="inline-flex items-center gap-1" title="Tracked topics">
							<Radar class="w-3.5 h-3.5 text-secondary" />
							{ov.tracked_topics.length}
						</span>
					</div>
					<div class="text-xs mt-1">
						<span
							class:text-success={stale.tone === 'fresh'}
							class:text-warning={stale.tone === 'aging'}
							class:text-error={stale.tone === 'stale'}
						>
							{stale.label} ago
						</span>
						<span class="text-base-content/45">· {latestRun?.run_type ?? 'sqlite'}</span>
					</div>
				</a>

				<!-- Pending Questions -->
				<a
					href="/dashboard#summary"
					class="rounded-xl bg-base-200/45 border border-base-content/10 p-3 flex flex-col gap-1 hover:bg-base-200/75 transition-colors no-underline"
				>
					<div class="text-xs uppercase tracking-wider text-base-content/45 font-semibold flex items-center gap-1.5">
						<HelpCircle class="w-3.5 h-3.5 text-primary" />
						<span>Questions</span>
					</div>
					{#if ov.counts.pending_questions > 0}
						<div class="flex items-baseline gap-1.5">
							<span class="text-base font-mono text-warning">{ov.counts.pending_questions}</span>
							<span class="text-xs text-base-content/60">pending</span>
						</div>
						<div class="text-xs text-base-content/45">Click to answer →</div>
					{:else}
						<div class="text-sm text-base-content/45 italic">All caught up</div>
					{/if}
				</a>
			</div>

			<!-- Top Open Actions -->
			{#if topActions.length > 0}
				<section class="rounded-xl bg-base-200/45 border border-base-content/10 p-3.5 flex flex-col gap-2">
					<div class="flex items-center justify-between gap-2">
						<span class="text-xs uppercase tracking-wider text-base-content/50 font-semibold flex items-center gap-1.5">
							<CheckSquare class="w-3.5 h-3.5 text-primary" />
							<span>Top open actions</span>
						</span>
						<a href="/dashboard" class="text-xs text-primary hover:underline">all ({ov.counts.open_actions}) →</a>
					</div>

					<ul class="flex flex-col gap-1.5">
						{#each topActions as a (a.id)}
							{@const isDone = a.status === 'done' || recentlyCompleted.has(a.id)}
							{@const inThings = Boolean(a.things_dedup_key)}
							<li
								class="rounded-lg bg-base-200/60 border border-base-content/10 px-3 py-2 flex items-start justify-between gap-2.5 {isDone
									? 'opacity-55'
									: ''}"
							>
								<div class="flex items-start gap-2 min-w-0 flex-1">
									<button
										type="button"
										class="mt-0.5 shrink-0 cursor-pointer {isDone
											? 'text-success'
											: 'text-base-content/45 hover:text-success'}"
										onclick={() => void toggleAction(a)}
										title={isDone ? 'Undo' : 'Mark done'}
										aria-label={isDone ? 'Undo action' : 'Mark action done'}
									>
										{#if isDone}
											<SquareCheck class="w-4 h-4" />
										{:else}
											<Square class="w-4 h-4" />
										{/if}
									</button>
									<div class="min-w-0 flex-1 flex flex-col gap-1">
										<span class="text-xs font-medium text-base-content/90 leading-snug {isDone ? 'line-through' : ''}">
											{a.title}
										</span>
										<V2TagPills tags={a.tags} selectedTagIds={[]} max={3} />
									</div>
								</div>

								<button
									type="button"
									class="btn btn-xs h-5 min-h-0 px-1.5 text-[11px] gap-1 shrink-0 {inThings
										? 'btn-success btn-soft'
										: 'btn-ghost text-base-content/55 hover:text-primary'}"
									disabled={sendingThingsId === a.id}
									onclick={() => void sendToThings(a)}
									title={inThings ? 'Already in Things' : 'Send to Things'}
								>
									{#if inThings}
										<Check class="w-3 h-3" />
									{:else}
										<Send class="w-3 h-3" />
									{/if}
									<span>Things</span>
								</button>
							</li>
						{/each}
					</ul>
				</section>
			{/if}

			<!-- Focus + Fun -->
			<div class="grid grid-cols-1 lg:grid-cols-2 gap-3">
				{#if ov.day.focus_text}
					<section class="rounded-xl bg-primary/10 border border-primary/25 px-4 py-3 flex flex-col gap-1.5">
						<div class="text-xs uppercase tracking-wider font-semibold text-primary flex items-center gap-1.5">
							<Target class="w-3.5 h-3.5" />
							<span>Today’s focus</span>
						</div>
						<p class="text-xs text-base-content/85 leading-relaxed whitespace-pre-wrap break-words">
							{stripMarkdown(ov.day.focus_text)}
						</p>
					</section>
				{/if}

				{#if ov.day.fun_fact || ov.day.fun_joke}
					<button
						type="button"
						class="rounded-xl bg-gradient-to-br from-secondary/10 via-accent/5 to-primary/10 border border-base-content/10 px-4 py-3 text-left hover:scale-[1.01] transition-transform cursor-pointer flex flex-col gap-1.5"
						onclick={() => (funShowJoke = !funShowJoke)}
						title="Click to flip"
					>
						<div class="flex items-center justify-between text-xs uppercase tracking-wider text-base-content/55 font-semibold">
							<span class="flex items-center gap-1.5">
								<Sparkles class="w-3.5 h-3.5 text-accent" />
								<span>{funShowJoke && ov.day.fun_joke ? 'Joke' : 'Fun fact'}</span>
							</span>
							{#if ov.day.fun_fact && ov.day.fun_joke}
								<RefreshCw class="w-3 h-3 opacity-50" />
							{/if}
						</div>
						<p class="text-xs text-base-content/80 leading-relaxed break-words">
							{funShowJoke && ov.day.fun_joke
								? ov.day.fun_joke
								: (ov.day.fun_fact ?? ov.day.fun_joke)}
						</p>
					</button>
				{/if}
			</div>
		{:else if loaded && !loadError}
			<div class="rounded-xl bg-base-200/40 border border-base-content/10 px-4 py-6 text-center">
				<p class="text-sm text-base-content/65">No briefings in SQLite yet.</p>
				<p class="text-xs text-base-content/45 mt-1">
					Open <a href="/dashboard" class="text-primary hover:underline">Dashboard</a> or run
					<code class="font-mono">yarvis db seed --preset demo</code>.
				</p>
			</div>
		{:else if loadError && loaded}
			<div class="rounded-xl bg-error/10 border border-error/25 px-4 py-3 text-xs text-error">
				<div class="font-semibold mb-1">Couldn’t load dashboard database</div>
				<div class="font-mono opacity-80 whitespace-pre-wrap break-words">{loadError}</div>
				<div class="mt-1.5 opacity-80">
					Check the SQLite database path in <a href="/settings" class="underline">Settings</a>.
				</div>
			</div>
		{/if}
	</div>
</div>
