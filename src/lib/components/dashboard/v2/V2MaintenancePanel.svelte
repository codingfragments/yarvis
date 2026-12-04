<script lang="ts">
	import {
		AlertTriangle,
		Database,
		Download,
		HardDrive,
		RotateCcw,
		Trash2,
		Upload
	} from 'lucide-svelte';
	import * as v2Service from '$lib/services/dashboardV2';
	import type { BackupEntryV2 } from '$lib/types/dashboardV2';

	interface Props {
		dbPath: string;
		docsDir: string;
		onStatus: (msg: string) => void;
		onError: (err: string) => void;
		onDataChanged: () => void;
	}

	let { dbPath, docsDir, onStatus, onError, onDataChanged }: Props = $props();

	let configJsonPath = $state('~/.yarvis/config-backup.json');
	let backups = $state<BackupEntryV2[]>([]);
	let busy = $state(false);
	let confirmReset = $state(false);
	let confirmRestorePath = $state<string | null>(null);

	async function loadBackups() {
		try {
			backups = await v2Service.listBackups(dbPath);
		} catch (e) {
			onError(String(e));
		}
	}

	$effect(() => {
		void dbPath;
		void loadBackups();
	});

	async function handleExportConfig() {
		busy = true;
		try {
			const rep = await v2Service.exportConfigJson(dbPath, docsDir, configJsonPath.trim());
			onStatus(
				`Exported config to ${rep.export_path} (${rep.watchlist_count} watchlist, ${rep.vip_channels_count} VIP Slack, ${rep.tags_count} tags).`
			);
		} catch (e) {
			onError(String(e));
		} finally {
			busy = false;
		}
	}

	async function handleImportConfig() {
		busy = true;
		try {
			const rep = await v2Service.importConfigJson(dbPath, docsDir, configJsonPath.trim());
			onDataChanged();
			onStatus(
				`Imported config from ${rep.source_path} (${rep.watchlist_imported} watchlist, ${rep.vip_channels_imported} VIP Slack, ${rep.tags_imported} tags).`
			);
		} catch (e) {
			onError(String(e));
		} finally {
			busy = false;
		}
	}

	async function handleCreateBackup() {
		busy = true;
		try {
			const rep = await v2Service.backupDb(dbPath, null);
			await loadBackups();
			onStatus(`Created WAL-safe SQLite backup at ${rep.backup_path} (${fmtBytes(rep.size_bytes)}).`);
		} catch (e) {
			onError(String(e));
		} finally {
			busy = false;
		}
	}

	async function handleRestore(path: string) {
		busy = true;
		try {
			const rep = await v2Service.restoreDb(dbPath, path);
			confirmRestorePath = null;
			await loadBackups();
			onDataChanged();
			onStatus(
				`Restored DB from ${rep.restored_from} (schema v${rep.schema_version}). Safety backup saved at ${rep.safety_backup_path ?? 'n/a'}.`
			);
		} catch (e) {
			onError(String(e));
		} finally {
			busy = false;
		}
	}

	async function handleResetData() {
		if (!confirmReset) return;
		busy = true;
		try {
			const rep = await v2Service.resetBriefingData(dbPath);
			confirmReset = false;
			onDataChanged();
			onStatus(
				`Cleared all briefing data (${rep.days_deleted} days, ${rep.actions_deleted} actions, ${rep.questions_deleted} questions, ${rep.deep_briefs_deleted} deep briefs). Preserved ${rep.watchlist_preserved} Watchlist items & ${rep.vip_channels_preserved} VIP Slack rules.`
			);
		} catch (e) {
			onError(String(e));
		} finally {
			busy = false;
		}
	}

	function fmtBytes(n: number): string {
		if (n < 1024) return `${n} B`;
		if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
		return `${(n / (1024 * 1024)).toFixed(2)} MB`;
	}
</script>

<div class="flex-1 min-h-0 overflow-y-auto overscroll-contain py-4 flex flex-col gap-4 max-w-4xl">
	<!-- 1. Portable Config Export / Import (JSON) -->
	<section class="rounded-xl bg-base-200/45 border border-base-content/10 p-4 flex flex-col gap-3">
		<div>
			<h2 class="text-xs uppercase tracking-wider font-semibold text-base-content/60 flex items-center gap-1.5">
				<HardDrive class="w-3.5 h-3.5 text-primary" />
				<span>Portable Config Export &amp; Import (JSON)</span>
			</h2>
			<p class="text-xs text-base-content/55 mt-1">
				Exports your entire Watchlist, VIP Slack rules, Lookbacks/Rules, and Tag colors/pins to a
				portable <code>yarvis-config-v1</code> JSON file so you can version or transfer config cleanly.
			</p>
		</div>

		<div class="flex items-center gap-2 flex-wrap">
			<input
				type="text"
				class="input input-xs input-bordered font-mono flex-1 min-w-56"
				bind:value={configJsonPath}
				placeholder="~/.yarvis/config-backup.json"
			/>
			<button
				type="button"
				class="btn btn-xs btn-primary gap-1"
				disabled={busy}
				onclick={() => void handleExportConfig()}
			>
				<Download class="w-3 h-3" />
				<span>Export JSON</span>
			</button>
			<button
				type="button"
				class="btn btn-xs btn-ghost border border-base-content/15 gap-1"
				disabled={busy}
				onclick={() => void handleImportConfig()}
			>
				<Upload class="w-3 h-3" />
				<span>Import JSON</span>
			</button>
		</div>
	</section>

	<!-- 2. Online WAL-Safe SQLite Backup & Restore -->
	<section class="rounded-xl bg-base-200/45 border border-base-content/10 p-4 flex flex-col gap-3">
		<div class="flex items-start justify-between gap-3 flex-wrap">
			<div>
				<h2 class="text-xs uppercase tracking-wider font-semibold text-base-content/60 flex items-center gap-1.5">
					<Database class="w-3.5 h-3.5 text-primary" />
					<span>SQLite Database Backup &amp; Restore</span>
				</h2>
				<p class="text-xs text-base-content/55 mt-1">
					Uses SQLite’s online <code>VACUUM INTO</code> so snapshots are 100% consistent even while
					Yarvis and <code>yarvis mcp</code> are active. Restoring automatically takes a pre-restore
					safety snapshot first.
				</p>
			</div>

			<button
				type="button"
				class="btn btn-xs btn-primary gap-1 shrink-0"
				disabled={busy}
				onclick={() => void handleCreateBackup()}
			>
				<Database class="w-3 h-3" />
				<span>Create Backup Now</span>
			</button>
		</div>

		{#if backups.length === 0}
			<div class="rounded-lg bg-base-200/50 border border-base-content/10 px-3 py-3 text-xs text-base-content/50">
				No backups in <code>~/.yarvis/backups/</code> yet.
			</div>
		{:else}
			<div class="flex flex-col gap-1.5">
				{#each backups as b (b.path)}
					<div
						class="rounded-lg bg-base-200/60 border border-base-content/10 px-3 py-2 flex items-center justify-between gap-3"
					>
						<div class="min-w-0">
							<div class="text-xs font-mono font-medium text-base-content/90 truncate">
								{b.filename}
							</div>
							<div class="text-[11px] font-mono text-base-content/45">
								{b.modified_at} · {fmtBytes(b.size_bytes)}
							</div>
						</div>

						<div class="flex items-center gap-1.5 shrink-0">
							{#if confirmRestorePath === b.path}
								<button
									type="button"
									class="btn btn-xs btn-warning"
									disabled={busy}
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
							{:else}
								<button
									type="button"
									class="btn btn-xs btn-ghost border border-base-content/15 gap-1 text-base-content/75 hover:text-warning"
									disabled={busy}
									onclick={() => (confirmRestorePath = b.path)}
								>
									<RotateCcw class="w-3 h-3" />
									<span>Restore</span>
								</button>
							{/if}
						</div>
					</div>
				{/each}
			</div>
		{/if}
	</section>

	<!-- 3. Reset Briefing Data (Keep Config Intact) -->
	<section class="rounded-xl bg-error/8 border border-error/30 p-4 flex flex-col gap-3">
		<div>
			<h2 class="text-xs uppercase tracking-wider font-semibold text-error flex items-center gap-1.5">
				<AlertTriangle class="w-3.5 h-3.5" />
				<span>Reset Briefing Data (Keep Config Intact)</span>
			</h2>
			<p class="text-xs text-base-content/75 mt-1 leading-relaxed">
				Deletes all daily briefings, calendar events, emails, Slack digests, deep briefs, actions,
				questions, topic updates, and unlinked ad-hoc tags. <strong>Preserves</strong> your Watchlist
				(Deals/Projects/Topics), VIP Slack channels, Lookbacks &amp; Rules, and Watchlist-linked tags.
			</p>
		</div>

		<div class="flex items-center justify-between gap-3 flex-wrap pt-1">
			<label class="flex items-center gap-2 text-xs text-base-content/80 cursor-pointer select-none">
				<input type="checkbox" class="checkbox checkbox-xs checkbox-error" bind:checked={confirmReset} />
				<span>I understand — delete all briefing data and keep my config</span>
			</label>

			<button
				type="button"
				class="btn btn-xs btn-error gap-1"
				disabled={!confirmReset || busy}
				onclick={() => void handleResetData()}
			>
				<Trash2 class="w-3 h-3" />
				<span>Wipe Briefing Data</span>
			</button>
		</div>
	</section>
</div>
