<script lang="ts">
	import { onMount } from 'svelte';
	import {
		ArrowLeft,
		BarChart3,
		BellOff,
		ExternalLink,
		Filter,
		Flame,
		Layers,
		MessageSquare,
		PanelRight,
		Pin,
		RefreshCw,
		Search,
		StickyNote,
		Target,
		Upload,
		Users,
		X
	} from 'lucide-svelte';
	import { getSettingsStore } from '$lib/stores/settings.svelte';
	import * as trackerService from '$lib/services/trackers';
	import * as v2Service from '$lib/services/dashboardV2';
	import { isTauri, openUrl } from '$lib/services/tauri';
	import TrackerAskInspector from './TrackerAskInspector.svelte';
	import TrackerOverviewPanel from './TrackerOverviewPanel.svelte';
	import TrackerPersonInspector from './TrackerPersonInspector.svelte';
	import TrackerTopicInspector from './TrackerTopicInspector.svelte';
	import TrackerTopicSparkline from './TrackerTopicSparkline.svelte';
	import type {
		TrackerAskRecord,
		TrackerDashboardState,
		TrackerPersonInput,
		SetTrackerAskTriageInput,
		SetTrackerTopicTriageInput
	} from '$lib/types/trackers';

	interface Props {
		/** When set (e.g. "oli" or "bharat"), locks the view to that person and hides the principal selector. */
		lockedTracker?: string | null;
	}

	let { lockedTracker = null }: Props = $props();

	const settings = getSettingsStore();
	const inTauri = isTauri();
	const dbPath = $derived(settings.current.db_path || '~/.yarvis/yarvis.db');

	type TrackerView = 'overview' | 'topics' | 'asks' | 'updates' | 'people';
	type RailTarget =
		| { kind: 'topic'; topic: string; trackerSlug: string }
		| { kind: 'ask'; askId: string; trackerSlug: string }
		| { kind: 'person'; name: string };

	let selectedTracker = $state<string>('all'); // only used when lockedTracker === null
	const activeTrackerSlug = $derived(lockedTracker ?? (selectedTracker === 'all' ? null : selectedTracker));

	let stateData = $state<TrackerDashboardState | null>(null);
	let loading = $state(false);
	let importing = $state(false);
	let error = $state<string | null>(null);
	let view = $state<TrackerView>('overview');
	let scopeGroup = $state<string>('all');

	// Universal structured topic filter (independent of manual Search!)
	let activeTopicFilters = $state<string[]>([]);

	// Manual search & tab-specific filters (NEVER overwritten by clicks!)
	let query = $state('');
	let stateFilter = $state<string>('active');
	let themeFilter = $state<string>('all');
	let interestFilter = $state<string>('all');
	let hasNoteOnly = $state(false);
	let hideMutedSnoozed = $state(true);

	// Unified Master-Detail Right Rail (~50% default width, drag-resizable & collapsible)
	let railTarget = $state<RailTarget | null>(null);
	let railOpen = $state(false);

	const RAIL_STORAGE_KEY = 'yarvis.trackers.rightRailWidth';
	const RAIL_MIN_WIDTH = 320;
	const RAIL_MAX_WIDTH = 980;
	let railWidth = $state(560);
	let railDragging = $state(false);

	function defaultHalfWidth(): number {
		if (typeof window === 'undefined') return 560;
		return clampRailWidth(Math.floor(window.innerWidth * 0.48));
	}

	function clampRailWidth(raw: number): number {
		const viewportCap =
			typeof window !== 'undefined' ? Math.floor(window.innerWidth * 0.65) : RAIL_MAX_WIDTH;
		const upper = Math.max(RAIL_MIN_WIDTH, Math.min(RAIL_MAX_WIDTH, viewportCap));
		return Math.round(Math.min(upper, Math.max(RAIL_MIN_WIDTH, raw)));
	}

	function persistRailWidth(w: number) {
		try {
			localStorage.setItem(RAIL_STORAGE_KEY, String(w));
		} catch {
			// Ignore storage errors
		}
	}

	function startRailDrag(e: PointerEvent) {
		e.preventDefault();
		const startX = e.clientX;
		const startW = railWidth;
		railDragging = true;
		const prevCursor = document.body.style.cursor;
		const prevSelect = document.body.style.userSelect;
		document.body.style.cursor = 'col-resize';
		document.body.style.userSelect = 'none';

		const onMove = (ev: PointerEvent) => {
			railWidth = clampRailWidth(startW + (startX - ev.clientX));
		};
		const onUp = () => {
			railDragging = false;
			document.body.style.cursor = prevCursor;
			document.body.style.userSelect = prevSelect;
			persistRailWidth(railWidth);
			window.removeEventListener('pointermove', onMove);
			window.removeEventListener('pointerup', onUp);
			window.removeEventListener('pointercancel', onUp);
		};
		window.addEventListener('pointermove', onMove);
		window.addEventListener('pointerup', onUp);
		window.addEventListener('pointercancel', onUp);
	}

	function resetRailWidth() {
		railWidth = defaultHalfWidth();
		persistRailWidth(railWidth);
	}

	function openTopicInRail(topic: string, slug?: string) {
		const resolvedSlug =
			slug ??
			activeTrackerSlug ??
			rawAsks.find((a) => (a.topic || '(Uncategorized)') === topic)?.tracker_slug ??
			'oli';
		railTarget = { kind: 'topic', topic, trackerSlug: resolvedSlug };
		railOpen = true;
	}

	function openAskInRail(askId: string, slug?: string) {
		const resolvedSlug =
			slug ??
			activeTrackerSlug ??
			rawAsks.find((a) => a.id === askId)?.tracker_slug ??
			'oli';
		railTarget = { kind: 'ask', askId, trackerSlug: resolvedSlug };
		railOpen = true;
	}

	function openPersonInRail(name: string) {
		railTarget = { kind: 'person', name };
		railOpen = true;
	}

	function toggleRail() {
		if (!railOpen && !railTarget) {
			if (topicSummaries.length > 0) {
				openTopicInRail(topicSummaries[0].topic, topicSummaries[0].trackerSlug);
			} else if (filteredAsks.length > 0) {
				openAskInRail(filteredAsks[0].id, filteredAsks[0].tracker_slug);
			}
		}
		railOpen = !railOpen;
	}

	function toggleTopicFilter(topic: string) {
		if (activeTopicFilters.includes(topic)) {
			activeTopicFilters = activeTopicFilters.filter((t) => t !== topic);
		} else {
			activeTopicFilters = [...activeTopicFilters, topic];
		}
	}

	async function loadState() {
		if (!inTauri) return;
		loading = true;
		error = null;
		try {
			stateData = await trackerService.getTrackerState(dbPath, activeTrackerSlug);
		} catch (e) {
			error = String(e);
		} finally {
			loading = false;
		}
	}

	onMount(() => {
		try {
			const saved = Number(localStorage.getItem(RAIL_STORAGE_KEY));
			if (Number.isFinite(saved) && saved >= RAIL_MIN_WIDTH) {
				railWidth = clampRailWidth(saved);
			} else {
				railWidth = defaultHalfWidth();
			}
		} catch {
			// Ignore storage errors
		}

		const onResize = () => {
			railWidth = clampRailWidth(railWidth);
		};
		window.addEventListener('resize', onResize);

		let unlisten: (() => void) | null = null;
		void settings.load().then(async () => {
			await loadState();
			unlisten = await v2Service.listenDashboardUpdated(() => {
				void loadState();
			});
		});
		return () => {
			window.removeEventListener('resize', onResize);
			unlisten?.();
		};
	});

	// Reload cleanly whenever lockedTracker or selectedTracker changes
	$effect(() => {
		activeTrackerSlug;
		if (settings.loaded) {
			activeTopicFilters = [];
			railTarget = null;
			railOpen = false;
			void loadState();
		}
	});

	const sparkTodayIso = new Date().toISOString().slice(0, 10);
	const sparkStartIso = new Date(Date.now() - 59 * 86_400_000).toISOString().slice(0, 10);

	const trackers = $derived(stateData?.trackers ?? []);
	const activeTrackers = $derived(trackers.filter((t) => t.active));
	const currentTrackerMeta = $derived(
		activeTrackerSlug ? (trackers.find((t) => t.slug === activeTrackerSlug) ?? null) : null
	);
	const trackerMap = $derived(new Map(trackers.map((t) => [t.slug, t])));

	const rawAsks = $derived(stateData?.asks ?? []);
	const rawUpdates = $derived(stateData?.updates ?? []);
	const people = $derived(stateData?.people ?? []);
	const unknownPeople = $derived(stateData?.unknown_people ?? []);
	const topicTriageMap = $derived(
		new Map((stateData?.topic_triage ?? []).map((t) => [t.topic, t]))
	);
	const peopleMap = $derived(new Map(people.map((p) => [p.name.toLowerCase(), p])));
	const lastRun = $derived(stateData?.runs[0] ?? null);

	const pinnedTopics = $derived(
		(stateData?.topic_triage ?? [])
			.filter((t) => t.pinned)
			.map((t) => t.topic)
			.filter((v, i, arr) => arr.indexOf(v) === i)
			.sort((a, b) => a.localeCompare(b))
	);

	const universalTopicPills = $derived.by(() => {
		const set = new Set<string>(pinnedTopics);
		for (const t of activeTopicFilters) set.add(t);
		return Array.from(set);
	});

	const topicFilterSet = $derived(new Set(activeTopicFilters.map((t) => t.toLowerCase())));

	const scopedAsks = $derived.by(() => {
		return rawAsks.filter((a) => {
			if (scopeGroup !== 'all' && a.owner_group !== scopeGroup) return false;
			if (topicFilterSet.size > 0 && !topicFilterSet.has((a.topic || '').toLowerCase())) {
				return false;
			}
			return true;
		});
	});

	const scopedUpdates = $derived.by(() => {
		if (topicFilterSet.size === 0) return rawUpdates;
		return rawUpdates.filter((u) => topicFilterSet.has((u.topic || '').toLowerCase()));
	});

	const themes = $derived.by(() => {
		const s = new Set<string>();
		for (const a of rawAsks) if (a.theme) s.add(a.theme);
		return Array.from(s).sort();
	});

	const filteredAsks = $derived.by(() => {
		const q = query.trim().toLowerCase();
		return scopedAsks.filter((a) => {
			if (stateFilter === 'active') {
				if (a.state !== 'open' && a.state !== 'in_progress') return false;
			} else if (stateFilter !== 'all' && a.state !== stateFilter) {
				return false;
			}
			if (themeFilter !== 'all' && a.theme !== themeFilter) return false;
			if (interestFilter !== 'all' && a.interest !== interestFilter) return false;
			if (hasNoteOnly && !a.triage_note.trim()) return false;
			if (hideMutedSnoozed) {
				if (a.triage_state === 'mute' || a.triage_state === 'snooze') return false;
				if (topicTriageMap.get(a.topic)?.muted) return false;
			}
			if (q) {
				const hay = `${a.topic} ${a.subject} ${a.company ?? ''} ${a.owner} ${a.summary} ${a.quote} ${a.theme} ${a.triage_note} ${a.tracker_slug}`.toLowerCase();
				if (!hay.includes(q)) return false;
			}
			return true;
		});
	});

	const topicSummaries = $derived.by(() => {
		const q = query.trim().toLowerCase();
		const map = new Map<
			string,
			{
				topic: string;
				trackerSlug: string;
				total: number;
				openCount: number;
				inProgressCount: number;
				highCount: number;
				latestDate: string;
				updateCount: number;
				pinned: boolean;
				muted: boolean;
			}
		>();
		for (const a of scopedAsks) {
			const key = a.topic || '(Uncategorized)';
			const tr = topicTriageMap.get(key);
			let entry = map.get(key);
			if (!entry) {
				entry = {
					topic: key,
					trackerSlug: a.tracker_slug,
					total: 0,
					openCount: 0,
					inProgressCount: 0,
					highCount: 0,
					latestDate: a.last_activity || a.ask_date,
					updateCount: 0,
					pinned: Boolean(tr?.pinned),
					muted: Boolean(tr?.muted)
				};
				map.set(key, entry);
			}
			entry.total++;
			if (a.state === 'open') entry.openCount++;
			if (a.state === 'in_progress') entry.inProgressCount++;
			if (a.interest === 'high') entry.highCount++;
			const d = a.last_activity || a.ask_date;
			if (d > entry.latestDate) entry.latestDate = d;
		}
		for (const u of scopedUpdates) {
			const entry = map.get(u.topic);
			if (entry) {
				entry.updateCount++;
				if (u.update_date > entry.latestDate) entry.latestDate = u.update_date;
			}
		}
		return Array.from(map.values())
			.filter((t) => !q || t.topic.toLowerCase().includes(q))
			.sort(
				(a, b) =>
					Number(b.pinned) - Number(a.pinned) ||
					b.openCount + b.inProgressCount - (a.openCount + a.inProgressCount) ||
					b.latestDate.localeCompare(a.latestDate)
			);
	});

	const filteredUpdates = $derived.by(() => {
		const q = query.trim().toLowerCase();
		if (!q) return scopedUpdates;
		return scopedUpdates.filter((u) =>
			`${u.topic} ${u.company ?? ''} ${u.who} ${u.summary} ${u.source} ${u.tracker_slug}`.toLowerCase().includes(q)
		);
	});

	const involvedPeopleNames = $derived.by(() => {
		if (topicFilterSet.size === 0 && scopeGroup === 'all' && !activeTrackerSlug) return null;
		const s = new Set<string>();
		for (const a of scopedAsks) {
			if (a.owner) s.add(a.owner.toLowerCase());
			for (const r of a.responses) if (r.who) s.add(r.who.toLowerCase());
		}
		for (const u of scopedUpdates) {
			if (u.who) s.add(u.who.toLowerCase());
		}
		return s;
	});

	const filteredPeople = $derived.by(() => {
		const q = query.trim().toLowerCase();
		return people.filter((p) => {
			if (involvedPeopleNames && !involvedPeopleNames.has(p.name.toLowerCase())) return false;
			if (q && !`${p.name} ${p.title ?? ''} ${p.owner_group} ${p.notes}`.toLowerCase().includes(q)) {
				return false;
			}
			return true;
		});
	});

	const viewTabs = $derived([
		{ key: 'overview' as TrackerView, label: 'Overview', icon: BarChart3, count: null as number | null },
		{ key: 'topics' as TrackerView, label: 'Topics', icon: Layers, count: topicSummaries.length },
		{ key: 'asks' as TrackerView, label: 'Asks', icon: Target, count: filteredAsks.length },
		{ key: 'updates' as TrackerView, label: 'Updates', icon: MessageSquare, count: filteredUpdates.length },
		{ key: 'people' as TrackerView, label: 'People', icon: Users, count: filteredPeople.length + unknownPeople.length }
	]);

	const inspectedAsk = $derived.by(() => {
		const rt = railTarget;
		if (rt?.kind !== 'ask') return null;
		return rawAsks.find((a) => a.id === rt.askId && a.tracker_slug === rt.trackerSlug)
			?? rawAsks.find((a) => a.id === rt.askId)
			?? null;
	});
	const inspectedAskUpdates = $derived(
		inspectedAsk
			? rawUpdates.filter(
					(u) =>
						u.tracker_slug === inspectedAsk.tracker_slug &&
						((inspectedAsk.topic && u.topic.toLowerCase() === inspectedAsk.topic.toLowerCase()) ||
							(inspectedAsk.company &&
								u.company &&
								u.company.toLowerCase() === inspectedAsk.company.toLowerCase()))
				)
			: []
	);
	const inspectedTopicAsks = $derived.by(() => {
		const rt = railTarget;
		if (rt?.kind !== 'topic') return [];
		return rawAsks.filter((a) => (a.topic || '(Uncategorized)') === rt.topic);
	});
	const inspectedTopicUpdates = $derived.by(() => {
		const rt = railTarget;
		if (rt?.kind !== 'topic') return [];
		return rawUpdates.filter((u) => u.topic === rt.topic);
	});
	const inspectedPersonRecord = $derived.by(() => {
		const rt = railTarget;
		if (rt?.kind !== 'person') return null;
		return peopleMap.get(rt.name.toLowerCase()) ?? null;
	});
	const inspectedPersonAsks = $derived.by(() => {
		const rt = railTarget;
		if (rt?.kind !== 'person') return [];
		const targetLower = rt.name.toLowerCase();
		return rawAsks.filter(
			(a) =>
				a.owner.toLowerCase() === targetLower ||
				a.responses.some((r) => r.who.toLowerCase() === targetLower)
		);
	});
	const inspectedPersonUpdates = $derived.by(() => {
		const rt = railTarget;
		if (rt?.kind !== 'person') return [];
		const targetLower = rt.name.toLowerCase();
		return rawUpdates.filter((u) => u.who.toLowerCase() === targetLower);
	});

	async function handleImportDefault() {
		importing = true;
		error = null;
		try {
			await trackerService.importTrackerJson(
				dbPath,
				'~/claude-chats/apps/oli-ask-tracker/state',
				activeTrackerSlug ?? 'oli'
			);
			await loadState();
		} catch (e) {
			error = String(e);
		} finally {
			importing = false;
		}
	}

	async function handleSetAskTriage(input: SetTrackerAskTriageInput) {
		try {
			const slug =
				input.tracker_slug ??
				(railTarget?.kind === 'ask' ? railTarget.trackerSlug : activeTrackerSlug) ??
				'oli';
			await trackerService.setTrackerAskTriage(dbPath, { ...input, tracker_slug: slug });
			await loadState();
		} catch (e) {
			error = String(e);
		}
	}

	async function handleSetTopicTriage(input: SetTrackerTopicTriageInput) {
		try {
			const slug =
				input.tracker_slug ??
				(railTarget?.kind === 'topic' ? railTarget.trackerSlug : activeTrackerSlug) ??
				'oli';
			await trackerService.setTrackerTopicTriage(dbPath, { ...input, tracker_slug: slug });
			await loadState();
		} catch (e) {
			error = String(e);
		}
	}

	async function handleSavePerson(input: TrackerPersonInput) {
		try {
			await trackerService.setTrackerPersonGroup(dbPath, input);
			await loadState();
		} catch (e) {
			error = String(e);
		}
	}

	async function handlePromoteToAction(ask: TrackerAskRecord) {
		const label = trackerMap.get(ask.tracker_slug)?.display_name.replace(/ Tracker$/i, '') ?? ask.tracker_slug;
		await v2Service.createAction(dbPath, {
			title: `[${label}] ${ask.topic || ask.subject}`,
			details: ask.summary,
			source: 'tracker',
			source_url: ask.url || `/trackers/${ask.tracker_slug}`,
			source_label: ask.url ? `${label} (${sourceLabel(ask.source)})` : `${label} Tracker`,
			urgency: ask.interest === 'high' ? 'high' : 'normal',
			due_date: null
		});
	}

	async function handleCreateTodo(title: string, details: string) {
		await v2Service.createAction(dbPath, {
			title,
			details,
			urgency: 'normal',
			due_date: null
		});
	}

	function sourceLabel(src: string): string {
		const s = (src || '').toLowerCase();
		if (s === 'slack') return 'Slack';
		if (s === 'granola') return 'Granola';
		if (s === 'gmail') return 'Gmail';
		return 'Source';
	}

	function stateBadgeClass(st: string): string {
		switch (st) {
			case 'open':
				return 'badge-error badge-soft';
			case 'in_progress':
				return 'badge-warning badge-soft';
			case 'answered':
				return 'badge-success badge-soft';
			case 'passed':
				return 'badge-ghost opacity-60';
			default:
				return 'badge-info badge-soft';
		}
	}

	const headerTitle = $derived(
		currentTrackerMeta
			? currentTrackerMeta.display_name
			: lockedTracker
				? `${lockedTracker} Tracker`
				: 'Executive Ask Trackers'
	);
	const headerAccent = $derived(currentTrackerMeta?.accent_color ?? '#c6a0f6');
	const principalLabel = $derived.by(() => {
		if (currentTrackerMeta) {
			return currentTrackerMeta.display_name.replace(/\s*Tracker$/i, '').trim() || currentTrackerMeta.person_name;
		}
		return lockedTracker ? lockedTracker : 'Executive';
	});
	const inspectedAskPrincipalLabel = $derived.by(() => {
		if (!inspectedAsk) return principalLabel;
		const tr = trackerMap.get(inspectedAsk.tracker_slug);
		return tr
			? tr.display_name.replace(/\s*Tracker$/i, '').trim() || tr.person_name
			: inspectedAsk.tracker_slug;
	});
</script>

<div class="h-[calc(100vh-6rem)] flex flex-col px-4 w-full">
	<!-- Header -->
	<div class="shrink-0 flex items-center justify-between gap-3 py-2.5 border-b border-base-content/10 flex-wrap">
		<div class="flex items-center gap-3">
			<a href="/" class="btn btn-ghost btn-xs gap-1">
				<ArrowLeft class="w-3.5 h-3.5" />
				Home
			</a>
			<div>
				<h1 class="text-base font-semibold text-base-content flex items-center gap-2">
					<Target class="w-4 h-4" style="color: {headerAccent}" />
					<span>{headerTitle}</span>
					{#if currentTrackerMeta?.role_label}
						<span class="badge badge-xs badge-ghost font-mono">{currentTrackerMeta.role_label}</span>
					{/if}
					<span class="text-xs font-mono text-base-content/45">({scopedAsks.length})</span>
				</h1>
				{#if lastRun}
					<p class="text-[11px] font-mono text-base-content/50">
						Last {lastRun.kind} refresh: {lastRun.run_at.slice(0, 16).replace('T', ' ')}Z
						{#if stateData?.cursors.gmail}· cursors: gmail {stateData.cursors.gmail}{/if}
					</p>
				{:else if currentTrackerMeta}
					<p class="text-[11px] font-mono text-base-content/50">
						{currentTrackerMeta.person_name}{currentTrackerMeta.email ? ` · ${currentTrackerMeta.email}` : ''}
					</p>
				{/if}
			</div>
		</div>

		<!-- Global Group Scope + Refresh + Rail Toggle -->
		<div class="flex items-center gap-2 flex-wrap">
			<div class="join">
				{#each [
					['all', 'All'],
					['corpdev', 'CorpDev'],
					['product', 'Product'],
					['eng', 'Eng'],
					['sales', 'Sales']
				] as [gk, glabel] (gk)}
					<button
						type="button"
						class="btn btn-xs join-item {scopeGroup === gk
							? 'btn-primary'
							: 'btn-ghost border border-base-content/10'}"
						onclick={() => (scopeGroup = gk)}
					>
						{glabel}
					</button>
				{/each}
			</div>
			<button
				type="button"
				class="btn btn-xs btn-ghost border border-base-content/10"
				onclick={() => void loadState()}
				disabled={loading}
				title="Refresh"
			>
				<RefreshCw class="w-3.5 h-3.5 {loading ? 'animate-spin' : ''}" />
			</button>
			<button
				type="button"
				class="btn btn-xs border gap-1.5 {railOpen && railTarget
					? 'btn-neutral border-base-content/20'
					: 'btn-ghost border-base-content/10 text-base-content/70'}"
				onclick={toggleRail}
				title={railOpen ? 'Close Inspector rail' : 'Open Inspector rail'}
			>
				<PanelRight class="w-3.5 h-3.5" />
				<span class="hidden sm:inline">Rail</span>
			</button>
		</div>
	</div>

	<!-- Principal Selector Strip (ONLY shown in generalized /trackers mode; hidden on locked /trackers/[slug]!) -->
	{#if lockedTracker === null && activeTrackers.length > 0}
		<div class="shrink-0 flex items-center gap-1.5 py-2 border-b border-base-content/10 overflow-x-auto text-xs">
			<span class="text-[11px] font-mono text-base-content/45 mr-1 shrink-0">Principal:</span>
			<button
				type="button"
				class="btn btn-xs rounded-full shrink-0 {selectedTracker === 'all'
					? 'btn-primary'
					: 'btn-ghost border border-base-content/15'}"
				onclick={() => (selectedTracker = 'all')}
			>
				All ({activeTrackers.reduce((acc, t) => acc + t.ask_count, 0)})
			</button>
			{#each activeTrackers as tr (tr.slug)}
				<button
					type="button"
					class="btn btn-xs rounded-full gap-1.5 shrink-0 {selectedTracker === tr.slug
						? 'btn-neutral'
						: 'btn-ghost border border-base-content/15'}"
					onclick={() => (selectedTracker = tr.slug)}
				>
					<span class="w-2 h-2 rounded-full" style:background={tr.accent_color}></span>
					<span>{tr.display_name.replace(/ Tracker$/i, '')}</span>
					<span class="font-mono text-[10px] opacity-70">{tr.ask_count}</span>
				</button>
			{/each}
		</div>
	{/if}

	<!-- View Tabs + Manual Search & Tab Filters -->
	<div class="shrink-0 flex items-center justify-between gap-3 py-2 border-b border-base-content/10 flex-wrap">
		<div class="flex items-center gap-1">
			{#each viewTabs as tab (tab.key)}
				{@const Icon = tab.icon}
				<button
					type="button"
					class="btn btn-xs gap-1.5 {view === tab.key ? 'btn-primary' : 'btn-ghost'}"
					onclick={() => (view = tab.key)}
				>
					<Icon class="w-3.5 h-3.5" />
					<span>{tab.label}</span>
					{#if tab.count !== null}
						<span class="font-mono text-[10px] opacity-75">{tab.count}</span>
					{/if}
				</button>
			{/each}
		</div>

		<div class="flex items-center gap-2 flex-wrap">
			<label class="input input-xs input-bordered flex items-center gap-1.5 w-56">
				<Search class="w-3 h-3 text-base-content/45" />
				<input
					type="text"
					class="grow text-xs"
					placeholder="Manual search…"
					bind:value={query}
				/>
				{#if query}
					<button
						type="button"
						class="text-base-content/40 hover:text-base-content cursor-pointer"
						onclick={() => (query = '')}
						aria-label="Clear search"
					>
						<X class="w-3 h-3" />
					</button>
				{/if}
			</label>

			{#if view === 'asks'}
				<select class="select select-xs select-bordered text-xs" bind:value={stateFilter}>
					<option value="active">Active (Open + In Prog)</option>
					<option value="all">All states</option>
					<option value="open">Open</option>
					<option value="in_progress">In Progress</option>
					<option value="answered">Answered</option>
					<option value="fyi">FYI</option>
					<option value="passed">Passed</option>
				</select>
				<select class="select select-xs select-bordered text-xs" bind:value={themeFilter}>
					<option value="all">All themes</option>
					{#each themes as th}
						<option value={th}>{th}</option>
					{/each}
				</select>
				<select class="select select-xs select-bordered text-xs" bind:value={interestFilter}>
					<option value="all">All interest</option>
					<option value="high">High</option>
					<option value="medium">Medium</option>
					<option value="low">Low</option>
				</select>
				<button
					type="button"
					class="btn btn-xs gap-1 {hasNoteOnly ? 'btn-secondary' : 'btn-ghost border border-base-content/10'}"
					onclick={() => (hasNoteOnly = !hasNoteOnly)}
				>
					<StickyNote class="w-3 h-3" />
					<span>Notes</span>
				</button>
				<label class="flex items-center gap-1 text-xs text-base-content/60 cursor-pointer">
					<input type="checkbox" class="checkbox checkbox-xs" bind:checked={hideMutedSnoozed} />
					<span>Hide muted/snoozed</span>
				</label>
			{/if}
		</div>
	</div>

	<!-- Universal Pinned Topic Filter Bar -->
	{#if universalTopicPills.length > 0}
		<div class="shrink-0 flex items-center gap-1.5 py-1.5 border-b border-base-content/10 overflow-x-auto text-xs">
			<span class="inline-flex items-center gap-1 text-[11px] font-mono text-base-content/45 shrink-0 mr-1">
				<Filter class="w-3 h-3" />
				<span>Topics:</span>
			</span>
			{#each universalTopicPills as topicName (topicName)}
				{@const active = activeTopicFilters.includes(topicName)}
				{@const isPinned = pinnedTopics.includes(topicName)}
				<button
					type="button"
					class="btn btn-xs gap-1 rounded-full shrink-0 {active
						? 'btn-primary'
						: 'btn-ghost border border-base-content/15 text-base-content/75'}"
					onclick={() => toggleTopicFilter(topicName)}
				>
					{#if isPinned}
						<Pin class="w-2.5 h-2.5" />
					{/if}
					<span>{topicName}</span>
				</button>
			{/each}
			{#if activeTopicFilters.length > 0}
				<button
					type="button"
					class="btn btn-xs btn-ghost text-base-content/50 hover:text-error gap-1 ml-1 shrink-0"
					onclick={() => (activeTopicFilters = [])}
				>
					<X class="w-3 h-3" />
					<span>Clear</span>
				</button>
			{/if}
		</div>
	{/if}

	{#if error}
		<div class="mt-2 rounded-lg bg-error/10 border border-error/30 px-3 py-2 text-xs text-error">
			{error}
		</div>
	{/if}

	<!-- Empty State -->
	{#if !loading && rawAsks.length === 0}
		<div class="my-10 mx-auto max-w-lg rounded-xl bg-base-200/50 border border-base-content/10 p-6 flex flex-col gap-3 items-start">
			<h2 class="text-sm font-semibold text-base-content">
				No asks recorded yet for {headerTitle}
			</h2>
			{#if activeTrackerSlug === 'oli'}
				<p class="text-xs text-base-content/65 leading-relaxed">
					Import your existing Oli tracker state from <code class="font-mono">~/claude-chats/apps/oli-ask-tracker/state</code> in one click:
				</p>
				<button
					type="button"
					class="btn btn-sm btn-primary gap-1.5"
					disabled={importing}
					onclick={() => void handleImportDefault()}
				>
					<Upload class="w-3.5 h-3.5" />
					<span>{importing ? 'Importing…' : 'Import Oli Tracker State'}</span>
				</button>
			{:else}
				<p class="text-xs text-base-content/65 leading-relaxed">
					Run <code class="font-mono">/ask-tracker tracker={activeTrackerSlug ?? 'bharat'} mode=sweep</code> in Claude Desktop to populate this tracker directly into Yarvis SQLite via <code class="font-mono">yarvis mcp</code>.
				</p>
			{/if}
		</div>
	{:else}
		<!-- Main Canvas + Unified Resizable Right Rail -->
		<div class="flex flex-1 min-h-0 overflow-hidden -mx-4">
			<main class="flex-1 min-w-0 overflow-y-auto overscroll-contain px-4 py-3">
				{#if view === 'overview'}
					<TrackerOverviewPanel
						asks={scopedAsks}
						updates={scopedUpdates}
						{topicTriageMap}
						{principalLabel}
						selectedAskId={railTarget?.kind === 'ask' ? railTarget.askId : null}
						activeGroupFilter={scopeGroup}
						onSelectAsk={(id) => openAskInRail(id)}
						onJumpTopic={(topic) => openTopicInRail(topic)}
						onSelectGroup={(g) => (scopeGroup = scopeGroup === g ? 'all' : g)}
					/>
				{:else if view === 'topics'}
					<div class="flex flex-col gap-2">
						{#each topicSummaries as t (t.topic)}
							{@const tr = topicTriageMap.get(t.topic)}
							{@const tAsks = scopedAsks.filter((a) => (a.topic || '(Uncategorized)') === t.topic)}
							{@const tUpds = scopedUpdates.filter((u) => u.topic === t.topic)}
							{@const isSel = railOpen && railTarget?.kind === 'topic' && railTarget.topic === t.topic}
							<!-- svelte-ignore a11y_click_events_have_key_events -->
							<!-- svelte-ignore a11y_no_static_element_interactions -->
							<div
								onclick={() => openTopicInRail(t.topic, t.trackerSlug)}
								class="rounded-xl border px-3.5 py-2.5 flex items-center justify-between gap-3 transition-all cursor-pointer {isSel
									? 'bg-primary/10 border-primary/50'
									: 'bg-base-200/45 border-base-content/10 hover:border-base-content/25'} {t.muted ? 'opacity-55' : ''}"
							>
								<div class="min-w-0 flex-1 flex flex-col gap-1">
									<div class="flex items-center gap-2 flex-wrap">
										{#if t.pinned}
											<Pin class="w-3 h-3 text-primary shrink-0" />
										{/if}
										<span class="text-sm font-semibold text-base-content truncate">{t.topic}</span>
										{#if !activeTrackerSlug}
											<span class="badge badge-xs badge-ghost font-mono">{t.trackerSlug}</span>
										{/if}
										{#if t.openCount > 0}
											<span class="badge badge-xs badge-error badge-soft font-mono">{t.openCount} open</span>
										{/if}
										{#if t.inProgressCount > 0}
											<span class="badge badge-xs badge-warning badge-soft font-mono">{t.inProgressCount} in prog</span>
										{/if}
										<span class="text-[11px] font-mono text-base-content/45">
											{t.total} ask{t.total === 1 ? '' : 's'}{t.updateCount > 0 ? ` · ${t.updateCount} upd` : ''}
										</span>
									</div>
									{#if tr?.note}
										<p class="text-[11px] text-secondary truncate">Note: {tr.note}</p>
									{/if}
								</div>

								<div class="flex items-center gap-2 shrink-0">
									<TrackerTopicSparkline
										asks={tAsks}
										updates={tUpds}
										startDateIso={sparkStartIso}
										todayIso={sparkTodayIso}
									/>
									<span class="text-[11px] font-mono text-base-content/45 w-20 text-right">
										{t.latestDate}
									</span>
									<button
										type="button"
										class="btn btn-xs btn-ghost btn-square {t.pinned ? 'text-primary' : 'text-base-content/40 hover:text-primary'}"
										title={t.pinned ? 'Unpin topic' : 'Pin topic to universal filter bar'}
										onclick={(e) => {
											e.stopPropagation();
											void handleSetTopicTriage({
												tracker_slug: t.trackerSlug,
												topic: t.topic,
												pinned: !t.pinned
											});
										}}
									>
										<Pin class="w-3.5 h-3.5" />
									</button>
									<button
										type="button"
										class="btn btn-xs btn-ghost btn-square {t.muted ? 'text-warning' : 'text-base-content/40 hover:text-warning'}"
										title={t.muted ? 'Unmute topic' : 'Mute topic'}
										onclick={(e) => {
											e.stopPropagation();
											void handleSetTopicTriage({
												tracker_slug: t.trackerSlug,
												topic: t.topic,
												muted: !t.muted
											});
										}}
									>
										<BellOff class="w-3.5 h-3.5" />
									</button>
								</div>
							</div>
						{/each}
					</div>
				{:else if view === 'asks'}
					{#if filteredAsks.length === 0}
						<div class="py-12 text-center text-xs text-base-content/50">
							No asks match the active filters.
						</div>
					{:else}
						<div class="flex flex-col gap-2">
							{#each filteredAsks as ask (`${ask.tracker_slug}-${ask.id}`)}
								{@const isSel = railOpen && railTarget?.kind === 'ask' && railTarget.askId === ask.id && railTarget.trackerSlug === ask.tracker_slug}
								<!-- svelte-ignore a11y_click_events_have_key_events -->
								<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
								<article
									onclick={() => openAskInRail(ask.id, ask.tracker_slug)}
									class="rounded-xl border px-3.5 py-2.5 flex flex-col gap-1.5 transition-all cursor-pointer {isSel
										? 'bg-primary/10 border-primary/50'
										: 'bg-base-200/45 border-base-content/10 hover:border-base-content/25'}"
								>
									<div class="flex items-start justify-between gap-2">
										<div class="flex items-center gap-1.5 flex-wrap min-w-0">
											{#if ask.triage_pinned}
												<Pin class="w-3 h-3 text-primary shrink-0" />
											{/if}
											{#if !activeTrackerSlug}
												<span
													class="badge badge-xs font-mono"
													style:background={(trackerMap.get(ask.tracker_slug)?.accent_color ?? '#8aadf4') + '26'}
													style:color={trackerMap.get(ask.tracker_slug)?.accent_color ?? '#8aadf4'}
												>
													{ask.tracker_slug}
												</span>
											{/if}
											<span class="badge badge-xs font-mono {stateBadgeClass(ask.state)}">
												{ask.state.replace('_', ' ')}
											</span>
											{#if ask.interest === 'high'}
												<Flame class="w-3 h-3 text-warning shrink-0" />
											{/if}
											<span class="text-sm font-medium text-base-content/95 truncate">
												{ask.topic || ask.subject}
											</span>
											{#if ask.company && ask.company !== ask.topic}
												<span class="text-xs text-base-content/50">({ask.company})</span>
											{/if}
										</div>
										<div class="flex items-center gap-1.5 shrink-0 text-[11px] font-mono text-base-content/45">
											<span>{ask.ask_date}</span>
											{#if ask.url}
												<button
													type="button"
													class="btn btn-xs btn-ghost h-5 min-h-5 px-1.5 text-[11px] text-base-content/60 hover:text-primary gap-1"
													onclick={(e) => { e.stopPropagation(); void openUrl(ask.url); }}
												>
													<ExternalLink class="w-3 h-3" />
													<span>{sourceLabel(ask.source)}</span>
												</button>
											{/if}
										</div>
									</div>

									{#if ask.quote}
										<p class="text-xs italic text-base-content/75 line-clamp-1">“{ask.quote}”</p>
									{/if}
									<p class="text-xs text-base-content/70 line-clamp-2 leading-snug">{ask.summary}</p>

									<div class="flex items-center justify-between gap-2 flex-wrap text-[11px] font-mono text-base-content/50 pt-0.5">
										<div class="flex items-center gap-2 flex-wrap">
											{#if ask.owner}
												<button
													type="button"
													class="hover:text-primary cursor-pointer"
													onclick={(e) => { e.stopPropagation(); openPersonInRail(ask.owner); }}
												>
													{ask.owner} ({ask.owner_group})
												</button>
											{:else}
												<span>Unassigned ({ask.owner_group})</span>
											{/if}
											<span>· {ask.theme}</span>
											{#if ask.responses.length > 0}
												<span>· {ask.responses.length} resp</span>
											{/if}
											{#if ask.followup_notes.length > 0}
												<span class="text-warning">· {ask.followup_notes.length} fu</span>
											{/if}
										</div>
										<div class="flex items-center gap-1">
											{#if ask.triage_note}
												<span class="badge badge-xs badge-secondary badge-soft gap-0.5">
													<StickyNote class="w-2.5 h-2.5" />
													note
												</span>
											{/if}
											{#if ask.triage_state}
												<span class="badge badge-xs badge-ghost">{ask.triage_state}</span>
											{/if}
										</div>
									</div>
								</article>
							{/each}
						</div>
					{/if}
				{:else if view === 'updates'}
					<div class="flex flex-col gap-2">
						{#each filteredUpdates as u (u.id)}
							<div class="rounded-xl bg-base-200/45 border border-base-content/10 px-3.5 py-2.5 flex flex-col gap-1">
								<div class="flex items-center justify-between gap-2 text-xs">
									<div class="flex items-center gap-2 flex-wrap">
										{#if !activeTrackerSlug}
											<span class="badge badge-xs badge-ghost font-mono">{u.tracker_slug}</span>
										{/if}
										<button
											type="button"
											class="font-semibold text-base-content/95 hover:text-primary cursor-pointer"
											onclick={() => openTopicInRail(u.topic, u.tracker_slug)}
										>
											{u.topic}
										</button>
										<span class="badge badge-xs badge-ghost font-mono">{u.source}</span>
										<button
											type="button"
											class="text-base-content/60 hover:text-primary cursor-pointer"
											onclick={() => openPersonInRail(u.who)}
										>
											{u.who} ({u.owner_group})
										</button>
									</div>
									<div class="flex items-center gap-2 font-mono text-[11px] text-base-content/45">
										<span>{u.update_date}</span>
										{#if u.url}
											<button
												type="button"
												class="text-primary hover:underline cursor-pointer"
												onclick={() => void openUrl(u.url)}
											>
												<ExternalLink class="w-3 h-3" />
											</button>
										{/if}
									</div>
								</div>
								<p class="text-xs text-base-content/80 leading-relaxed">{u.summary}</p>
							</div>
						{/each}
					</div>
				{:else if view === 'people'}
					<div class="flex flex-col gap-3">
						{#if unknownPeople.length > 0}
							<div class="rounded-xl bg-warning/10 border border-warning/25 p-3 flex flex-col gap-2">
								<div class="text-xs font-semibold text-warning">
									Unassigned People ({unknownPeople.length}) — click to assign role &amp; inspect asks
								</div>
								<div class="flex flex-wrap gap-1.5">
									{#each unknownPeople as name (name)}
										<button
											type="button"
											class="btn btn-xs btn-ghost border border-warning/30 text-xs"
											onclick={() => openPersonInRail(name)}
										>
											{name}
										</button>
									{/each}
								</div>
							</div>
						{/if}

						<div class="grid grid-cols-1 md:grid-cols-2 gap-2">
							{#each filteredPeople as person (person.name)}
								{@const isSel = railOpen && railTarget?.kind === 'person' && railTarget.name === person.name}
								<button
									type="button"
									class="text-left rounded-lg border px-3 py-2 flex items-center justify-between gap-2 text-xs transition-colors cursor-pointer {isSel
										? 'bg-primary/10 border-primary/50'
										: 'bg-base-200/45 border-base-content/10 hover:border-base-content/25'}"
									onclick={() => openPersonInRail(person.name)}
								>
									<div class="min-w-0">
										<div class="font-medium text-base-content/90 truncate">{person.name}</div>
										{#if person.title}
											<div class="text-[11px] text-base-content/50 truncate">{person.title}</div>
										{/if}
									</div>
									<span class="badge badge-xs badge-ghost font-mono shrink-0">{person.owner_group}</span>
								</button>
							{/each}
						</div>
					</div>
				{/if}
			</main>

			<!-- Unified Resizable Collapsible Right Rail -->
			{#if railOpen && railTarget}
				<aside
					class="relative shrink-0 border-l border-base-content/10 bg-base-200/30 flex flex-col min-h-0"
					style:width="{railWidth}px"
				>
					<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
					<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
					<div
						role="separator"
						aria-orientation="vertical"
						aria-label="Resize Inspector rail"
						aria-valuemin={RAIL_MIN_WIDTH}
						aria-valuemax={RAIL_MAX_WIDTH}
						aria-valuenow={railWidth}
						tabindex="0"
						class="group absolute left-0 top-0 bottom-0 -ml-1 w-2.5 z-20 cursor-col-resize flex items-center justify-center focus:outline-none"
						onpointerdown={startRailDrag}
						ondblclick={resetRailWidth}
						title="Drag to resize · Double-click to reset (~50%)"
					>
						<div
							class="w-0.5 h-full transition-colors {railDragging
								? 'bg-primary'
								: 'bg-transparent group-hover:bg-primary/60 group-focus:bg-primary/60'}"
						></div>
					</div>

					<div class="shrink-0 flex items-center justify-between gap-2 px-3.5 py-2 border-b border-base-content/10 bg-base-200/40">
						<span class="text-xs font-mono uppercase tracking-wider text-base-content/50">
							{#if railTarget.kind === 'topic'}
								Topic Deep Dive
							{:else if railTarget.kind === 'person'}
								Person Inspector
							{:else}
								Ask Inspector
							{/if}
						</span>
						<button
							type="button"
							class="btn btn-ghost btn-xs btn-square text-base-content/55 hover:text-base-content"
							onclick={() => (railOpen = false)}
							title="Close inspector"
							aria-label="Close inspector"
						>
							<X class="w-3.5 h-3.5" />
						</button>
					</div>

					<div class="flex-1 min-h-0 overflow-y-auto overscroll-contain">
						{#if railTarget.kind === 'topic'}
							<TrackerTopicInspector
								topic={railTarget.topic}
								asks={inspectedTopicAsks}
								updates={inspectedTopicUpdates}
								triage={topicTriageMap.get(railTarget.topic) ?? null}
								isTopicFiltered={activeTopicFilters.includes(railTarget.topic)}
								{sparkStartIso}
								{sparkTodayIso}
								onToggleTopicFilter={toggleTopicFilter}
								onSetTopicTriage={handleSetTopicTriage}
								onSetAskTriage={handleSetAskTriage}
								onPromoteToAction={handlePromoteToAction}
								onSelectPerson={(name) => openPersonInRail(name)}
							/>
						{:else if railTarget.kind === 'person'}
							<TrackerPersonInspector
								personName={railTarget.name}
								record={inspectedPersonRecord}
								asks={inspectedPersonAsks}
								updates={inspectedPersonUpdates}
								{principalLabel}
								onSavePerson={handleSavePerson}
								onSelectAsk={(id) => openAskInRail(id)}
								onCreateTodo={handleCreateTodo}
							/>
						{:else if inspectedAsk}
							<TrackerAskInspector
								ask={inspectedAsk}
								topicUpdates={inspectedAskUpdates}
								principalLabel={inspectedAskPrincipalLabel}
								onSetTriage={handleSetAskTriage}
								onPromoteToAction={handlePromoteToAction}
								onSelectPerson={(name) => openPersonInRail(name)}
							/>
						{/if}
					</div>
				</aside>
			{/if}
		</div>
	{/if}
</div>
