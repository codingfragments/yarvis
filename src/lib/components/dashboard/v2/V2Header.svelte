<script lang="ts">
	import {
		BarChart3,
		Brain,
		ChevronLeft,
		ChevronRight,
		Clock,
		Database,
		Keyboard,
		PanelRight,
		Pin,
		Radio,
		RefreshCw,
		Search,
		SlidersHorizontal
	} from 'lucide-svelte';
	import {
		formatLogicalDate,
		formatUtcClockWithZone,
		type ResolvedDisplayTimeZone
	} from '$lib/dashboard/timezone';
	import type { BriefingRunV2, DbStatus } from '$lib/types/dashboardV2';

	interface Props {
		selectedDate: string | null;
		canGoPrev: boolean;
		canGoNext: boolean;
		isTodayDate: boolean;
		latestRun: BriefingRunV2 | null;
		status: DbStatus | null;
		displayTz: ResolvedDisplayTimeZone;
		watcherActive: boolean;
		liveEventCount: number;
		loading: boolean;
		rightRailOpen: boolean;
		onPrevDate: () => void;
		onNextDate: () => void;
		onGoToToday: () => void;
		onToggleTimezoneMode: () => void;
		onOpenSearch: () => void;
		onOpenMemory: () => void;
		onOpenShortcuts: () => void;
		onRefresh: () => void;
		onToggleRightRail: () => void;
	}

	let {
		selectedDate,
		canGoPrev,
		canGoNext,
		isTodayDate,
		latestRun,
		status,
		displayTz,
		watcherActive,
		liveEventCount,
		loading,
		rightRailOpen,
		onPrevDate,
		onNextDate,
		onGoToToday,
		onToggleTimezoneMode,
		onOpenSearch,
		onOpenMemory,
		onOpenShortcuts,
		onRefresh,
		onToggleRightRail
	}: Props = $props();

	const dateLabel = $derived(formatLogicalDate(selectedDate));
	const runTimeLabel = $derived(
		latestRun
			? formatUtcClockWithZone(latestRun.completed_at ?? latestRun.started_at, displayTz.zone)
			: null
	);
</script>

<header class="flex items-center justify-between gap-3 py-2.5 border-b border-base-content/10 flex-wrap">
	<!-- Left: Date Navigation -->
	<div class="flex items-center gap-1.5">
		<div class="join">
			<button
				type="button"
				class="btn btn-ghost btn-xs join-item border border-base-content/10"
				disabled={!canGoPrev}
				onclick={onPrevDate}
				title="Previous briefing day"
				aria-label="Previous briefing day"
			>
				<ChevronLeft class="w-3.5 h-3.5" />
			</button>
			<div
				class="join-item flex items-center gap-2 px-3 bg-base-200/70 border-y border-base-content/10 text-xs font-semibold text-base-content/90"
				title={selectedDate ?? 'No date loaded'}
			>
				<span>{dateLabel}</span>
				{#if selectedDate}
					<span class="font-mono text-base-content/45 font-normal hidden sm:inline">
						{selectedDate}
					</span>
				{/if}
			</div>
			<button
				type="button"
				class="btn btn-ghost btn-xs join-item border border-base-content/10"
				disabled={!canGoNext}
				onclick={onNextDate}
				title="Next briefing day"
				aria-label="Next briefing day"
			>
				<ChevronRight class="w-3.5 h-3.5" />
			</button>
		</div>

		{#if selectedDate && !isTodayDate}
			<button
				type="button"
				class="btn btn-xs btn-primary btn-outline"
				onclick={onGoToToday}
				title="Jump to today ({displayTz.shortName})"
			>
				Today
			</button>
		{/if}
	</div>

	<!-- Right: TZ Quick-Switch, Live WAL Status, Refresh, Right Rail Toggle -->
	<div class="flex items-center gap-2 flex-wrap">
		<!-- Local <-> Pinned Timezone quick-switcher -->
		<button
			type="button"
			class="btn btn-xs gap-1.5 border {displayTz.mode === 'pinned'
				? 'border-primary/40 bg-primary/10 text-primary'
				: 'btn-ghost border-base-content/10 text-base-content/75'}"
			onclick={onToggleTimezoneMode}
			title={displayTz.mode === 'pinned'
				? `Pinned to ${displayTz.pinnedZone}. Click to switch to Local (${displayTz.localZone}).`
				: `Using Local timezone (${displayTz.localZone}). Click to switch to Pinned (${displayTz.pinnedZone}).`}
		>
			{#if displayTz.mode === 'pinned'}
				<Pin class="w-3 h-3" />
			{:else}
				<Clock class="w-3 h-3" />
			{/if}
			<span class="font-mono">{displayTz.shortName}</span>
			<span class="text-base-content/45 hidden md:inline">
				{displayTz.mode === 'pinned' ? 'pinned' : 'local'}
			</span>
		</button>

		<!-- Latest run + live WAL watcher pill -->
		{#if latestRun && runTimeLabel}
			<div
				class="flex items-center gap-1.5 px-2 py-1 rounded-md bg-base-200/60 border border-base-content/10 text-xs text-base-content/70"
				title="Latest run ({latestRun.run_type}) — {latestRun.summary}"
			>
				<Radio
					class="w-3 h-3 {watcherActive ? 'text-success' : 'text-base-content/40'}"
				/>
				<span class="capitalize font-medium text-base-content/85">{latestRun.run_type}</span>
				<span class="font-mono text-base-content/55">{runTimeLabel}</span>
				{#if latestRun.status === 'partial'}
					<span class="badge badge-xs badge-warning badge-soft font-mono">partial</span>
				{:else if latestRun.status === 'failed'}
					<span class="badge badge-xs badge-error badge-soft font-mono">failed</span>
				{/if}
				{#if liveEventCount > 0}
					<span
						class="badge badge-xs badge-success badge-soft font-mono"
						title="Live SQLite WAL updates received this session"
					>
						+{liveEventCount} live
					</span>
				{/if}
			</div>
		{:else if status}
			<div
				class="flex items-center gap-1.5 px-2 py-1 rounded-md bg-base-200/60 border border-base-content/10 text-xs text-base-content/60 font-mono"
				title="SQLite journal mode and schema version"
			>
				<Database class="w-3 h-3" />
				<span>{status.journal_mode.toUpperCase()} v{status.schema_version}</span>
			</div>
		{/if}

		<!-- FTS5 Command Palette trigger -->
		<button
			type="button"
			class="btn btn-ghost btn-xs border border-base-content/10 gap-1.5 text-base-content/70"
			onclick={onOpenSearch}
			title="Search briefings, attendees, deep briefs & docs (⌘K)"
		>
			<Search class="w-3.5 h-3.5" />
			<span class="hidden md:inline">Search</span>
			<kbd class="kbd kbd-xs opacity-60">⌘K</kbd>
		</button>

		<!-- 1-click Memory viewer -->
		<button
			type="button"
			class="btn btn-ghost btn-xs border border-base-content/10 gap-1 text-base-content/70 hover:text-primary"
			onclick={onOpenMemory}
			title="Open memory.md in document viewer"
		>
			<Brain class="w-3.5 h-3.5" />
			<span class="hidden xl:inline">Memory</span>
		</button>

		<!-- Weekly / Multi-Day Review link -->
		<a
			href="/dashboard/review"
			class="btn btn-ghost btn-xs border border-base-content/10 gap-1 text-base-content/70 hover:text-primary"
			title="Multi-day & Weekly Review"
		>
			<BarChart3 class="w-3.5 h-3.5" />
			<span class="hidden lg:inline">Review</span>
		</a>

		<!-- Briefing Setup link -->
		<a
			href="/dashboard/config?from=dashboard"
			class="btn btn-ghost btn-xs border border-base-content/10 gap-1 text-base-content/70 hover:text-primary"
			title="Configure Projects, Deals, VIP Slack Channels, Rules & Tracked Topics"
		>
			<SlidersHorizontal class="w-3.5 h-3.5" />
			<span class="hidden lg:inline">Setup</span>
		</a>

		<!-- Keyboard shortcuts cheat-sheet -->
		<button
			type="button"
			class="btn btn-ghost btn-xs border border-base-content/10 text-base-content/60 hover:text-primary"
			onclick={onOpenShortcuts}
			title="Keyboard shortcuts (?)"
			aria-label="Keyboard shortcuts"
		>
			<Keyboard class="w-3.5 h-3.5" />
		</button>

		<!-- Manual refresh -->
		<button
			type="button"
			class="btn btn-ghost btn-xs border border-base-content/10"
			onclick={onRefresh}
			disabled={loading}
			title="Refresh from SQLite (R)"
			aria-label="Refresh from SQLite"
		>
			<RefreshCw class="w-3.5 h-3.5 {loading ? 'animate-spin' : ''}" />
		</button>

		<!-- Collapsible right rail toggle -->
		<button
			type="button"
			class="btn btn-xs border gap-1.5 {rightRailOpen
				? 'btn-neutral border-base-content/20'
				: 'btn-ghost border-base-content/10 text-base-content/70'}"
			onclick={onToggleRightRail}
			title={rightRailOpen ? 'Collapse right rail (A)' : 'Open right rail (A)'}
		>
			<PanelRight class="w-3.5 h-3.5" />
			<span class="hidden sm:inline">Rail</span>
		</button>
	</div>
</header>
