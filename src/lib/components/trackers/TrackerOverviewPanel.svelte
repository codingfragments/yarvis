<script lang="ts">
	import { onMount } from 'svelte';
	import { Clock, Flame, Pin, Users } from 'lucide-svelte';
	import { getSettingsStore } from '$lib/stores/settings.svelte';
	import type {
		TrackerAskRecord,
		TrackerTopicTriageRecord,
		TrackerUpdateRecord
	} from '$lib/types/trackers';

	const settings = getSettingsStore();
	const isLight = $derived(
		settings.current.theme === 'light' ||
			(settings.current.theme === 'auto' &&
				typeof window !== 'undefined' &&
				!window.matchMedia('(prefers-color-scheme: dark)').matches)
	);

	// Theme-aware Catppuccin palettes: rich saturated Latte in light mode, luminous Macchiato in dark mode
	const pal = $derived(
		isLight
			? {
					red: '#d20f39',
					yellow: '#df8e1d',
					green: '#40a02b',
					blue: '#1e66f5',
					slate: '#6c6f85',
					mauve: '#8839ef',
					teal: '#179299',
					peach: '#fe640b',
					pink: '#ea76cb',
					sapphire: '#209fb5'
				}
			: {
					red: '#ed8796',
					yellow: '#eed49f',
					green: '#a6da95',
					blue: '#8aadf4',
					slate: '#8087a2',
					mauve: '#c6a0f6',
					teal: '#8bd5ca',
					peach: '#f5a97f',
					pink: '#f5bde6',
					sapphire: '#7dc4e4'
				}
	);

	interface Props {
		asks: TrackerAskRecord[];
		updates: TrackerUpdateRecord[];
		topicTriageMap: Map<string, TrackerTopicTriageRecord>;
		selectedAskId: string | null;
		activeGroupFilter: string;
		principalLabel?: string;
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
		principalLabel = 'Oli',
		onSelectAsk,
		onJumpTopic,
		onSelectGroup
	}: Props = $props();

	const DAY = 86_400_000;
	const todayIso = new Date().toISOString().slice(0, 10);
	const todayMs = Date.parse(todayIso + 'T12:00:00Z');

	const HOT_ACTIVE_STORAGE_KEY = 'yarvis.trackers.overviewHotActiveOnly';

	let windowDays = $state<30 | 60 | 90 | 180>(60);
	let hotAndActiveOnly = $state(true);
	let attTab = $state<'waiting' | 'hot' | 'pinned'>('waiting');

	function toggleHotAndActive() {
		hotAndActiveOnly = !hotAndActiveOnly;
		try {
			localStorage.setItem(HOT_ACTIVE_STORAGE_KEY, hotAndActiveOnly ? '1' : '0');
		} catch {
			// Ignore storage errors
		}
	}
	let hoveredTip = $state<{
		x: number;
		y: number;
		header: string;
		body: string;
		meta?: string;
	} | null>(null);

	const MONTHS_SHORT = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

	function fmtShortDate(iso: string): string {
		const parts = iso.split('-');
		if (parts.length !== 3) return iso;
		const m = Number(parts[1]) - 1;
		const d = Number(parts[2]);
		if (m < 0 || m > 11 || Number.isNaN(d)) return iso;
		return `${MONTHS_SHORT[m]} ${d}`;
	}

	function setTip(e: MouseEvent, header: string, body: string, meta?: string) {
		hoveredTip = { x: e.clientX, y: e.clientY, header, body, meta };
	}

	function moveTip(e: MouseEvent) {
		if (hoveredTip) {
			hoveredTip = { ...hoveredTip, x: e.clientX, y: e.clientY };
		}
	}

	function parseMs(d: string): number {
		const ms = Date.parse(d + 'T12:00:00Z');
		return Number.isNaN(ms) ? todayMs : ms;
	}

	function daysAgo(d: string): number {
		return Math.max(0, Math.round((todayMs - parseMs(d)) / DAY));
	}

	function isParked(a: TrackerAskRecord): boolean {
		return (
			a.triage_state === 'mute' ||
			a.triage_state === 'snooze' ||
			Boolean(topicTriageMap.get(a.topic)?.muted)
		);
	}

	function effectiveState(a: TrackerAskRecord): string {
		if (a.triage_state === 'answered') return 'answered';
		return a.state;
	}

	function isLive(a: TrackerAskRecord): boolean {
		const st = effectiveState(a);
		return st === 'open' || st === 'in_progress';
	}

	function idleDays(a: TrackerAskRecord): number {
		return daysAgo(a.last_activity || a.ask_date);
	}

	function isStale(a: TrackerAskRecord): boolean {
		return isLive(a) && idleDays(a) >= 14;
	}

	function isHotOrActiveAsk(a: TrackerAskRecord): boolean {
		if (isParked(a)) return false;
		if (a.triage_pinned || Boolean(topicTriageMap.get(a.topic)?.pinned)) return true;
		// Hot: touched or followed up within the last 14 days
		if (daysAgo(a.last_activity || a.ask_date) <= 14) return true;
		// Active: still open / in progress and not gone cold (>21d idle)
		if (isLive(a) && idleDays(a) <= 21) return true;
		return false;
	}

	const displayAsks = $derived(hotAndActiveOnly ? asks.filter(isHotOrActiveAsk) : asks);
	const suppressedAskCount = $derived(Math.max(0, asks.length - displayAsks.length));

	function stateColor(st: string): string {
		switch (st) {
			case 'open':
				return pal.red;
			case 'in_progress':
				return pal.yellow;
			case 'answered':
				return pal.green;
			case 'passed':
				return pal.slate;
			default:
				return pal.blue;
		}
	}

	function groupColor(g: string): string {
		switch (g) {
			case 'corpdev':
				return pal.blue;
			case 'product':
				return pal.mauve;
			case 'eng':
				return pal.teal;
			case 'sales':
				return pal.pink;
			default:
				return pal.peach;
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
		const active = displayAsks.filter((a) => !isParked(a));
		const parkedCount = displayAsks.length - active.length;
		const byState: Record<string, number> = {};
		let staleCount = 0;
		for (const a of active) {
			const st = effectiveState(a);
			byState[st] = (byState[st] ?? 0) + 1;
			if (isStale(a)) staleCount++;
		}
		const frs = displayAsks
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
			total: displayAsks.length,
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
		asks: TrackerAskRecord[];
		touches: Array<{
			askId: string;
			date: string;
			state: string;
			interest: string;
			owner: string;
			isFollowup: boolean;
			subject: string;
			detail: string;
		}>;
		replies: Array<{
			date: string;
			group: string;
			who: string;
			kind: 'response' | 'update';
			summary: string;
		}>;
		firstDate: string;
		lastDate: string;
		lastTouchDate: string;
		idleDays: number;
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
					idleDays: 0,
					heat: 'dorm',
					parked: Boolean(topicTriageMap.get(key)?.muted),
					openCount: 0
				};
				map.set(key, lane);
			}
			lane.asks.push(a);
			if (isLive(a) && !isParked(a)) lane.openCount++;
			lane.touches.push({
				askId: a.id,
				date: a.ask_date,
				state: effectiveState(a),
				interest: a.interest,
				owner: a.owner || a.owner_group,
				isFollowup: false,
				subject: a.subject,
				detail: a.summary || a.quote || a.subject
			});
			for (const fu of a.followups) {
				const matchingNote = a.followup_notes.find((n) => n.startsWith(fu));
				lane.touches.push({
					askId: a.id,
					date: fu,
					state: effectiveState(a),
					interest: a.interest,
					owner: a.owner || a.owner_group,
					isFollowup: true,
					subject: a.subject,
					detail: matchingNote || `${principalLabel} follow-up on "${a.subject}"`
				});
				if (fu > lane.lastTouchDate) lane.lastTouchDate = fu;
				if (fu > lane.lastDate) lane.lastDate = fu;
			}
			for (const r of a.responses) {
				if (r.date) {
					lane.replies.push({
						date: r.date,
						group: r.group || a.owner_group,
						who: r.who,
						kind: 'response',
						summary: r.summary || `Response from ${r.who}`
					});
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
				lane.replies.push({
					date: u.update_date,
					group: u.owner_group,
					who: u.who,
					kind: 'update',
					summary: u.summary
				});
				if (u.update_date > lane.lastDate) lane.lastDate = u.update_date;
			}
		}
		for (const lane of map.values()) {
			const idle = daysAgo(lane.lastDate);
			lane.idleDays = idle;
			lane.heat = idle <= 7 ? 'hot' : idle <= 21 ? 'warm' : idle <= 45 ? 'cool' : 'dorm';
			if (lane.asks.every((a) => isParked(a))) lane.parked = true;
		}
		return Array.from(map.values());
	});

	const visibleLanes = $derived.by(() => {
		const filtered = hotAndActiveOnly
			? topicLanes.filter(
					(t) =>
						!t.parked &&
						(Boolean(topicTriageMap.get(t.name)?.pinned) ||
							t.heat === 'hot' ||
							(t.heat === 'warm' && t.openCount > 0)) &&
						parseMs(t.lastDate) >= pulseStartMs
				)
			: topicLanes;
		return [...filtered].sort(
			(a, b) =>
				b.lastTouchDate.localeCompare(a.lastTouchDate) || b.touches.length - a.touches.length
		);
	});

	// Responsive 1:1 CSS-pixel SVG geometry: fonts stay crisp at a steady 11-12px
	// while ONLY the horizontal timeline area (X0..X1) stretches or compresses!
	let pulseWrapEl = $state<HTMLDivElement | null>(null);
	let containerW = $state(960);

	onMount(() => {
		try {
			const saved = localStorage.getItem(HOT_ACTIVE_STORAGE_KEY);
			if (saved === '0') hotAndActiveOnly = false;
			else if (saved === '1') hotAndActiveOnly = true;
		} catch {
			// Ignore storage errors
		}
		if (!pulseWrapEl || typeof ResizeObserver === 'undefined') return;
		const ro = new ResizeObserver((entries) => {
			for (const entry of entries) {
				const w = Math.floor(entry.contentRect.width);
				if (w > 0) containerW = w;
			}
		});
		ro.observe(pulseWrapEl);
		containerW = Math.floor(pulseWrapEl.clientWidth) || 960;
		return () => ro.disconnect();
	});

	const W = $derived(Math.max(660, containerW));
	const LBL = 205;
	const RIGHT = 108;
	const X0 = LBL;
	const X1 = $derived(W - RIGHT);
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
			principal: number;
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
				principal: 0,
				team: 0
			});
		}
		for (const lane of visibleLanes) {
			for (const t of lane.touches) {
				const wi = Math.floor((parseMs(t.date) - pulseStartMs) / DAY / 7);
				if (wi >= 0 && wi < buckets.length) buckets[wi].principal++;
			}
			for (const r of lane.replies) {
				const wi = Math.floor((parseMs(r.date) - pulseStartMs) / DAY / 7);
				if (wi >= 0 && wi < buckets.length) buckets[wi].team++;
			}
		}
		return buckets;
	});

	const maxWeekVal = $derived(
		Math.max(1, ...weekBuckets.map((b) => Math.max(b.principal, b.team)))
	);

	// 3. Attention Queue
	const attentionItems = $derived.by(() => {
		if (attTab === 'waiting') {
			return displayAsks
				.filter((a) => !isParked(a) && (effectiveState(a) === 'open' || isStale(a)))
				.sort((a, b) => idleDays(b) - idleDays(a));
		}
		if (attTab === 'hot') {
			return displayAsks
				.filter((a) => daysAgo(a.ask_date) <= 7 || a.followups.some((d) => daysAgo(d) <= 7))
				.sort((a, b) => (b.last_activity || b.ask_date).localeCompare(a.last_activity || a.ask_date));
		}
		return displayAsks
			.filter((a) => a.triage_pinned)
			.sort((a, b) => (b.last_activity || b.ask_date).localeCompare(a.last_activity || a.ask_date));
	});

	const pinnedCount = $derived(displayAsks.filter((a) => a.triage_pinned).length);

	// 4. Owner Group Board
	const groupCards = $derived.by(() => {
		return GROUPS.map((g) => {
			const list = displayAsks.filter((a) => a.owner_group === g.k && !isParked(a));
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
				return { label: 'Hot', color: pal.peach };
			case 'warm':
				return { label: 'Warm', color: pal.yellow };
			case 'cool':
				return { label: 'Cooling', color: pal.blue };
			default:
				return { label: 'Dormant', color: pal.slate };
		}
	}
</script>

<div class="flex flex-col gap-5 w-full pb-6">
	<!-- Overview Focus Filter Bar (single toggle: Hot & Active vs All) -->
	<div class="flex items-center justify-between gap-2 flex-wrap">
		<div class="text-xs text-base-content/55">
			{#if hotAndActiveOnly}
				Showing <strong class="text-base-content">{displayAsks.length}</strong> hot &amp; active asks across <strong class="text-base-content">{visibleLanes.length}</strong> lanes
				{#if suppressedAskCount > 0}
					<span class="font-mono text-base-content/45">({suppressedAskCount} cold/old hidden)</span>
				{/if}
			{:else}
				Showing all <strong class="text-base-content">{asks.length}</strong> asks across <strong class="text-base-content">{visibleLanes.length}</strong> lanes
			{/if}
		</div>
		<button
			type="button"
			class="btn btn-xs gap-1.5 {hotAndActiveOnly
				? 'btn-warning'
				: 'btn-ghost border border-base-content/15 text-base-content/75'}"
			onclick={toggleHotAndActive}
			title={hotAndActiveOnly
				? 'Suppressing cold (>21d) and old resolved asks — click to show all'
				: 'Showing all asks including cold & old — click for Hot & Active only'}
		>
			<Flame class="w-3.5 h-3.5" />
			<span>{hotAndActiveOnly ? 'Hot & Active' : `All (${asks.length})`}</span>
		</button>
	</div>

	<!-- 1. 6-Card Executive KPI Strip -->
	<section class="grid grid-cols-2 md:grid-cols-3 xl:grid-cols-6 gap-2.5">
		<!-- Total + stacked state bar -->
		<div class="rounded-xl bg-base-200/50 border border-base-content/10 p-3 flex flex-col gap-1.5">
			<div class="text-2xl font-mono font-bold text-base-content leading-none">{kpiStats.total}</div>
			<div class="text-[11px] text-base-content/55">
				{hotAndActiveOnly ? 'hot & active asks' : 'asks tracked'}{kpiStats.parkedCount > 0 ? ` · ${kpiStats.parkedCount} parked` : ''}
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
			<div class="text-2xl font-mono font-bold leading-none" style:color={pal.red}>{kpiStats.open}</div>
			<div class="text-[11px] text-base-content/55">open, no answer yet</div>
		</div>

		<div class="rounded-xl bg-base-200/50 border border-base-content/10 p-3 flex flex-col gap-1">
			<div class="text-2xl font-mono font-bold leading-none" style:color={pal.yellow}>{kpiStats.inProgress}</div>
			<div class="text-[11px] text-base-content/55">in progress</div>
		</div>

		<div class="rounded-xl bg-base-200/50 border border-base-content/10 p-3 flex flex-col gap-1">
			<div class="text-2xl font-mono font-bold leading-none" style:color={pal.green}>{kpiStats.resolved}</div>
			<div class="text-[11px] text-base-content/55">answered or passed</div>
		</div>

		<div class="rounded-xl bg-base-200/50 border border-base-content/10 p-3 flex flex-col gap-1">
			<div class="text-2xl font-mono font-bold leading-none" style:color={pal.peach}>{kpiStats.staleCount}</div>
			<div class="text-[11px] text-base-content/55">stale (idle 14d+)</div>
		</div>

		<div class="rounded-xl bg-base-200/50 border border-base-content/10 p-3 flex flex-col gap-1">
			<div class="text-2xl font-mono font-bold leading-none" style:color={pal.teal}>{kpiStats.median}d</div>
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
					Weekly {principalLabel} asks vs team replies + active topic lifespans (click any lane to inspect its asks).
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
				<span class="w-2.5 h-2.5 rounded-full inline-block border-2" style:border-color={pal.mauve}></span>
				{principalLabel} follow-up
			</span>
			<span class="inline-flex items-center gap-1">
				<span class="w-1 h-3 rounded-xs inline-block" style:background={pal.teal}></span>
				Team reply / update
			</span>
		</div>

		<div bind:this={pulseWrapEl} class="relative w-full overflow-x-auto">
			{#if visibleLanes.length === 0 && hotAndActiveOnly && topicLanes.length > 0}
				<div class="py-8 text-center flex flex-col items-center gap-2 text-xs text-base-content/55">
					<span>No hot or active topic lanes in the last {windowDays}d ({topicLanes.length} cold/old hidden).</span>
					<button type="button" class="btn btn-xs btn-ghost border border-base-content/15" onclick={toggleHotAndActive}>
						Show All ({asks.length})
					</button>
				</div>
			{:else}
			<svg width={W} height={svgHeight} viewBox="0 0 {W} {svgHeight}" class="block select-none">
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
					stroke={pal.mauve}
					stroke-width="1"
					stroke-dasharray="3 3"
					opacity="0.75"
				/>
				<text
					x={xForDate(todayIso) - 4}
					y={TOP - 10}
					font-size="10"
					text-anchor="end"
					fill={pal.mauve}
					font-family="ui-monospace, monospace"
				>
					today
				</text>

				<!-- Left histogram legend -->
				<text x={LBL - 12} y={TOP + 14} font-size="11" text-anchor="end" fill="currentColor" fill-opacity="0.65">
					Weekly touches
				</text>
				<text x={LBL - 12} y={TOP + 30} font-size="10" font-weight="600" text-anchor="end" fill={pal.mauve}>
					{principalLabel} asks / fu
				</text>
				<text x={LBL - 12} y={TOP + 45} font-size="10" font-weight="600" text-anchor="end" fill={pal.teal}>
					Team replies
				</text>
				<text x={LBL - 12} y={TOP + 59} font-size="9.5" text-anchor="end" fill="currentColor" fill-opacity="0.4" font-family="ui-monospace, monospace">
					max {maxWeekVal}/wk
				</text>

				<!-- Weekly histogram bars -->
				{#each weekBuckets as wk (wk.iso)}
					{@const bw = Math.max(4, Math.min(18, wk.w / 2 - 4))}
					{@const principalH = (wk.principal / maxWeekVal) * (HIST - 16)}
					{@const teamH = (wk.team / maxWeekVal) * (HIST - 16)}
					<!-- svelte-ignore a11y_no_static_element_interactions -->
					<g
						onmouseenter={(e) =>
							setTip(
								e,
								`Week of ${wk.label}`,
								`${principalLabel} touches: ${wk.principal} · Team replies & updates: ${wk.team}`
							)}
						onmousemove={moveTip}
						onmouseleave={() => (hoveredTip = null)}
					>
						<rect x={wk.x} y={TOP} width={wk.w} height={HIST} fill="transparent" />
						<rect
							x={wk.x + wk.w / 2 - bw - 1.5}
							y={BASE_Y - principalH}
							width={bw}
							height={principalH}
							rx="2"
							fill={pal.mauve}
							opacity="0.9"
						/>
						<rect
							x={wk.x + wk.w / 2 + 1.5}
							y={BASE_Y - teamH}
							width={bw}
							height={teamH}
							rx="2"
							fill={pal.teal}
							opacity="0.82"
						/>
						{#if wk.principal > 0}
							<text
								x={wk.x + wk.w / 2 - bw / 2 - 1.5}
								y={BASE_Y - principalH - 3}
								font-size="9.5"
								font-weight="600"
								text-anchor="middle"
								fill={pal.mauve}
								font-family="ui-monospace, monospace"
							>
								{wk.principal}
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
							setTip(
								e,
								`${lane.name} · ${hb.label.toUpperCase()} (${lane.idleDays}d ago)`,
								`${lane.asks.length} ask(s), ${lane.openCount} live, ${lane.replies.length} replies/updates. Hover any dot or tick for details, or click to filter.`
							)}
						onmousemove={moveTip}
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

						<!-- Team replies / updates ticks (with rich per-tick hover!) -->
						{#each lane.replies as rep}
							{#if parseMs(rep.date) >= pulseStartMs}
								{@const rx = xForDate(rep.date)}
								<g
									onmouseenter={(e) => {
										e.stopPropagation();
										setTip(
											e,
											`${fmtShortDate(rep.date)} · ${rep.who} (${rep.kind})`,
											rep.summary
										);
									}}
									onmousemove={moveTip}
									onmouseleave={() => (hoveredTip = null)}
								>
									<rect x={rx - 4} y={y - 2} width="8" height="15" fill="transparent" />
									<rect
										x={rx - 1.2}
										y={y + 2.5}
										width="2.4"
										height="7.5"
										rx="0.7"
										fill={groupColor(rep.group)}
										opacity="0.92"
									/>
								</g>
							{/if}
						{/each}

						<!-- Oli asks & follow-ups (with rich per-dot hover & click-to-inspect!) -->
						{#each lane.touches as touch}
							{#if parseMs(touch.date) >= pulseStartMs}
								{@const tx = xForDate(touch.date)}
								<g
									onclick={(e) => {
										e.stopPropagation();
										onSelectAsk(touch.askId);
									}}
									onmouseenter={(e) => {
										e.stopPropagation();
										setTip(
											e,
											touch.isFollowup
												? `${fmtShortDate(touch.date)} · ${principalLabel} follow-up`
												: `${fmtShortDate(touch.date)} · ${principalLabel} ask · ${touch.state.replace('_', ' ')} · ${touch.owner}`,
											touch.detail,
											touch.isFollowup ? touch.subject : 'Click dot to open Ask Inspector'
										);
									}}
									onmousemove={moveTip}
									onmouseleave={() => (hoveredTip = null)}
								>
									<circle cx={tx} cy={y} r="8" fill="transparent" />
									{#if touch.isFollowup}
										<circle
											cx={tx}
											cy={y}
											r="3.8"
											class="fill-base-100"
											stroke={pal.mauve}
											stroke-width="1.7"
										/>
									{:else}
										<circle
											cx={tx}
											cy={y}
											r="4.5"
											fill={stateColor(touch.state)}
											class="stroke-base-100"
											stroke-width="1.2"
										/>
									{/if}
								</g>
							{/if}
						{/each}

						<!-- Right-hand Heat badge + idle days (e.g. HOT 3d / WARM 12d) -->
						<text
							x={X1 + 12}
							y={y + 3.5}
							font-size="10"
							font-weight="600"
							fill={hb.color}
							font-family="ui-monospace, monospace"
						>
							{hb.label.toUpperCase()}
						</text>
						<text
							x={W - 6}
							y={y + 3.5}
							font-size="10"
							text-anchor="end"
							fill="currentColor"
							fill-opacity="0.45"
							font-family="ui-monospace, monospace"
						>
							{lane.idleDays}d
						</text>
					</g>
				{/each}
			</svg>
			{/if}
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
								style:color={idle >= 14 ? pal.peach : idle >= 7 ? pal.yellow : pal.mauve}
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
								<span style:color={pal.peach}>{g.stale} stale</span>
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

<!-- Rich Floating Hover Card (follows pointer, auto-clamped to viewport) -->
{#if hoveredTip}
	{@const vw = typeof window !== 'undefined' ? window.innerWidth : 1280}
	{@const vh = typeof window !== 'undefined' ? window.innerHeight : 800}
	{@const tipW = 340}
	{@const left = Math.max(12, Math.min(hoveredTip.x + 14, vw - tipW - 16))}
	{@const top = hoveredTip.y + 180 > vh ? Math.max(12, hoveredTip.y - 160) : hoveredTip.y + 14}
	<div
		class="fixed z-50 pointer-events-none rounded-xl bg-base-200/95 backdrop-blur-sm border border-base-content/20 shadow-2xl px-3.5 py-2.5 text-xs text-base-content flex flex-col gap-1.5"
		style:width="{tipW}px"
		style:left="{left}px"
		style:top="{top}px"
	>
		<div class="font-mono text-[11px] text-base-content/55 leading-tight">
			{hoveredTip.header}
		</div>
		<p class="text-xs text-base-content/90 leading-relaxed whitespace-pre-line">
			{hoveredTip.body}
		</p>
		{#if hoveredTip.meta}
			<div class="text-[10px] font-mono text-primary/80 pt-0.5 border-t border-base-content/10">
				{hoveredTip.meta}
			</div>
		{/if}
	</div>
{/if}
