<script lang="ts">
	import type { TagBadgeV2 } from '$lib/types/dashboardV2';

	interface Props {
		tags: TagBadgeV2[];
		selectedTagIds: number[];
		onToggleTag?: (id: number) => void;
		max?: number;
	}

	let { tags, selectedTagIds, onToggleTag, max = 4 }: Props = $props();

	const visible = $derived(tags.slice(0, max));
	const overflow = $derived(Math.max(0, tags.length - max));
</script>

{#if visible.length > 0}
	<div class="flex items-center gap-1 flex-wrap">
		{#each visible as t (t.id)}
			{@const active = selectedTagIds.includes(t.id)}
			{#if onToggleTag}
				<button
					type="button"
					class="inline-flex items-center gap-1 px-1.5 py-0.2 rounded text-[11px] border transition-colors cursor-pointer {active
						? 'bg-primary/15 border-primary/40 text-primary font-medium'
						: 'bg-base-300/45 border-base-content/10 text-base-content/65 hover:border-base-content/25 hover:text-base-content'}"
					onclick={(e) => {
						e.stopPropagation();
						onToggleTag(t.id);
					}}
					title="Filter by {t.namespace}:{t.slug}"
				>
					<span
						class="w-1.5 h-1.5 rounded-full shrink-0"
						style:background-color={t.color ?? 'currentColor'}
					></span>
					<span>{t.label}</span>
				</button>
			{:else}
				<span
					class="inline-flex items-center gap-1 px-1.5 py-0.2 rounded text-[11px] bg-base-300/45 border border-base-content/10 text-base-content/65"
					title="{t.namespace}:{t.slug}"
				>
					<span
						class="w-1.5 h-1.5 rounded-full shrink-0"
						style:background-color={t.color ?? 'currentColor'}
					></span>
					<span>{t.label}</span>
				</span>
			{/if}
		{/each}
		{#if overflow > 0}
			<span class="text-[11px] font-mono text-base-content/40">+{overflow}</span>
		{/if}
	</div>
{/if}
