<script lang="ts">
	import {
		ExternalLink,
		Hash,
		MessageSquare,
		UserRound
	} from 'lucide-svelte';
	import { formatUtcTime } from '$lib/dashboard/timezone';
	import { stripMarkdown } from '$lib/dashboard/markdown';
	import { openUrl } from '$lib/services/tauri';
	import type {
		SlackChannelPreviewV2,
		SlackDmPreviewV2,
		SlackInspectSelectionV2
	} from '$lib/types/dashboardV2';
	import V2TagPills from './V2TagPills.svelte';

	interface Props {
		channels: SlackChannelPreviewV2[];
		dms: SlackDmPreviewV2[];
		selectedSlack?: SlackInspectSelectionV2 | null;
		highlightedItem?: { entityType: string; entityId: number } | null;
		selectedTagIds: number[];
		hasActiveFilters: boolean;
		displayZone: string;
		onInspectSlack: (sel: SlackInspectSelectionV2) => void;
		onToggleTag: (id: number) => void;
		onClearTags: () => void;
	}

	let {
		channels,
		dms,
		selectedSlack = null,
		highlightedItem = null,
		selectedTagIds,
		hasActiveFilters,
		displayZone,
		onInspectSlack,
		onToggleTag,
		onClearTags
	}: Props = $props();

	let activeOnly = $state(true);

	$effect(() => {
		if (highlightedItem?.entityType === 'slack_channel') {
			const target = channels.find((c) => c.id === highlightedItem.entityId);
			if (target && target.message_count === 0 && target.messages.length === 0) {
				activeOnly = false;
			}
		}
	});

	const visibleChannels = $derived(
		activeOnly
			? channels.filter((c) => c.message_count > 0 || c.messages.length > 0)
			: channels
	);
	const hiddenQuietCount = $derived(channels.length - visibleChannels.length);

	function activityBadge(level: string): string {
		switch (level) {
			case 'urgent':
				return 'badge-error badge-soft';
			case 'busy':
				return 'badge-warning badge-soft';
			case 'quiet':
				return 'badge-ghost opacity-60';
			default:
				return 'badge-info badge-soft';
		}
	}
</script>

<div class="flex flex-col gap-4 w-full">
	{#if channels.length === 0 && dms.length === 0}
		<div
			class="rounded-xl bg-base-200/35 border border-base-content/10 px-4 py-6 text-xs text-base-content/55 flex items-center justify-between"
		>
			<span>
				{hasActiveFilters
					? 'No Slack channels or DMs match the active tag filters.'
					: 'No Slack updates summarized for this day.'}
			</span>
			{#if hasActiveFilters}
				<button type="button" class="btn btn-xs btn-ghost text-primary" onclick={onClearTags}>
					Clear filters
				</button>
			{/if}
		</div>
	{:else}
		<!-- Direct Messages -->
		{#if dms.length > 0}
			<section class="flex flex-col gap-2">
				<div class="flex items-center justify-between">
					<h2 class="text-sm font-semibold text-base-content flex items-center gap-1.5">
						<UserRound class="w-4 h-4 text-primary" />
						<span>Direct Messages</span>
					</h2>
					<span class="text-xs font-mono text-base-content/45">{dms.length}</span>
				</div>

				<div class="flex flex-col gap-2">
					{#each dms as dm (dm.id)}
						{@const isFound = highlightedItem?.entityType === 'slack_dm' && highlightedItem?.entityId === dm.id}
						{@const isSelected = selectedSlack?.kind === 'dm' && selectedSlack.dm.id === dm.id}
						<!-- svelte-ignore a11y_click_events_have_key_events -->
						<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
						<article
							data-v2-item="slack_dm-{dm.id}"
							onclick={() => onInspectSlack({ kind: 'dm', dm })}
							class="rounded-xl border px-3.5 py-2.5 flex flex-col gap-1.5 transition-all cursor-pointer {isFound
								? 'bg-primary/15 border-primary ring-2 ring-primary/50'
								: isSelected
									? 'bg-primary/10 border-primary/50'
									: 'bg-base-200/50 border-base-content/10 hover:border-base-content/25'}"
						>
							<div class="flex items-center justify-between gap-2">
								<div class="flex items-center gap-2">
									<span class="text-sm font-medium text-base-content/95">{dm.sender}</span>
									<span class="font-mono text-[11px] text-base-content/45">
										{formatUtcTime(dm.posted_at, displayZone)}
									</span>
								</div>
								{#if dm.link_url}
									<button
										type="button"
										class="btn btn-xs btn-ghost border border-base-content/15 gap-1 text-base-content/65 hover:text-primary"
										onclick={(e) => { e.stopPropagation(); void openUrl(dm.link_url); }}
									>
										<ExternalLink class="w-3 h-3" />
										<span>Slack</span>
									</button>
								{/if}
							</div>
							<p class="text-xs text-base-content/80 leading-relaxed">{stripMarkdown(dm.summary)}</p>
							{#if dm.action_needed}
								<div class="text-xs font-medium text-warning">→ {dm.action_needed}</div>
							{/if}
							<V2TagPills tags={dm.tags} {selectedTagIds} {onToggleTag} />
						</article>
					{/each}
				</div>
			</section>
		{/if}

		<!-- Channels -->
		<section class="flex flex-col gap-2">
			<div class="flex items-center justify-between gap-2 flex-wrap">
				<h2 class="text-sm font-semibold text-base-content flex items-center gap-1.5">
					<MessageSquare class="w-4 h-4 text-info" />
					<span>Channels</span>
					<span class="font-mono text-xs text-base-content/45 font-normal">
						({visibleChannels.length})
					</span>
				</h2>

				<label class="flex items-center gap-1.5 text-xs text-base-content/60 cursor-pointer select-none">
					<input
						type="checkbox"
						class="checkbox checkbox-xs"
						bind:checked={activeOnly}
					/>
					<span>
						Active only{#if hiddenQuietCount > 0} ({hiddenQuietCount} quiet hidden){/if}
					</span>
				</label>
			</div>

			{#if visibleChannels.length === 0}
				<div class="rounded-lg bg-base-200/35 border border-base-content/10 px-4 py-5 text-xs text-base-content/50 flex items-center justify-between">
					<span>No active channels{hasActiveFilters ? ' matching filters' : ''}.</span>
					{#if hiddenQuietCount > 0}
						<button
							type="button"
							class="btn btn-xs btn-ghost text-primary"
							onclick={() => (activeOnly = false)}
						>
							Show {hiddenQuietCount} quiet
						</button>
					{/if}
				</div>
			{:else}
				<div class="flex flex-col gap-2">
					{#each visibleChannels as ch (ch.id)}
						{@const isFound = highlightedItem?.entityType === 'slack_channel' && highlightedItem?.entityId === ch.id}
						{@const isChSelected = selectedSlack?.kind === 'channel' && selectedSlack.channel.id === ch.id}
						<!-- svelte-ignore a11y_click_events_have_key_events -->
						<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
						<article
							data-v2-item="slack_channel-{ch.id}"
							onclick={() => onInspectSlack({ kind: 'channel', channel: ch })}
							class="rounded-xl border px-3.5 py-3 flex flex-col gap-2 transition-all cursor-pointer {isFound
								? 'bg-primary/15 border-primary ring-2 ring-primary/50'
								: isChSelected
									? 'bg-primary/10 border-primary/50'
									: 'bg-base-200/45 border-base-content/10 hover:border-base-content/25'}"
						>
							<div class="flex items-center justify-between gap-2 flex-wrap">
								<div class="flex items-center gap-2 min-w-0">
									<Hash class="w-3.5 h-3.5 text-base-content/45 shrink-0" />
									<span class="text-sm font-semibold font-mono text-base-content/95 truncate">
										{ch.channel_name.replace(/^#/, '')}
									</span>
									<span class="badge badge-xs font-mono {activityBadge(ch.activity_level)}">
										{ch.activity_level}
									</span>
									<span class="text-xs font-mono text-base-content/45">
										{ch.message_count} msg{ch.message_count === 1 ? '' : 's'}
									</span>
								</div>

								{#if ch.link_url}
									<button
										type="button"
										class="btn btn-xs btn-ghost text-base-content/60 hover:text-primary gap-1"
										onclick={(e) => { e.stopPropagation(); void openUrl(ch.link_url); }}
									>
										<ExternalLink class="w-3 h-3" />
										<span>Slack</span>
									</button>
								{/if}
							</div>

							{#if ch.summary}
								<p class="text-xs text-base-content/80 leading-relaxed">{stripMarkdown(ch.summary)}</p>
							{/if}

							<V2TagPills tags={ch.tags} {selectedTagIds} {onToggleTag} />

							<!-- Message-level highlights -->
							{#if ch.messages.length > 0}
								<div class="mt-0.5 pt-2 border-t border-base-content/10 flex flex-col gap-1.5">
									{#each ch.messages as msg (msg.id)}
										{@const isMsgFound = highlightedItem?.entityType === 'slack_message' && highlightedItem?.entityId === msg.id}
										{@const isMsgSelected = selectedSlack?.kind === 'message' && selectedSlack.message.id === msg.id}
										{@const directUrl = msg.link_url || ch.link_url}
										<!-- svelte-ignore a11y_click_events_have_key_events -->
										<!-- svelte-ignore a11y_no_static_element_interactions -->
										<div
											data-v2-item="slack_message-{msg.id}"
											onclick={(e) => { e.stopPropagation(); onInspectSlack({ kind: 'message', channel: ch, message: msg }); }}
											class="rounded-lg px-2.5 py-2 flex flex-col gap-1 transition-all cursor-pointer border {isMsgFound
												? 'bg-primary/20 border-primary ring-2 ring-primary/55'
												: isMsgSelected
													? 'bg-primary/15 border-primary/50'
													: 'bg-base-300/35 border-transparent hover:border-base-content/15'}"
										>
											<div class="flex items-center justify-between gap-2 text-xs">
												<span class="font-medium text-base-content/90">{msg.author}</span>
												<div class="flex items-center gap-2 shrink-0">
													<span class="font-mono text-[11px] text-base-content/45">
														{formatUtcTime(msg.posted_at, displayZone)}
													</span>
													{#if directUrl}
														<button
															type="button"
															class="btn btn-xs btn-ghost h-5 min-h-5 px-1.5 text-[11px] text-base-content/60 hover:text-primary gap-1"
															onclick={(e) => { e.stopPropagation(); void openUrl(directUrl); }}
															title={msg.link_url ? 'Open Slack message' : 'Open Slack channel'}
														>
															<ExternalLink class="w-3 h-3" />
															<span>Open</span>
														</button>
													{/if}
												</div>
											</div>
											<p class="text-xs text-base-content/75 leading-snug">{stripMarkdown(msg.summary)}</p>
											<V2TagPills tags={msg.tags} {selectedTagIds} {onToggleTag} max={4} />
										</div>
									{/each}
								</div>
							{/if}
						</article>
					{/each}
				</div>
			{/if}
		</section>
	{/if}
</div>
