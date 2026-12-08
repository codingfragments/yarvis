<script lang="ts">
	import { onMount } from 'svelte';
	import { Edit3, Home, Plus, Save, Target, Trash2, X } from 'lucide-svelte';
	import { getSettingsStore } from '$lib/stores/settings.svelte';
	import * as trackerService from '$lib/services/trackers';
	import { isTauri } from '$lib/services/tauri';
	import type { AskTrackerRecord, UpsertAskTrackerInput } from '$lib/types/trackers';

	interface Props {
		onMessage?: (msg: string) => void;
	}

	let { onMessage }: Props = $props();

	const settings = getSettingsStore();
	const dbPath = $derived(settings.current.db_path || '~/.yarvis/yarvis.db');

	const ACCENT_PRESETS = [
		{ label: 'Red', hex: '#ed8796' },
		{ label: 'Blue', hex: '#8aadf4' },
		{ label: 'Mauve', hex: '#c6a0f6' },
		{ label: 'Teal', hex: '#8bd5ca' },
		{ label: 'Peach', hex: '#f5a97f' },
		{ label: 'Yellow', hex: '#eed49f' },
		{ label: 'Green', hex: '#a6da95' },
		{ label: 'Pink', hex: '#f5bde6' }
	];

	let trackers = $state<AskTrackerRecord[]>([]);
	let loading = $state(false);
	let saving = $state(false);
	let errorText = $state('');

	// Editor form state (null = closed)
	let editingSlug = $state<string | null>(null);
	let isNew = $state(false);
	let formSlug = $state('');
	let formDisplayName = $state('');
	let formPersonName = $state('');
	let formRoleLabel = $state('');
	let formEmail = $state('');
	let formSlackId = $state('');
	let formAliases = $state('');
	let formExcludeNames = $state('');
	let formAccent = $state('#8aadf4');
	let formShowOnHome = $state(true);
	let formActive = $state(true);
	let formSortOrder = $state(100);
	let confirmDeleteSlug = $state<string | null>(null);

	async function loadTrackers() {
		if (!isTauri()) return;
		loading = true;
		errorText = '';
		try {
			trackers = await trackerService.listAskTrackers(dbPath, false);
		} catch (e) {
			errorText = String(e);
		} finally {
			loading = false;
		}
	}

	onMount(() => {
		void loadTrackers();
	});

	$effect(() => {
		void dbPath;
		void loadTrackers();
	});

	function openEdit(tr: AskTrackerRecord) {
		isNew = false;
		editingSlug = tr.slug;
		formSlug = tr.slug;
		formDisplayName = tr.display_name;
		formPersonName = tr.person_name;
		formRoleLabel = tr.role_label;
		formEmail = tr.email;
		formSlackId = tr.slack_user_id;
		formAliases = tr.aliases.join(', ');
		formExcludeNames = tr.exclude_names.join(', ');
		formAccent = tr.accent_color || '#8aadf4';
		formShowOnHome = tr.show_on_home;
		formActive = tr.active;
		formSortOrder = tr.sort_order;
	}

	function openAdd() {
		isNew = true;
		editingSlug = '__new__';
		formSlug = '';
		formDisplayName = '';
		formPersonName = '';
		formRoleLabel = '';
		formEmail = '';
		formSlackId = '';
		formAliases = '';
		formExcludeNames = '';
		formAccent = '#f5a97f';
		formShowOnHome = true;
		formActive = true;
		formSortOrder = (trackers.length + 1) * 10;
	}

	function closeEditor() {
		editingSlug = null;
		isNew = false;
	}

	function splitCsv(raw: string): string[] {
		return raw
			.split(',')
			.map((s) => s.trim())
			.filter(Boolean);
	}

	async function handleSave() {
		if (!formDisplayName.trim() || !formPersonName.trim()) {
			errorText = 'Display Name and Full Person Name are required.';
			return;
		}
		const slug = (formSlug.trim() || formPersonName.trim().split(/\s+/)[0]).toLowerCase();
		saving = true;
		errorText = '';
		try {
			const input: UpsertAskTrackerInput = {
				slug,
				display_name: formDisplayName.trim(),
				person_name: formPersonName.trim(),
				role_label: formRoleLabel.trim(),
				email: formEmail.trim(),
				slack_user_id: formSlackId.trim(),
				aliases: splitCsv(formAliases),
				exclude_names: splitCsv(formExcludeNames),
				accent_color: formAccent,
				show_on_home: formShowOnHome,
				sort_order: Number(formSortOrder) || 100,
				active: formActive
			};
			await trackerService.upsertAskTracker(dbPath, input);
			closeEditor();
			await loadTrackers();
			onMessage?.(`Saved ask tracker "${input.display_name}"`);
		} catch (e) {
			errorText = String(e);
		} finally {
			saving = false;
		}
	}

	async function toggleQuickFlag(tr: AskTrackerRecord, field: 'show_on_home' | 'active') {
		saving = true;
		errorText = '';
		try {
			await trackerService.upsertAskTracker(dbPath, {
				slug: tr.slug,
				display_name: tr.display_name,
				person_name: tr.person_name,
				role_label: tr.role_label,
				email: tr.email,
				slack_user_id: tr.slack_user_id,
				aliases: tr.aliases,
				exclude_names: tr.exclude_names,
				accent_color: tr.accent_color,
				show_on_home: field === 'show_on_home' ? !tr.show_on_home : tr.show_on_home,
				sort_order: tr.sort_order,
				active: field === 'active' ? !tr.active : tr.active
			});
			await loadTrackers();
			onMessage?.(`Updated ${tr.display_name}`);
		} catch (e) {
			errorText = String(e);
		} finally {
			saving = false;
		}
	}

	async function handleDelete(slug: string) {
		saving = true;
		errorText = '';
		try {
			await trackerService.deleteAskTracker(dbPath, slug);
			confirmDeleteSlug = null;
			await loadTrackers();
			onMessage?.(`Deleted tracker "${slug}"`);
		} catch (e) {
			errorText = String(e);
		} finally {
			saving = false;
		}
	}
</script>

<section
	id="ask-trackers"
	class="bg-base-200/40 rounded-lg p-5 flex flex-col gap-4 border border-base-content/5"
>
	<div class="flex items-center justify-between gap-2 flex-wrap">
		<div>
			<div class="flex items-center gap-2">
				<Target class="w-4 h-4 text-secondary" />
				<h2 class="text-sm font-semibold text-base-content">Executive Ask Trackers</h2>
			</div>
			<p class="text-[11px] text-base-content/55 mt-0.5">
				Manage tracked principals (Oli, Bharat, Alexis, Sesh, …). Toggle <strong>Home Tile</strong> to show or hide a dedicated person tile on the Home launcher alongside <strong>All Trackers</strong>.
			</p>
		</div>
		<button
			type="button"
			class="btn btn-xs btn-primary gap-1"
			onclick={openAdd}
			disabled={saving}
		>
			<Plus class="w-3.5 h-3.5" />
			<span>Add Tracker</span>
		</button>
	</div>

	{#if errorText}
		<div class="rounded-lg bg-error/10 border border-error/30 px-3 py-2 text-xs text-error">
			{errorText}
		</div>
	{/if}

	<!-- Tracker list -->
	<div class="flex flex-col gap-2">
		{#each trackers as tr (tr.slug)}
			<div
				class="rounded-lg bg-base-100/60 border border-base-content/10 px-3 py-2.5 flex items-center justify-between gap-3 flex-wrap {!tr.active
					? 'opacity-55'
					: ''}"
			>
				<div class="flex items-center gap-2.5 min-w-0">
					<span
						class="w-3 h-3 rounded-full shrink-0"
						style:background={tr.accent_color || '#8aadf4'}
					></span>
					<div class="min-w-0">
						<div class="flex items-center gap-1.5 flex-wrap">
							<a
								href="/trackers/{tr.slug}"
								class="text-xs font-semibold text-base-content hover:text-primary no-underline"
							>
								{tr.display_name}
							</a>
							{#if tr.role_label}
								<span class="badge badge-xs badge-ghost font-mono">{tr.role_label}</span>
							{/if}
							<span class="text-[11px] font-mono text-base-content/45">
								{tr.ask_count} asks · {tr.open_count} open
							</span>
						</div>
						<div class="text-[11px] font-mono text-base-content/55 truncate">
							{tr.person_name}
							{#if tr.email} · {tr.email}{/if}
							{#if tr.slack_user_id} · {tr.slack_user_id}{/if}
						</div>
					</div>
				</div>

				<div class="flex items-center gap-2 shrink-0 flex-wrap">
					<label class="flex items-center gap-1 text-[11px] text-base-content/70 cursor-pointer" title="Show dedicated tile on Home launcher">
						<input
							type="checkbox"
							class="toggle toggle-xs toggle-primary"
							checked={tr.show_on_home}
							disabled={saving}
							onchange={() => void toggleQuickFlag(tr, 'show_on_home')}
						/>
						<Home class="w-3 h-3" />
						<span>Home</span>
					</label>

					<label class="flex items-center gap-1 text-[11px] text-base-content/70 cursor-pointer" title="Include in active trackers">
						<input
							type="checkbox"
							class="toggle toggle-xs toggle-success"
							checked={tr.active}
							disabled={saving}
							onchange={() => void toggleQuickFlag(tr, 'active')}
						/>
						<span>Active</span>
					</label>

					<button
						type="button"
						class="btn btn-xs btn-ghost border border-base-content/10 gap-1"
						onclick={() => openEdit(tr)}
					>
						<Edit3 class="w-3 h-3" />
						<span>Edit</span>
					</button>

					{#if tr.slug !== 'oli'}
						{#if confirmDeleteSlug === tr.slug}
							<button
								type="button"
								class="btn btn-xs btn-error"
								disabled={saving}
								onclick={() => void handleDelete(tr.slug)}
							>
								Confirm
							</button>
							<button
								type="button"
								class="btn btn-xs btn-ghost"
								onclick={() => (confirmDeleteSlug = null)}
							>
								Cancel
							</button>
						{:else}
							<button
								type="button"
								class="btn btn-xs btn-ghost text-error/70 hover:text-error"
								title="Delete tracker & its asks"
								onclick={() => (confirmDeleteSlug = tr.slug)}
							>
								<Trash2 class="w-3 h-3" />
							</button>
						{/if}
					{/if}
				</div>
			</div>
		{/each}
		{#if !loading && trackers.length === 0}
			<p class="text-xs text-base-content/45">No ask trackers configured yet.</p>
		{/if}
	</div>

	<!-- Add / Edit Form -->
	{#if editingSlug !== null}
		<div class="rounded-lg bg-base-100/80 border border-primary/30 p-4 flex flex-col gap-3">
			<div class="flex items-center justify-between">
				<span class="text-xs font-semibold text-base-content">
					{isNew ? 'Add Executive Ask Tracker' : `Edit Tracker: ${formDisplayName}`}
				</span>
				<button type="button" class="btn btn-xs btn-ghost btn-square" onclick={closeEditor}>
					<X class="w-3.5 h-3.5" />
				</button>
			</div>

			<div class="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-2.5 text-xs">
				<label class="flex flex-col gap-1">
					<span class="text-[11px] text-base-content/60">Slug (URL &amp; MCP key)</span>
					<input
						type="text"
						class="input input-xs input-bordered font-mono"
						placeholder="e.g. bharat"
						disabled={!isNew}
						bind:value={formSlug}
					/>
				</label>
				<label class="flex flex-col gap-1">
					<span class="text-[11px] text-base-content/60">Display Name</span>
					<input
						type="text"
						class="input input-xs input-bordered"
						placeholder="e.g. Bharat Tracker"
						bind:value={formDisplayName}
					/>
				</label>
				<label class="flex flex-col gap-1">
					<span class="text-[11px] text-base-content/60">Full Person Name</span>
					<input
						type="text"
						class="input input-xs input-bordered"
						placeholder="e.g. Bharat Sajnani"
						bind:value={formPersonName}
					/>
				</label>
				<label class="flex flex-col gap-1">
					<span class="text-[11px] text-base-content/60">Role Label</span>
					<input
						type="text"
						class="input input-xs input-bordered"
						placeholder="CEO, CTO, CorpDev, VPE"
						bind:value={formRoleLabel}
					/>
				</label>
				<label class="flex flex-col gap-1">
					<span class="text-[11px] text-base-content/60">Email (auto-resolved if empty)</span>
					<input
						type="text"
						class="input input-xs input-bordered font-mono"
						placeholder="name@datadoghq.com"
						bind:value={formEmail}
					/>
				</label>
				<label class="flex flex-col gap-1">
					<span class="text-[11px] text-base-content/60">Slack User ID (auto-resolved if empty)</span>
					<input
						type="text"
						class="input input-xs input-bordered font-mono"
						placeholder="U02R6K50W"
						bind:value={formSlackId}
					/>
				</label>
				<label class="flex flex-col gap-1 sm:col-span-2">
					<span class="text-[11px] text-base-content/60">Aliases (comma-separated)</span>
					<input
						type="text"
						class="input input-xs input-bordered"
						placeholder="Oli, Olivier Pomel, Pomel"
						bind:value={formAliases}
					/>
				</label>
				<label class="flex flex-col gap-1">
					<span class="text-[11px] text-base-content/60">Sort Order</span>
					<input
						type="number"
						class="input input-xs input-bordered font-mono"
						bind:value={formSortOrder}
					/>
				</label>
				<label class="flex flex-col gap-1 sm:col-span-3">
					<span class="text-[11px] text-base-content/60">Exclude Namesakes (comma-separated, e.g. Oliver B., Oli G.)</span>
					<input
						type="text"
						class="input input-xs input-bordered"
						placeholder="Oliver B., Oliver F."
						bind:value={formExcludeNames}
					/>
				</label>
			</div>

			<div class="flex items-center justify-between gap-3 flex-wrap pt-1">
				<div class="flex items-center gap-1.5 flex-wrap">
					<span class="text-[11px] text-base-content/60 mr-1">Accent:</span>
					{#each ACCENT_PRESETS as preset (preset.hex)}
						<button
							type="button"
							class="w-5 h-5 rounded-full border-2 transition-transform cursor-pointer {formAccent === preset.hex
								? 'border-base-content scale-110'
								: 'border-transparent opacity-75 hover:opacity-100'}"
							style:background={preset.hex}
							title={preset.label}
							onclick={() => (formAccent = preset.hex)}
						></button>
					{/each}
				</div>

				<div class="flex items-center gap-2">
					<button type="button" class="btn btn-xs btn-ghost" onclick={closeEditor}>
						Cancel
					</button>
					<button
						type="button"
						class="btn btn-xs btn-primary gap-1"
						disabled={saving}
						onclick={() => void handleSave()}
					>
						<Save class="w-3 h-3" />
						<span>{saving ? 'Saving…' : 'Save Tracker'}</span>
					</button>
				</div>
			</div>
		</div>
	{/if}
</section>
