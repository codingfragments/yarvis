<script lang="ts">
	import { onMount } from 'svelte';
	import {
		AlertTriangle,
		ChevronDown,
		ChevronRight,
		Database,
		Download,
		HardDrive,
		History,
		RotateCcw,
		Target,
		Trash2,
		Upload
	} from 'lucide-svelte';
	import { getSettingsStore } from '$lib/stores/settings.svelte';
	import * as v2Service from '$lib/services/dashboardV2';
	import * as trackerService from '$lib/services/trackers';
	import { isTauri } from '$lib/services/tauri';
	import type { BackupEntryV2 } from '$lib/types/dashboardV2';
	import type {
		AskTrackerRecord,
		DbDomainCounts,
		DbMetadataAndChangelog
	} from '$lib/types/trackers';

	interface Props {
		onMessage?: (msg: string) => void;
	}

	let { onMessage }: Props = $props();

	const settings = getSettingsStore();
	const dbPath = $derived(settings.current.db_path || '~/.yarvis/yarvis.db');
	const docsDir = $derived(settings.current.managed_docs_dir || '~/.yarvis/docs');

	let configJsonPath = $state('~/.yarvis/config-backup.json');
	let selectedTrackerSlug = $state('oli');
	let trackers = $state<AskTrackerRecord[]>([]);
	let trackerJsonPath = $state('~/.yarvis/oli-backup.json');
	let backups = $state<BackupEntryV2[]>([]);
	let counts = $state<DbDomainCounts | null>(null);
	let dbMeta = $state<DbMetadataAndChangelog | null>(null);
	let showChangelog = $state(false);
	let busy = $state(false);
	let confirmResetBriefings = $state(false);
	let confirmResetTracker = $state(false);
	let confirmRestorePath = $state<string | null>(null);
	let statusText = $state('');
	let errorText = $state('');

	function setStatus(msg: string) {
		errorText = '';
		statusText = msg;
		onMessage?.(msg);
	}

	function setError(err: string) {
		statusText = '';
		errorText = err;
	}

	async function refreshMeta() {
		if (!isTauri()) return;
		try {
			const [b, c, t, m] = await Promise.all([
				v2Service.listBackups(dbPath),
				trackerService.getDbDomainCounts(dbPath),
				trackerService.listAskTrackers(dbPath, false),
				trackerService.getDbMetadataAndChangelog(dbPath, 25)
			]);
			backups = b;
			counts = c;
			trackers = t;
			dbMeta = m;
		} catch (e) {
			setError(String(e));
		}
	}

	onMount(() => {
		void refreshMeta();
	});

	$effect(() => {
		void dbPath;
		void refreshMeta();
	});

	function fmtBytes(n: number): string {
		if (n >= 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(2)} MB`;
		if (n >= 1024) return `${(n / 1024).toFixed(1)} KB`;
		return `${n} B`;
	}

	async function handleCreateBackup() {
		busy = true;
		try {
			const rep = await v2Service.backupDb(dbPath, null);
			await refreshMeta();
			setStatus(
				`Created WAL-safe full SQLite backup at ${rep.backup_path} (${fmtBytes(rep.size_bytes)}, schema v${rep.schema_version ?? dbMeta?.latest_schema_version ?? '?'}).`
			);
		} catch (e) {
			setError(String(e));
		} finally {
			busy = false;
		}
	}

	async function handleRestore(path: string) {
		busy = true;
		try {
			const rep = await v2Service.restoreDb(dbPath, path);
			confirmRestorePath = null;
			await refreshMeta();
			const migNote =
				rep.migrated_steps && rep.migrated_steps > 0
					? `forward-migrated v${rep.from_schema_version} → v${rep.schema_version}`
					: `schema v${rep.schema_version}`;
			setStatus(
				`Restored full database from ${rep.restored_from} (${migNote}, FTS5 rebuilt). Safety snapshot: ${rep.safety_backup_path ?? 'none'}.`
			);
		} catch (e) {
			setError(String(e));
		} finally {
			busy = false;
		}
	}

	async function handleExportConfig() {
		busy = true;
		try {
			const rep = await v2Service.exportConfigJson(dbPath, docsDir, configJsonPath.trim());
			setStatus(
				`Exported config to ${rep.export_path} (${rep.watchlist_count} watchlist, ${rep.vip_channels_count} VIP Slack, ${rep.tags_count} tags).`
			);
		} catch (e) {
			setError(String(e));
		} finally {
			busy = false;
		}
	}

	async function handleImportConfig() {
		busy = true;
		try {
			const rep = await v2Service.importConfigJson(dbPath, docsDir, configJsonPath.trim());
			await refreshMeta();
			setStatus(
				`Imported config from ${rep.source_path} (${rep.watchlist_imported} watchlist, ${rep.vip_channels_imported} VIP Slack, ${rep.tags_imported} tags).`
			);
		} catch (e) {
			setError(String(e));
		} finally {
			busy = false;
		}
	}

	async function handleExportTracker() {
		busy = true;
		try {
			const rep = await trackerService.exportTrackerJson(
				dbPath,
				trackerJsonPath.trim(),
				selectedTrackerSlug
			);
			setStatus(
				`Exported tracker "${rep.tracker_slug}" to ${rep.export_path} (${rep.asks_count} asks, ${rep.updates_count} updates, ${rep.people_count} people, ${rep.runs_count} runs).`
			);
		} catch (e) {
			setError(String(e));
		} finally {
			busy = false;
		}
	}

	async function handleImportTracker(source: string) {
		busy = true;
		try {
			const rep = await trackerService.importTrackerJson(
				dbPath,
				source.trim(),
				selectedTrackerSlug
			);
			await refreshMeta();
			setStatus(
				`Imported tracker "${rep.tracker_slug}" from ${rep.source_dir}: ${rep.asks_imported} asks, ${rep.updates_imported} updates, ${rep.people_imported} people, ${rep.runs_imported} runs.`
			);
		} catch (e) {
			setError(String(e));
		} finally {
			busy = false;
		}
	}

	async function handleResetBriefings() {
		busy = true;
		try {
			const rep = await v2Service.resetBriefingData(dbPath);
			confirmResetBriefings = false;
			await refreshMeta();
			setStatus(
				`Reset daily briefing data (${rep.days_deleted} days, ${rep.actions_deleted} actions, ${rep.questions_deleted} questions cleared). Preserved Watchlist, VIP Slack, Ask Trackers, Feedback & Claude Instructions.`
			);
		} catch (e) {
			setError(String(e));
		} finally {
			busy = false;
		}
	}

	async function handleResetTracker() {
		busy = true;
		try {
			const rep = await trackerService.resetTrackerData(dbPath, selectedTrackerSlug);
			confirmResetTracker = false;
			await refreshMeta();
			setStatus(
				`Reset tracker "${selectedTrackerSlug}" data (${rep.asks_deleted} asks, ${rep.updates_deleted} updates, ${rep.runs_deleted} runs cleared). Other trackers, Briefings & Yarvis config preserved.`
			);
		} catch (e) {
			setError(String(e));
		} finally {
			busy = false;
		}
	}
</script>

<section
	id="maintenance"
	class="bg-base-200/40 rounded-lg p-5 flex flex-col gap-4 border border-base-content/5"
>
	<div class="flex items-center justify-between gap-2 flex-wrap">
		<div class="flex items-center gap-2 flex-wrap">
			<Database class="w-4 h-4 text-primary" />
			<h2 class="text-sm font-semibold text-base-content">Database &amp; Maintenance</h2>
			{#if dbMeta}
				<span class="badge badge-xs badge-primary badge-soft font-mono">
					schema v{dbMeta.metadata.schema_version ?? dbMeta.latest_schema_version}
				</span>
				{#if dbMeta.metadata.app_version}
					<span class="badge badge-xs badge-ghost font-mono">
						app v{dbMeta.metadata.app_version}
					</span>
				{/if}
			{/if}
		</div>
		<span class="text-[11px] font-mono text-base-content/50">{dbPath}</span>
	</div>

	<!-- Domain counts strip -->
	{#if counts}
		<div class="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-6 gap-2">
			{#each [
				['Briefing Days', counts.briefing_days],
				['Tracker Asks', counts.tracker_asks],
				['Watchlist', counts.watchlist_items],
				['VIP Slack', counts.vip_slack_channels],
				['Feedback', counts.feedback_items],
				['Claude Notes', counts.claude_instructions]
			] as [label, val] (label)}
				<div class="rounded-lg bg-base-100/70 border border-base-content/10 px-2.5 py-2 flex flex-col">
					<span class="text-[10px] uppercase tracking-wider text-base-content/45">{label}</span>
					<span class="text-sm font-mono font-semibold text-base-content">{val}</span>
				</div>
			{/each}
		</div>
	{/if}

	<!-- Schema metadata & collapsible changelog -->
	{#if dbMeta}
		<div class="rounded-lg bg-base-100/50 border border-base-content/10 p-3 flex flex-col gap-2">
			<div class="flex items-center justify-between gap-2 flex-wrap text-xs">
				<button
					type="button"
					class="flex items-center gap-1.5 font-semibold text-base-content/85 hover:text-primary cursor-pointer"
					onclick={() => (showChangelog = !showChangelog)}
				>
					{#if showChangelog}
						<ChevronDown class="w-3.5 h-3.5" />
					{:else}
						<ChevronRight class="w-3.5 h-3.5" />
					{/if}
					<History class="w-3.5 h-3.5 text-secondary" />
					<span>Schema Metadata &amp; Migration Changelog ({dbMeta.changelog.length})</span>
				</button>
				<div class="flex items-center gap-2 text-[11px] font-mono text-base-content/55 flex-wrap">
					<span>dashboard v{dbMeta.metadata['domain_version.dashboard'] ?? '?'}</span>
					<span>· trackers v{dbMeta.metadata['domain_version.trackers'] ?? '?'}</span>
					<span>· feedback v{dbMeta.metadata['domain_version.feedback'] ?? '?'}</span>
				</div>
			</div>

			{#if showChangelog}
				<div class="flex flex-col gap-1.5 pt-2 border-t border-base-content/10 max-h-48 overflow-y-auto text-[11px]">
					{#each dbMeta.changelog as entry (entry.id)}
						<div class="rounded bg-base-200/55 px-2.5 py-1.5 flex items-start justify-between gap-2">
							<div class="min-w-0">
								<div class="flex items-center gap-1.5 flex-wrap font-mono">
									<span class="badge badge-xs badge-primary badge-soft">v{entry.schema_version}</span>
									<span class="badge badge-xs badge-ghost">{entry.event_kind}</span>
									<span class="text-base-content/55">{entry.domain} · app {entry.app_version}</span>
								</div>
								<div class="text-base-content/80 mt-0.5">{entry.summary}</div>
							</div>
							<span class="font-mono text-[10px] text-base-content/45 shrink-0">
								{entry.applied_at.slice(0, 16).replace('T', ' ')}Z
							</span>
						</div>
					{/each}
				</div>
			{/if}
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

	<!-- 1. Full WAL-Safe SQLite Backup & Restore -->
	<div class="rounded-lg bg-base-100/50 border border-base-content/10 p-3.5 flex flex-col gap-2.5">
		<div class="flex items-center justify-between gap-2 flex-wrap">
			<div>
				<div class="text-xs font-semibold text-base-content flex items-center gap-1.5">
					<HardDrive class="w-3.5 h-3.5 text-info" />
					<span>Full Database Backup &amp; Forward-Migrating Restore (VACUUM INTO)</span>
				</div>
				<p class="text-[11px] text-base-content/55 mt-0.5">
					Atomically backs up everything — Briefings, Ask Trackers, Watchlist, VIP Slack, Feedback &amp; Claude Instructions. Restore automatically snapshots the live DB first, runs any pending forward migrations, and rebuilds FTS5 search.
				</p>
			</div>
			<button
				type="button"
				class="btn btn-xs btn-primary gap-1.5"
				disabled={busy}
				onclick={() => void handleCreateBackup()}
			>
				<HardDrive class="w-3 h-3" />
				<span>Create Backup</span>
			</button>
		</div>

		{#if backups.length > 0}
			<div class="flex flex-col gap-1.5 max-h-48 overflow-y-auto">
				{#each backups as b (b.path)}
					{@const latestV = dbMeta?.latest_schema_version ?? 14}
					{@const tooNew = b.schema_version != null && b.schema_version > latestV}
					{@const willMigrate = b.schema_version != null && b.schema_version < latestV}
					<div class="rounded-md bg-base-200/60 border border-base-content/10 px-2.5 py-1.5 flex items-center justify-between gap-2 text-xs">
						<div class="min-w-0">
							<div class="flex items-center gap-1.5 flex-wrap">
								<span class="font-mono text-base-content/90 truncate">{b.filename}</span>
								{#if b.schema_version != null}
									<span
										class="badge badge-xs font-mono {tooNew
											? 'badge-error'
											: willMigrate
												? 'badge-warning badge-soft'
												: 'badge-ghost'}"
									>
										v{b.schema_version}{b.app_version ? ` · ${b.app_version}` : ''}
									</span>
								{/if}
							</div>
							<div class="text-[10px] font-mono text-base-content/45">
								{b.modified_at} · {fmtBytes(b.size_bytes)}
								{#if willMigrate}· auto-migrates to v{latestV}{/if}
								{#if tooNew}· requires newer Yarvis{/if}
							</div>
						</div>
						{#if confirmRestorePath === b.path}
							<div class="flex items-center gap-1 shrink-0">
								<button
									type="button"
									class="btn btn-xs btn-warning"
									disabled={busy || tooNew}
									onclick={() => void handleRestore(b.path)}
								>
									Confirm Restore
								</button>
								<button
									type="button"
									class="btn btn-xs btn-ghost"
									onclick={() => (confirmRestorePath = null)}
								>
									Cancel
								</button>
							</div>
						{:else}
							<button
								type="button"
								class="btn btn-xs btn-ghost border border-base-content/10 gap-1 shrink-0"
								disabled={busy || tooNew}
								onclick={() => (confirmRestorePath = b.path)}
							>
								<RotateCcw class="w-3 h-3" />
								<span>Restore</span>
							</button>
						{/if}
					</div>
				{/each}
			</div>
		{:else}
			<p class="text-[11px] text-base-content/45">No backups in ~/.yarvis/backups/ yet.</p>
		{/if}
	</div>

	<!-- 2. Config JSON Export / Import -->
	<div class="rounded-lg bg-base-100/50 border border-base-content/10 p-3.5 flex flex-col gap-2">
		<div class="text-xs font-semibold text-base-content">Briefing Config JSON Export / Import</div>
		<div class="flex items-center gap-2 flex-wrap">
			<input
				type="text"
				class="input input-xs input-bordered font-mono flex-1 min-w-[220px]"
				bind:value={configJsonPath}
			/>
			<button
				type="button"
				class="btn btn-xs btn-outline gap-1"
				disabled={busy}
				onclick={() => void handleExportConfig()}
			>
				<Download class="w-3 h-3" />
				<span>Export</span>
			</button>
			<button
				type="button"
				class="btn btn-xs btn-outline gap-1"
				disabled={busy}
				onclick={() => void handleImportConfig()}
			>
				<Upload class="w-3 h-3" />
				<span>Import</span>
			</button>
		</div>
	</div>

	<!-- 3. Ask Tracker Export / Import -->
	<div class="rounded-lg bg-base-100/50 border border-base-content/10 p-3.5 flex flex-col gap-2.5">
		<div class="flex items-center justify-between gap-2 flex-wrap">
			<div class="text-xs font-semibold text-base-content flex items-center gap-1.5">
				<Target class="w-3.5 h-3.5 text-secondary" />
				<span>Ask Tracker JSON Export / Import</span>
			</div>
			<label class="flex items-center gap-1.5 text-xs">
				<span class="text-base-content/55">Tracker:</span>
				<select
					class="select select-xs select-bordered font-mono"
					bind:value={selectedTrackerSlug}
					onchange={() => (trackerJsonPath = `~/.yarvis/${selectedTrackerSlug}-backup.json`)}
				>
					{#each trackers as tr (tr.slug)}
						<option value={tr.slug}>{tr.display_name} ({tr.ask_count})</option>
					{/each}
					{#if trackers.length === 0}
						<option value="oli">Oli Tracker</option>
					{/if}
				</select>
			</label>
		</div>
		<div class="flex items-center gap-2 flex-wrap">
			<input
				type="text"
				class="input input-xs input-bordered font-mono flex-1 min-w-[220px]"
				bind:value={trackerJsonPath}
			/>
			<button
				type="button"
				class="btn btn-xs btn-outline gap-1"
				disabled={busy}
				onclick={() => void handleExportTracker()}
			>
				<Download class="w-3 h-3" />
				<span>Export</span>
			</button>
			<button
				type="button"
				class="btn btn-xs btn-outline gap-1"
				disabled={busy}
				onclick={() => void handleImportTracker(trackerJsonPath)}
			>
				<Upload class="w-3 h-3" />
				<span>Import</span>
			</button>
		</div>
	</div>

	<!-- 4. Scoped Reset Daily Briefing Data -->
	<div class="rounded-lg bg-error/5 border border-error/20 p-3.5 flex items-center justify-between gap-3 flex-wrap">
		<div>
			<div class="text-xs font-semibold text-error flex items-center gap-1.5">
				<AlertTriangle class="w-3.5 h-3.5" />
				<span>Reset Daily Briefing Data (Keep Config &amp; Ask Trackers)</span>
			</div>
			<p class="text-[11px] text-base-content/60 mt-0.5">
				Deletes daily briefings, events, emails, Slack, intel, topic updates, actions &amp; questions. Preserves Watchlist, VIP Slack, Rules, Ask Trackers, Feedback Backlog &amp; Claude Instructions.
			</p>
		</div>
		{#if confirmResetBriefings}
			<div class="flex items-center gap-1.5 shrink-0">
				<button
					type="button"
					class="btn btn-xs btn-error"
					disabled={busy}
					onclick={() => void handleResetBriefings()}
				>
					Confirm Reset
				</button>
				<button
					type="button"
					class="btn btn-xs btn-ghost"
					onclick={() => (confirmResetBriefings = false)}
				>
					Cancel
				</button>
			</div>
		{:else}
			<button
				type="button"
				class="btn btn-xs btn-outline btn-error gap-1 shrink-0"
				disabled={busy}
				onclick={() => (confirmResetBriefings = true)}
			>
				<Trash2 class="w-3 h-3" />
				<span>Reset Briefing Data</span>
			</button>
		{/if}
	</div>

	<!-- 5. Scoped Reset Selected Ask Tracker Data -->
	<div class="rounded-lg bg-error/5 border border-error/20 p-3.5 flex items-center justify-between gap-3 flex-wrap">
		<div>
			<div class="text-xs font-semibold text-error flex items-center gap-1.5">
				<AlertTriangle class="w-3.5 h-3.5" />
				<span>Reset Selected Ask Tracker ({selectedTrackerSlug})</span>
			</div>
			<p class="text-[11px] text-base-content/60 mt-0.5">
				Deletes asks, triage flags/notes, updates &amp; refresh runs for <strong>{selectedTrackerSlug}</strong> only. Preserves all other trackers, shared People directory, Daily Briefings, Watchlist &amp; Config.
			</p>
		</div>
		{#if confirmResetTracker}
			<div class="flex items-center gap-1.5 shrink-0">
				<button
					type="button"
					class="btn btn-xs btn-error"
					disabled={busy}
					onclick={() => void handleResetTracker()}
				>
					Confirm Reset ({selectedTrackerSlug})
				</button>
				<button
					type="button"
					class="btn btn-xs btn-ghost"
					onclick={() => (confirmResetTracker = false)}
				>
					Cancel
				</button>
			</div>
		{:else}
			<button
				type="button"
				class="btn btn-xs btn-outline btn-error gap-1 shrink-0"
				disabled={busy}
				onclick={() => (confirmResetTracker = true)}
			>
				<Trash2 class="w-3 h-3" />
				<span>Reset {selectedTrackerSlug}</span>
			</button>
		{/if}
	</div>
</section>
