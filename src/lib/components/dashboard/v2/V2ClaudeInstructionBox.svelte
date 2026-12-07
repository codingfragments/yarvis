<script lang="ts">
	import { Bot, Check, Plus, Repeat, Trash2, X } from 'lucide-svelte';
	import { getSettingsStore } from '$lib/stores/settings.svelte';
	import {
		createClaudeInstruction,
		deleteClaudeInstruction,
		dismissClaudeInstruction,
		listClaudeInstructions
	} from '$lib/services/dashboardV2';
	import { isTauri } from '$lib/services/tauri';
	import type {
		ClaudeInstructionEntityTypeV2,
		ClaudeInstructionV2
	} from '$lib/types/dashboardV2';

	interface Props {
		entityType: ClaudeInstructionEntityTypeV2;
		entityId: number | null;
		entityTitle: string;
		date?: string | null;
	}

	let { entityType, entityId, entityTitle, date = null }: Props = $props();

	const settings = getSettingsStore();
	const dbPath = $derived(settings.current.db_path || '~/.yarvis/yarvis.db');

	let items = $state<ClaudeInstructionV2[]>([]);
	let openComposer = $state(false);
	let draft = $state('');
	let scope = $state<'next_run' | 'recurring'>('next_run');
	let saving = $state(false);
	let error = $state<string | null>(null);

	async function loadItems() {
		if (!isTauri() || entityId === null) {
			items = [];
			return;
		}
		try {
			const list = await listClaudeInstructions(dbPath, entityType, entityId, null);
			items = list.filter((i) => i.status !== 'dismissed');
		} catch {
			items = [];
		}
	}

	$effect(() => {
		entityType;
		entityId;
		void loadItems();
	});

	async function handleSubmit(e: SubmitEvent) {
		e.preventDefault();
		const text = draft.trim();
		if (!text || !isTauri()) return;
		saving = true;
		error = null;
		try {
			await createClaudeInstruction(dbPath, {
				entity_type: entityType,
				entity_id: entityId,
				entity_title: entityTitle,
				date,
				instruction: text,
				scope
			});
			draft = '';
			scope = 'next_run';
			openComposer = false;
			await loadItems();
		} catch (err) {
			error = String(err);
		} finally {
			saving = false;
		}
	}

	async function handleDismiss(id: number) {
		try {
			await dismissClaudeInstruction(dbPath, id);
			await loadItems();
		} catch (err) {
			error = String(err);
		}
	}

	async function handleDelete(id: number) {
		try {
			await deleteClaudeInstruction(dbPath, id);
			await loadItems();
		} catch (err) {
			error = String(err);
		}
	}
</script>

<section class="flex flex-col gap-2 pt-2.5 border-t border-base-content/10">
	<div class="flex items-center justify-between gap-2">
		<h4 class="text-xs uppercase tracking-wider font-semibold text-base-content/55 flex items-center gap-1.5">
			<Bot class="w-3.5 h-3.5 text-secondary" />
			<span>Instruct Claude</span>
			{#if items.length > 0}
				<span class="font-mono text-[11px] text-secondary">{items.length}</span>
			{/if}
		</h4>
		<button
			type="button"
			class="btn btn-xs btn-ghost text-secondary gap-1"
			onclick={() => (openComposer = !openComposer)}
		>
			<Plus class="w-3 h-3" />
			<span>{openComposer ? 'Close' : 'Add note'}</span>
		</button>
	</div>

	{#if openComposer}
		<form
			class="rounded-lg bg-base-200/70 border border-secondary/30 p-2.5 flex flex-col gap-2"
			onsubmit={handleSubmit}
		>
			<textarea
				class="textarea textarea-bordered textarea-xs w-full text-xs leading-snug min-h-[54px]"
				placeholder="Tell Claude what to add, change, or check for this item on the next run…"
				bind:value={draft}
				onkeydown={(e) => {
					if ((e.metaKey || e.ctrlKey) && e.key === 'Enter') {
						e.preventDefault();
						void handleSubmit(new SubmitEvent('submit'));
					}
				}}
			></textarea>
			<div class="flex items-center justify-between gap-2 flex-wrap">
				<div class="join">
					<button
						type="button"
						class="btn btn-xs join-item {scope === 'next_run' ? 'btn-secondary' : 'btn-ghost border border-base-content/10'}"
						onclick={() => (scope = 'next_run')}
					>
						Next run
					</button>
					<button
						type="button"
						class="btn btn-xs join-item gap-1 {scope === 'recurring' ? 'btn-secondary' : 'btn-ghost border border-base-content/10'}"
						onclick={() => (scope = 'recurring')}
					>
						<Repeat class="w-3 h-3" />
						<span>Always</span>
					</button>
				</div>
				<button
					type="submit"
					class="btn btn-xs btn-secondary"
					disabled={saving || !draft.trim()}
				>
					{saving ? 'Saving…' : 'Queue for Claude'}
				</button>
			</div>
		</form>
	{/if}

	{#if error}
		<p class="text-[11px] text-error">{error}</p>
	{/if}

	{#if items.length > 0}
		<div class="flex flex-col gap-1.5">
			{#each items as item (item.id)}
				<div class="rounded-lg bg-base-200/50 border {item.status === 'applied' ? 'border-success/25' : 'border-secondary/25'} px-2.5 py-2 flex flex-col gap-1">
					<div class="flex items-start justify-between gap-2">
						<p class="text-xs text-base-content/90 leading-snug flex-1">{item.instruction}</p>
						<div class="flex items-center gap-0.5 shrink-0">
							{#if item.scope === 'recurring'}
								<button
									type="button"
									class="btn btn-xs btn-ghost btn-square h-5 min-h-5 w-5 text-base-content/45 hover:text-warning"
									title="Stop recurring instruction"
									onclick={() => void handleDismiss(item.id)}
								>
									<X class="w-3 h-3" />
								</button>
							{/if}
							<button
								type="button"
								class="btn btn-xs btn-ghost btn-square h-5 min-h-5 w-5 text-base-content/40 hover:text-error"
								title="Delete instruction"
								onclick={() => void handleDelete(item.id)}
							>
								<Trash2 class="w-3 h-3" />
							</button>
						</div>
					</div>
					<div class="flex items-center gap-1.5 flex-wrap text-[10px] font-mono">
						<span class="badge badge-xs {item.scope === 'recurring' ? 'badge-secondary badge-soft' : 'badge-ghost'}">
							{item.scope === 'recurring' ? 'always' : 'next run'}
						</span>
						<span class="badge badge-xs {item.status === 'applied' ? 'badge-success badge-soft gap-0.5' : 'badge-warning badge-soft'}">
							{#if item.status === 'applied'}
								<Check class="w-2.5 h-2.5" />
							{/if}
							{item.status}
						</span>
						{#if item.applied_note}
							<span class="text-success/90 truncate max-w-[200px]" title={item.applied_note}>
								· {item.applied_note}
							</span>
						{/if}
					</div>
				</div>
			{/each}
		</div>
	{:else if !openComposer}
		<p class="text-[11px] text-base-content/40">
			Add a note to tell Claude what to add or adjust for this item on the next run.
		</p>
	{/if}
</section>
