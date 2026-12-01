<script lang="ts">
	import { Compass, ExternalLink, Radar } from 'lucide-svelte';
	import { formatUtcTime } from '$lib/dashboard/timezone';
	import { openUrl } from '$lib/services/tauri';
	import type { IntelPreviewV2 } from '$lib/types/dashboardV2';
	import V2TagPills from './V2TagPills.svelte';

	interface Props {
		items: IntelPreviewV2[];
		highlightedItem?: { entityType: string; entityId: number } | null;
		selectedTagIds: number[];
		hasActiveFilters: boolean;
		displayZone: string;
		onToggleTag: (id: number) => void;
		onClearTags: () => void;
	}

	let {
		items,
		highlightedItem = null,
		selectedTagIds,
		hasActiveFilters,
		displayZone,
		onToggleTag,
		onClearTags
	}: Props = $props();

	const grouped = $derived.by(() => {
		const map = new Map<string, { slug: string; label: string; items: IntelPreviewV2[] }>();
		for (const item of items) {
			const existing = map.get(item.category_slug);
			if (existing) {
				existing.items.push(item);
			} else {
				map.set(item.category_slug, {
					slug: item.category_slug,
					label: item.category_label,
					items: [item]
				});
			}
		}
		return Array.from(map.values());
	});
</script>

<div class="flex flex-col gap-4 max-w-4xl">
	<!-- Tracked Topics placeholder banner (lands in Slice 5) -->
	<div
		class="rounded-xl bg-base-200/35 border border-dashed border-base-content/15 px-3.5 py-2.5 flex items-center justify-between gap-3 text-xs text-base-content/55"
	>
		<span class="flex items-center gap-2">
			<Radar class="w-4 h-4 text-primary/70 shrink-0" />
			<span>
				<strong class="text-base-content/80">Tracked Topics Watchlist</strong> (Executive Delta
				cards + living Markdown briefs + <code>/dashboard/topics</code> setup) lands here in Slice 5.
			</span>
		</span>
	</div>

	{#if grouped.length === 0}
		<div
			class="rounded-xl bg-base-200/35 border border-base-content/10 px-4 py-6 text-xs text-base-content/55 flex items-center justify-between"
		>
			<span>
				{hasActiveFilters
					? 'No research signals match the active tag filters.'
					: 'No research signals recorded for this day.'}
			</span>
			{#if hasActiveFilters}
				<button type="button" class="btn btn-xs btn-ghost text-primary" onclick={onClearTags}>
					Clear filters
				</button>
			{/if}
		</div>
	{:else}
		{#each grouped as group (group.slug)}
			<section class="flex flex-col gap-2">
				<div class="flex items-center justify-between">
					<h2 class="text-sm font-semibold text-base-content flex items-center gap-1.5">
						<Compass class="w-4 h-4 text-secondary" />
						<span>{group.label}</span>
					</h2>
					<span class="text-xs font-mono text-base-content/45">{group.items.length}</span>
				</div>

				<div class="flex flex-col gap-2">
					{#each group.items as item (item.id)}
						{@const isFound = highlightedItem?.entityType === 'intel_item' && highlightedItem?.entityId === item.id}
						<article
							data-v2-item="intel_item-{item.id}"
							class="rounded-xl border px-3.5 py-3 flex flex-col gap-1.5 transition-all {isFound
								? 'bg-primary/15 border-primary ring-2 ring-primary/50'
								: 'bg-base-200/45 border-base-content/10'}"
						>
							<div class="flex items-start justify-between gap-3">
								<h3 class="text-sm font-medium text-base-content/95 leading-snug">
									{item.title}
								</h3>
								{#if item.link_url}
									<button
										type="button"
										class="btn btn-xs btn-ghost border border-base-content/15 gap-1 shrink-0 text-base-content/65 hover:text-primary"
										onclick={() => void openUrl(item.link_url)}
									>
										<ExternalLink class="w-3 h-3" />
										<span>Read</span>
									</button>
								{/if}
							</div>

							<p class="text-xs text-base-content/75 leading-relaxed">{item.summary}</p>

							<div class="flex items-center justify-between gap-2 flex-wrap pt-0.5">
								<V2TagPills tags={item.tags} {selectedTagIds} {onToggleTag} />
								<div class="flex items-center gap-1.5 text-[11px] text-base-content/45 font-mono">
									{#if item.source_name}
										<span>{item.source_name}</span>
									{/if}
									{#if item.published_at}
										<span>· {formatUtcTime(item.published_at, displayZone)}</span>
									{/if}
								</div>
							</div>
						</article>
					{/each}
				</div>
			</section>
		{/each}
	{/if}
</div>
