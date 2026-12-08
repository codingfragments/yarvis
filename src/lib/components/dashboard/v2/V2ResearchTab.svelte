<script lang="ts">
	import {
		Compass,
		ExternalLink,
		FileText,
		History,
		Radar,
		SlidersHorizontal
	} from 'lucide-svelte';
	import { formatUtcClockWithZone, formatUtcTime } from '$lib/dashboard/timezone';
	import { stripMarkdown } from '$lib/dashboard/markdown';
	import { openUrl } from '$lib/services/tauri';
	import type {
		IntelPreviewV2,
		TrackedTopicRecordV2
	} from '$lib/types/dashboardV2';
	import V2TagPills from './V2TagPills.svelte';

	interface Props {
		topics: TrackedTopicRecordV2[];
		items: IntelPreviewV2[];
		selectedTopicId: number | null;
		topicInspectorOpen: boolean;
		highlightedItem?: { entityType: string; entityId: number } | null;
		selectedTagIds: number[];
		hasActiveFilters: boolean;
		displayZone: string;
		onInspectTopic: (topicId: number) => void;
		onOpenDocument: (docId: number, title: string) => void;
		onToggleTag: (id: number) => void;
		onClearTags: () => void;
	}

	let {
		topics,
		items,
		selectedTopicId,
		topicInspectorOpen,
		highlightedItem = null,
		selectedTagIds,
		hasActiveFilters,
		displayZone,
		onInspectTopic,
		onOpenDocument,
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

	function signalMeta(level: string | undefined): { label: string; badgeCls: string; borderCls: string } {
		switch (level) {
			case 'action_needed':
				return {
					label: 'Action needed',
					badgeCls: 'badge-warning badge-soft',
					borderCls: 'border-warning/35 bg-warning/5'
				};
			case 'notable':
				return {
					label: 'Notable',
					badgeCls: 'badge-info badge-soft',
					borderCls: 'border-info/25 bg-base-200/50'
				};
			default:
				return {
					label: 'Quiet',
					badgeCls: 'badge-ghost opacity-70',
					borderCls: 'border-base-content/10 bg-base-200/40'
				};
		}
	}
</script>

<div class="flex flex-col gap-5 w-full">
	<!-- Top Section: Tracked Topics Watchlist (Executive Delta Cards) -->
	<section class="flex flex-col gap-2.5">
		<div class="flex items-center justify-between gap-2 flex-wrap">
			<h2 class="text-sm font-semibold text-base-content flex items-center gap-1.5">
				<Radar class="w-4 h-4 text-primary" />
				<span>Tracked Topics</span>
				<span class="font-mono text-xs text-base-content/45 font-normal">({topics.length})</span>
			</h2>

			<a
				href="/dashboard/config?filter=briefs&from=research"
				class="btn btn-xs btn-ghost border border-base-content/15 gap-1.5 text-base-content/75 hover:text-primary"
			>
				<SlidersHorizontal class="w-3 h-3" />
				<span>Configure watchlist</span>
			</a>
		</div>

		{#if topics.length === 0}
			<div
				class="rounded-xl bg-base-200/35 border border-base-content/10 px-4 py-5 text-xs text-base-content/55 flex items-center justify-between gap-3"
			>
				<span>
					{hasActiveFilters
						? 'No tracked topics match the active tag filters.'
						: 'No active tracked topics configured yet.'}
				</span>
				{#if hasActiveFilters}
					<button type="button" class="btn btn-xs btn-ghost text-primary" onclick={onClearTags}>
						Clear filters
					</button>
				{:else}
					<a href="/dashboard/config?filter=briefs&from=research" class="btn btn-xs btn-primary">Add topic</a>
				{/if}
			</div>
		{:else}
			<div class="grid grid-cols-1 2xl:grid-cols-2 gap-2.5">
				{#each topics as topic (topic.id)}
					{@const latest = topic.latest_update}
					{@const sig = signalMeta(latest?.signal_level)}
					{@const isSelected = selectedTopicId === topic.id && topicInspectorOpen}
					{@const isFound =
						highlightedItem?.entityType === 'tracked_topic' &&
						highlightedItem?.entityId === topic.id}
					<!-- svelte-ignore a11y_no_static_element_interactions -->
					<div
						role="button"
						tabindex="0"
						data-v2-item="tracked_topic-{topic.id}"
						class="rounded-xl border px-4 py-3 flex flex-col gap-2 transition-all cursor-pointer {isFound
							? 'bg-primary/15 border-primary ring-2 ring-primary/50'
							: isSelected
								? 'bg-primary/10 border-primary/45'
								: `${sig.borderCls} hover:bg-base-200/75`}"
						onclick={() => onInspectTopic(topic.id)}
						onkeydown={(e) => {
							if (e.key === 'Enter' || e.key === ' ') {
								e.preventDefault();
								onInspectTopic(topic.id);
							}
						}}
					>
						<!-- Card Header -->
						<div class="flex items-start justify-between gap-3 flex-wrap">
							<div class="flex items-center gap-2 flex-wrap min-w-0">
								<h3 class="text-sm font-semibold text-base-content/95">{topic.title}</h3>
								{#if latest}
									<span class="badge badge-xs font-mono {sig.badgeCls}">{sig.label}</span>
								{:else}
									<span class="badge badge-xs badge-ghost font-mono">Awaiting run</span>
								{/if}
								{#if topic.tag}
									<V2TagPills tags={[topic.tag]} {selectedTagIds} {onToggleTag} max={2} />
								{/if}
							</div>

							<div class="text-[11px] font-mono text-base-content/50 shrink-0">
								{#if latest}
									Updated {formatUtcClockWithZone(latest.created_at, displayZone)}
								{:else}
									{topic.cadence}
								{/if}
							</div>
						</div>

						<!-- Executive Delta Summary -->
						{#if latest}
							{#if latest.delta_note}
								<div class="text-xs font-medium text-primary/95 leading-snug">
									Δ {stripMarkdown(latest.delta_note)}
								</div>
							{:else}
								<div class="text-xs font-medium text-base-content/90 leading-snug">
									{latest.headline}
								</div>
							{/if}

							{#if latest.bullets.length > 0}
								<ul class="flex flex-col gap-1">
									{#each latest.bullets.slice(0, 5) as bullet}
										<li class="text-xs text-base-content/80 flex items-start gap-1.5 leading-snug">
											<span class="text-base-content/40">•</span>
											<span>{bullet}</span>
										</li>
									{/each}
								</ul>
							{/if}
						{:else if topic.description}
							<p class="text-xs text-base-content/65 leading-snug">{topic.description}</p>
						{/if}

						<!-- Footer Actions -->
						<div class="flex items-center justify-between gap-2 flex-wrap pt-1 border-t border-base-content/10">
							<div class="flex items-center gap-1.5 flex-wrap">
								{#if topic.doc_id}
									<button
										type="button"
										class="btn btn-xs btn-primary btn-soft gap-1"
										disabled={!topic.doc_exists}
										onclick={(e) => {
											e.stopPropagation();
											onOpenDocument(topic.doc_id!, topic.title);
										}}
										title={topic.doc_exists
											? `Open rolling summary (${topic.resolved_doc_path})`
											: `Rolling summary not written yet (${topic.resolved_doc_path})`}
									>
										<FileText class="w-3 h-3" />
										<span>{topic.doc_exists ? 'Open rolling summary' : 'No summary yet'}</span>
									</button>
								{/if}

								<button
									type="button"
									class="btn btn-xs btn-ghost border border-base-content/15 gap-1 text-base-content/70"
									onclick={(e) => {
										e.stopPropagation();
										onInspectTopic(topic.id);
									}}
								>
									<History class="w-3 h-3" />
									<span>History ({topic.update_count})</span>
								</button>
							</div>

							{#if latest && latest.sources.length > 0}
								<div class="flex items-center gap-2 flex-wrap">
									{#each latest.sources.slice(0, 3) as src}
										<button
											type="button"
											class="inline-flex items-center gap-1 text-[11px] text-primary/90 hover:underline cursor-pointer"
											onclick={(e) => {
												e.stopPropagation();
												void openUrl(src.url);
											}}
										>
											<ExternalLink class="w-3 h-3" />
											<span>{src.label}</span>
										</button>
									{/each}
								</div>
							{/if}
						</div>
					</div>
				{/each}
			</div>
		{/if}
	</section>

	<!-- Bottom Section: Daily Intel Stream -->
	<div class="border-t border-base-content/10 pt-4 flex flex-col gap-4">
		{#if grouped.length === 0}
			<div
				class="rounded-xl bg-base-200/35 border border-base-content/10 px-4 py-5 text-xs text-base-content/55 flex items-center justify-between"
			>
				<span>
					{hasActiveFilters
						? 'No daily intel signals match the active tag filters.'
						: 'No ad-hoc daily intel signals recorded for this day.'}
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
							{@const isFound =
								highlightedItem?.entityType === 'intel_item' &&
								highlightedItem?.entityId === item.id}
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

								<p class="text-xs text-base-content/75 leading-relaxed">{stripMarkdown(item.summary)}</p>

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
</div>
