<script lang="ts">
	import { onMount } from 'svelte';
	import {
		AlertTriangle,
		BookOpen,
		Check,
		Clock,
		FileText,
		LayoutGrid,
		List,
		MapPin,
		MessageSquare,
		Users,
		Video
	} from 'lucide-svelte';
	import { formatUtcClockWithZone, formatUtcTime } from '$lib/dashboard/timezone';
	import { stripMarkdown } from '$lib/dashboard/markdown';
	import { openUrl } from '$lib/services/tauri';
	import type {
		CalendarEventPreviewV2,
		ConflictRecordV2
	} from '$lib/types/dashboardV2';
	import V2CalendarGrid from './V2CalendarGrid.svelte';
	import V2TagPills from './V2TagPills.svelte';

	const VIEW_MODE_KEY = 'yarvis.dashboardV2.calendarViewMode';

	interface Props {
		calendarSummary: string;
		selectedDate: string;
		events: CalendarEventPreviewV2[];
		conflicts: ConflictRecordV2[];
		selectedEventId: number | null;
		inspectorOpen: boolean;
		highlightedItem?: { entityType: string; entityId: number } | null;
		selectedTagIds: number[];
		hasActiveFilters: boolean;
		displayZone: string;
		displayZoneShort: string;
		onInspectEvent: (id: number) => void;
		onToggleConflictResolved: (id: number, currentResolved: boolean) => void;
		onToggleTag: (id: number) => void;
		onClearTags: () => void;
	}

	let {
		calendarSummary,
		selectedDate,
		events,
		conflicts,
		selectedEventId,
		inspectorOpen,
		highlightedItem = null,
		selectedTagIds,
		hasActiveFilters,
		displayZone,
		displayZoneShort,
		onInspectEvent,
		onToggleConflictResolved,
		onToggleTag,
		onClearTags
	}: Props = $props();

	let nowMs = $state(Date.now());
	let viewMode = $state<'agenda' | 'grid'>('agenda');

	function setViewMode(mode: 'agenda' | 'grid') {
		viewMode = mode;
		try {
			localStorage.setItem(VIEW_MODE_KEY, mode);
		} catch {
			// Ignore storage errors
		}
	}

	onMount(() => {
		try {
			const saved = localStorage.getItem(VIEW_MODE_KEY);
			if (saved === 'grid' || saved === 'agenda') viewMode = saved;
		} catch {
			// Ignore storage errors
		}
		const timer = setInterval(() => {
			nowMs = Date.now();
		}, 30_000);
		return () => clearInterval(timer);
	});

	const unresolvedConflicts = $derived(conflicts.filter((c) => !c.resolved));

	// Check whether `nowMs` falls on the selected logical date (in the active display timezone)
	const isTodayInDisplayZone = $derived.by(() => {
		try {
			const fmt = new Intl.DateTimeFormat('en-CA', {
				year: 'numeric',
				month: '2-digit',
				day: '2-digit',
				timeZone: displayZone
			}).format(new Date(nowMs));
			return fmt === selectedDate;
		} catch {
			return new Date(nowMs).toISOString().slice(0, 10) === selectedDate;
		}
	});

	const nowClockLabel = $derived(
		formatUtcClockWithZone(new Date(nowMs).toISOString(), displayZone)
	);

	function msOf(iso: string): number {
		const t = Date.parse(iso);
		return Number.isNaN(t) ? 0 : t;
	}

	function formatDuration(mins: number): string {
		if (mins < 60) return `${mins}m`;
		const h = Math.floor(mins / 60);
		const m = mins % 60;
		return m === 0 ? `${h}h` : `${h}h ${m}m`;
	}

	function eventDurationLabel(ev: CalendarEventPreviewV2): string {
		const mins = Math.max(0, Math.round((msOf(ev.end_at) - msOf(ev.start_at)) / 60_000));
		return formatDuration(mins);
	}

	function isEventLive(ev: CalendarEventPreviewV2): boolean {
		const start = msOf(ev.start_at);
		const end = msOf(ev.end_at);
		return nowMs >= start && nowMs < end;
	}

	function isEventPast(ev: CalendarEventPreviewV2): boolean {
		return isTodayInDisplayZone && nowMs >= msOf(ev.end_at);
	}

	// Build timeline rows with focus-gap dividers (>= 20 min) and live "now" marker
	type TimelineRow =
		| { kind: 'now'; key: string }
		| { kind: 'gap'; key: string; minutes: number }
		| { kind: 'event'; key: string; event: CalendarEventPreviewV2 };

	const timelineRows = $derived.by(() => {
		const rows: TimelineRow[] = [];
		let maxPrevEnd = 0;
		let nowInserted = false;

		for (let i = 0; i < events.length; i++) {
			const ev = events[i];
			const start = msOf(ev.start_at);
			const end = msOf(ev.end_at);

			if (i > 0 && maxPrevEnd > 0) {
				const gapMins = Math.round((start - maxPrevEnd) / 60_000);
				if (gapMins >= 20) {
					rows.push({ kind: 'gap', key: `gap-${i}`, minutes: gapMins });
				}
			}

			if (isTodayInDisplayZone && !nowInserted && nowMs < start) {
				rows.push({ kind: 'now', key: 'now-line' });
				nowInserted = true;
			}

			rows.push({ kind: 'event', key: `ev-${ev.id}`, event: ev });

			if (isTodayInDisplayZone && nowMs >= start && nowMs < end) {
				nowInserted = true; // Active meeting carries the live NOW pill
			}

			if (end > maxPrevEnd) maxPrevEnd = end;
		}

		if (isTodayInDisplayZone && !nowInserted && events.length > 0 && nowMs >= maxPrevEnd) {
			rows.push({ kind: 'now', key: 'now-line-end' });
		}

		return rows;
	});
</script>

<div class="flex flex-col gap-3 w-full">
	<!-- Calendar summary + Agenda | Day Grid toggle bar -->
	<div class="flex items-center justify-between gap-3 flex-wrap">
		{#if calendarSummary && !hasActiveFilters}
			<div
				class="flex-1 min-w-0 rounded-lg bg-base-200/45 border border-base-content/10 px-3.5 py-2 text-xs text-base-content/75 flex items-center justify-between gap-3"
			>
				<span class="truncate">{stripMarkdown(calendarSummary)}</span>
				<span class="font-mono text-base-content/50 shrink-0">{displayZoneShort}</span>
			</div>
		{:else}
			<div class="text-xs font-mono text-base-content/50">
				{events.length} event{events.length === 1 ? '' : 's'} · {displayZoneShort}
			</div>
		{/if}

		<div class="join shrink-0" role="group" aria-label="Calendar view mode">
			<button
				type="button"
				class="btn btn-xs join-item gap-1 {viewMode === 'agenda'
					? 'btn-primary'
					: 'btn-ghost border border-base-content/15 text-base-content/70'}"
				onclick={() => setViewMode('agenda')}
			>
				<List class="w-3 h-3" />
				<span>Agenda</span>
			</button>
			<button
				type="button"
				class="btn btn-xs join-item gap-1 {viewMode === 'grid'
					? 'btn-primary'
					: 'btn-ghost border border-base-content/15 text-base-content/70'}"
				onclick={() => setViewMode('grid')}
			>
				<LayoutGrid class="w-3 h-3" />
				<span>Day Grid</span>
			</button>
		</div>
	</div>

	<!-- Always-visible Unresolved Conflicts Banner (never hidden collapsed) -->
	{#if unresolvedConflicts.length > 0}
		<div class="rounded-xl bg-warning/10 border border-warning/30 p-3 flex flex-col gap-2">
			<div class="flex items-center justify-between gap-2">
				<div class="flex items-center gap-1.5 text-xs font-semibold text-warning">
					<AlertTriangle class="w-3.5 h-3.5" />
					<span>
						{unresolvedConflicts.length} unresolved schedule conflict{unresolvedConflicts.length === 1
							? ''
							: 's'}
					</span>
				</div>
				<span class="font-mono text-[11px] text-warning/80">{displayZoneShort}</span>
			</div>

			{#each unresolvedConflicts as c (c.id)}
				<div
					class="rounded-lg bg-base-100/60 border border-warning/20 px-3 py-2 flex items-start justify-between gap-3"
				>
					<div class="flex flex-col gap-1 min-w-0">
						<div class="flex items-center gap-2 flex-wrap text-xs">
							<span class="font-mono font-semibold text-warning">
								{formatUtcTime(c.conflict_time, displayZone)}
							</span>
							{#if c.event_a_id && c.event_a_title}
								<button
									type="button"
									class="font-medium text-base-content/90 hover:text-primary hover:underline cursor-pointer"
									onclick={() => onInspectEvent(c.event_a_id!)}
								>
									{c.event_a_title}
								</button>
							{/if}
							{#if c.event_a_title && c.event_b_title}
								<span class="text-base-content/40">×</span>
							{/if}
							{#if c.event_b_id && c.event_b_title}
								<button
									type="button"
									class="font-medium text-base-content/90 hover:text-primary hover:underline cursor-pointer"
									onclick={() => onInspectEvent(c.event_b_id!)}
								>
									{c.event_b_title}
								</button>
							{/if}
						</div>
						<p class="text-xs text-base-content/70 leading-snug">{c.description}</p>
						{#if c.action_needed}
							<p class="text-xs font-medium text-base-content/90">→ {c.action_needed}</p>
						{/if}
					</div>
					<button
						type="button"
						class="btn btn-xs btn-ghost border border-warning/30 text-warning hover:bg-warning/15 gap-1 shrink-0"
						onclick={() => onToggleConflictResolved(c.id, c.resolved)}
						title="Mark this conflict as resolved"
					>
						<Check class="w-3 h-3" />
						<span>Resolve</span>
					</button>
				</div>
			{/each}
		</div>
	{/if}

	<!-- Agenda Timeline OR Proportional Day Grid -->
	{#if events.length === 0}
		<div
			class="rounded-lg bg-base-200/35 border border-base-content/10 px-4 py-6 text-xs text-base-content/55 flex items-center justify-between"
		>
			<span>
				{hasActiveFilters
					? 'No calendar events match the active tag filters.'
					: 'No events scheduled for this day.'}
			</span>
			{#if hasActiveFilters}
				<button type="button" class="btn btn-xs btn-ghost text-primary" onclick={onClearTags}>
					Clear filters
				</button>
			{/if}
		</div>
	{:else if viewMode === 'grid'}
		<V2CalendarGrid
			{events}
			{selectedEventId}
			{inspectorOpen}
			{highlightedItem}
			{displayZone}
			isToday={isTodayInDisplayZone}
			{nowMs}
			{nowClockLabel}
			{onInspectEvent}
		/>
	{:else}
		<div class="flex flex-col gap-1.5">
			{#each timelineRows as row (row.key)}
				{#if row.kind === 'now'}
					<div class="flex items-center gap-2 py-1" aria-label="Current time indicator">
						<span class="w-2 h-2 rounded-full bg-error shrink-0"></span>
						<span class="font-mono text-[11px] font-semibold text-error shrink-0">
							NOW · {nowClockLabel}
						</span>
						<div class="h-px flex-1 bg-error/45"></div>
					</div>
				{:else if row.kind === 'gap'}
					<div class="flex items-center gap-2.5 py-1 px-2 text-[11px] text-base-content/40">
						<div class="h-px flex-1 border-t border-dashed border-base-content/15"></div>
						<span class="inline-flex items-center gap-1 font-mono shrink-0">
							<Clock class="w-3 h-3" />
							{formatDuration(row.minutes)} focus block
						</span>
						<div class="h-px flex-1 border-t border-dashed border-base-content/15"></div>
					</div>
				{:else}
					{@const ev = row.event}
					{@const isSelected = selectedEventId === ev.id && inspectorOpen}
					{@const isFound = highlightedItem?.entityType === 'calendar_event' && highlightedItem?.entityId === ev.id}
					{@const live = isEventLive(ev)}
					{@const past = isEventPast(ev)}
					{@const undecided = ev.rsvp_tentative + ev.rsvp_pending}
					<!-- svelte-ignore a11y_no_static_element_interactions -->
					<div
						role="button"
						tabindex="0"
						data-v2-item="calendar_event-{ev.id}"
						class="text-left rounded-xl border px-3.5 py-2.5 transition-all flex items-start justify-between gap-3 cursor-pointer {isFound
							? 'bg-primary/15 border-primary ring-2 ring-primary/50'
							: isSelected
								? 'bg-primary/10 border-primary/45 shadow-xs'
								: live
									? 'bg-error/5 border-error/35 hover:bg-error/10'
									: ev.has_conflict
										? 'bg-warning/5 border-warning/30 hover:bg-warning/10'
										: 'bg-base-200/45 border-base-content/10 hover:bg-base-200/75'} {past && !isSelected && !isFound
							? 'opacity-65'
							: ''}"
						onclick={() => onInspectEvent(ev.id)}
						onkeydown={(e) => {
							if (e.key === 'Enter' || e.key === ' ') {
								e.preventDefault();
								onInspectEvent(ev.id);
							}
						}}
					>
						<div class="flex items-start gap-3 min-w-0 flex-1">
							<!-- Time column -->
							<div class="w-24 shrink-0 pt-0.5 flex flex-col">
								<span class="font-mono text-xs font-medium text-base-content/85">
									{formatUtcTime(ev.start_at, displayZone)}–{formatUtcTime(ev.end_at, displayZone)}
								</span>
								<span class="font-mono text-[11px] text-base-content/45">
									{eventDurationLabel(ev)}
								</span>
							</div>

							<!-- Content column -->
							<div class="flex flex-col gap-1.5 min-w-0 flex-1">
								<div class="flex items-center gap-2 flex-wrap">
									{#if live}
										<span class="badge badge-xs badge-error font-mono">NOW</span>
									{/if}
									<span class="text-sm font-medium text-base-content/95 leading-snug">
										{ev.title}
									</span>
									{#if ev.has_conflict}
										<span
											class="inline-flex items-center gap-1 px-1.5 py-0.5 rounded bg-warning/15 text-warning text-[11px] font-medium"
										>
											<AlertTriangle class="w-3 h-3" />
											Conflict
										</span>
									{/if}
								</div>

								<!-- Compact critical-detail pills -->
								<div class="flex items-center gap-2.5 text-xs text-base-content/60 flex-wrap">
									{#if ev.attendee_count > 0}
										<span
											class="inline-flex items-center gap-1"
											title="{ev.rsvp_accepted} accepted, {ev.rsvp_tentative} tentative, {ev.rsvp_pending} pending, {ev.rsvp_declined} declined"
										>
											<Users class="w-3 h-3" />
											<span>{ev.attendee_count}</span>
											{#if ev.external_attendee_count > 0}
												<span class="text-primary font-medium">
													· {ev.external_attendee_count} ext
												</span>
											{/if}
											{#if undecided > 0}
												<span class="text-warning font-mono">· {undecided}?</span>
											{/if}
										</span>
									{/if}

									{#if ev.location}
										<span class="inline-flex items-center gap-1 truncate max-w-40">
											<MapPin class="w-3 h-3 shrink-0" />
											<span class="truncate">{ev.location}</span>
										</span>
									{/if}

									{#if ev.has_prep}
										<span
											class="inline-flex items-center gap-1 px-1.5 py-0.2 rounded bg-primary/10 text-primary text-[11px] font-medium"
										>
											<FileText class="w-3 h-3" />
											Prep
										</span>
									{/if}

									{#if ev.deep_brief_count > 0}
										<span
											class="inline-flex items-center gap-1 px-1.5 py-0.2 rounded bg-secondary/15 text-secondary text-[11px] font-medium"
										>
											<BookOpen class="w-3 h-3" />
											Deep Brief{ev.deep_brief_subjects.length > 0
												? ` · ${ev.deep_brief_subjects.join(', ')}`
												: ` (${ev.deep_brief_count})`}
										</span>
									{/if}

									{#if ev.update_count > 0}
										<span
											class="inline-flex items-center gap-1 px-1.5 py-0.2 rounded bg-info/15 text-info text-[11px] font-medium"
										>
											<MessageSquare class="w-3 h-3" />
											{ev.update_count} update{ev.update_count === 1 ? '' : 's'}
										</span>
									{/if}
								</div>

								<!-- Latest incremental update preview (e.g. midday Slack summary) -->
								{#if ev.latest_update_summary}
									<div
										class="text-xs text-info/90 bg-info/8 border border-info/20 rounded-md px-2.5 py-1.5 leading-snug flex items-start justify-between gap-2"
									>
										<span class="line-clamp-2">{stripMarkdown(ev.latest_update_summary)}</span>
										{#if ev.latest_update_at}
											<span class="font-mono text-[11px] text-info/70 shrink-0">
												{formatUtcTime(ev.latest_update_at, displayZone)}
											</span>
										{/if}
									</div>
								{/if}

								<V2TagPills tags={ev.tags} {selectedTagIds} {onToggleTag} max={5} />
							</div>
						</div>

						<!-- Trailing quick action (Join) -->
						<div class="flex items-center gap-1.5 shrink-0 pt-0.5">
							{#if ev.meeting_url}
								<button
									type="button"
									class="btn btn-xs btn-ghost border border-base-content/15 hover:border-primary/40 hover:text-primary gap-1"
									onclick={(e) => {
										e.stopPropagation();
										void openUrl(ev.meeting_url);
									}}
									title="Join meeting"
								>
									<Video class="w-3 h-3" />
									<span>Join</span>
								</button>
							{/if}
						</div>
					</div>
				{/if}
			{/each}
		</div>
	{/if}
</div>
