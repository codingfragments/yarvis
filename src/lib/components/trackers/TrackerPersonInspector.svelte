<script lang="ts">
	import {
		Check,
		ExternalLink,
		MessageSquare,
		Plus,
		Target,
		UserRound
	} from 'lucide-svelte';
	import { openUrl } from '$lib/services/tauri';
	import type {
		TrackerAskRecord,
		TrackerPersonGroup,
		TrackerPersonInput,
		TrackerPersonRecord,
		TrackerUpdateRecord
	} from '$lib/types/trackers';

	interface Props {
		personName: string;
		record: TrackerPersonRecord | null;
		asks: TrackerAskRecord[];
		updates: TrackerUpdateRecord[];
		principalLabel?: string;
		onSavePerson: (input: TrackerPersonInput) => Promise<void>;
		onSelectAsk: (askId: string) => void;
		onCreateTodo: (title: string, details: string) => Promise<void>;
	}

	let {
		personName,
		record,
		asks,
		updates,
		principalLabel = 'Executive',
		onSavePerson,
		onSelectAsk,
		onCreateTodo
	}: Props = $props();

	let group = $state<TrackerPersonGroup>('other');
	let title = $state('');
	let notes = $state('');
	let saving = $state(false);
	let savedFlash = $state(false);
	let todoDraft = $state('');
	let addingTodo = $state(false);
	let todoSavedFlash = $state(false);

	$effect(() => {
		group = (record?.owner_group as TrackerPersonGroup) || 'other';
		title = record?.title ?? '';
		notes = record?.notes ?? '';
		savedFlash = false;
		todoDraft = '';
	});

	async function handleSave(e: SubmitEvent) {
		e.preventDefault();
		saving = true;
		try {
			await onSavePerson({
				name: personName,
				group,
				title: title.trim() || null,
				notes: notes.trim()
			});
			savedFlash = true;
			setTimeout(() => (savedFlash = false), 1800);
		} finally {
			saving = false;
		}
	}

	async function handleAddTodo(e: SubmitEvent) {
		e.preventDefault();
		const t = todoDraft.trim();
		if (!t) return;
		addingTodo = true;
		try {
			await onCreateTodo(t, `${principalLabel} Tracker person follow-up: ${personName} (${group})`);
			todoDraft = '';
			todoSavedFlash = true;
			setTimeout(() => (todoSavedFlash = false), 1800);
		} finally {
			addingTodo = false;
		}
	}

	function stateBadgeClass(st: string): string {
		switch (st) {
			case 'open':
				return 'badge-error badge-soft';
			case 'in_progress':
				return 'badge-warning badge-soft';
			case 'answered':
				return 'badge-success badge-soft';
			default:
				return 'badge-ghost';
		}
	}
</script>

<div class="flex flex-col gap-4 p-4">
	<!-- Person Header & Role/Notes Editor -->
	<form class="flex flex-col gap-2.5 pb-3 border-b border-base-content/10" onsubmit={handleSave}>
		<div class="flex items-center gap-2">
			<div class="w-8 h-8 rounded-lg bg-primary/15 text-primary flex items-center justify-center shrink-0">
				<UserRound class="w-4 h-4" />
			</div>
			<div class="min-w-0">
				<h2 class="text-sm font-semibold text-base-content truncate">{personName}</h2>
				<div class="text-[11px] font-mono text-base-content/50">
					{asks.length} relevant ask{asks.length === 1 ? '' : 's'} · {updates.length} update{updates.length === 1 ? '' : 's'}
				</div>
			</div>
		</div>

		<div class="grid grid-cols-2 gap-2">
			<label class="flex flex-col gap-1">
				<span class="text-[10px] uppercase tracking-wider text-base-content/45 font-semibold">Group</span>
				<select class="select select-xs select-bordered font-mono text-xs" bind:value={group}>
					<option value="corpdev">corpdev</option>
					<option value="product">product</option>
					<option value="eng">eng</option>
					<option value="sales">sales</option>
					<option value="exec">exec</option>
					<option value="other">other</option>
				</select>
			</label>
			<label class="flex flex-col gap-1">
				<span class="text-[10px] uppercase tracking-wider text-base-content/45 font-semibold">Role / Title</span>
				<input
					type="text"
					class="input input-xs input-bordered text-xs"
					placeholder="e.g. VP Product"
					bind:value={title}
				/>
			</label>
		</div>

		<label class="flex flex-col gap-1">
			<span class="text-[10px] uppercase tracking-wider text-base-content/45 font-semibold">Notes</span>
			<textarea
				class="textarea textarea-bordered textarea-xs w-full text-xs min-h-[54px]"
				placeholder="Context, domains, or notes for this person…"
				bind:value={notes}
			></textarea>
		</label>

		<div class="flex items-center justify-end gap-2">
			{#if savedFlash}
				<span class="text-xs text-success flex items-center gap-1">
					<Check class="w-3 h-3" /> Saved
				</span>
			{/if}
			<button type="submit" class="btn btn-xs btn-primary" disabled={saving}>
				{saving ? 'Saving…' : 'Save Role & Notes'}
			</button>
		</div>
	</form>

	<!-- Quick Add Dashboard Todo -->
	<form class="flex flex-col gap-1.5" onsubmit={handleAddTodo}>
		<span class="text-[10px] uppercase tracking-wider text-base-content/45 font-semibold">
			Add Follow-up Todo
		</span>
		<div class="flex items-center gap-1.5">
			<input
				type="text"
				class="input input-xs input-bordered flex-1 text-xs"
				placeholder={`Follow up with ${personName} on…`}
				bind:value={todoDraft}
			/>
			<button
				type="submit"
				class="btn btn-xs btn-outline gap-1"
				disabled={addingTodo || !todoDraft.trim()}
			>
				{#if todoSavedFlash}
					<Check class="w-3 h-3 text-success" />
				{:else}
					<Plus class="w-3 h-3" />
				{/if}
				<span>Todo</span>
			</button>
		</div>
	</form>

	<!-- Relevant Asks -->
	<section class="flex flex-col gap-1.5 pt-2 border-t border-base-content/10">
		<h3 class="text-xs uppercase tracking-wider font-semibold text-base-content/55 flex items-center gap-1.5">
			<Target class="w-3.5 h-3.5 text-primary" />
			<span>Relevant {principalLabel} Asks ({asks.length})</span>
		</h3>
		{#if asks.length === 0}
			<p class="text-xs text-base-content/45">No asks linked to this person in current scope.</p>
		{:else}
			<div class="flex flex-col gap-1.5">
				{#each asks as a (a.id)}
					<button
						type="button"
						class="w-full text-left rounded-lg bg-base-200/50 hover:bg-base-200 border border-base-content/10 px-2.5 py-2 flex flex-col gap-1 transition-colors cursor-pointer"
						onclick={() => onSelectAsk(a.id)}
					>
						<div class="flex items-center justify-between gap-2">
							<div class="flex items-center gap-1.5 min-w-0">
								<span class="badge badge-xs font-mono {stateBadgeClass(a.state)}">
									{a.state.replace('_', ' ')}
								</span>
								<span class="text-xs font-medium text-base-content/95 truncate">
									{a.topic || a.subject}
								</span>
							</div>
							<div class="flex items-center gap-1.5 text-[11px] font-mono text-base-content/45 shrink-0">
								{#if a.url}
									<span
										role="link"
										tabindex="0"
										class="text-primary/80 hover:text-primary"
										title="Open original source thread ({a.url})"
										onclick={(e) => {
											e.stopPropagation();
											void openUrl(a.url);
										}}
										onkeydown={(e) => {
											if (e.key === 'Enter' || e.key === ' ') {
												e.preventDefault();
												e.stopPropagation();
												void openUrl(a.url);
											}
										}}
									>
										<ExternalLink class="w-3 h-3" />
									</span>
								{/if}
								<span>{a.ask_date}</span>
							</div>
						</div>
						<p class="text-[11px] text-base-content/65 line-clamp-2">{a.summary}</p>
					</button>
				{/each}
			</div>
		{/if}
	</section>

	<!-- Relevant Progress Updates -->
	{#if updates.length > 0}
		<section class="flex flex-col gap-1.5 pt-2 border-t border-base-content/10">
			<h3 class="text-xs uppercase tracking-wider font-semibold text-base-content/55 flex items-center gap-1.5">
				<MessageSquare class="w-3.5 h-3.5 text-info" />
				<span>Updates ({updates.length})</span>
			</h3>
			<div class="flex flex-col gap-1.5">
				{#each updates as u (u.id)}
					<div class="rounded-lg bg-base-200/45 border border-base-content/10 px-2.5 py-2 flex flex-col gap-1 text-xs">
						<div class="flex items-center justify-between gap-2 text-[11px] font-mono">
							<span class="font-semibold text-base-content/85">{u.topic}</span>
							<div class="flex items-center gap-1.5 text-base-content/45">
								<span>{u.update_date}</span>
								{#if u.url}
									<button
										type="button"
										class="text-primary cursor-pointer"
										onclick={() => void openUrl(u.url)}
									>
										<ExternalLink class="w-3 h-3" />
									</button>
								{/if}
							</div>
						</div>
						<p class="text-xs text-base-content/75 leading-snug">{u.summary}</p>
					</div>
				{/each}
			</div>
		</section>
	{/if}
</div>
