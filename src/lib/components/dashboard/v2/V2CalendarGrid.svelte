<script lang="ts">
	import {
		AlertTriangle,
		BookOpen,
		FileText,
		MessageSquare,
		Users,
		Video
	} from 'lucide-svelte';
	import { formatUtcTime } from '$lib/dashboard/timezone';
	import { openUrl } from '$lib/services/tauri';
	import type { CalendarEventPreviewV2 } from '$lib/types/dashboardV2';

	interface Props {
		events: CalendarEventPreviewV2[];
		selectedEventId: number | null;
		inspectorOpen: boolean;
		highlightedItem?: { entityType: string; entityId: number } | null;
		displayZone: string;
		isToday: boolean;
		nowMs: number;
		nowClockLabel: string;
		onInspectEvent: (id: number) => void;
	}

	let {
		events,
		selectedEventId,
		inspectorOpen,
		highlightedItem = null,
		displayZone,
		isToday,
		nowMs,
		nowClockLabel,
		onInspectEvent
	}: Props = $props();

	const PX_PER_HOUR = 64;
	const PX_PER_MIN = PX_PER_HOUR / 60;

	/** Return minutes since midnight [0..1440] in the active display timezone. */
	function minutesInZone(isoOrMs: string | number, zone: string): number {
		const d = typeof isoOrMs === 'number' ? new Date(isoOrMs) : new Date(isoOrMs);
		if (Number.isNaN(d.getTime())) return 0;
		try {
			const parts = new Intl.DateTimeFormat('en-GB', {
				hour: '2-digit',
				minute: '2-digit',
				hour12: false,
				timeZone: zone
			}).formatToParts(d);
			const h = Number(parts.find((p) => p.type === 'hour')?.value ?? '0');
			const m = Number(parts.find((p) => p.type === 'minute')?.value ?? '0');
			return (h === 24 ? 0 : h) * 60 + m;
		} catch {
			return d.getUTCHours() * 60 + d.getUTCMinutes();
		}
	}

	interface PositionedEvent {
		event: CalendarEventPreviewV2;
		startMin: number;
		endMin: number;
		col: number;
		colCount: number;
	}

	// Compute proportional positions + side-by-side overlap lanes
	const layout = $derived.by(() => {
		const raw = events
			.map((event) => {
				const startMin = minutesInZone(event.start_at, displayZone);
				let endMin = minutesInZone(event.end_at, displayZone);
				if (endMin <= startMin) endMin = Math.min(24 * 60, startMin + 30);
				return { event, startMin, endMin };
			})
			.sort((a, b) => a.startMin - b.startMin || b.endMin - a.endMin);

		// Auto-expand baseline 08:00..18:00 to include early/late meetings in active Display TZ
		let startHour = 8;
		let endHour = 18;
		for (const item of raw) {
			startHour = Math.min(startHour, Math.floor(item.startMin / 60));
			endHour = Math.max(endHour, Math.ceil(item.endMin / 60));
		}
		startHour = Math.max(0, startHour);
		endHour = Math.min(24, Math.max(startHour + 4, endHour));

		// Sweep into concurrent overlap clusters, then greedily pack lanes inside each cluster
		const positioned: PositionedEvent[] = [];
		let cluster: typeof raw = [];
		let clusterMaxEnd = -1;

		function flushCluster(items: typeof raw) {
			if (items.length === 0) return;
			const laneEnds: number[] = [];
			const assigned: { item: (typeof raw)[number]; col: number }[] = [];
			for (const item of items) {
				let col = laneEnds.findIndex((end) => end <= item.startMin);
				if (col === -1) {
					col = laneEnds.length;
					laneEnds.push(item.endMin);
				} else {
					laneEnds[col] = item.endMin;
				}
				assigned.push({ item, col });
			}
			const colCount = Math.max(1, laneEnds.length);
			for (const a of assigned) {
				positioned.push({
					event: a.item.event,
					startMin: a.item.startMin,
					endMin: a.item.endMin,
					col: a.col,
					colCount
				});
			}
		}

		for (const item of raw) {
			if (cluster.length === 0 || item.startMin < clusterMaxEnd) {
				cluster.push(item);
				clusterMaxEnd = Math.max(clusterMaxEnd, item.endMin);
			} else {
				flushCluster(cluster);
				cluster = [item];
				clusterMaxEnd = item.endMin;
			}
		}
		flushCluster(cluster);

		const hours: number[] = [];
		for (let h = startHour; h <= endHour; h++) hours.push(h);

		return {
			startHour,
			endHour,
			hours,
			totalHeight: (endHour - startHour) * PX_PER_HOUR,
			items: positioned
		};
	});

	const nowTopPx = $derived.by(() => {
		if (!isToday) return null;
		const mins = minutesInZone(nowMs, displayZone);
		const gridStart = layout.startHour * 60;
		const gridEnd = layout.endHour * 60;
		if (mins < gridStart || mins > gridEnd) return null;
		return (mins - gridStart) * PX_PER_MIN;
	});

	function fmtHour(h: number): string {
		return `${String(h).padStart(2, '0')}:00`;
	}
</script>

<div class="rounded-xl bg-base-200/35 border border-base-content/10 p-3 overflow-x-auto">
	<div class="relative flex min-w-[28rem]" style:height="{layout.totalHeight + 16}px">
		<!-- Left hour labels gutter -->
		<div class="w-14 shrink-0 relative select-none">
			{#each layout.hours as h (h)}
				<div
					class="absolute left-0 right-2 text-right font-mono text-[11px] text-base-content/45 -translate-y-1/2"
					style:top="{(h - layout.startHour) * PX_PER_HOUR + 8}px"
				>
					{fmtHour(h)}
				</div>
			{/each}
		</div>

		<!-- Right proportional timeline track -->
		<div class="flex-1 relative border-l border-base-content/10">
			<!-- Hour & half-hour horizontal gridlines -->
			{#each layout.hours as h (h)}
				<div
					class="absolute left-0 right-0 border-t border-base-content/10 pointer-events-none"
					style:top="{(h - layout.startHour) * PX_PER_HOUR + 8}px"
				></div>
				{#if h < layout.endHour}
					<div
						class="absolute left-0 right-0 border-t border-dashed border-base-content/5 pointer-events-none"
						style:top="{(h - layout.startHour) * PX_PER_HOUR + PX_PER_HOUR / 2 + 8}px"
					></div>
				{/if}
			{/each}

			<!-- Live NOW bar -->
			{#if nowTopPx !== null}
				<div
					class="absolute left-0 right-0 z-20 flex items-center pointer-events-none -translate-y-1/2"
					style:top="{nowTopPx + 8}px"
				>
					<span class="w-2 h-2 rounded-full bg-error -ml-1 shrink-0"></span>
					<div class="h-0.5 flex-1 bg-error/70"></div>
					<span class="px-1.5 py-0.2 rounded bg-error text-error-content font-mono text-[10px] font-semibold">
						{nowClockLabel}
					</span>
				</div>
			{/if}

			<!-- Event blocks with side-by-side overlap lanes -->
			{#each layout.items as item (item.event.id)}
				{@const ev = item.event}
				{@const topPx = (item.startMin - layout.startHour * 60) * PX_PER_MIN + 8}
				{@const heightPx = Math.max(26, (item.endMin - item.startMin) * PX_PER_MIN - 2)}
				{@const widthPct = 100 / item.colCount}
				{@const leftPct = item.col * widthPct}
				{@const isSelected = selectedEventId === ev.id && inspectorOpen}
				{@const isFound =
					highlightedItem?.entityType === 'calendar_event' && highlightedItem?.entityId === ev.id}
				{@const compact = heightPx < 44}

				<!-- svelte-ignore a11y_no_static_element_interactions -->
				<div
					role="button"
					tabindex="0"
					data-v2-item="calendar_event-{ev.id}"
					class="absolute z-10 rounded-lg border px-2.5 py-1 overflow-hidden cursor-pointer transition-all flex flex-col justify-between {isFound
						? 'bg-primary/20 border-primary ring-2 ring-primary/50 z-30'
						: isSelected
							? 'bg-primary/18 border-primary/60 shadow-sm z-20'
							: ev.has_conflict
								? 'bg-warning/12 border-warning/45 hover:bg-warning/20'
								: ev.external_attendee_count > 0
									? 'bg-base-100/90 border-primary/35 hover:bg-base-100'
									: 'bg-base-200/85 border-base-content/15 hover:bg-base-200'}"
					style:top="{topPx}px"
					style:height="{heightPx}px"
					style:left="calc({leftPct}% + 3px)"
					style:width="calc({widthPct}% - 6px)"
					onclick={() => onInspectEvent(ev.id)}
					onkeydown={(e) => {
						if (e.key === 'Enter' || e.key === ' ') {
							e.preventDefault();
							onInspectEvent(ev.id);
						}
					}}
				>
					<div class="flex items-start justify-between gap-1.5 min-w-0">
						<div class="min-w-0 flex-1">
							<div class="flex items-center gap-1.5 min-w-0">
								<span class="font-mono text-[10px] text-base-content/55 shrink-0">
									{formatUtcTime(ev.start_at, displayZone)}
								</span>
								<span class="text-xs font-semibold text-base-content/95 truncate leading-tight">
									{ev.title}
								</span>
							</div>
						</div>

						<div class="flex items-center gap-1 shrink-0">
							{#if ev.has_conflict}
								<span title="Schedule conflict">
									<AlertTriangle class="w-3 h-3 text-warning" />
								</span>
							{/if}
							{#if ev.meeting_url}
								<button
									type="button"
									class="text-base-content/50 hover:text-primary cursor-pointer"
									onclick={(e) => {
										e.stopPropagation();
										void openUrl(ev.meeting_url);
									}}
									title="Join meeting"
									aria-label="Join meeting"
								>
									<Video class="w-3 h-3" />
								</button>
							{/if}
						</div>
					</div>

					{#if !compact}
						<div class="flex items-center gap-2 text-[10px] text-base-content/60 flex-wrap mt-0.5">
							{#if ev.attendee_count > 0}
								<span class="inline-flex items-center gap-0.5">
									<Users class="w-2.5 h-2.5" />
									{ev.attendee_count}{#if ev.external_attendee_count > 0} ({ev.external_attendee_count} ext){/if}
								</span>
							{/if}
							{#if ev.has_prep}
								<span class="inline-flex items-center gap-0.5 text-primary font-medium">
									<FileText class="w-2.5 h-2.5" />
									Prep
								</span>
							{/if}
							{#if ev.deep_brief_count > 0}
								<span class="inline-flex items-center gap-0.5 text-secondary font-medium">
									<BookOpen class="w-2.5 h-2.5" />
									Deep Brief
								</span>
							{/if}
							{#if ev.update_count > 0}
								<span class="inline-flex items-center gap-0.5 text-info font-medium">
									<MessageSquare class="w-2.5 h-2.5" />
									{ev.update_count}
								</span>
							{/if}
						</div>
					{/if}
				</div>
			{/each}
		</div>
	</div>
</div>
