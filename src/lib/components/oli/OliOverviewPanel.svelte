<script lang="ts">
	import { Clock, Flame, Pin, Users } from 'lucide-svelte';
	import type {
		OliAskRecord,
		OliTopicTriageRecord,
		OliUpdateRecord
	} from '$lib/types/oli';

	interface Props {
		asks: OliAskRecord[];
		updates: OliUpdateRecord[];
		topicTriageMap: Map<string, OliTopicTriageRecord>;
		selectedAskId: string | null;
		activeGroupFilter: string;
		onSelectAsk: (askId: string) => void;
		onJumpTopic: (topic: string) => void;
		onSelectGroup: (group: string) => void;
	}

	let {
		asks,
		updates,
		topicTriageMap,
		selectedAskId,
		activeGroupFilter,
		onSelectAsk,
		onJumpTopic,
		onSelectGroup
	}: Props = $props();

	const DAY = 86_400_000;
	const todayIso = new Date().toISOString().slice(0, 10);
	const todayMs = Date.parse(todayIso + 'T12:00:00Z');

	let windowDays = $state<30 | 60 | 90 | 180>(60);
	let showAllLanes = $state(false);
	let attTab = $state<'waiting' | 'hot' | 'pinned'>('waiting');
	let hoveredTip = $state<{ x: number; y: number; lines: string[] } | null>(null);

	function parseMs(d: string): number {
		const ms = Date.parse(d + 'T12:00:00Z');
		return Number.isNaN(ms) ? todayMs : ms;
	}

	function daysAgo(d: string): number {
		return Math.max(0, Math.round((todayMs - parseMs(d)) / DAY));
	}

	function isParked(a: OliAskRecord): boolean {
		return (
			a.triage_state === 'mute' ||
			a.triage_state === 'snooze' ||
			Boolean(topicTriageMap.get(a.topic)?.muted)
		);
	}

	function effectiveState(a: OliAskRecord): string {
		if (a.triage_state === 'answered') return 'answered';
		return a.state;
	}

	function isLive(a: OliAskRecord): boolean {
		const st = effectiveState(a);
		return st === 'open' || st === 'in_progress';
	}

	function idleDays(a: OliAskRecord): number {
		return daysAgo(a.last_activity || a.ask_date);
	}

	function isStale(a: OliAskRecord): boolean {
		return isLive(a) && idleDays(a) >= 14;
	}

	function stateColor(st: string): string {
		switch (st) {
			case 'open':
				return '#ed8796';
			case 'in_progress':
				return '#eed49f';
			case 'answered':
				return '#a6da95';
			case 'passed':
				return '#8087a2';
			default:
				return '#8aadf4';
		}
	}

	function groupColor(g: string): string {
		switch (g) {
			case 'corpdev':
				return '#c6a0f6';
			case 'product':
				return '#8aadf4';
			case 'eng':
				return '#8bd5ca';
			case 'sales':
				return '#f5a97f';
			default:
				return '#939ab7';
		}
	}

	const STATES = [
		{ k: 'open', label: 'Open' },
		{ k: 'in_progress', label: 'In progress' },
		{ k: 'answered', label: 'Answered' },
		{ k: 'passed', label: 'Passed' },
		{ k: 'fyi', label: 'FYI' }
	];

	const GROUPS = [
		{ k: 'corpdev', label: 'Corp Dev' },
		{ k: 'product', label: 'Product' },
		{ k: 'eng', label: 'Engineering' },
		{ k: 'sales', label: 'Sales & GTM' },
		{ k: 'other', label: 'Other' }
	];

	// 1. 6-Card Executive KPIs
	const kpiStats = $derived.by(() => {
		const active = asks.filter((a) => !isParked(a));
		const parkedCount = asks.length - active.length;
		const byState: Record<string, number> = {};
		let staleCount = 0;
		for (const a of active) {
			const st = effectiveState(a);
			byState[st] = (byState[st] ?? 0) + 1;
			if (isStale(a)) staleCount++;
		}
		const frs = asks
			.map((a) => a.first_response_days)
			.filter((v): v is number => v !== null && Number.isFinite(v))
			.sort((a, b) => a - b);
		const median =
			frs.length === 0
				? 0
				: frs.length % 2
					? frs[(frs.length - 1) / 2]
					: Math.round((frs[frs.length / 2 - 1] + frs[frs.length / 2]) / 2);
		const sameDayPct = frs.length
			? Math.round((frs.filter((v) => v <= 1).length / frs.length) * 100)
			: 0;

		return {
			total: asks.length,
			activeTotal: Math.max(1, active.length),
			parkedCount,
			open: byState.open ?? 0,
			inProgress: byState.in_progress ?? 0,
			resolved: (byState.answered ?? 0) + (byState.passed ?? 0),
			staleCount,
			median,
			sameDayPct,
			byState
		};
	});

	// 2. Activity Pulse SVG Model (Weekly Histogram + Topic Swimlanes)
	const pulseStartMs = $derived(todayMs - (windowDays - 1) * DAY);
	const pulseStartIso = $derived(new Date(pulseStartMs).toISOString().slice(0, 10));
	const pulseSpan = $derived(windowDays);

	interface TopicLane {
		name: string;
		asks: OliAskRecord[];
		touches: Array<{ date: string; state: string; isFollowup: boolean; subject: string }>;
		replies: Array<{ date: string; group: string; who: string }>;
		firstDate: string;
		lastDate: string;
		lastTouchDate: string;
		heat: 'hot' | 'warm' | 'cool' | 'dorm';
		parked: boolean;
		openCount: number;
	}

	const topicLanes = $derived.by(() => {
		const map = new Map<string, TopicLane>();
		for (const a of asks) {
			const key = a.topic || a.subject || '(Uncategorized)';
			let lane = map.get(key);
			if (!lane) {
				lane = {
					name: key,
					asks: [],
					touches: [],
					replies: [],
					firstDate: a.ask_date,
					lastDate: a.last_activity || a.ask_date,
					lastTouchDate: a.ask_date,
					heat: 'dorm',
					parked: Boolean(topicTriageMap.get(key)?.muted),
					openCount: 0
				};
				map.set(key, lane);
			}
			lane.asks.push(a);
			if (isLive(a) && !isParked(a)) lane.openCount++;
			lane.touches.push({
				date: a.ask_date,
				state: effectiveState(a),
				isFollowup: false,
				subject: a.subject
			});
			for (const fu of a.followups) {
				lane.touches.push({
					date: fu,
					state: effectiveState(a),
					isFollowup: true,
					subject: a.subject
				});
				if (fu > lane.lastTouchDate) lane.lastTouchDate = fu;
			}
			for (const r of a.responses) {
				if (r.date) {
					lane.replies.push({ date: r.date, group: r.group || a.owner_group, who: r.who });
					if (r.date > lane.lastDate) lane.lastDate = r.date;
				}
			}
			if (a.ask_date && a.ask_date < lane.firstDate) lane.firstDate = a.ask_date;
			if (a.ask_date > lane.lastTouchDate) lane.lastTouchDate = a.ask_date;
			const actD = a.last_activity || a.ask_date;
			if (actD > lane.lastDate) lane.lastDate = actD;
		}
		for (const u of updates) {
			const lane = map.get(u.topic);
			if (lane && u.update_date) {
				lane.replies.push({ date: u.update_date, group: u.owner_group, who: u.who });
				if (u.update_date > lane.lastDate) lane.lastDate = u.update_date;
			}
		}
		for (const lane of map.values()) {
			const idle = daysAgo(lane.lastDate);
			lane.heat = idle <= 7 ? 'hot' : idle <= 21 ? 'warm' : idle <= 45 ? 'cool' : 'dorm';
			if (lane.asks.every((a) => isParked(a))) lane.parked = true;
		}
		return Array.from(map.values());
	});

	const visibleLanes = $derived.by(() => {
		const filtered = showAllLanes
			? topicLanes
			: topicLanes.filter(
					(t) =>
						!t.parked &&
						(t.asks.length > 1 || t.heat === 'hot' || t.openCount > 0) &&
						parseMs(t.lastDate) >= pulseStartMs
				);
		return [...filtered]
			.sort(
				(a, b) =>
					b.lastTouchDate.localeCompare(a.lastTouchDate) || b.touches.length - a.touches.length
			)
			.slice(0, showAllLanes ? 60 : 18);
	});

	// SVG geometry
	const W = 1000;
	const LBL = 215;
	const RIGHT = 86;
	const X0 = LBL;
	const X1 = W - RIGHT;
	const TOP = 26;
	const HIST = 68;
	const ROW = 28;
	const BASE_Y = TOP + HIST;
	const LANES_Y0 = BASE_Y + 14;
	const svgHeight = $derived(LANES_Y0 + Math.max(1, visibleLanes.length) * ROW + 12);

	function xForDate(d: string): number {
		const ms = Math.max(pulseStartMs, Math.min(todayMs, parseMs(d)));
		const offset = Math.round((ms - pulseStartMs) / DAY);
		return X0 + ((offset + 0.5) / pulseSpan) * (X1 - X0);
	}

	const weekBuckets = $derived.by(() => {
		const months = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
		const buckets: Array<{
			iso: string;
			label: string;
			x: number;
			w: number;
			oli: number;
			team: number;
		}> = [];
		const nWeeks = Math.ceil(pulseSpan / 7);
		const wPx = ((X1 - X0) / pulseSpan) * 7;
		for (let i = 0; i < nWeeks; i++) {
			const d = new Date(pulseStartMs + i * 7 * DAY);
			buckets.push({
				iso: d.toISOString().slice(0, 10),
				label: `${months[d.getUTCMonth()]} ${d.getUTCDate()}`,
				x: X0 + i * wPx,
				w: wPx,
				oli: 0,
				team: 0
			});
		}
		for (const lane of topicLanes) {
			for (const t of lane.touches) {
				const wi = Math.floor((parseMs(t.date) - pulseStartMs) / DAY / 7);
				if (wi >= 0 && wi < buckets.length) buckets[wi].oli++;
			}
			for (const r of lane.replies) {
				const wi = Math.floor((parseMs(r.date) - pulseStartMs) / DAY / 7);
				if (wi >= 0 && wi < buckets.length) buckets[wi].team++;
			}
		}
		return buckets;
	});

	const maxWeekVal = $derived(
		Math.max(1, ...weekBuckets.map((b) => Math.max(b.oli, b.team)))
	);

	// 3. Attention Queue
	const attentionItems = $derived.by(() => {
		if (attTab === 'waiting') {
			return asks
				.filter((a) => !isParked(a) && (effectiveState(a) === 'open' || isStale(a)))
				.sort((a, b) => idleDays(b) - idleDays(a));
		}
		if (attTab === 'hot') {
			return asks
				.filter((a) => daysAgo(a.ask_date) <= 7 || a.followups.some((d) => daysAgo(d) <= 7))
				.sort((a, b) => (b.last_activity || b.ask_date).localeCompare(a.last_activity || a.ask_date));
		}
		return asks
			.filter((a) => a.triage_pinned)
			.sort((a, b) => (b.last_activity || b.ask_date).localeCompare(a.last_activity || a.ask_date));
	});

	const pinnedCount = $derived(asks.filter((a) => a.triage_pinned).length);

	// 4. Owner Group Board
	const groupCards = $derived.by(() => {
		return GROUPS.map((g) => {
			const list = asks.filter((a) => a.owner_group === g.k && !isParked(a));
			const byState: Record<string, number> = {};
			const ownerCounts = new Map<string, number>();
			let live = 0;
			let stale = 0;
			for (const a of list) {
				const st = effectiveState(a);
				byState[st] = (byState[st] ?? 0) + 1;
				if (isLive(a)) {
					live++;
					const ow = a.owner || 'Unassigned';
					ownerCounts.set(ow, (ownerCounts.get(ow) ?? 0) + 1);
				}
				if (isStale(a)) stale++;
			}
			const topOwners = Array.from(ownerCounts.entries())
				.sort((a, b) => b[1] - a[1])
				.slice(0, 4);
			return {
				...g,
				total: list.length,
				live,
				stale,
				byState,
				topOwners
			};
		});
	});

	function heatBadge(heat: TopicLane['heat']): { label: string; color: string } {
		switch (heat) {
			case 'hot':
				return { label: 'Hot', color: '#ed8796' };
			case 'warm':
				return { label: 'Warm', color: '#f5a97f' };
			case 'cool':
				return { label: 'Cooling', color: '#8aadf4' };
			default:
				return { label: 'Dormant', color: '#8087a2' };
		}
	}
</script>

<div class="flex flex-col gap-5 w-full pb-6">
	<!-- 1. 6-Card Executive KPI Strip -->
	<section class="grid grid-cols-2 md:grid-cols-3 xl:grid-cols-6 gap-2.5">
		<!-- Total + stacked state bar -->
		<div class="rounded-xl bg-base-200/50 border border-base-content/10 p-3 flex flex-col gap-1.5">
			<div class="text-2xl font-mono font-bold text-base-content leading-none">{kpiStats.total}</div>
			<div class="text-[11px] text-base-content/55">
				asks tracked{kpiStats.parkedCount > 0 ? ` · ${kpiStats.parkedCount} parked` : ''}
			</div>
			<div class="h-1.5 w-full rounded-full overflow-hidden flex bg-base-300/70 mt-auto">
				{#each STATES as s (s.k)}
					{@const n = kpiStats.byState[s.k] ?? 0}
					{#if n > 0}
						<div
							style:width="{(n / kpiStats.activeTotal) * 100}%"
							style:background={stateColor(s.k)}
							title="{s.label}: {n}"
						></div>
					{/if}
				{/each}
			</div>
		</div>

		<div class="rounded-xl bg-base-200/50 border border-base-content/10 p-3 flex flex-col gap-1">
			<div class="text-2xl font-mono font-bold leading-none" style:color="#ed8796">{kpiStats.open}</div>
			<div class="text-[11px] text-base-content/55">open, no answer yet</div>
		</div>

		<div class="rounded-xl bg-base-200/50 border border-base-content/10 p-3 flex flex-col gap-1">
			<div class="text-2xl font-mono font-bold leading-none" style:color="#eed49f">{kpiStats.inProgress}</div>
			<div class="text-[11px] text-base-content/55">in progress</div>
		</div>

		<div class="rounded-xl bg-base-200/50 border border-base-content/10 p-3 flex flex-col gap-1">
			<div class="text-2xl font-mono font-bold leading-none" style:color="#a6da95">{kpiStats.resolved}</div>
			<div class="text-[11px] text-base-content/55">answered or passed</div>
		</div>

		<div class="rounded-xl bg-base-200/50 border border-base-content/10 p-3 flex flex-col gap-1">
			<div class="text-2xl font-mono font-bold leading-none" style:color="#f5a97f">{kpiStats.staleCount}</div>
			<div class="text-[11px] text-base-content/55">stale (idle 14d+)</div>
		</div>

		<div class="rounded-xl bg-base-200/50 border border-base-content/10 p-3 flex flex-col gap-1">
			<div class="text-2xl font-mono font-bold leading-none" style:color="#8bd5ca">{kpiStats.median}d</div>
			<div class="text-[11px] text-base-content/55">
				median 1st reply · {kpiStats.sameDayPct}% ≤1d
			</div>
		</div>
	</section>

	<!-- 2. SVG Activity Pulse Timeline (Weekly Histogram + Topic Swimlanes) -->
	<section class="rounded-xl bg-base-200/45 border border-base-content/10 p-4 flex flex-col gap-3">
		<div class="flex items-center justify-between gap-2 flex-wrap">
			<div>
				<h2 class="text-sm font-semibold text-base-content">Activity Pulse &amp; Topic Swimlanes</h2>
				<p class="text-xs text-base-content/55">
					Weekly Oli asks vs team replies + active topic lifespans (click any lane to inspect its asks).
				</p>
			</div>

			<div class="flex items-center gap-2 flex-wrap">
				<div class="join">
					{#each [30, 60, 90, 180] as d (d)}
						<button
							type="button"
							class="btn btn-xs join-item font-mono {windowDays === d
								? 'btn-primary'
								: 'btn-ghost border border-base-content/10'}"
							onclick={() => (windowDays = d as 30 | 60 | 90 | 180)}
						>
							{d}d
						</button>
					{/each}
				</div>
				<button
					type="button"
					class="btn btn-xs btn-ghost border border-base-content/10"
					onclick={() => (showAllLanes = !showAllLanes)}
				>
					{showAllLanes ? 'Hot & active only' : `Show all (${topicLanes.length})`}
				</button>
			</div>
		</div>

		<!-- Legend -->
		<div class="flex items-center gap-3 flex-wrap text-[11px] text-base-content/60">
			{#each STATES as s (s.k)}
				<span class="inline-flex items-center gap-1">
					<span class="w-2.5 h-2.5 rounded-full inline-block" style:background={stateColor(s.k)}></span>
					{s.label}
				</span>
			{/each}
			<span class="inline-flex items-center gap-1">
				<span class="w-2.5 h-2.5 rounded-full inline-block border-2" style:border-color="#c6a0f6"></span>
				Oli follow-up
			</span>
			<span class="inline-flex items-center gap-1">
				<span class="w-1 h-3 rounded-xs inline-block" style:background="#8bd5ca"></span>
				Team reply / update
			</span>
		</div>

		<div class="relative w-full overflow-x-auto">
			<svg viewBox="0 0 {W} {svgHeight}" class="w-full min-w-[700px] h-auto select-none">
				<!-- Weekly vertical gridlines & dates -->
				{#each weekBuckets as wk (wk.iso)}
					<line
						x1={wk.x}
						x2={wk.x}
						y1={TOP - 6}
						y2={svgHeight - 6}
						stroke="currentColor"
						stroke-opacity="0.08"
						stroke-width="1"
					/>
					<text
						x={wk.x + 4}
						y={TOP - 10}
						font-size="10"
						fill="currentColor"
						fill-opacity="0.45"
						font-family="ui-monospace, monospace"
					>
						{wk.label}
					</text>
				{/each}

				<!-- Today dashed line -->
				<line
					x1={xForDate(todayIso)}
					x2={xForDate(todayIso)}
					y1={TOP - 6}
					y2={svgHeight - 6}
					stroke="#c6a0f6"
					stroke-width="1"
					stroke-dasharray="3 3"
					opacity="0.7"
				/>
				<text
					x={xForDate(todayIso) - 4}
					y={TOP - 10}
					font-size="10"
					text-anchor="end"
					fill="#c6a0f6"
					font-family="ui-monospace, monospace"
				>
					today
				</text>

				<!-- Left histogram legend -->
				<text x={LBL - 12} y={TOP + 14} font-size="11" text-anchor="end" fill="currentColor" fill-opacity="0.65">
					Weekly touches
				</text>
				<text x={LBL - 12} y={TOP + 30} font-size="10" text-anchor="end" fill="#c6a0f6">
					Oli asks / fu
				</text>
				<text x={LBL - 12} y={TOP + 45} font-size="10" text-anchor="end" fill="#8bd5ca">
					Team replies
				</text>
				<text x={LBL - 12} y={TOP + 59} font-size="9.5" text-anchor="end" fill="currentColor" fill-opacity="0.4" font-family="ui-monospace, monospace">
					max {maxWeekVal}/wk
				</text>

				<!-- Weekly histogram bars -->
				{#each weekBuckets as wk (wk.iso)}
					{@const bw = Math.max(4, Math.min(18, wk.w / 2 - 4))}
					{@const oliH = (wk.oli / maxWeekVal) * (HIST - 16)}
					{@const teamH = (wk.team / maxWeekVal) * (HIST - 16)}
					<!-- svelte-ignore a11y_no_static_element_interactions -->
					<g
						onmouseenter={(e) =>
							(hoveredTip = {
								x: e.clientX,
								y: e.clientY,
								lines: [`Week of ${wk.label}`, `Oli touches: ${wk.oli}`, `Team replies/updates: ${wk.team}`]
							})}
						onmouseleave={() => (hoveredTip = null)}
					>
						<rect x={wk.x} y={TOP} width={wk.w} height={HIST} fill="transparent" />
						<rect
							x={wk.x + wk.w / 2 - bw - 1.5}
							y={BASE_Y - oliH}
							width={bw}
							height={oliH}
							rx="2"
							fill="#c6a0f6"
							opacity="0.9"
						/>
						<rect
							x={wk.x + wk.w / 2 + 1.5}
							y={BASE_Y - teamH}
							width={bw}
							height={teamH}
							rx="2"
							fill="#8bd5ca"
							opacity="0.75"
						/>
						{#if wk.oli > 0}
							<text
								x={wk.x + wk.w / 2 - bw / 2 - 1.5}
								y={BASE_Y - oliH - 3}
								font-size="9.5"
								text-anchor="middle"
								fill="#c6a0f6"
								font-family="ui-monospace, monospace"
							>
								{wk.oli}
							</text>
						{/if}
					</g>
				{/each}

				<line x1={X0} x2={X1} y1={BASE_Y + 0.5} y2={BASE_Y + 0.5} stroke="currentColor" stroke-opacity="0.16" />

				<!-- Topic Swimlanes -->
				{#each visibleLanes as lane, idx (lane.name)}
					{@const y = LANES_Y0 + idx * ROW + ROW / 2}
					{@const shortName = lane.name.length > 26 ? lane.name.slice(0, 25) + '…' : lane.name}
					{@const hb = heatBadge(lane.heat)}
					<!-- svelte-ignore a11y_click_events_have_key_events -->
					<!-- svelte-ignore a11y_no_static_element_interactions -->
					<g
						class="cursor-pointer group"
						opacity={lane.parked ? 0.45 : 1}
						onclick={() => onJumpTopic(lane.name)}
						onmouseenter={(e) =>
							(hoveredTip = {
								x: e.clientX,
								y: e.clientY,
								lines: [
									lane.name,
									`${lane.asks.length} ask(s) · ${lane.openCount} live · ${lane.replies.length} replies/updates`,
									`Last activity: ${lane.lastDate}`
								]
							})}
						onmouseleave={() => (hoveredTip = null)}
					>
						<rect
							x="0"
							y={y - ROW / 2}
							width={W}
							height={ROW}
							rx="5"
							class="fill-transparent group-hover:fill-base-300/50 transition-colors"
						/>
						<text
							x={LBL - 12}
							y={y + 4}
							font-size="12"
							text-anchor="end"
							fill="currentColor"
							fill-opacity="0.9"
						>
							{shortName}
							<tspan fill="currentColor" fill-opacity="0.45" font-size="10.5" font-family="ui-monospace, monospace">
								{' '}{lane.asks.length}
							</tspan>
						</text>

						<!-- Lifespan line -->
						<line
							x1={xForDate(lane.firstDate)}
							x2={xForDate(lane.lastDate)}
							y1={y}
							y2={y}
							stroke="currentColor"
							stroke-opacity="0.22"
							stroke-width="2"
						/>

						<!-- Team replies / updates ticks -->
						{#each lane.replies as rep}
							{#if parseMs(rep.date) >= pulseStartMs}
								<rect
									x={xForDate(rep.date) - 1}
									y={y + 2}
									width="2"
									height="7"
									rx="0.5"
									fill={groupColor(rep.group)}
									opacity="0.85"
								/>
							{/if}
						{/each}

						<!-- Oli asks & follow-ups -->
						{#each lane.touches as touch}
							{#if parseMs(touch.date) >= pulseStartMs}
								{#if touch.isFollowup}
									<circle
										cx={xForDate(touch.date)}
										cy={y}
										r="3.2"
										fill="none"
										stroke="#c6a0f6"
										stroke-width="1.5"
									/>
								{:else}
									<circle
										cx={xForDate(touch.date)}
										cy={y}
										r="4.2"
										fill={stateColor(touch.state)}
									/>
								{/if}
							{/if}
						{/each}

						<!-- Right-hand Heat badge -->
						<text
							x={X1 + 10}
							y={y + 3.5}
							font-size="10"
							fill={hb.color}
							font-family="ui-monospace, monospace"
						>
							{hb.label}
						</text>
					</g>
				{/each}
			</svg>
		</div>
	</section>

	<!-- 3. Attention Queue + 4. Owner Group Board -->
	<div class="grid grid-cols-1 xl:grid-cols-12 gap-4">
		<!-- Attention Queue (7 cols) -->
		<section class="xl:col-span-7 rounded-xl bg-base-200/45 border border-base-content/10 p-4 flex flex-col gap-3">
			<div class="flex items-center justify-between gap-2 flex-wrap">
				<h2 class="text-sm font-semibold text-base-content flex items-center gap-1.5">
					<Flame class="w-4 h-4 text-warning" />
					<span>Needs Attention</span>
				</h2>
				<div class="join">
					<button
						type="button"
						class="btn btn-xs join-item gap-1 {attTab === 'waiting' ? 'btn-primary' : 'btn-ghost border border-base-content/10'}"
						onclick={() => (attTab = 'waiting')}
					>
						<Clock class="w-3 h-3" />
						<span>Waiting on us</span>
					</button>
					<button
						type="button"
						class="btn btn-xs join-item gap-1 {attTab === 'hot' ? 'btn-primary' : 'btn-ghost border border-base-content/10'}"
						onclick={() => (attTab = 'hot')}
					>
						<Flame class="w-3 h-3" />
						<span>Hot (7d)</span>
					</button>
					<button
						type="button"
						class="btn btn-xs join-item gap-1 {attTab === 'pinned' ? 'btn-primary' : 'btn-ghost border border-base-content/10'}"
						onclick={() => (attTab = 'pinned')}
					>
						<Pin class="w-3 h-3" />
						<span>Pinned{pinnedCount > 0 ? ` (${pinnedCount})` : ''}</span>
					</button>
				</div>
			</div>

			{#if attentionItems.length === 0}
				<p class="text-xs text-base-content/50 py-6 text-center">
					{attTab === 'pinned'
						? 'Nothing pinned yet — select any ask to pin it here.'
						: 'All caught up in this queue!'}
				</p>
			{:else}
				<div class="flex flex-col gap-1.5 max-h-[340px] overflow-y-auto pr-1">
					{#each attentionItems.slice(0, 14) as a (a.id)}
						{@const idle = idleDays(a)}
						<button
							type="button"
							class="w-full text-left rounded-lg border px-3 py-2 flex items-center justify-between gap-3 transition-colors cursor-pointer {selectedAskId === a.id
								? 'bg-primary/15 border-primary/50'
								: 'bg-base-100/55 border-base-content/10 hover:border-base-content/25'}"
							onclick={() => onSelectAsk(a.id)}
						>
							<div class="min-w-0 flex-1">
								<div class="flex items-center gap-1.5">
									<span
										class="w-2 h-2 rounded-full shrink-0"
										style:background={stateColor(effectiveState(a))}
									></span>
									<span class="text-xs font-medium text-base-content/95 truncate">
										{a.topic || a.subject}
									</span>
									<span class="text-[11px] font-mono text-base-content/45 shrink-0">
										· {a.owner || a.owner_group}
									</span>
								</div>
								<p class="text-[11px] text-base-content/60 truncate mt-0.5">
									{a.quote || a.summary}
								</p>
							</div>
							<span
								class="text-xs font-mono font-semibold shrink-0"
								style:color={idle >= 14 ? '#f5a97f' : idle >= 7 ? '#eed49f' : '#c6a0f6'}
							>
								{idle}d
							</span>
						</button>
					{/each}
				</div>
			{/if}
		</section>

		<!-- Owner Group Board (5 cols) -->
		<section class="xl:col-span-5 rounded-xl bg-base-200/45 border border-base-content/10 p-4 flex flex-col gap-3">
			<div class="flex items-center justify-between">
				<h2 class="text-sm font-semibold text-base-content flex items-center gap-1.5">
					<Users class="w-4 h-4 text-info" />
					<span>By Owner Group</span>
				</h2>
				<span class="text-[11px] text-base-content/45">Click to filter asks</span>
			</div>

			<div class="grid grid-cols-1 sm:grid-cols-2 gap-2">
				{#each groupCards as g (g.k)}
					<button
						type="button"
						class="text-left rounded-lg border p-2.5 flex flex-col gap-1.5 transition-all cursor-pointer {activeGroupFilter === g.k
							? 'bg-primary/15 border-primary/50'
							: 'bg-base-100/55 border-base-content/10 hover:border-base-content/25'}"
						onclick={() => onSelectGroup(g.k)}
					>
						<div class="flex items-center justify-between gap-2">
							<span class="text-xs font-semibold flex items-center gap-1.5">
								<span class="w-2 h-2 rounded-full" style:background={groupColor(g.k)}></span>
								{g.label}
							</span>
							<span class="text-sm font-mono font-bold text-base-content">{g.total}</span>
						</div>

						<!-- Proportional stacked state bar -->
						<div class="h-1.5 w-full rounded-full overflow-hidden flex bg-base-300/70">
							{#each STATES as s (s.k)}
								{@const n = g.byState[s.k] ?? 0}
								{#if n > 0 && g.total > 0}
									<div
										style:width="{(n / g.total) * 100}%"
										style:background={stateColor(s.k)}
									></div>
								{/if}
							{/each}
						</div>

						<div class="flex items-center justify-between text-[11px] font-mono">
							<span class="text-base-content/60">{g.live} live</span>
							{#if g.stale > 0}
								<span style:color="#f5a97f">{g.stale} stale</span>
							{:else}
								<span class="text-base-content/35">0 stale</span>
							{/if}
						</div>

						{#if g.topOwners.length > 0}
							<div class="flex flex-col gap-0.5 pt-1 border-t border-base-content/10 text-[11px]">
								{#each g.topOwners as [owner, cnt]}
									<div class="flex items-center justify-between gap-2 text-base-content/70">
										<span class="truncate">{owner}</span>
										<span class="font-mono text-base-content/45">{cnt}</span>
									</div>
								{/each}
							</div>
						{/if}
					</button>
				{/each}
			</div>
		</section>
	</div>
</div>

<!-- Hover Tooltip -->
{#if hoveredTip}
	<div
		class="fixed z-50 pointer-events-none rounded-lg bg-base-100 border border-base-content/20 shadow-xl px-2.5 py-1.5 text-[11px] text-base-content flex flex-col gap-0.5"
		style:left="{Math.min(hoveredTip.x + 12, (typeof window !== 'undefined' ? window.innerWidth : 1200) - 260)}px"
		style:top="{hoveredTip.y + 12}px"
	>
		{#each hoveredTip.lines as line, idx}
			<div class={idx === 0 ? 'font-semibold text-base-content' : 'text-base-content/70 font-mono'}>
				{line}
			</div>
		{/each}
	</div>
{/if}
