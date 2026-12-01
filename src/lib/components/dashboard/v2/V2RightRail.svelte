<script lang="ts">
	import { ArrowLeft, CheckSquare } from 'lucide-svelte';
	import type { RightRailMode } from '$lib/stores/dashboardV2.svelte';
	import type {
		ActionItemPreviewV2,
		CalendarEventDetailV2
	} from '$lib/types/dashboardV2';
	import V2EventInspector from './V2EventInspector.svelte';
	import V2TagPills from './V2TagPills.svelte';

	interface Props {
		mode: RightRailMode;
		openActions: ActionItemPreviewV2[];
		eventDetail: CalendarEventDetailV2 | null;
		detailLoading: boolean;
		detailError: string | null;
		selectedTagIds: number[];
		hasActiveFilters: boolean;
		displayZone: string;
		onShowActions: () => void;
		onToggleTag: (id: number) => void;
		onClearTags: () => void;
		onToggleConflictResolved: (id: number, currentResolved: boolean) => void;
		onToggleActionDone: (id: number, currentStatus: string) => void;
		onOpenDocument: (docId: number, title: string) => void;
		onOpenDocumentExternal: (docId: number, reveal: boolean) => void;
	}

	let {
		mode,
		openActions,
		eventDetail,
		detailLoading,
		detailError,
		selectedTagIds,
		hasActiveFilters,
		displayZone,
		onShowActions,
		onToggleTag,
		onClearTags,
		onToggleConflictResolved,
		onToggleActionDone,
		onOpenDocument,
		onOpenDocumentExternal
	}: Props = $props();
</script>

<aside
	class="w-80 xl:w-[26rem] shrink-0 border-l border-base-content/10 bg-base-200/30 flex flex-col min-h-0"
>
	{#if mode === 'inspector'}
		<div
			class="flex items-center justify-between gap-2 px-3.5 py-2.5 border-b border-base-content/10 shrink-0"
		>
			<button
				type="button"
				class="btn btn-ghost btn-xs gap-1 text-base-content/70"
				onclick={onShowActions}
			>
				<ArrowLeft class="w-3.5 h-3.5" />
				<span>Actions ({openActions.length})</span>
			</button>
			<span class="text-xs font-mono uppercase tracking-wider text-base-content/45">
				Event Inspector
			</span>
		</div>

		<V2EventInspector
			detail={eventDetail}
			loading={detailLoading}
			error={detailError}
			{selectedTagIds}
			{displayZone}
			{onToggleTag}
			{onToggleConflictResolved}
			{onToggleActionDone}
			{onOpenDocument}
			{onOpenDocumentExternal}
		/>
	{:else}
		<div
			class="flex items-center justify-between gap-2 px-3.5 py-2.5 border-b border-base-content/10 shrink-0"
		>
			<div class="flex items-center gap-1.5 text-xs font-semibold text-base-content/85">
				<CheckSquare class="w-3.5 h-3.5 text-primary" />
				<span>Open Actions</span>
			</div>
			<span class="font-mono text-xs text-base-content/50">{openActions.length}</span>
		</div>

		<div class="p-3 flex flex-col gap-2 overflow-y-auto flex-1 min-h-0">
			{#if openActions.length === 0}
				<div class="text-xs text-base-content/50 py-6 text-center flex flex-col items-center gap-2">
					<span>
						{hasActiveFilters ? 'No open actions match active filters.' : 'No open actions.'}
					</span>
					{#if hasActiveFilters}
						<button type="button" class="btn btn-xs btn-ghost text-primary" onclick={onClearTags}>
							Clear filters
						</button>
					{/if}
				</div>
			{:else}
				{#each openActions as action (action.id)}
					<div
						class="rounded-lg bg-base-200/60 border border-base-content/10 px-3 py-2 flex flex-col gap-1.5"
					>
						<div class="text-xs font-medium text-base-content/90 leading-snug">
							{action.title}
						</div>
						<V2TagPills tags={action.tags} {selectedTagIds} {onToggleTag} max={3} />
						<div class="flex items-center justify-between gap-2 text-xs font-mono text-base-content/45">
							<span>{action.source} · {action.urgency}</span>
							<span>since {action.first_seen_date}</span>
						</div>
					</div>
				{/each}
			{/if}
			<p class="text-xs text-base-content/40 pt-1">
				Full interactive Actions rail + Things export arrive in Slice 3. Click any Calendar event
				to inspect its full details.
			</p>
		</div>
	{/if}
</aside>
