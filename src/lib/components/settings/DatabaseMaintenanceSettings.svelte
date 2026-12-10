<script lang="ts">
	import { onMount } from 'svelte';
	import {
		AlertTriangle,
		Archive,
		ChevronDown,
		ChevronRight,
		Database,
		Download,
		HardDrive,
		History,
		Lock,
		RotateCcw,
		Sparkles,
		Target,
		Trash2,
		Upload
	} from 'lucide-svelte';
	import { getSettingsStore } from '$lib/stores/settings.svelte';
	import * as v2Service from '$lib/services/dashboardV2';
	import * as trackerService from '$lib/services/trackers';
	import { isTauri } from '$lib/services/tauri';
	import type { BackupEntryV2, BackupMaintenanceReportV2 } from '$lib/types/dashboardV2';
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
	let confirmDeletePath = $state<string | null>(null);
	let compressKeptInMaintenance = $state(true);
	let maintenancePreview = $state<BackupMaintenanceReportV2 | null>(null);
	let statusText = $state('');
	let errorText = $state('');

	const totalBackupBytes = $derived(backups.reduce((sum, b) => sum + b.size_bytes, 0));
	const uncompressedUnlockedCount = $derived(
		backups.filter((b) => !b.compressed && !b.locked).length
	);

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
			const compress = settings.current.backup_compress_new ?? true;
			const rep = await v2Service.backupDb(dbPath, null, compress);
			maintenancePreview = null;
			await refreshMeta();
			const sizeDetail =
				rep.compressed && rep.uncompressed_size_bytes
					? `${fmtBytes(rep.size_bytes)} gzipped from ${fmtBytes(rep.uncompressed_size_bytes)}`
					: fmtBytes(rep.size_bytes);
			setStatus(
				`Created WAL-safe ${rep.compressed ? 'compressed ' : ''}SQLite backup at ${rep.backup_path} (${sizeDetail}, schema v${rep.schema_version ?? dbMeta?.latest_schema_version ?? '?'}).`
			);
		} catch (e) {
			setError(String(e));
		} finally {
			busy = false;
		}
	}

	async function handleCompressSingle(path: string) {
		busy = true;
		try {
			const rep = await v2Service.compressBackup(dbPath, path);
			maintenancePreview = null;
			await refreshMeta();
			setStatus(
				`Compressed backup to ${rep.compressed_path} (${fmtBytes(rep.size_before_bytes)} → ${fmtBytes(rep.size_after_bytes)}, saved ${fmtBytes(Math.max(0, rep.bytes_saved))}).`
			);
		} catch (e) {
			setError(String(e));
		} finally {
			busy = false;
		}
	}

	async function handleDeleteSingle(path: string) {
		busy = true;
		try {
			const freed = await v2Service.deleteBackup(dbPath, path);
			confirmDeletePath = null;
			maintenancePreview = null;
			await refreshMeta();
			setStatus(`Deleted backup (${fmtBytes(freed)} freed).`);
		} catch (e) {
			setError(String(e));
		} finally {
			busy = false;
		}
	}

	function retentionPolicy() {
		return {
			keepDaily: Math.max(0, Number(settings.current.backup_keep_daily ?? 7) || 0),
			keepWeekly: Math.max(0, Number(settings.current.backup_keep_weekly ?? 4) || 0),
			keepMonthly: Math.max(0, Number(settings.current.backup_keep_monthly ?? 6) || 0),
			compressKept: compressKeptInMaintenance
		};
	}

	async function handlePreviewMaintenance() {
		busy = true;
		try {
			const rep = await v2Service.runBackupMaintenance(dbPath, {
				...retentionPolicy(),
				dryRun: true
			});
			maintenancePreview = rep;
			errorText = '';
		} catch (e) {
			setError(String(e));
		} finally {
			busy = false;
		}
	}

	async function handleApplyMaintenance() {
		busy = true;
		try {
			await settings.save();
			const rep = await v2Service.runBackupMaintenance(dbPath, {
				...retentionPolicy(),
				dryRun: false
			});
			maintenancePreview = null;
			await refreshMeta();
			setStatus(
				`Backup cleanup complete: compressed ${rep.compressed_count}, deleted ${rep.deleted_count}, kept ${rep.kept_count} (${fmtBytes(Math.max(0, rep.bytes_saved))} reclaimed).`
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

	<!-- 1. Full WAL-Safe SQLite Backup, Compression & Retention -->
	<div class="rounded-lg bg-base-100/50 border border-base-content/10 p-3.5 flex flex-col gap-3">
		<div class="flex items-center justify-between gap-2 flex-wrap">
			<div>
				<div class="text-xs font-semibold text-base-content flex items-center gap-1.5 flex-wrap">
					<HardDrive class="w-3.5 h-3.5 text-info" />
					<span>Full Database Backup, Compression &amp; Retention</span>
					{#if backups.length > 0}
						<span class="badge badge-xs badge-ghost font-mono">
							{backups.length} files · {fmtBytes(totalBackupBytes)}
						</span>
					{/if}
				</div>
				<p class="text-[11px] text-base-content/55 mt-0.5">
					Atomically backs up everything via <code class="font-mono">VACUUM INTO</code> (gzip <code class="font-mono">.db.gz</code> saves ~68%). Restore accepts both <code class="font-mono">.db</code> and <code class="font-mono">.db.gz</code>, snapshots live data first, runs forward migrations, and rebuilds FTS5.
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

		<!-- Compression & GFS retention policy controls -->
		<div class="rounded-md bg-base-200/45 border border-base-content/10 p-2.5 flex flex-col gap-2">
			<div class="flex items-center justify-between gap-3 flex-wrap">
				<label class="flex items-center gap-2 text-xs cursor-pointer">
					<input
						type="checkbox"
						class="toggle toggle-xs toggle-primary"
						checked={settings.current.backup_compress_new ?? true}
						onchange={(e) => {
							settings.update({ backup_compress_new: e.currentTarget.checked });
							void settings.save();
						}}
					/>
					<span class="text-base-content/85">Compress new backups (<code class="font-mono text-[11px]">.db.gz</code>)</span>
				</label>
				{#if uncompressedUnlockedCount > 0}
					<span class="text-[11px] text-info font-mono">
						{uncompressedUnlockedCount} uncompressed backup{uncompressedUnlockedCount === 1 ? '' : 's'}
					</span>
				{/if}
			</div>

			<div class="flex items-end justify-between gap-2 flex-wrap pt-1.5 border-t border-base-content/10">
				<div class="flex items-end gap-2.5 flex-wrap">
					<label class="flex flex-col gap-0.5">
						<span class="text-[10px] uppercase tracking-wider text-base-content/50">Keep daily</span>
						<input
							type="number"
							min="0"
							max="365"
							class="input input-xs input-bordered font-mono w-16"
							value={settings.current.backup_keep_daily ?? 7}
							onchange={(e) => {
								const v = Math.max(0, Number(e.currentTarget.value) || 0);
								settings.update({ backup_keep_daily: v });
								maintenancePreview = null;
							}}
						/>
					</label>
					<label class="flex flex-col gap-0.5">
						<span class="text-[10px] uppercase tracking-wider text-base-content/50">Keep weekly</span>
						<input
							type="number"
							min="0"
							max="104"
							class="input input-xs input-bordered font-mono w-16"
							value={settings.current.backup_keep_weekly ?? 4}
							onchange={(e) => {
								const v = Math.max(0, Number(e.currentTarget.value) || 0);
								settings.update({ backup_keep_weekly: v });
								maintenancePreview = null;
							}}
						/>
					</label>
					<label class="flex flex-col gap-0.5">
						<span class="text-[10px] uppercase tracking-wider text-base-content/50">Keep monthly</span>
						<input
							type="number"
							min="0"
							max="60"
							class="input input-xs input-bordered font-mono w-16"
							value={settings.current.backup_keep_monthly ?? 6}
							onchange={(e) => {
								const v = Math.max(0, Number(e.currentTarget.value) || 0);
								settings.update({ backup_keep_monthly: v });
								maintenancePreview = null;
							}}
						/>
					</label>
					<label class="flex items-center gap-1.5 text-[11px] text-base-content/75 pb-1 cursor-pointer">
						<input
							type="checkbox"
							class="checkbox checkbox-xs checkbox-primary"
							bind:checked={compressKeptInMaintenance}
							onchange={() => (maintenancePreview = null)}
						/>
						<span>Gzip kept <code class="font-mono">.db</code></span>
					</label>
				</div>

				<button
					type="button"
					class="btn btn-xs btn-secondary btn-soft gap-1.5"
					disabled={busy || backups.length === 0}
					onclick={() => void handlePreviewMaintenance()}
				>
					<Sparkles class="w-3 h-3" />
					<span>Compress &amp; Delete…</span>
				</button>
			</div>

			{#if maintenancePreview}
				<div class="rounded-md bg-base-100/80 border border-secondary/30 p-2.5 flex flex-col gap-2 mt-1">
					<div class="flex items-center justify-between gap-2 flex-wrap">
						<div class="text-xs font-medium text-base-content flex items-center gap-1.5 flex-wrap">
							<span>Dry-Run Plan:</span>
							<span class="badge badge-xs badge-info badge-soft font-mono">
								{maintenancePreview.compressed_count} compress
							</span>
							<span class="badge badge-xs badge-error badge-soft font-mono">
								{maintenancePreview.deleted_count} delete
							</span>
							<span class="badge badge-xs badge-ghost font-mono">
								{maintenancePreview.kept_count} keep
							</span>
							{#if maintenancePreview.locked_count > 0}
								<span class="badge badge-xs badge-warning badge-soft font-mono">
									{maintenancePreview.locked_count} locked
								</span>
							{/if}
							<span class="text-[11px] font-mono text-success">
								~{fmtBytes(Math.max(0, maintenancePreview.bytes_saved))} saved
							</span>
						</div>
						<div class="flex items-center gap-1.5">
							<button
								type="button"
								class="btn btn-xs btn-warning gap-1"
								disabled={busy || (maintenancePreview.compressed_count === 0 && maintenancePreview.deleted_count === 0)}
								onclick={() => void handleApplyMaintenance()}
							>
								<Archive class="w-3 h-3" />
								<span>Apply Compress &amp; Delete</span>
							</button>
							<button
								type="button"
								class="btn btn-xs btn-ghost"
								onclick={() => (maintenancePreview = null)}
							>
								Cancel
							</button>
						</div>
					</div>
					{#if maintenancePreview.compressed_count === 0 && maintenancePreview.deleted_count === 0}
						<p class="text-[11px] text-base-content/55">
							Nothing to compress or delete under the current daily/weekly/monthly policy.
						</p>
					{:else}
						<div class="flex flex-col gap-1 max-h-40 overflow-y-auto text-[11px]">
							{#each maintenancePreview.items as item (item.path)}
								<div class="flex items-center justify-between gap-2 px-2 py-1 rounded bg-base-200/50">
									<div class="flex items-center gap-1.5 min-w-0">
										<span
											class="badge badge-xs font-mono shrink-0 {item.action === 'delete'
												? 'badge-error'
												: item.action === 'compress'
													? 'badge-info'
													: 'badge-ghost'}"
										>
											{item.action}
										</span>
										<span class="font-mono truncate text-base-content/85">{item.filename}</span>
									</div>
									<div class="flex items-center gap-1.5 shrink-0 font-mono text-[10px] text-base-content/50">
										<span>{item.reasons.join(', ')}</span>
										<span>· {fmtBytes(item.size_bytes)}</span>
									</div>
								</div>
							{/each}
						</div>
					{/if}
				</div>
			{/if}
		</div>

		{#if backups.length > 0}
			<div class="flex flex-col gap-1.5 max-h-60 overflow-y-auto">
				{#each backups as b (b.path)}
					{@const latestV = dbMeta?.latest_schema_version ?? 15}
					{@const tooNew = b.schema_version != null && b.schema_version > latestV}
					{@const willMigrate = b.schema_version != null && b.schema_version < latestV}
					<div class="rounded-md bg-base-200/60 border border-base-content/10 px-2.5 py-1.5 flex items-center justify-between gap-2 text-xs">
						<div class="min-w-0">
							<div class="flex items-center gap-1.5 flex-wrap">
								<span class="font-mono text-base-content/90 truncate">{b.filename}</span>
								{#if b.compressed}
									<span class="badge badge-xs badge-info badge-soft font-mono">gz</span>
								{/if}
								{#if b.locked}
									<span class="badge badge-xs badge-warning badge-soft font-mono gap-0.5">
										<Lock class="w-2.5 h-2.5" />
										locked
									</span>
								{/if}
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
						<div class="flex items-center gap-1 shrink-0">
							{#if confirmRestorePath === b.path}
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
							{:else if confirmDeletePath === b.path}
								<button
									type="button"
									class="btn btn-xs btn-error"
									disabled={busy}
									onclick={() => void handleDeleteSingle(b.path)}
								>
									Confirm Delete
								</button>
								<button
									type="button"
									class="btn btn-xs btn-ghost"
									onclick={() => (confirmDeletePath = null)}
								>
									Cancel
								</button>
							{:else}
								{#if !b.compressed && !b.locked}
									<button
										type="button"
										class="btn btn-xs btn-ghost border border-base-content/10 gap-1"
										title="Compress to .db.gz"
										disabled={busy}
										onclick={() => void handleCompressSingle(b.path)}
									>
										<Archive class="w-3 h-3" />
										<span>Gzip</span>
									</button>
								{/if}
								<button
									type="button"
									class="btn btn-xs btn-ghost border border-base-content/10 gap-1"
									disabled={busy || tooNew}
									onclick={() => {
										confirmDeletePath = null;
										confirmRestorePath = b.path;
									}}
								>
									<RotateCcw class="w-3 h-3" />
									<span>Restore</span>
								</button>
								{#if !b.locked}
									<button
										type="button"
										class="btn btn-xs btn-ghost text-error/75 hover:text-error px-1.5"
										title="Delete backup"
										disabled={busy}
										onclick={() => {
											confirmRestorePath = null;
											confirmDeletePath = b.path;
										}}
									>
										<Trash2 class="w-3 h-3" />
									</button>
								{/if}
							{/if}
						</div>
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
