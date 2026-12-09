<script lang="ts">
	import {
		ArchiveX,
		Calendar,
		Check,
		CheckSquare,
		ExternalLink,
		Plus,
		Send,
		Square,
		SquareCheck
	} from 'lucide-svelte';
	import type {
		ActionItemPreviewV2,
		CreateManualActionInputV2
	} from '$lib/types/dashboardV2';
	import { openActionSource, resolveActionSource } from '$lib/dashboard/actionSource';
	import V2TagPills from './V2TagPills.svelte';

	interface Props {
		openActions: ActionItemPreviewV2[];
		completedActions: ActionItemPreviewV2[];
		highlightedItem?: { entityType: string; entityId: number } | null;
		selectedTagIds: number[];
		hasActiveFilters: boolean;
		onCreateAction?: (input: CreateManualActionInputV2) => Promise<unknown>;
		onToggleDone: (id: number, currentStatus: string) => void;
		onDismiss: (id: number) => void;
		onSendToThings: (action: ActionItemPreviewV2) => Promise<{ status: 'created' | 'exists' } | null>;
		onInspectEvent: (eventId: number) => void;
		onToggleTag: (id: number) => void;
		onClearTags: () => void;
	}

	let {
		openActions,
		completedActions,
		highlightedItem = null,
		selectedTagIds,
		hasActiveFilters,
		onCreateAction,
		onToggleDone,
		onDismiss,
		onSendToThings,
		onInspectEvent,
		onToggleTag,
		onClearTags
	}: Props = $props();

	let showDone = $state(false);
	let sendingId = $state<number | null>(null);
	let adding = $state(false);
	let newTitle = $state('');
	let newUrgency = $state<'normal' | 'high' | 'critical'>('normal');
	let newDueDate = $state('');
	let submitting = $state(false);

	async function handleAddAction(e: SubmitEvent) {
		e.preventDefault();
		const title = newTitle.trim();
		if (!title || !onCreateAction || submitting) return;
		submitting = true;
		try {
			await onCreateAction({
				title,
				urgency: newUrgency,
				due_date: newDueDate.trim() || null,
				tag_ids: selectedTagIds.length > 0 ? [...selectedTagIds] : null
			});
			newTitle = '';
			newDueDate = '';
			newUrgency = 'normal';
			adding = false;
		} finally {
			submitting = false;
		}
	}

	$effect(() => {
		if (
			highlightedItem?.entityType === 'action_item' &&
			completedActions.some((a) => a.id === highlightedItem.entityId)
		) {
			showDone = true;
		}
	});

	async function handleThings(action: ActionItemPreviewV2) {
		if (sendingId !== null) return;
		sendingId = action.id;
		try {
			await onSendToThings(action);
		} finally {
			sendingId = null;
		}
	}

	function urgencyDot(urgency: string): string {
		switch (urgency) {
			case 'critical':
				return 'bg-error';
			case 'high':
				return 'bg-warning';
			case 'low':
				return 'bg-base-content/30';
			default:
				return 'bg-primary/60';
		}
	}
</script>

<div
	class="flex items-center justify-between gap-2 px-3.5 py-2.5 border-b border-base-content/10 shrink-0"
>
	<div class="flex items-center gap-1.5 text-xs font-semibold text-base-content/85">
		<CheckSquare class="w-3.5 h-3.5 text-primary" />
		<span>Actions</span>
		<span class="font-mono text-base-content/45 font-normal">{openActions.length}</span>
	</div>

	<div class="flex items-center gap-1">
		{#if onCreateAction}
			<button
				type="button"
				class="btn btn-xs h-5 min-h-0 px-1.5 gap-0.5 text-[11px] {adding
					? 'btn-primary'
					: 'btn-ghost text-base-content/65 hover:text-primary'}"
				onclick={() => (adding = !adding)}
				title="Quick-add manual action"
			>
				<Plus class="w-3 h-3" />
				<span>Add</span>
			</button>
		{/if}
		{#if completedActions.length > 0}
			<button
				type="button"
				class="btn btn-ghost btn-xs h-5 min-h-0 px-1.5 text-[11px] {showDone
					? 'text-primary'
					: 'text-base-content/50'}"
				onclick={() => (showDone = !showDone)}
			>
				{showDone ? 'Hide done' : `Done (${completedActions.length})`}
			</button>
		{/if}
	</div>
</div>

{#if adding && onCreateAction}
	<form
		class="shrink-0 px-3 py-2.5 border-b border-base-content/10 bg-base-200/50 flex flex-col gap-2"
		onsubmit={handleAddAction}
	>
		<input
			type="text"
			required
			class="input input-xs input-bordered w-full text-xs"
			bind:value={newTitle}
			placeholder="Add manual action… (Enter to save)"
			disabled={submitting}
		/>
		<div class="flex items-center justify-between gap-1.5 flex-wrap">
			<div class="flex items-center gap-1">
				<select
					class="select select-xs select-bordered text-[11px] h-6 min-h-0"
					bind:value={newUrgency}
					disabled={submitting}
				>
					<option value="normal">Normal</option>
					<option value="high">High</option>
					<option value="critical">Critical</option>
				</select>
				<input
					type="date"
					class="input input-xs input-bordered font-mono text-[11px] h-6 min-h-0 w-28"
					bind:value={newDueDate}
					disabled={submitting}
					title="Optional due date"
				/>
			</div>
			<div class="flex items-center gap-1">
				{#if selectedTagIds.length > 0}
					<span
						class="text-[10px] font-mono text-primary/80"
						title="Will attach active filter tags"
					>
						+{selectedTagIds.length} tag{selectedTagIds.length === 1 ? '' : 's'}
					</span>
				{/if}
				<button type="submit" class="btn btn-xs btn-primary h-6 min-h-0 px-2" disabled={submitting}>
					{submitting ? '…' : 'Save'}
				</button>
			</div>
		</div>
	</form>
{/if}

<div class="p-3 flex flex-col gap-2 overflow-y-auto overscroll-contain flex-1 min-h-0">
	{#if openActions.length === 0 && (!showDone || completedActions.length === 0)}
		<div class="text-xs text-base-content/50 py-8 text-center flex flex-col items-center gap-2">
			<span>
				{hasActiveFilters
					? 'No open actions match active filters.'
					: completedActions.length > 0
						? 'All actions completed — nice.'
						: 'No open actions queued.'}
			</span>
			{#if hasActiveFilters}
				<button type="button" class="btn btn-xs btn-ghost text-primary" onclick={onClearTags}>
					Clear filters
				</button>
			{/if}
		</div>
	{:else}
		{#each openActions as action (action.id)}
			{@const inThings = Boolean(action.things_dedup_key)}
			{@const isSending = sendingId === action.id}
			{@const isFound = highlightedItem?.entityType === 'action_item' && highlightedItem?.entityId === action.id}
			{@const srcLink = resolveActionSource(action)}
			<div
				data-v2-item="action_item-{action.id}"
				class="group rounded-lg border px-3 py-2.5 flex flex-col gap-1.5 transition-all {isFound
					? 'bg-primary/15 border-primary ring-2 ring-primary/50'
					: 'bg-base-200/60 border-base-content/10 hover:border-base-content/20'}"
			>
				<div class="flex items-start gap-2">
					<button
						type="button"
						class="mt-0.5 text-base-content/45 hover:text-success transition-colors shrink-0 cursor-pointer"
						onclick={() => onToggleDone(action.id, action.status)}
						title="Mark action done"
						aria-label="Mark action done"
					>
						<Square class="w-4 h-4" />
					</button>

					<div class="flex-1 min-w-0 flex flex-col gap-1">
						<div class="flex items-start gap-1.5">
							<span
								class="w-1.5 h-1.5 rounded-full shrink-0 mt-1.5 {urgencyDot(action.urgency)}"
								title="Urgency: {action.urgency}"
							></span>
							<span class="text-xs font-medium text-base-content/90 leading-snug">
								{action.title}
							</span>
						</div>
						{#if action.details}
							<p class="text-[11px] text-base-content/55 leading-snug">{action.details}</p>
						{/if}
					</div>
				</div>

				<V2TagPills tags={action.tags} {selectedTagIds} {onToggleTag} max={4} />

				<div class="flex items-center justify-between gap-2 pt-0.5">
					<div class="flex items-center gap-1.5 text-[11px] font-mono text-base-content/45 min-w-0 truncate">
						<span>{action.source}</span>
						{#if action.due_date}
							<span class="text-warning/85">· due {action.due_date}</span>
						{:else}
							<span>· {action.first_seen_date}</span>
						{/if}
					</div>

					<div class="flex items-center gap-1 shrink-0">
						{#if srcLink}
							<button
								type="button"
								class="btn btn-ghost btn-xs h-5 min-h-0 px-1.5 text-[11px] font-mono text-primary/85 hover:text-primary gap-1"
								onclick={() => void openActionSource(srcLink)}
								title="Open source ({srcLink.url})"
							>
								<ExternalLink class="w-3 h-3" />
								<span>{srcLink.label}</span>
							</button>
						{/if}
						{#if action.event_id !== null}
							<button
								type="button"
								class="btn btn-ghost btn-xs h-5 min-h-0 px-1.5 text-[11px] text-base-content/55 hover:text-primary gap-1"
								onclick={() => onInspectEvent(action.event_id!)}
								title="Open linked calendar event in Inspector"
							>
								<Calendar class="w-3 h-3" />
							</button>
						{/if}

						<button
							type="button"
							class="btn btn-xs h-5 min-h-0 px-1.5 text-[11px] gap-1 {inThings
								? 'btn-success btn-soft'
								: 'btn-ghost text-base-content/60 hover:text-primary'}"
							disabled={isSending}
							onclick={() => void handleThings(action)}
							title={inThings ? 'Already sent to Things (click to verify)' : 'Send to Things'}
						>
							{#if inThings}
								<Check class="w-3 h-3" />
								<span>Things</span>
							{:else}
								<Send class="w-3 h-3" />
								<span>{isSending ? '…' : 'Things'}</span>
							{/if}
						</button>

						<button
							type="button"
							class="btn btn-ghost btn-xs h-5 min-h-0 px-1 text-base-content/35 opacity-0 group-hover:opacity-100 hover:text-error transition-opacity"
							onclick={() => onDismiss(action.id)}
							title="Dismiss action"
							aria-label="Dismiss action"
						>
							<ArchiveX class="w-3 h-3" />
						</button>
					</div>
				</div>
			</div>
		{/each}

		{#if showDone && completedActions.length > 0}
			<div class="pt-2 mt-1 border-t border-base-content/10 flex flex-col gap-1.5">
				<div class="text-[11px] uppercase tracking-wider font-semibold text-base-content/40 px-0.5">
					Completed ({completedActions.length})
				</div>
				{#each completedActions as action (action.id)}
					{@const isFound = highlightedItem?.entityType === 'action_item' && highlightedItem?.entityId === action.id}
					<div
						data-v2-item="action_item-{action.id}"
						class="rounded-lg border px-3 py-2 flex items-start gap-2 transition-all {isFound
							? 'bg-primary/15 border-primary ring-2 ring-primary/50 opacity-100'
							: 'bg-base-200/35 border-base-content/10 opacity-65 hover:opacity-90'}"
					>
						<button
							type="button"
							class="mt-0.5 text-success shrink-0 cursor-pointer"
							onclick={() => onToggleDone(action.id, action.status)}
							title="Reopen action"
							aria-label="Reopen action"
						>
							<SquareCheck class="w-4 h-4" />
						</button>
						<div class="min-w-0 flex-1">
							<div class="text-xs text-base-content/75 line-through leading-snug">
								{action.title}
							</div>
							<div class="text-[11px] font-mono text-base-content/40 mt-0.5">
								{action.source} · done
							</div>
						</div>
					</div>
				{/each}
			</div>
		{/if}
	{/if}
</div>
