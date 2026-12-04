<script lang="ts">
	import {
		Check,
		Eye,
		EyeOff,
		Pencil,
		Pin,
		Trash2,
		X
	} from 'lucide-svelte';
	import * as v2Service from '$lib/services/dashboardV2';
	import type { TagRecordV2 } from '$lib/types/dashboardV2';

	const CATPPUCCIN_SWATCHES = [
		'#8aadf4', // blue
		'#a6da95', // green
		'#eed49f', // yellow
		'#f5a97f', // peach
		'#ed8796', // red
		'#c6a0f6', // mauve
		'#8bd5ca', // teal
		'#f5bde6', // pink
		'#91d7e3' // sky
	];

	interface Props {
		dbPath: string;
		onStatus: (msg: string) => void;
		onError: (err: string) => void;
	}

	let { dbPath, onStatus, onError }: Props = $props();

	let tags = $state<TagRecordV2[]>([]);
	let loading = $state(false);
	let nsFilter = $state<'all' | 'deal' | 'topic' | 'person' | 'category' | 'custom'>('all');
	let search = $state('');
	let showArchived = $state(true);

	let editingId = $state<number | null>(null);
	let editLabel = $state('');
	let editColor = $state('');
	let confirmDeleteId = $state<number | null>(null);

	async function loadTags() {
		loading = true;
		try {
			tags = await v2Service.listTags(dbPath, null, true);
		} catch (e) {
			onError(String(e));
		} finally {
			loading = false;
		}
	}

	$effect(() => {
		void dbPath;
		void loadTags();
	});

	const filtered = $derived.by(() => {
		const q = search.trim().toLowerCase();
		return tags.filter((t) => {
			if (!showArchived && t.archived) return false;
			if (nsFilter !== 'all' && t.namespace !== nsFilter) return false;
			if (!q) return true;
			return (
				t.label.toLowerCase().includes(q) ||
				t.slug.toLowerCase().includes(q) ||
				`${t.namespace}:${t.slug}`.toLowerCase().includes(q)
			);
		});
	});

	const hiddenCount = $derived(tags.filter((t) => t.archived).length);

	function startEdit(t: TagRecordV2) {
		editingId = t.id;
		editLabel = t.label;
		editColor = t.color ?? '';
		confirmDeleteId = null;
	}

	async function saveEdit(tagId: number) {
		try {
			await v2Service.updateTag(dbPath, tagId, editLabel.trim(), editColor.trim());
			editingId = null;
			await loadTags();
			onStatus('Updated tag.');
		} catch (e) {
			onError(String(e));
		}
	}

	async function togglePin(t: TagRecordV2) {
		try {
			await v2Service.setTagPinned(dbPath, t.id, !t.pinned);
			await loadTags();
		} catch (e) {
			onError(String(e));
		}
	}

	async function toggleHide(t: TagRecordV2) {
		try {
			await v2Service.setTagArchived(dbPath, t.id, !t.archived);
			await loadTags();
			onStatus(
				t.archived
					? `Unhid ${t.namespace}:${t.slug}.`
					: `Hidden ${t.namespace}:${t.slug} — hidden from UI and ignored by MCP writes.`
			);
		} catch (e) {
			onError(String(e));
		}
	}

	async function confirmDelete(t: TagRecordV2) {
		try {
			await v2Service.deleteTag(dbPath, t.id);
			confirmDeleteId = null;
			await loadTags();
			onStatus(`Deleted tag ${t.namespace}:${t.slug}.`);
		} catch (e) {
			onError(String(e));
		}
	}
</script>

<div class="flex-1 min-h-0 flex flex-col py-4 gap-3 overflow-hidden max-w-5xl">
	<!-- Controls -->
	<div class="shrink-0 flex items-center justify-between gap-2 flex-wrap">
		<div class="join">
			{#each ['all', 'deal', 'topic', 'person', 'category', 'custom'] as ns (ns)}
				<button
					type="button"
					class="btn btn-xs join-item capitalize {nsFilter === ns ? 'btn-neutral' : 'btn-ghost border border-base-content/10'}"
					onclick={() => (nsFilter = ns as typeof nsFilter)}
				>
					{ns}
				</button>
			{/each}
		</div>

		<div class="flex items-center gap-2">
			<input
				type="text"
				class="input input-xs input-bordered w-52 text-xs"
				bind:value={search}
				placeholder="Search tags…"
			/>
			<label class="flex items-center gap-1.5 text-xs text-base-content/70 cursor-pointer select-none">
				<input type="checkbox" class="checkbox checkbox-xs" bind:checked={showArchived} />
				<span>Show hidden ({hiddenCount})</span>
			</label>
		</div>
	</div>

	<p class="shrink-0 text-xs text-base-content/50">
		<strong>Hide</strong> suppresses a tag in the UI and prevents MCP from re-attaching it without
		deleting history. <strong>Delete</strong> permanently removes the tag and its associations.
	</p>

	<!-- Scrollable Tag List -->
	<div class="flex-1 min-h-0 overflow-y-auto overscroll-contain flex flex-col gap-1.5 pr-1">
		{#if loading && tags.length === 0}
			<div class="py-8 text-center text-xs text-base-content/50">Loading tags…</div>
		{:else if filtered.length === 0}
			<div class="py-8 text-center text-xs text-base-content/50">No tags match.</div>
		{:else}
			{#each filtered as t (t.id)}
				<div
					class="rounded-lg border px-3 py-2 flex flex-col gap-2 transition-colors {t.archived
						? 'bg-base-200/25 border-base-content/10 opacity-65'
						: 'bg-base-200/50 border-base-content/10'}"
				>
					{#if editingId === t.id}
						<div class="flex flex-col gap-2">
							<div class="flex items-center gap-2 flex-wrap">
								<span class="font-mono text-xs text-base-content/50">{t.namespace}:{t.slug}</span>
								<input
									type="text"
									class="input input-xs input-bordered flex-1 min-w-40 text-xs"
									bind:value={editLabel}
									placeholder="Display label"
								/>
								<input
									type="text"
									class="input input-xs input-bordered font-mono w-24 text-xs"
									bind:value={editColor}
									placeholder="#8aadf4"
								/>
								<button
									type="button"
									class="btn btn-xs btn-primary gap-1"
									onclick={() => void saveEdit(t.id)}
								>
									<Check class="w-3 h-3" />
									<span>Save</span>
								</button>
								<button
									type="button"
									class="btn btn-xs btn-ghost px-1.5"
									onclick={() => (editingId = null)}
									aria-label="Cancel edit"
								>
									<X class="w-3.5 h-3.5" />
								</button>
							</div>
							<div class="flex items-center gap-1.5 flex-wrap">
								<span class="text-[11px] text-base-content/45">Swatches:</span>
								{#each CATPPUCCIN_SWATCHES as hex}
									<button
										type="button"
										class="w-4 h-4 rounded-full border cursor-pointer {editColor === hex
											? 'border-base-content scale-110'
											: 'border-base-content/20'}"
										style:background-color={hex}
										onclick={() => (editColor = hex)}
										title={hex}
										aria-label="Pick color {hex}"
									></button>
								{/each}
								<button
									type="button"
									class="btn btn-ghost btn-xs h-5 min-h-0 px-1.5 text-[11px]"
									onclick={() => (editColor = '')}
								>
									Clear color
								</button>
							</div>
						</div>
					{:else}
						<div class="flex items-center justify-between gap-3">
							<div class="flex items-center gap-2 min-w-0">
								<span
									class="w-2.5 h-2.5 rounded-full shrink-0"
									style:background-color={t.color ?? 'oklch(var(--bc) / 0.35)'}
								></span>
								<span class="font-mono text-xs text-base-content/50 shrink-0">
									{t.namespace}:{t.slug}
								</span>
								<span class="text-xs font-semibold text-base-content/90 truncate">{t.label}</span>
								{#if t.archived}
									<span class="badge badge-xs badge-ghost font-mono">hidden</span>
								{/if}
							</div>

							<div class="flex items-center gap-1.5 shrink-0">
								<span
									class="font-mono text-[11px] text-base-content/50 mr-1"
									title="Items using this tag (total)"
								>
									{t.total_item_count} use{t.total_item_count === 1 ? '' : 's'}
								</span>

								<button
									type="button"
									class="btn btn-ghost btn-xs px-1.5 {t.pinned ? 'text-primary' : 'text-base-content/45'}"
									onclick={() => void togglePin(t)}
									title={t.pinned ? 'Unpin from quick bar' : 'Pin to quick bar'}
									aria-label="Pin tag"
								>
									<Pin class="w-3.5 h-3.5" />
								</button>

								<button
									type="button"
									class="btn btn-ghost btn-xs px-1.5 text-base-content/60 hover:text-primary"
									onclick={() => startEdit(t)}
									title="Edit label & color"
									aria-label="Edit tag"
								>
									<Pencil class="w-3.5 h-3.5" />
								</button>

								<button
									type="button"
									class="btn btn-ghost btn-xs gap-1 text-base-content/65 hover:text-warning"
									onclick={() => void toggleHide(t)}
									title={t.archived ? 'Unhide tag' : 'Hide (archive) tag'}
								>
									{#if t.archived}
										<Eye class="w-3.5 h-3.5" />
										<span>Show</span>
									{:else}
										<EyeOff class="w-3.5 h-3.5" />
										<span>Hide</span>
									{/if}
								</button>

								{#if confirmDeleteId === t.id}
									<button
										type="button"
										class="btn btn-xs btn-error"
										onclick={() => void confirmDelete(t)}
									>
										Confirm delete
									</button>
									<button
										type="button"
										class="btn btn-xs btn-ghost px-1"
										onclick={() => (confirmDeleteId = null)}
									>
										<X class="w-3 h-3" />
									</button>
								{:else}
									<button
										type="button"
										class="btn btn-ghost btn-xs px-1.5 text-base-content/45 hover:text-error"
										onclick={() => (confirmDeleteId = t.id)}
										title="Permanently delete tag"
										aria-label="Delete tag"
									>
										<Trash2 class="w-3.5 h-3.5" />
									</button>
								{/if}
							</div>
						</div>
					{/if}
				</div>
			{/each}
		{/if}
	</div>
</div>
