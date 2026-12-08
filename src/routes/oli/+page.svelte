<script lang="ts">
	import { onMount } from 'svelte';
	import {
		ArrowLeft,
		BarChart3,
		BellOff,
		ExternalLink,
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
	import * as oliService from '$lib/services/oli';
	import * as v2Service from '$lib/services/dashboardV2';
	import { isTauri, openUrl } from '$lib/services/tauri';
	import OliAskInspector from '$lib/components/oli/OliAskInspector.svelte';
	import OliOverviewPanel from '$lib/components/oli/OliOverviewPanel.svelte';
	import OliTopicSparkline from '$lib/components/oli/OliTopicSparkline.svelte';
	import type {
		OliAskRecord,
		OliDashboardState,
		OliPersonGroup,
		OliSetAskTriageInput
	} from '$lib/types/oli';

	const settings = getSettingsStore();
	const inTauri = isTauri();
	const dbPath = $derived(settings.current.db_path || '~/.yarvis/yarvis.db');

	type OliView = 'overview' | 'asks' | 'topics' | 'updates' | 'people';

	let stateData = $state<OliDashboardState | null>(null);
	let loading = $state(false);
	let importing = $state(false);
	let error = $state<string | null>(null);
	let view = $state<OliView>('overview');
	let scopeGroup = $state<string>('all'); // Global scope across Overview + Asks + Topics

	// Filters
	let query = $state('');
	let stateFilter = $state<string>('active'); // active | all | open | in_progress | answered | passed | fyi
	let groupFilter = $state<string>('all');
	let themeFilter = $state<string>('all');
	let interestFilter = $state<string>('all');
	let pinnedOnly = $state(false);
	let hasNoteOnly = $state(false);
	let hideMutedSnoozed = $state(true);

	let selectedAskId = $state<string | null>(null);
	let railOpen = $state(false);

	const RAIL_STORAGE_KEY = 'yarvis.oli.rightRailWidth';
	const RAIL_DEFAULT_WIDTH = 420;
	const RAIL_MIN_WIDTH = 280;
	const RAIL_MAX_WIDTH = 960;

	let railWidth = $state(RAIL_DEFAULT_WIDTH);
	let railDragging = $state(false);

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
		railWidth = clampRailWidth(RAIL_DEFAULT_WIDTH);
		persistRailWidth(railWidth);
	}

	function selectAsk(id: string) {
		selectedAskId = id;
		railOpen = true;
	}

	function toggleRail() {
		if (!railOpen && !selectedAskId && filteredAsks.length > 0) {
			selectedAskId = filteredAsks[0].id;
		}
		railOpen = !railOpen;
	}

	async function loadState() {
		if (!inTauri) return;
		loading = true;
		error = null;
		try {
			stateData = await oliService.getOliState(dbPath);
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

	const rawAsks = $derived(stateData?.asks ?? []);
	const asks = $derived(
		scopeGroup === 'all' ? rawAsks : rawAsks.filter((a) => a.owner_group === scopeGroup)
	);
	const sparkTodayIso = new Date().toISOString().slice(0, 10);
	const sparkStartIso = new Date(Date.now() - 59 * 86_400_000).toISOString().slice(0, 10);
	const updates = $derived(stateData?.updates ?? []);
	const people = $derived(stateData?.people ?? []);
	const unknownPeople = $derived(stateData?.unknown_people ?? []);
	const topicTriageMap = $derived(
		new Map((stateData?.topic_triage ?? []).map((t) => [t.topic, t]))
	);
	const lastRun = $derived(stateData?.runs[0] ?? null);

	const themes = $derived.by(() => {
		const s = new Set<string>();
		for (const a of asks) if (a.theme) s.add(a.theme);
		return Array.from(s).sort();
	});

	const kpis = $derived.by(() => {
		let open = 0;
		let inProgress = 0;
		let answered = 0;
		let high = 0;
		let pinned = 0;
		for (const a of asks) {
			if (a.state === 'open') open++;
			else if (a.state === 'in_progress') inProgress++;
			else if (a.state === 'answered') answered++;
			if (a.interest === 'high' && (a.state === 'open' || a.state === 'in_progress')) high++;
			if (a.triage_pinned) pinned++;
		}
		return { open, inProgress, answered, high, pinned, total: asks.length };
	});

	const filteredAsks = $derived.by(() => {
		const q = query.trim().toLowerCase();
		return asks.filter((a) => {
			if (stateFilter === 'active') {
				if (a.state !== 'open' && a.state !== 'in_progress') return false;
			} else if (stateFilter !== 'all' && a.state !== stateFilter) {
				return false;
			}
			if (groupFilter !== 'all' && a.owner_group !== groupFilter) return false;
			if (themeFilter !== 'all' && a.theme !== themeFilter) return false;
			if (interestFilter !== 'all' && a.interest !== interestFilter) return false;
			if (pinnedOnly && !a.triage_pinned) return false;
			if (hasNoteOnly && !a.triage_note.trim()) return false;
			if (hideMutedSnoozed) {
				if (a.triage_state === 'mute' || a.triage_state === 'snooze') return false;
				if (topicTriageMap.get(a.topic)?.muted) return false;
			}
			if (q) {
				const hay = `${a.topic} ${a.subject} ${a.company ?? ''} ${a.owner} ${a.summary} ${a.quote} ${a.theme} ${a.triage_note}`.toLowerCase();
				if (!hay.includes(q)) return false;
			}
			return true;
		});
	});

	const selectedAsk = $derived(
		selectedAskId ? (asks.find((a) => a.id === selectedAskId) ?? null) : null
	);

	const selectedAskUpdates = $derived(
		selectedAsk
			? updates.filter(
					(u) =>
						(selectedAsk.topic && u.topic.toLowerCase() === selectedAsk.topic.toLowerCase()) ||
						(selectedAsk.company &&
							u.company &&
							u.company.toLowerCase() === selectedAsk.company.toLowerCase())
				)
			: []
	);

	// Grouped Topics view
	const topicSummaries = $derived.by(() => {
		const q = query.trim().toLowerCase();
		const map = new Map<
			string,
			{
				topic: string;
				total: number;
				openCount: number;
				inProgressCount: number;
				highCount: number;
				latestDate: string;
				updateCount: number;
			}
		>();
		for (const a of asks) {
			const key = a.topic || '(Uncategorized)';
			let entry = map.get(key);
			if (!entry) {
				entry = {
					topic: key,
					total: 0,
					openCount: 0,
					inProgressCount: 0,
					highCount: 0,
					latestDate: a.last_activity || a.ask_date,
					updateCount: 0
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
		for (const u of updates) {
			const entry = map.get(u.topic);
			if (entry) {
				entry.updateCount++;
				if (u.update_date > entry.latestDate) entry.latestDate = u.update_date;
			}
		}
		return Array.from(map.values())
			.filter((t) => (!q || t.topic.toLowerCase().includes(q)))
			.sort((a, b) => b.openCount + b.inProgressCount - (a.openCount + a.inProgressCount) || b.latestDate.localeCompare(a.latestDate));
	});

	const filteredUpdates = $derived.by(() => {
		const q = query.trim().toLowerCase();
		if (!q) return updates;
		return updates.filter((u) =>
			`${u.topic} ${u.company ?? ''} ${u.who} ${u.summary} ${u.source}`.toLowerCase().includes(q)
		);
	});

	const viewTabs = $derived([
		{ key: 'overview' as OliView, label: 'Overview', icon: BarChart3, count: null as number | null },
		{ key: 'asks' as OliView, label: 'Asks', icon: Target, count: filteredAsks.length },
		{ key: 'topics' as OliView, label: 'Topics', icon: Layers, count: topicSummaries.length },
		{ key: 'updates' as OliView, label: 'Updates', icon: MessageSquare, count: filteredUpdates.length },
		{ key: 'people' as OliView, label: 'People', icon: Users, count: people.length + unknownPeople.length }
	]);

	async function handleImportDefault() {
		importing = true;
		error = null;
		try {
			await oliService.importOliJsonDir(dbPath, '~/claude-chats/apps/oli-ask-tracker/state');
			await loadState();
		} catch (e) {
			error = String(e);
		} finally {
			importing = false;
		}
	}

	async function handleSetAskTriage(input: OliSetAskTriageInput) {
		try {
			await oliService.setOliAskTriage(dbPath, input);
			await loadState();
		} catch (e) {
			error = String(e);
		}
	}

	async function handleToggleTopicMute(topic: string, currentMuted: boolean) {
		try {
			await oliService.setOliTopicTriage(dbPath, { topic, muted: !currentMuted });
			await loadState();
		} catch (e) {
			error = String(e);
		}
	}

	async function handleSetPersonGroup(name: string, group: OliPersonGroup) {
		try {
			await oliService.setOliPersonGroup(dbPath, { name, group });
			await loadState();
		} catch (e) {
			error = String(e);
		}
	}

	async function handlePromoteToAction(ask: OliAskRecord) {
		await v2Service.createAction(dbPath, {
			title: `[Oli] ${ask.topic || ask.subject}`,
			details: `${ask.summary}${ask.url ? `\n${ask.url}` : ''}`,
			urgency: ask.interest === 'high' ? 'high' : 'normal',
			due_date: null
		});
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
</script>

<div class="h-[calc(100vh-6rem)] flex flex-col px-4 w-full">
	<!-- Header -->
	<div class="shrink-0 flex items-center justify-between gap-3 py-3 border-b border-base-content/10 flex-wrap">
		<div class="flex items-center gap-3">
			<a href="/" class="btn btn-ghost btn-xs gap-1">
				<ArrowLeft class="w-3.5 h-3.5" />
				Home
			</a>
			<div>
				<h1 class="text-base font-semibold text-base-content flex items-center gap-2">
					<Target class="w-4 h-4 text-primary" />
					<span>Oli Ask Tracker</span>
					<span class="text-xs font-mono text-base-content/45">({kpis.total})</span>
				</h1>
				{#if lastRun}
					<p class="text-[11px] font-mono text-base-content/50">
						Last {lastRun.kind} refresh: {lastRun.run_at.slice(0, 16).replace('T', ' ')}Z
						{#if stateData?.cursors.gmail}· cursors: gmail {stateData.cursors.gmail}{/if}
					</p>
				{/if}
			</div>
		</div>

		<!-- Group Scope Switcher + Refresh -->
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
				class="btn btn-xs border gap-1.5 {railOpen && selectedAsk
					? 'btn-neutral border-base-content/20'
					: 'btn-ghost border-base-content/10 text-base-content/70'}"
				onclick={toggleRail}
				title={railOpen ? 'Close Ask Inspector rail' : 'Open Ask Inspector rail'}
			>
				<PanelRight class="w-3.5 h-3.5" />
				<span class="hidden sm:inline">Rail</span>
			</button>
		</div>
	</div>

	<!-- View Tabs + Search + Filters -->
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
					placeholder="Search asks, topics, owners…"
					bind:value={query}
				/>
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
				<select class="select select-xs select-bordered text-xs" bind:value={groupFilter}>
					<option value="all">All groups</option>
					<option value="corpdev">CorpDev</option>
					<option value="product">Product</option>
					<option value="eng">Eng</option>
					<option value="sales">Sales</option>
					<option value="other">Other</option>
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
					class="btn btn-xs gap-1 {pinnedOnly ? 'btn-primary' : 'btn-ghost border border-base-content/10'}"
					onclick={() => (pinnedOnly = !pinnedOnly)}
				>
					<Pin class="w-3 h-3" />
					<span>Pinned</span>
				</button>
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

	{#if error}
		<div class="mt-2 rounded-lg bg-error/10 border border-error/30 px-3 py-2 text-xs text-error">
			{error}
		</div>
	{/if}

	<!-- Empty state with 1-click importer -->
	{#if !loading && asks.length === 0}
		<div class="my-10 mx-auto max-w-lg rounded-xl bg-base-200/50 border border-base-content/10 p-6 flex flex-col gap-3 items-start">
			<h2 class="text-sm font-semibold text-base-content">No Oli asks in SQLite yet</h2>
			<p class="text-xs text-base-content/65 leading-relaxed">
				Import your existing tracker state from <code class="font-mono">~/claude-chats/apps/oli-ask-tracker/state</code> (asks, updates, people, runs &amp; triage flags) into Yarvis SQLite in one click:
			</p>
			<button
				type="button"
				class="btn btn-sm btn-primary gap-1.5"
				disabled={importing}
				onclick={() => void handleImportDefault()}
			>
				<Upload class="w-3.5 h-3.5" />
				<span>{importing ? 'Importing…' : 'Import Oli Tracker State Now'}</span>
			</button>
		</div>
	{:else}
		<!-- Main Workspace + Optional Right-Rail Ask Inspector -->
		<div class="flex flex-1 min-h-0 overflow-hidden -mx-4">
			<main class="flex-1 min-w-0 overflow-y-auto overscroll-contain px-4 py-3">
				{#if view === 'overview'}
					<OliOverviewPanel
						{asks}
						{updates}
						{topicTriageMap}
						{selectedAskId}
						activeGroupFilter={groupFilter}
						onSelectAsk={(id) => selectAsk(id)}
						onJumpTopic={(topic) => {
							query = topic;
							stateFilter = 'all';
							view = 'asks';
						}}
						onSelectGroup={(g) => {
							groupFilter = groupFilter === g ? 'all' : g;
							stateFilter = 'active';
							view = 'asks';
						}}
					/>
				{:else if view === 'asks'}
					{#if filteredAsks.length === 0}
						<div class="py-12 text-center text-xs text-base-content/50">
							No Oli asks match the active filters.
						</div>
					{:else}
						<div class="flex flex-col gap-2">
							{#each filteredAsks as ask (ask.id)}
								{@const isSel = selectedAskId === ask.id}
								<!-- svelte-ignore a11y_click_events_have_key_events -->
								<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
								<article
									onclick={() => selectAsk(ask.id)}
									class="rounded-xl border px-3.5 py-2.5 flex flex-col gap-1.5 transition-all cursor-pointer {isSel
										? 'bg-primary/10 border-primary/50'
										: 'bg-base-200/45 border-base-content/10 hover:border-base-content/25'}"
								>
									<div class="flex items-start justify-between gap-2">
										<div class="flex items-center gap-1.5 flex-wrap min-w-0">
											{#if ask.triage_pinned}
												<Pin class="w-3 h-3 text-primary shrink-0" />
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
													<span>{ask.source === 'slack' ? 'Slack' : 'Gmail'}</span>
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
											<span>{ask.owner || 'Unassigned'} ({ask.owner_group})</span>
											<span>· {ask.theme}</span>
											{#if ask.responses.length > 0}
												<span>· {ask.responses.length} resp</span>
											{/if}
											{#if ask.followup_notes.length > 0}
												<span class="text-warning">· {ask.followup_notes.length} Oli fu</span>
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
				{:else if view === 'topics'}
					<div class="grid grid-cols-1 lg:grid-cols-2 xl:grid-cols-3 gap-2.5">
						{#each topicSummaries as t (t.topic)}
							{@const tr = topicTriageMap.get(t.topic)}
							{@const tAsks = asks.filter((a) => (a.topic || '(Uncategorized)') === t.topic)}
							{@const tUpds = updates.filter((u) => u.topic === t.topic)}
							<div class="rounded-xl bg-base-200/45 border border-base-content/10 p-3 flex flex-col gap-2 {tr?.muted ? 'opacity-55' : ''}">
								<div class="flex items-start justify-between gap-2">
									<button
										type="button"
										class="text-sm font-semibold text-base-content hover:text-primary text-left cursor-pointer"
										onclick={() => {
											query = t.topic;
											stateFilter = 'all';
											view = 'asks';
										}}
									>
										{t.topic}
									</button>
									<div class="flex items-center gap-1.5 shrink-0">
										<OliTopicSparkline
											asks={tAsks}
											updates={tUpds}
											startDateIso={sparkStartIso}
											todayIso={sparkTodayIso}
										/>
										<button
											type="button"
											class="btn btn-xs btn-ghost text-base-content/50 hover:text-warning"
											title={tr?.muted ? 'Unmute topic' : 'Mute topic'}
											onclick={() => void handleToggleTopicMute(t.topic, Boolean(tr?.muted))}
										>
											<BellOff class="w-3 h-3" />
										</button>
									</div>
								</div>
								<div class="flex items-center gap-1.5 flex-wrap text-[11px] font-mono">
									{#if t.openCount > 0}
										<span class="badge badge-xs badge-error badge-soft">{t.openCount} open</span>
									{/if}
									{#if t.inProgressCount > 0}
										<span class="badge badge-xs badge-warning badge-soft">{t.inProgressCount} in prog</span>
									{/if}
									<span class="badge badge-xs badge-ghost">{t.total} asks</span>
									{#if t.updateCount > 0}
										<span class="badge badge-xs badge-info badge-soft">{t.updateCount} updates</span>
									{/if}
									<span class="text-base-content/40 ml-auto">{t.latestDate}</span>
								</div>
							</div>
						{/each}
					</div>
				{:else if view === 'updates'}
					<div class="flex flex-col gap-2">
						{#each filteredUpdates as u (u.id)}
							<div class="rounded-xl bg-base-200/45 border border-base-content/10 px-3.5 py-2.5 flex flex-col gap-1">
								<div class="flex items-center justify-between gap-2 text-xs">
									<div class="flex items-center gap-2">
										<span class="font-semibold text-base-content/95">{u.topic}</span>
										<span class="badge badge-xs badge-ghost font-mono">{u.source}</span>
										<span class="text-base-content/55">{u.who} ({u.owner_group})</span>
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
					<div class="flex flex-col gap-4">
						{#if unknownPeople.length > 0}
							<div class="rounded-xl bg-warning/10 border border-warning/25 p-3.5 flex flex-col gap-2">
								<div class="text-xs font-semibold text-warning">
									Unassigned People ({unknownPeople.length})
								</div>
								<div class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-2">
									{#each unknownPeople as name (name)}
										<div class="rounded-lg bg-base-100/80 border border-base-content/10 px-2.5 py-1.5 flex items-center justify-between gap-2 text-xs">
											<span class="truncate font-medium">{name}</span>
											<select
												class="select select-xs select-bordered text-xs"
												value=""
												onchange={(e) => {
													const val = e.currentTarget.value as OliPersonGroup;
													if (val) void handleSetPersonGroup(name, val);
												}}
											>
												<option value="" disabled>Assign…</option>
												<option value="corpdev">corpdev</option>
												<option value="product">product</option>
												<option value="eng">eng</option>
												<option value="sales">sales</option>
												<option value="exec">exec</option>
												<option value="other">other</option>
											</select>
										</div>
									{/each}
								</div>
							</div>
						{/if}

						<div class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-2">
							{#each people.filter((p) => !query.trim() || p.name.toLowerCase().includes(query.trim().toLowerCase())) as person (person.name)}
								<div class="rounded-lg bg-base-200/45 border border-base-content/10 px-3 py-2 flex items-center justify-between gap-2 text-xs">
									<div class="min-w-0">
										<div class="font-medium text-base-content/90 truncate">{person.name}</div>
										{#if person.title}
											<div class="text-[11px] text-base-content/50 truncate">{person.title}</div>
										{/if}
									</div>
									<select
										class="select select-xs select-bordered font-mono text-xs shrink-0"
										value={person.owner_group}
										onchange={(e) =>
											void handleSetPersonGroup(person.name, e.currentTarget.value as OliPersonGroup)}
									>
										<option value="corpdev">corpdev</option>
										<option value="product">product</option>
										<option value="eng">eng</option>
										<option value="sales">sales</option>
										<option value="exec">exec</option>
										<option value="other">other</option>
									</select>
								</div>
							{/each}
						</div>
					</div>
				{/if}
			</main>

			<!-- Resizable Collapsible Right-Rail Ask Detail Inspector -->
			{#if railOpen && selectedAsk}
				<aside
					class="relative shrink-0 border-l border-base-content/10 bg-base-200/30 flex flex-col min-h-0"
					style:width="{railWidth}px"
				>
					<!-- Left-edge drag-resize handle -->
					<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
					<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
					<div
						role="separator"
						aria-orientation="vertical"
						aria-label="Resize Ask Inspector"
						aria-valuemin={RAIL_MIN_WIDTH}
						aria-valuemax={RAIL_MAX_WIDTH}
						aria-valuenow={railWidth}
						tabindex="0"
						class="group absolute left-0 top-0 bottom-0 -ml-1 w-2.5 z-20 cursor-col-resize flex items-center justify-center focus:outline-none"
						onpointerdown={startRailDrag}
						ondblclick={resetRailWidth}
						title="Drag to resize · Double-click to reset ({railWidth}px)"
					>
						<div
							class="w-0.5 h-full transition-colors {railDragging
								? 'bg-primary'
								: 'bg-transparent group-hover:bg-primary/60 group-focus:bg-primary/60'}"
						></div>
					</div>

					<div class="shrink-0 flex items-center justify-between gap-2 px-3.5 py-2 border-b border-base-content/10 bg-base-200/40">
						<span class="text-xs font-mono uppercase tracking-wider text-base-content/50">
							Ask Inspector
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
						<OliAskInspector
							ask={selectedAsk}
							topicUpdates={selectedAskUpdates}
							onSetTriage={handleSetAskTriage}
							onPromoteToAction={handlePromoteToAction}
						/>
					</div>
				</aside>
			{/if}
		</div>
	{/if}
</div>
