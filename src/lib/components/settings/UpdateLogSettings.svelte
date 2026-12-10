<script lang="ts">
	import { onMount } from 'svelte';
	import {
		Activity,
		Check,
		ChevronDown,
		ChevronRight,
		Copy,
		Layers,
		List,
		Radio,
		RefreshCw,
		Search,
		Trash2
	} from 'lucide-svelte';
	import { getSettingsStore } from '$lib/stores/settings.svelte';
	import * as v2Service from '$lib/services/dashboardV2';
	import { isTauri } from '$lib/services/tauri';
	import type { ActivityLogEvent, ActivityLogResponse } from '$lib/types/dashboardV2';

	interface Props {
		onMessage?: (msg: string) => void;
	}

	let { onMessage }: Props = $props();

	const settings = getSettingsStore();
	const dbPath = $derived(settings.current.db_path || '~/.yarvis/yarvis.db');

	let viewMode = $state<'sessions' | 'stream'>('sessions');
	let liveTail = $state(false);
	let sourceFilter = $state('all');
	let categoryFilter = $state('all');
	let statusFilter = $state('all');
	let hideProtocol = $state(true);
	let searchQuery = $state('');
	let limit = $state(300);

	let data = $state<ActivityLogResponse | null>(null);
	let loading = $state(false);
	let pruning = $state(false);
	let confirmClear = $state(false);
	let statusText = $state('');
	let errorText = $state('');

	let expandedSessions = $state<Record<string, boolean>>({});
	let expandedEventId = $state<string | null>(null);
	let copiedEventId = $state<string | null>(null);

	function fmtBytes(n: number): string {
		if (n >= 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(2)} MB`;
		if (n >= 1024) return `${(n / 1024).toFixed(1)} KB`;
		return `${n} B`;
	}

	function fmtTsShort(ts: string): string {
		if (!ts) return '—';
		return ts.slice(0, 19).replace('T', ' ') + 'Z';
	}

	function fmtTimeOnly(ts: string): string {
		if (!ts || ts.length < 19) return ts;
		return ts.slice(11, 19);
	}

	function sourceBadgeClass(src: string): string {
		switch (src) {
			case 'mcp':
				return 'badge-primary badge-soft';
			case 'calendar_sync':
				return 'badge-info badge-soft';
			case 'wal_watcher':
				return 'badge-secondary badge-soft';
			case 'cli':
				return 'badge-accent badge-soft';
			default:
				return 'badge-ghost';
		}
	}

	function categoryBadgeClass(cat: string): string {
		switch (cat) {
			case 'write':
				return 'badge-warning badge-soft';
			case 'sync':
				return 'badge-info badge-soft';
			case 'system':
				return 'badge-secondary badge-soft';
			case 'read':
				return 'badge-ghost';
			default:
				return 'badge-ghost opacity-70';
		}
	}

	async function loadLog(silent = false) {
		if (!isTauri()) return;
		if (!silent) loading = true;
		try {
			const res = await v2Service.queryActivityLog(dbPath, {
				source: sourceFilter === 'all' ? null : sourceFilter,
				category: categoryFilter === 'all' ? null : categoryFilter,
				status: statusFilter === 'all' ? null : statusFilter,
				search: searchQuery.trim() || null,
				hide_protocol: hideProtocol,
				limit
			});
			data = res;
			// Auto-expand the newest session on initial load if none toggled yet
			if (
				res.sessions.length > 0 &&
				Object.keys(expandedSessions).length === 0
			) {
				expandedSessions = { [res.sessions[0].session_id]: true };
			}
			errorText = '';
		} catch (e) {
			errorText = String(e);
		} finally {
			if (!silent) loading = false;
		}
	}

	onMount(() => {
		void loadLog();
	});

	$effect(() => {
		// Re-query when any filter or dbPath changes
		void dbPath;
		void sourceFilter;
		void categoryFilter;
		void statusFilter;
		void hideProtocol;
		void searchQuery;
		void limit;
		void loadLog();
	});

	$effect(() => {
		if (!liveTail || !isTauri()) return;
		const timer = setInterval(() => {
			void loadLog(true);
		}, 1500);
		return () => clearInterval(timer);
	});

	function toggleSession(sid: string) {
		expandedSessions = {
			...expandedSessions,
			[sid]: !expandedSessions[sid]
		};
	}

	function toggleEvent(id: string) {
		expandedEventId = expandedEventId === id ? null : id;
	}

	async function copyEventJson(evt: ActivityLogEvent) {
		try {
			await navigator.clipboard.writeText(JSON.stringify(evt, null, 2));
			copiedEventId = evt.id;
			setTimeout(() => {
				if (copiedEventId === evt.id) copiedEventId = null;
			}, 1500);
		} catch {
			// clipboard unavailable
		}
	}

	async function handlePrune(
		opts: { older_than_days?: number; keep_last_entries?: number; clear_all?: boolean },
		label: string
	) {
		if (!isTauri()) return;
		pruning = true;
		try {
			const rep = await v2Service.pruneActivityLog(dbPath, opts);
			confirmClear = false;
			await loadLog();
			const msg = `${label}: removed ${rep.entries_removed} entries (${rep.entries_after} remaining, ${fmtBytes(rep.bytes_after)}).`;
			statusText = msg;
			errorText = '';
			onMessage?.(msg);
		} catch (e) {
			errorText = String(e);
		} finally {
			pruning = false;
		}
	}
</script>

<section
	id="logs"
	class="bg-base-200/40 rounded-lg p-5 flex flex-col gap-4 border border-base-content/5"
>
	<!-- Header -->
	<div class="flex items-center justify-between gap-2 flex-wrap">
		<div class="flex items-center gap-2 flex-wrap">
			<Activity class="w-4 h-4 text-primary" />
			<h2 class="text-sm font-semibold text-base-content">Update &amp; MCP Activity Log</h2>
			<span class="badge badge-xs badge-ghost font-mono">JSONL</span>
			{#if liveTail}
				<span class="badge badge-xs badge-success badge-soft font-mono gap-1">
					<span class="w-1.5 h-1.5 rounded-full bg-success animate-pulse"></span>
					live tail
				</span>
			{/if}
		</div>

		<div class="flex items-center gap-3 flex-wrap">
			<label class="flex items-center gap-2 text-xs cursor-pointer">
				<input
					type="checkbox"
					class="toggle toggle-xs toggle-primary"
					checked={settings.current.update_log_enabled ?? true}
					onchange={(e) => {
						settings.update({ update_log_enabled: e.currentTarget.checked });
						void settings.save();
					}}
				/>
				<span class="text-base-content/80">Logging enabled</span>
			</label>
			<span class="text-[11px] font-mono text-base-content/45 truncate max-w-[300px]">
				{data?.stats.log_path ?? '~/.yarvis/logs/update-log.jsonl'}
			</span>
		</div>
	</div>

	<p class="text-xs text-base-content/55 -mt-2">
		App-level JSON debug log of MCP tool calls (grouped by stdio session), background Google Calendar syncs, WAL watcher DB updates, and maintenance actions. Stored outside SQLite so logging never triggers WAL refresh loops.
	</p>

	<!-- Stats strip -->
	{#if data}
		<div class="grid grid-cols-2 sm:grid-cols-4 gap-2">
			<div class="rounded-lg bg-base-100/70 border border-base-content/10 px-2.5 py-2 flex flex-col">
				<span class="text-[10px] uppercase tracking-wider text-base-content/45">Total Entries</span>
				<span class="text-sm font-mono font-semibold text-base-content">
					{data.stats.total_entries}
					{#if data.matched_entries !== data.stats.total_entries}
						<span class="text-[11px] font-normal text-base-content/50">
							({data.matched_entries} shown)
						</span>
					{/if}
				</span>
			</div>
			<div class="rounded-lg bg-base-100/70 border border-base-content/10 px-2.5 py-2 flex flex-col">
				<span class="text-[10px] uppercase tracking-wider text-base-content/45">Sessions</span>
				<span class="text-sm font-mono font-semibold text-base-content">{data.stats.total_sessions}</span>
			</div>
			<div class="rounded-lg bg-base-100/70 border border-base-content/10 px-2.5 py-2 flex flex-col">
				<span class="text-[10px] uppercase tracking-wider text-base-content/45">Errors</span>
				<span
					class="text-sm font-mono font-semibold {data.stats.error_entries > 0
						? 'text-error'
						: 'text-base-content'}"
				>
					{data.stats.error_entries}
				</span>
			</div>
			<div class="rounded-lg bg-base-100/70 border border-base-content/10 px-2.5 py-2 flex flex-col">
				<span class="text-[10px] uppercase tracking-wider text-base-content/45">Log File Size</span>
				<span class="text-sm font-mono font-semibold text-base-content">
					{fmtBytes(data.stats.size_bytes)}
				</span>
			</div>
		</div>
	{/if}

	{#if statusText}
		<div class="rounded-lg bg-success/10 border border-success/30 px-3 py-2 text-xs text-success">
			{statusText}
		</div>
	{/if}
	{#if errorText}
		<div class="rounded-lg bg-error/10 border border-error/30 px-3 py-2 text-xs text-error">
			{errorText}
		</div>
	{/if}

	<!-- View + Tail + Prune toolbar -->
	<div class="rounded-lg bg-base-100/50 border border-base-content/10 p-3 flex flex-col gap-2.5">
		<div class="flex items-center justify-between gap-2 flex-wrap">
			<div class="flex items-center gap-1.5 flex-wrap">
				<div class="join">
					<button
						type="button"
						class="btn btn-xs join-item gap-1 {viewMode === 'sessions'
							? 'btn-primary'
							: 'btn-ghost border border-base-content/10'}"
						onclick={() => (viewMode = 'sessions')}
					>
						<Layers class="w-3 h-3" />
						<span>Sessions</span>
					</button>
					<button
						type="button"
						class="btn btn-xs join-item gap-1 {viewMode === 'stream'
							? 'btn-primary'
							: 'btn-ghost border border-base-content/10'}"
						onclick={() => (viewMode = 'stream')}
					>
						<List class="w-3 h-3" />
						<span>Flat Stream</span>
					</button>
				</div>

				<button
					type="button"
					class="btn btn-xs gap-1 {liveTail
						? 'btn-success btn-soft border border-success/40'
						: 'btn-ghost border border-base-content/10'}"
					onclick={() => (liveTail = !liveTail)}
				>
					<Radio class="w-3 h-3" />
					<span>{liveTail ? 'Tail: ON (1.5s)' : 'Live Tail'}</span>
				</button>

				<button
					type="button"
					class="btn btn-xs btn-ghost border border-base-content/10 gap-1"
					disabled={loading}
					onclick={() => void loadLog()}
				>
					<RefreshCw class="w-3 h-3 {loading ? 'animate-spin' : ''}" />
					<span>Refresh</span>
				</button>
			</div>

			<!-- Prune actions -->
			<div class="flex items-center gap-1.5 flex-wrap">
				<button
					type="button"
					class="btn btn-xs btn-ghost border border-base-content/10"
					disabled={pruning || !data?.stats.total_entries}
					onclick={() => void handlePrune({ older_than_days: 7 }, 'Pruned >7d')}
				>
					Prune &gt;7d
				</button>
				<button
					type="button"
					class="btn btn-xs btn-ghost border border-base-content/10"
					disabled={pruning || !data?.stats.total_entries}
					onclick={() => void handlePrune({ keep_last_entries: 200 }, 'Kept last 200')}
				>
					Keep 200
				</button>
				{#if confirmClear}
					<button
						type="button"
						class="btn btn-xs btn-error"
						disabled={pruning}
						onclick={() => void handlePrune({ clear_all: true }, 'Cleared log')}
					>
						Confirm Clear
					</button>
					<button
						type="button"
						class="btn btn-xs btn-ghost"
						onclick={() => (confirmClear = false)}
					>
						Cancel
					</button>
				{:else}
					<button
						type="button"
						class="btn btn-xs btn-ghost text-error/80 hover:text-error border border-error/20 gap-1"
						disabled={pruning || !data?.stats.total_entries}
						onclick={() => (confirmClear = true)}
					>
						<Trash2 class="w-3 h-3" />
						<span>Clear</span>
					</button>
				{/if}
			</div>
		</div>

		<!-- Filters row -->
		<div class="flex items-center gap-2 flex-wrap pt-2 border-t border-base-content/10">
			<label class="relative flex-1 min-w-[180px]">
				<Search class="w-3.5 h-3.5 text-base-content/40 absolute left-2.5 top-1/2 -translate-y-1/2 pointer-events-none" />
				<input
					type="text"
					class="input input-xs input-bordered w-full pl-7 font-mono"
					placeholder="Filter tool, session, client, args, error..."
					bind:value={searchQuery}
				/>
			</label>

			<select class="select select-xs select-bordered font-mono" bind:value={sourceFilter}>
				<option value="all">Source: All</option>
				<option value="mcp">mcp</option>
				<option value="calendar_sync">calendar_sync</option>
				<option value="wal_watcher">wal_watcher</option>
				<option value="cli">cli</option>
				<option value="app">app</option>
			</select>

			<select class="select select-xs select-bordered font-mono" bind:value={categoryFilter}>
				<option value="all">Type: All</option>
				<option value="write">write</option>
				<option value="read">read</option>
				<option value="sync">sync</option>
				<option value="system">system</option>
				<option value="protocol">protocol</option>
			</select>

			<select class="select select-xs select-bordered font-mono" bind:value={statusFilter}>
				<option value="all">Status: All</option>
				<option value="ok">ok</option>
				<option value="error">error</option>
			</select>

			<select class="select select-xs select-bordered font-mono" bind:value={limit}>
				<option value={100}>Last 100</option>
				<option value={300}>Last 300</option>
				<option value={1000}>Last 1000</option>
			</select>

			<label class="flex items-center gap-1.5 text-[11px] text-base-content/70 cursor-pointer">
				<input
					type="checkbox"
					class="checkbox checkbox-xs checkbox-primary"
					bind:checked={hideProtocol}
				/>
				<span>Hide protocol</span>
			</label>
		</div>
	</div>

	<!-- Log content -->
	{#if !data || data.entries.length === 0}
		<div class="rounded-lg bg-base-100/40 border border-base-content/10 p-6 text-center text-xs text-base-content/50">
			{#if !data?.stats.exists || data.stats.total_entries === 0}
				No log entries recorded yet. MCP calls, background calendar syncs, WAL updates, and backups will appear here automatically.
			{:else}
				No entries match the current filters ({data.stats.total_entries} total in log).
			{/if}
		</div>
	{:else if viewMode === 'sessions'}
		<div class="flex flex-col gap-2 max-h-[540px] overflow-y-auto pr-0.5">
			{#each data.sessions as sess (sess.session_id)}
				{@const isOpen = !!expandedSessions[sess.session_id]}
				<div class="rounded-lg bg-base-100/60 border border-base-content/10 overflow-hidden">
					<button
						type="button"
						class="w-full px-3 py-2 flex items-center justify-between gap-2 text-left hover:bg-base-200/50 cursor-pointer"
						onclick={() => toggleSession(sess.session_id)}
					>
						<div class="flex items-center gap-1.5 min-w-0 flex-wrap">
							{#if isOpen}
								<ChevronDown class="w-3.5 h-3.5 text-base-content/55 shrink-0" />
							{:else}
								<ChevronRight class="w-3.5 h-3.5 text-base-content/55 shrink-0" />
							{/if}
							<span class="badge badge-xs font-mono {sourceBadgeClass(sess.source)}">
								{sess.source}
							</span>
							{#if sess.client}
								<span class="text-xs font-medium text-base-content">{sess.client}</span>
							{/if}
							<span class="text-[11px] font-mono text-base-content/45 truncate">
								{sess.session_id}
							</span>
						</div>

						<div class="flex items-center gap-1.5 shrink-0 text-[11px] font-mono">
							<span class="badge badge-xs badge-ghost">{sess.event_count} calls</span>
							{#if sess.write_count > 0}
								<span class="badge badge-xs badge-warning badge-soft">{sess.write_count}w</span>
							{/if}
							{#if sess.read_count > 0}
								<span class="badge badge-xs badge-ghost">{sess.read_count}r</span>
							{/if}
							{#if sess.error_count > 0}
								<span class="badge badge-xs badge-error">{sess.error_count} err</span>
							{/if}
							{#if sess.total_duration_ms > 0}
								<span class="text-base-content/45">{sess.total_duration_ms}ms</span>
							{/if}
							<span class="text-base-content/45 hidden sm:inline">
								{fmtTsShort(sess.last_event_at)}
							</span>
						</div>
					</button>

					{#if isOpen}
						<div class="border-t border-base-content/10 divide-y divide-base-content/5">
							{#each sess.events as evt (evt.id)}
								{@const rowOpen = expandedEventId === evt.id}
								<div class="bg-base-200/20">
									<button
										type="button"
										class="w-full px-3 py-1.5 flex items-center justify-between gap-2 text-left text-xs hover:bg-base-200/50 cursor-pointer"
										onclick={() => toggleEvent(evt.id)}
									>
										<div class="flex items-center gap-2 min-w-0">
											<span class="font-mono text-[10px] text-base-content/45 shrink-0">
												{fmtTimeOnly(evt.ts)}
											</span>
											<span class="badge badge-xs font-mono shrink-0 {categoryBadgeClass(evt.category)}">
												{evt.category}
											</span>
											<span class="font-mono font-medium text-base-content/90 shrink-0">
												{evt.name}
											</span>
											{#if evt.error}
												<span class="text-error truncate text-[11px]">{evt.error}</span>
											{:else if evt.summary}
												<span class="text-base-content/55 truncate text-[11px]">{evt.summary}</span>
											{/if}
										</div>
										<div class="flex items-center gap-1.5 shrink-0 font-mono text-[10px]">
											{#if evt.duration_ms != null}
												<span class="text-base-content/45">{evt.duration_ms}ms</span>
											{/if}
											<span
												class="badge badge-xs {evt.status === 'error'
													? 'badge-error'
													: 'badge-success badge-soft'}"
											>
												{evt.status}
											</span>
										</div>
									</button>

									{#if rowOpen}
										<div class="px-3 pb-2.5 pt-1 bg-base-300/35 border-t border-base-content/5">
											<div class="flex items-center justify-between mb-1">
												<span class="text-[10px] font-mono text-base-content/50">
													{evt.ts} · {evt.kind}
												</span>
												<button
													type="button"
													class="btn btn-xs btn-ghost h-5 min-h-0 px-1.5 text-[10px] gap-1"
													onclick={() => void copyEventJson(evt)}
												>
													{#if copiedEventId === evt.id}
														<Check class="w-2.5 h-2.5 text-success" />
														<span>Copied</span>
													{:else}
														<Copy class="w-2.5 h-2.5" />
														<span>Copy JSON</span>
													{/if}
												</button>
											</div>
											<pre class="text-[11px] font-mono bg-base-100/80 rounded p-2 overflow-x-auto max-h-56 text-base-content/85 border border-base-content/10">{JSON.stringify(evt, null, 2)}</pre>
										</div>
									{/if}
								</div>
							{/each}
						</div>
					{/if}
				</div>
			{/each}
		</div>
	{:else}
		<!-- Flat chronological stream (newest first) -->
		<div class="rounded-lg bg-base-100/60 border border-base-content/10 divide-y divide-base-content/5 max-h-[540px] overflow-y-auto">
			{#each data.entries as evt (evt.id)}
				{@const rowOpen = expandedEventId === evt.id}
				<div>
					<button
						type="button"
						class="w-full px-3 py-1.5 flex items-center justify-between gap-2 text-left text-xs hover:bg-base-200/50 cursor-pointer"
						onclick={() => toggleEvent(evt.id)}
					>
						<div class="flex items-center gap-1.5 min-w-0">
							<span class="font-mono text-[10px] text-base-content/45 shrink-0">
								{fmtTsShort(evt.ts)}
							</span>
							<span class="badge badge-xs font-mono shrink-0 {sourceBadgeClass(evt.source)}">
								{evt.source}
							</span>
							<span class="badge badge-xs font-mono shrink-0 {categoryBadgeClass(evt.category)}">
								{evt.category}
							</span>
							<span class="font-mono font-medium text-base-content/90 shrink-0">
								{evt.name}
							</span>
							{#if evt.error}
								<span class="text-error truncate text-[11px]">{evt.error}</span>
							{:else if evt.summary}
								<span class="text-base-content/55 truncate text-[11px]">{evt.summary}</span>
							{/if}
						</div>
						<div class="flex items-center gap-1.5 shrink-0 font-mono text-[10px]">
							{#if evt.duration_ms != null}
								<span class="text-base-content/45">{evt.duration_ms}ms</span>
							{/if}
							<span
								class="badge badge-xs {evt.status === 'error'
									? 'badge-error'
									: 'badge-success badge-soft'}"
							>
								{evt.status}
							</span>
						</div>
					</button>

					{#if rowOpen}
						<div class="px-3 pb-2.5 pt-1 bg-base-300/35 border-t border-base-content/5">
							<div class="flex items-center justify-between mb-1">
								<span class="text-[10px] font-mono text-base-content/50">
									session: {evt.session_id}{evt.client ? ` · ${evt.client}` : ''}
								</span>
								<button
									type="button"
									class="btn btn-xs btn-ghost h-5 min-h-0 px-1.5 text-[10px] gap-1"
									onclick={() => void copyEventJson(evt)}
								>
									{#if copiedEventId === evt.id}
										<Check class="w-2.5 h-2.5 text-success" />
										<span>Copied</span>
									{:else}
										<Copy class="w-2.5 h-2.5" />
										<span>Copy JSON</span>
									{/if}
								</button>
							</div>
							<pre class="text-[11px] font-mono bg-base-100/80 rounded p-2 overflow-x-auto max-h-56 text-base-content/85 border border-base-content/10">{JSON.stringify(evt, null, 2)}</pre>
						</div>
					{/if}
				</div>
			{/each}
		</div>
	{/if}
</section>
