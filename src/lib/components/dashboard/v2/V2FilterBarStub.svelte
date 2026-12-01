<script lang="ts">
	import { Filter, Tag } from 'lucide-svelte';
	import type { TagSummaryV2 } from '$lib/types/dashboardV2';

	interface Props {
		topTags: TagSummaryV2[];
		totalTags: number;
		activeDayTags: number;
	}

	let { topTags, totalTags, activeDayTags }: Props = $props();
</script>

<div
	class="flex items-center gap-2 py-2 border-b border-base-content/5 overflow-x-auto"
	aria-label="Tag filter bar"
>
	<button
		type="button"
		class="btn btn-xs btn-ghost border border-base-content/15 gap-1.5 shrink-0 text-base-content/75"
		disabled
		title="Interactive searchable grouped tag picker arrives in Slice 1"
	>
		<Filter class="w-3 h-3" />
		<span>Filter</span>
		<kbd class="kbd kbd-xs opacity-60">F</kbd>
	</button>

	<div class="h-3.5 w-px bg-base-content/10 shrink-0"></div>

	<div class="flex items-center gap-1.5 min-w-0 flex-1 overflow-x-auto">
		{#each topTags.slice(0, 5) as tag (tag.id)}
			<span
				class="inline-flex items-center gap-1.5 px-2 py-0.5 rounded-md bg-base-200/70 border border-base-content/10 text-xs text-base-content/75 shrink-0"
				title="{tag.namespace}:{tag.slug} ({tag.item_count} items on this day)"
			>
				<span
					class="w-1.5 h-1.5 rounded-full shrink-0"
					style:background-color={tag.color ?? 'currentColor'}
				></span>
				<span class="text-base-content/45 font-mono">{tag.namespace}:</span>
				<span class="font-medium text-base-content/85">{tag.label}</span>
				<span class="font-mono text-base-content/45">{tag.item_count}</span>
			</span>
		{/each}
	</div>

	<div
		class="flex items-center gap-1 text-xs font-mono text-base-content/45 shrink-0"
		title="Total non-archived tags in SQLite (Slice 1 adds full multi-namespace picker)"
	>
		<Tag class="w-3 h-3" />
		<span>{activeDayTags}/{totalTags} tags</span>
	</div>
</div>
