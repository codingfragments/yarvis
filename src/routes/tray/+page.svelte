<script lang="ts">
	import { onMount, tick } from 'svelte';
	import {
		AlertTriangle,
		BookOpen,
		Calendar,
		CalendarRange,
		CheckSquare,
		Clock,
		ExternalLink,
		FileText,
		LayoutDashboard,
		Mail,
		MessageSquare,
		MessageSquarePlus,
		Search,
		Settings,
		SlidersHorizontal,
		Sparkles,
		Target,
		X
	} from 'lucide-svelte';
	import { getSettingsStore } from '$lib/stores/settings.svelte';
	import * as v2Service from '$lib/services/dashboardV2';
	import {
		trayHidePopover,
		trayOpenFeedback,
		trayOpenRoute,
		trayOpenSearchHit
	} from '$lib/services/tray';
	import { isTauri } from '$lib/services/tauri';
	import {
		formatUtcTime,
		resolveDisplayTimeZone,
		todayDateInZone
	} from '$lib/dashboard/timezone';
	import type { DayOverviewV2, SearchHitV2 } from '$lib/types/dashboardV2';

	const settings = getSettingsStore();

	let searchInput = $state<HTMLInputElement | null>(null);
	let query = $state('');
	let searching = $state(false);
	let hits = $state<SearchHitV2[]>([]);
	let activeIndex = $state(0);
	let overview = $state<DayOverviewV2 | null>(null);
	let searchTimer: ReturnType<typeof setTimeout> | null = null;

	const displayTz = $derived(
		resolveDisplayTimeZone(settings.current.timezone_mode, settings.current.pinned_timezone)
	);

	interface QuickLink {
		label: string;
		hint: string;
		route: string;
		icon: typeof LayoutDashboard;
		accent: string;
	}

	const quickLinks: QuickLink[] = [
		{
			label: 'Dashboard',
			hint: 'Today overview',
			route: '/dashboard',
			icon: LayoutDashboard,
			accent: 'text-primary'
		},
		{
			label: 'Calendar',
			hint: 'Agenda & grid',
			route: '/dashboard#calendar',
			icon: Calendar,
			accent: 'text-info'
		},
		{
			label: 'Weekly Review',
			hint: 'Multi-day rollup',
			route: '/dashboard/review',
			icon: CalendarRange,
			accent: 'text-secondary'
		},
		{
			label: 'Learning',
			hint: 'Study sessions',
			route: '/learning',
			icon: BookOpen,
			accent: 'text-warning'
		},
		{
			label: 'Tasks & Qs',
			hint: 'Todos & questions',
			route: '/dashboard#tasks',
			icon: CheckSquare,
			accent: 'text-accent'
		},
		{
			label: 'Ask Trackers',
			hint: 'Oli, Bharat, Alexis, Sesh',
			route: '/trackers',
			icon: Target,
			accent: 'text-error'
		},
		{
			label: 'Briefing Setup',
			hint: 'Watchlist & VIPs',
			route: '/dashboard/config?from=dashboard',
			icon: SlidersHorizontal,
			accent: 'text-success'
		}
	];

	const nextMeeting = $derived.by(() => {
		const events = overview?.calendar_events ?? [];
		const now = Date.now();
		return (
			events.find((e) => {
				if (e.event_type === 'all_day') return false;
				const end = Date.parse(e.end_at);
				return !Number.isNaN(end) && end > now;
			}) ?? null
		);
	});

	const nextMeetingCountdown = $derived.by(() => {
		if (!nextMeeting) return null;
		const start = Date.parse(nextMeeting.start_at);
		if (Number.isNaN(start)) return null;
		const diffMin = Math.round((start - Date.now()) / 60000);
		if (diffMin <= 0) return 'Now';
		if (diffMin < 60) return `in ${diffMin}m`;
		const hrs = Math.floor(diffMin / 60);
		const mins = diffMin % 60;
		return mins > 0 ? `in ${hrs}h ${mins}m` : `in ${hrs}h`;
	});

	const criticalActionsCount = $derived(
		(overview?.open_actions ?? []).filter(
			(a) => a.urgency === 'critical' || a.urgency === 'high'
		).length
	);

	const openConflictsCount = $derived(
		(overview?.conflicts ?? []).filter((c) => !c.resolved).length
	);

	async function loadPulse() {
		if (!isTauri()) return;
		try {
			const dbPath = settings.current.db_path || '~/.yarvis/yarvis.db';
			const today = todayDateInZone(displayTz.zone);
			const res = await v2Service.getDayOverview(dbPath, today, []);
			overview = res.overview;
		} catch {
			// Best-effort pulse
		}
	}

	async function focusSearch() {
		await tick();
		searchInput?.focus();
		searchInput?.select();
	}

	onMount(() => {
		void settings.load().then(() => loadPulse());
		void focusSearch();

		let unlistenShown: (() => void) | null = null;
		let unlistenUpdated: (() => void) | null = null;
		if (isTauri()) {
			void import('@tauri-apps/api/event').then(async ({ listen }) => {
				unlistenShown = await listen('tray:shown', () => {
					query = '';
					hits = [];
					activeIndex = 0;
					void settings.load().then(() => loadPulse());
					void focusSearch();
				});
				unlistenUpdated = await listen('dashboard:updated', () => {
					void loadPulse();
				});
			});
		}

		const onFocus = () => void focusSearch();
		window.addEventListener('focus', onFocus);

		return () => {
			window.removeEventListener('focus', onFocus);
			unlistenShown?.();
			unlistenUpdated?.();
			if (searchTimer) clearTimeout(searchTimer);
		};
	});

	function handleSearchInput(val: string) {
		query = val;
		activeIndex = 0;
		if (searchTimer) clearTimeout(searchTimer);

		const trimmed = val.trim();
		if (trimmed.length < 2) {
			hits = [];
			searching = false;
			return;
		}

		searching = true;
		searchTimer = setTimeout(async () => {
			try {
				const dbPath = settings.current.db_path || '~/.yarvis/yarvis.db';
				hits = await v2Service.searchFts(dbPath, trimmed, null, 12);
				activeIndex = 0;
			} catch {
				hits = [];
			} finally {
				searching = false;
			}
		}, 140);
	}

	function handleKeyDown(e: KeyboardEvent) {
		if (e.key === 'Escape') {
			e.preventDefault();
			if (query) {
				query = '';
				hits = [];
			} else {
				void trayHidePopover();
			}
			return;
		}
		if (hits.length === 0) return;
		if (e.key === 'ArrowDown') {
			e.preventDefault();
			activeIndex = (activeIndex + 1) % hits.length;
		} else if (e.key === 'ArrowUp') {
			e.preventDefault();
			activeIndex = (activeIndex - 1 + hits.length) % hits.length;
		} else if (e.key === 'Enter') {
			e.preventDefault();
			const selected = hits[activeIndex];
			if (selected) void selectHit(selected);
		}
	}

	async function selectHit(hit: SearchHitV2) {
		query = '';
		hits = [];
		await trayOpenSearchHit(hit);
	}

	async function openNextMeeting() {
		if (!nextMeeting) return;
		await trayOpenSearchHit({
			entity_type: 'calendar_event',
			entity_id: nextMeeting.id,
			date: overview?.day.date ?? null,
			title: nextMeeting.title,
			snippet: '',
			subtitle: '',
			tab: 'calendar',
			link_url: nextMeeting.meeting_url ?? null,
			doc_id: null
		});
	}

	function hitIcon(entityType: string) {
		switch (entityType) {
			case 'calendar_event':
				return Calendar;
			case 'email_item':
				return Mail;
			case 'slack_channel':
			case 'slack_message':
			case 'slack_dm':
				return MessageSquare;
			case 'action_item':
				return CheckSquare;
			case 'document':
			case 'deep_brief':
				return FileText;
			default:
				return Sparkles;
		}
	}
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
	class="h-full w-full flex flex-col bg-base-100 border border-base-content/15 rounded-xl overflow-hidden shadow-2xl"
	role="application"
	onkeydown={handleKeyDown}
>
	<!-- Search header -->
	<div class="shrink-0 flex items-center gap-2 px-3 py-2.5 border-b border-base-content/10 bg-base-200/40">
		<Search class="w-4 h-4 text-primary shrink-0" />
		<input
			bind:this={searchInput}
			type="text"
			class="flex-1 bg-transparent text-xs text-base-content placeholder:text-base-content/40 focus:outline-none"
			placeholder="Search meetings, todos, emails, Slack, docs…"
			value={query}
			oninput={(e) => handleSearchInput(e.currentTarget.value)}
		/>
		{#if query}
			<button
				type="button"
				class="btn btn-ghost btn-xs btn-square text-base-content/50 hover:text-base-content"
				aria-label="Clear search"
				onclick={() => {
					query = '';
					hits = [];
					void focusSearch();
				}}
			>
				<X class="w-3.5 h-3.5" />
			</button>
		{/if}
	</div>

	<!-- Body -->
	<div class="flex-1 min-h-0 overflow-y-auto overscroll-contain p-3 flex flex-col gap-3">
		{#if query.trim().length >= 2}
			<!-- Live Search Results -->
			{#if searching}
				<div class="py-8 text-center text-xs text-base-content/45">Searching Yarvis…</div>
			{:else if hits.length === 0}
				<div class="py-8 text-center text-xs text-base-content/45">
					No matches for “{query.trim()}”
				</div>
			{:else}
				<div class="flex flex-col gap-1">
					{#each hits as hit, idx (`${hit.entity_type}-${hit.entity_id}-${idx}`)}
						{@const Icon = hitIcon(hit.entity_type)}
						<button
							type="button"
							class="w-full text-left px-2.5 py-2 rounded-lg flex items-start gap-2.5 transition-colors cursor-pointer {idx === activeIndex
								? 'bg-primary/15 border border-primary/30'
								: 'hover:bg-base-200/70 border border-transparent'}"
							onmouseenter={() => (activeIndex = idx)}
							onclick={() => void selectHit(hit)}
						>
							<Icon class="w-3.5 h-3.5 mt-0.5 shrink-0 text-primary" />
							<div class="min-w-0 flex-1">
								<div class="flex items-center justify-between gap-2">
									<span class="text-xs font-medium text-base-content truncate">{hit.title}</span>
									{#if hit.date}
										<span class="text-[10px] font-mono text-base-content/40 shrink-0">{hit.date}</span>
									{/if}
								</div>
								{#if hit.snippet}
									<p class="text-[11px] text-base-content/55 line-clamp-1 mt-0.5">{hit.snippet}</p>
								{/if}
							</div>
						</button>
					{/each}
				</div>
			{/if}
		{:else}
			<!-- Live Today Pulse -->
			{#if nextMeeting || criticalActionsCount > 0 || openConflictsCount > 0}
				<div class="rounded-lg bg-base-200/50 border border-base-content/10 p-2.5 flex flex-col gap-2">
					{#if nextMeeting}
						<button
							type="button"
							class="w-full text-left flex items-center justify-between gap-2 hover:bg-base-300/40 rounded px-1.5 py-1 -mx-1.5 -my-1 transition-colors cursor-pointer"
							onclick={() => void openNextMeeting()}
						>
							<div class="flex items-center gap-2 min-w-0">
								<Clock class="w-3.5 h-3.5 text-info shrink-0" />
								<div class="min-w-0">
									<div class="text-xs font-medium text-base-content truncate">
										{nextMeeting.title}
									</div>
									<div class="text-[11px] font-mono text-base-content/50">
										{formatUtcTime(nextMeeting.start_at, displayTz.zone)}
										{#if nextMeetingCountdown}
											· <span class="text-info font-semibold">{nextMeetingCountdown}</span>
										{/if}
									</div>
								</div>
							</div>
							<span class="text-[10px] text-primary shrink-0">Inspect →</span>
						</button>
					{/if}

					{#if criticalActionsCount > 0 || openConflictsCount > 0}
						<div class="flex items-center gap-2 flex-wrap pt-0.5">
							{#if criticalActionsCount > 0}
								<button
									type="button"
									class="badge badge-xs badge-warning gap-1 cursor-pointer"
									onclick={() => void trayOpenRoute('/dashboard')}
								>
									<CheckSquare class="w-2.5 h-2.5" />
									{criticalActionsCount} urgent {criticalActionsCount === 1 ? 'todo' : 'todos'}
								</button>
							{/if}
							{#if openConflictsCount > 0}
								<button
									type="button"
									class="badge badge-xs badge-error gap-1 cursor-pointer"
									onclick={() => void trayOpenRoute('/dashboard#calendar')}
								>
									<AlertTriangle class="w-2.5 h-2.5" />
									{openConflictsCount} {openConflictsCount === 1 ? 'conflict' : 'conflicts'}
								</button>
							{/if}
						</div>
					{/if}
				</div>
			{/if}

			<!-- Quick Section Shortcuts -->
			<div>
				<div class="text-[10px] uppercase tracking-wider font-semibold text-base-content/45 mb-1.5 px-0.5">
					Quick Jump
				</div>
				<div class="grid grid-cols-2 gap-1.5">
					{#each quickLinks as item (item.route)}
						{@const Icon = item.icon}
						<button
							type="button"
							class="flex items-center gap-2.5 px-2.5 py-2 rounded-lg bg-base-200/40 hover:bg-base-200 border border-base-content/5 hover:border-base-content/15 transition-colors text-left cursor-pointer"
							onclick={() => void trayOpenRoute(item.route)}
						>
							<Icon class="w-4 h-4 shrink-0 {item.accent}" />
							<div class="min-w-0">
								<div class="text-xs font-medium text-base-content truncate">{item.label}</div>
								<div class="text-[10px] text-base-content/45 truncate">{item.hint}</div>
							</div>
						</button>
					{/each}
				</div>
			</div>

			<!-- App Controls -->
			<div class="grid grid-cols-3 gap-1.5 pt-1">
				<button
					type="button"
					class="btn btn-sm btn-primary gap-1 text-xs"
					onclick={() => void trayOpenRoute('/')}
				>
					<ExternalLink class="w-3.5 h-3.5" />
					Open
				</button>
				<button
					type="button"
					class="btn btn-sm btn-ghost border border-base-content/10 gap-1 text-xs"
					onclick={() => void trayOpenFeedback()}
				>
					<MessageSquarePlus class="w-3.5 h-3.5 text-primary" />
					Feedback
				</button>
				<button
					type="button"
					class="btn btn-sm btn-ghost border border-base-content/10 gap-1 text-xs"
					onclick={() => void trayOpenRoute('/settings')}
				>
					<Settings class="w-3.5 h-3.5" />
					Settings
				</button>
			</div>
		{/if}
	</div>

	<!-- Footer -->
	<div class="shrink-0 flex items-center justify-between px-3 py-1.5 border-t border-base-content/10 bg-base-200/30 text-[10px] text-base-content/45">
		<span class="font-pixel text-[8px] tracking-wider text-primary">YARVIS</span>
		<span>Right-click tray for Quit · Esc hides</span>
	</div>
</div>
