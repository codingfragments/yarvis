<script lang="ts">
	import {
		ChevronDown,
		ChevronRight,
		ExternalLink,
		Inbox,
		MailWarning
	} from 'lucide-svelte';
	import { formatUtcTime } from '$lib/dashboard/timezone';
	import { stripMarkdown } from '$lib/dashboard/markdown';
	import { openUrl } from '$lib/services/tauri';
	import type { EmailPreviewV2 } from '$lib/types/dashboardV2';
	import V2TagPills from './V2TagPills.svelte';

	interface Props {
		emails: EmailPreviewV2[];
		selectedEmailId?: number | null;
		highlightedItem?: { entityType: string; entityId: number } | null;
		selectedTagIds: number[];
		hasActiveFilters: boolean;
		displayZone: string;
		onInspectEmail: (email: EmailPreviewV2) => void;
		onToggleTag: (id: number) => void;
		onClearTags: () => void;
	}

	let {
		emails,
		selectedEmailId = null,
		highlightedItem = null,
		selectedTagIds,
		hasActiveFilters,
		displayZone,
		onInspectEmail,
		onToggleTag,
		onClearTags
	}: Props = $props();

	let fyiOpen = $state(true);

	const actToday = $derived(emails.filter((e) => e.bucket === 'act_today'));
	const fyi = $derived(emails.filter((e) => e.bucket !== 'act_today'));

	$effect(() => {
		if (
			highlightedItem?.entityType === 'email_item' &&
			fyi.some((e) => e.id === highlightedItem.entityId)
		) {
			fyiOpen = true;
		}
	});

	function urgencyDot(u: string): string {
		switch (u) {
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

<div class="flex flex-col gap-4 w-full">
	{#if emails.length === 0}
		<div
			class="rounded-xl bg-base-200/35 border border-base-content/10 px-4 py-6 text-xs text-base-content/55 flex items-center justify-between"
		>
			<span>
				{hasActiveFilters
					? 'No emails match the active tag filters.'
					: 'No emails summarized for this day.'}
			</span>
			{#if hasActiveFilters}
				<button type="button" class="btn btn-xs btn-ghost text-primary" onclick={onClearTags}>
					Clear filters
				</button>
			{/if}
		</div>
	{:else}
		<!-- Act Today Section -->
		<section class="flex flex-col gap-2">
			<div class="flex items-center justify-between">
				<h2 class="text-sm font-semibold text-base-content flex items-center gap-1.5">
					<MailWarning class="w-4 h-4 text-warning" />
					<span>Act Today</span>
				</h2>
				<span class="text-xs font-mono text-base-content/45">{actToday.length}</span>
			</div>

			{#if actToday.length === 0}
				<div class="rounded-lg bg-base-200/35 border border-base-content/10 px-3.5 py-3 text-xs text-base-content/50">
					No action-required emails{hasActiveFilters ? ' matching filters' : ''}.
				</div>
			{:else}
				<div class="flex flex-col gap-2">
					{#each actToday as em (em.id)}
						{@const isFound = highlightedItem?.entityType === 'email_item' && highlightedItem?.entityId === em.id}
						{@const isSelected = selectedEmailId === em.id}
						<!-- svelte-ignore a11y_click_events_have_key_events -->
						<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
						<article
							data-v2-item="email_item-{em.id}"
							onclick={() => onInspectEmail(em)}
							class="rounded-xl border px-3.5 py-3 flex flex-col gap-1.5 transition-all cursor-pointer {isFound
								? 'bg-primary/15 border-primary ring-2 ring-primary/50'
								: isSelected
									? 'bg-primary/10 border-primary/50'
									: 'bg-base-200/55 border-warning/25 hover:border-warning/50'}"
						>
							<div class="flex items-start justify-between gap-3">
								<div class="flex items-start gap-2 min-w-0">
									<span
										class="w-2 h-2 rounded-full shrink-0 mt-1.5 {urgencyDot(em.urgency)}"
										title="Urgency: {em.urgency}"
									></span>
									<div class="min-w-0">
										<h3 class="text-sm font-medium text-base-content/95 leading-snug">
											{em.subject}
										</h3>
										<div class="text-xs text-base-content/50 mt-0.5 flex items-center gap-2 flex-wrap">
											<span>{em.sender}</span>
											{#if em.received_at}
												<span class="font-mono text-[11px] text-base-content/40">
													· {formatUtcTime(em.received_at, displayZone)}
												</span>
											{/if}
										</div>
									</div>
								</div>

								{#if em.link_url}
									<button
										type="button"
										class="btn btn-xs btn-ghost border border-base-content/15 gap-1 shrink-0 text-base-content/70 hover:text-primary"
										onclick={(e) => { e.stopPropagation(); void openUrl(em.link_url); }}
									>
										<ExternalLink class="w-3 h-3" />
										<span>Gmail</span>
									</button>
								{/if}
							</div>

							<p class="text-xs text-base-content/80 leading-relaxed">{stripMarkdown(em.summary)}</p>

							{#if em.action_needed}
								<div
									class="rounded-lg bg-warning/10 border border-warning/25 px-2.5 py-1.5 text-xs font-medium text-base-content/90"
								>
									→ {em.action_needed}
								</div>
							{/if}

							<V2TagPills tags={em.tags} {selectedTagIds} {onToggleTag} />
						</article>
					{/each}
				</div>
			{/if}
		</section>

		<!-- FYI Section (collapsible) -->
		{#if fyi.length > 0}
			<section class="flex flex-col gap-2">
				<button
					type="button"
					class="flex items-center justify-between w-full text-left py-1 cursor-pointer group"
					onclick={() => (fyiOpen = !fyiOpen)}
				>
					<span class="text-sm font-semibold text-base-content/80 group-hover:text-base-content flex items-center gap-1.5">
						{#if fyiOpen}
							<ChevronDown class="w-4 h-4 text-base-content/45" />
						{:else}
							<ChevronRight class="w-4 h-4 text-base-content/45" />
						{/if}
						<Inbox class="w-4 h-4 text-base-content/55" />
						<span>FYI</span>
					</span>
					<span class="text-xs font-mono text-base-content/45">{fyi.length}</span>
				</button>

				{#if fyiOpen}
					<div class="flex flex-col gap-1.5">
						{#each fyi as em (em.id)}
							{@const isFound = highlightedItem?.entityType === 'email_item' && highlightedItem?.entityId === em.id}
							{@const isSelected = selectedEmailId === em.id}
							<!-- svelte-ignore a11y_click_events_have_key_events -->
							<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
							<article
								data-v2-item="email_item-{em.id}"
								onclick={() => onInspectEmail(em)}
								class="rounded-xl border px-3.5 py-2.5 flex flex-col gap-1.5 transition-all cursor-pointer {isFound
									? 'bg-primary/15 border-primary ring-2 ring-primary/50'
									: isSelected
										? 'bg-primary/10 border-primary/50'
										: 'bg-base-200/35 border-base-content/10 hover:border-base-content/25'}"
							>
								<div class="flex items-start justify-between gap-3">
									<div class="min-w-0">
										<h3 class="text-sm font-medium text-base-content/90 leading-snug">
											{em.subject}
										</h3>
										<div class="text-xs text-base-content/50 mt-0.5 flex items-center gap-2 flex-wrap">
											<span>{em.sender}</span>
											{#if em.received_at}
												<span class="font-mono text-[11px] text-base-content/40">
													· {formatUtcTime(em.received_at, displayZone)}
												</span>
											{/if}
										</div>
									</div>
									{#if em.link_url}
										<button
											type="button"
											class="btn btn-xs btn-ghost text-base-content/55 hover:text-primary gap-1 shrink-0"
											onclick={(e) => { e.stopPropagation(); void openUrl(em.link_url); }}
											title="Open in Gmail"
										>
											<ExternalLink class="w-3 h-3" />
										</button>
									{/if}
								</div>
								<p class="text-xs text-base-content/70 leading-relaxed">{stripMarkdown(em.summary)}</p>
								<V2TagPills tags={em.tags} {selectedTagIds} {onToggleTag} />
							</article>
						{/each}
					</div>
				{/if}
			</section>
		{/if}
	{/if}
</div>
