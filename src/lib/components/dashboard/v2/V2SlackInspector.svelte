<script lang="ts">
	import {
		Calendar,
		CheckSquare,
		Compass,
		ExternalLink,
		Hash,
		Loader2,
		Mail,
		MessageSquare,
		Plus,
		Square,
		UserRound
	} from 'lucide-svelte';
	import { formatUtcTime, formatUtcTimeWithAge } from '$lib/dashboard/timezone';
	import { openUrl } from '$lib/services/tauri';
	import { openActionSource, resolveActionSource } from '$lib/dashboard/actionSource';
	import type {
		CreateManualActionInputV2,
		RelatedContextV2,
		SlackInspectSelectionV2
	} from '$lib/types/dashboardV2';
	import V2TagPills from './V2TagPills.svelte';
	import V2ClaudeInstructionBox from './V2ClaudeInstructionBox.svelte';
	import V2Markdown from './V2Markdown.svelte';

	interface Props {
		selection: SlackInspectSelectionV2;
		related: RelatedContextV2 | null;
		loading: boolean;
		error: string | null;
		selectedTagIds: number[];
		displayZone: string;
		briefingDate?: string | null;
		onToggleTag: (id: number) => void;
		onInspectEvent: (eventId: number) => void;
		onInspectTopic: (topicId: number) => void;
		onCreateAction: (input: CreateManualActionInputV2) => Promise<unknown>;
		onToggleActionDone: (id: number, currentStatus: string) => void;
		onRefreshRelated: () => Promise<void>;
	}

	let {
		selection,
		related,
		loading,
		error,
		selectedTagIds,
		displayZone,
		briefingDate = null,
		onToggleTag,
		onInspectEvent,
		onInspectTopic,
		onCreateAction,
		onToggleActionDone,
		onRefreshRelated
	}: Props = $props();

	let addingAction = $state(false);
	let newActionTitle = $state('');
	let newActionUrgency = $state<'normal' | 'high' | 'critical'>('normal');
	let newActionDue = $state('');
	let savingAction = $state(false);

	const directUrl = $derived.by(() => {
		if (selection.kind === 'message') {
			return selection.message.link_url || selection.channel.link_url || null;
		}
		if (selection.kind === 'dm') {
			return selection.dm.link_url || null;
		}
		return selection.channel.link_url || null;
	});

	const selectionTags = $derived.by(() => {
		if (selection.kind === 'message') {
			const seen = new Set<number>();
			return [...selection.message.tags, ...selection.channel.tags].filter((t) => {
				if (seen.has(t.id)) return false;
				seen.add(t.id);
				return true;
			});
		}
		if (selection.kind === 'dm') return selection.dm.tags;
		return selection.channel.tags;
	});

	function openAddAction() {
		if (selection.kind === 'message') {
			newActionTitle = `Follow up with ${selection.message.author} (${selection.channel.channel_name})`;
			newActionUrgency =
				selection.message.urgency === 'critical' || selection.message.urgency === 'high'
					? selection.message.urgency
					: 'normal';
		} else if (selection.kind === 'dm') {
			newActionTitle = selection.dm.action_needed?.trim() || `Reply to ${selection.dm.sender} on Slack`;
			newActionUrgency =
				selection.dm.urgency === 'critical' || selection.dm.urgency === 'high'
					? selection.dm.urgency
					: 'normal';
		} else {
			newActionTitle = `Follow up in ${selection.channel.channel_name}`;
			newActionUrgency = selection.channel.activity_level === 'urgent' ? 'high' : 'normal';
		}
		newActionDue = '';
		addingAction = true;
	}

	async function submitAction(e: SubmitEvent) {
		e.preventDefault();
		const title = newActionTitle.trim();
		if (!title) return;
		savingAction = true;
		try {
			const detail =
				selection.kind === 'message'
					? `${selection.channel.channel_name} · ${selection.message.author}: ${selection.message.summary}`
					: selection.kind === 'dm'
						? `Slack DM from ${selection.dm.sender}: ${selection.dm.summary}`
						: `${selection.channel.channel_name}: ${selection.channel.summary}`;
			const srcUrl =
				selection.kind === 'message'
					? selection.message.link_url || selection.channel.link_url || null
					: selection.kind === 'dm'
						? selection.dm.link_url || null
						: selection.channel.link_url || null;
			const srcLabel =
				selection.kind === 'dm'
					? `Slack DM (${selection.dm.sender})`
					: selection.channel.channel_name;
			await onCreateAction({
				title,
				details: detail,
				source: 'slack',
				source_url: srcUrl,
				source_label: srcLabel,
				urgency: newActionUrgency,
				due_date: newActionDue.trim() || null,
				tag_ids: selectionTags.map((t) => t.id)
			});
			addingAction = false;
			newActionTitle = '';
			await onRefreshRelated();
		} finally {
			savingAction = false;
		}
	}
</script>

<div class="flex flex-col gap-3.5 p-3.5">
	<!-- Header -->
	<div class="flex flex-col gap-2 pb-3 border-b border-base-content/10">
		<div class="flex items-center justify-between gap-2 flex-wrap">
			<div class="flex items-center gap-1.5 min-w-0">
				{#if selection.kind === 'dm'}
					<UserRound class="w-4 h-4 text-primary shrink-0" />
					<span class="text-sm font-semibold text-base-content truncate">{selection.dm.sender}</span>
					<span class="badge badge-xs badge-primary badge-soft font-mono">DM</span>
				{:else}
					<Hash class="w-4 h-4 text-info shrink-0" />
					<span class="text-sm font-semibold font-mono text-base-content truncate">
						{selection.channel.channel_name.replace(/^#/, '')}
					</span>
					<span class="badge badge-xs badge-info badge-soft font-mono">
						{selection.kind === 'message' ? selection.message.urgency : selection.channel.activity_level}
					</span>
				{/if}
			</div>

			{#if directUrl}
				<button
					type="button"
					class="btn btn-xs btn-primary gap-1 shrink-0"
					onclick={() => void openUrl(directUrl)}
				>
					<ExternalLink class="w-3 h-3" />
					<span>Open in Slack</span>
				</button>
			{/if}
		</div>

		{#if selection.kind === 'message'}
			<div class="text-xs text-base-content/60 flex items-center gap-2 flex-wrap">
				<span class="font-medium text-base-content/85">{selection.message.author}</span>
				{#if selection.message.bucket === 'unanswered'}
					<span class="badge badge-xs badge-warning badge-soft font-mono">Unanswered</span>
				{:else if selection.message.bucket === 'saved'}
					<span class="badge badge-xs badge-secondary badge-soft font-mono">Saved</span>
				{:else if selection.message.bucket === 'rolling'}
					<span class="badge badge-xs badge-ghost font-mono text-base-content/55">Earlier</span>
				{/if}
				<span class="font-mono text-[11px] text-base-content/45">
					· {formatUtcTimeWithAge(selection.message.posted_at, displayZone, briefingDate)}
				</span>
			</div>
		{:else if selection.kind === 'dm'}
			<div class="text-[11px] font-mono text-base-content/45 flex items-center gap-2 flex-wrap">
				<span>{formatUtcTimeWithAge(selection.dm.posted_at, displayZone, briefingDate)} · urgency: {selection.dm.urgency}</span>
				{#if selection.dm.bucket === 'unanswered'}
					<span class="badge badge-xs badge-warning badge-soft font-mono">Unanswered</span>
				{:else if selection.dm.bucket === 'saved'}
					<span class="badge badge-xs badge-secondary badge-soft font-mono">Saved</span>
				{/if}
			</div>
		{:else}
			<div class="text-[11px] font-mono text-base-content/45">
				{selection.channel.message_count} message{selection.channel.message_count === 1 ? '' : 's'}
			</div>
		{/if}

		<V2TagPills tags={selectionTags} {selectedTagIds} {onToggleTag} />
	</div>

	<!-- Primary Content -->
	<section class="flex flex-col gap-2">
		{#if selection.kind === 'message'}
			<V2Markdown
				text={selection.message.summary}
				class="text-xs text-base-content/85 leading-relaxed"
			/>
			{#if selection.channel.summary}
				<div class="rounded-lg bg-base-200/50 border border-base-content/10 px-2.5 py-2 text-xs text-base-content/70">
					<div class="text-[10px] uppercase tracking-wider font-semibold text-base-content/45 mb-0.5">
						Channel Digest
					</div>
					<V2Markdown text={selection.channel.summary} class="text-xs text-base-content/70 leading-relaxed" />
				</div>
			{/if}
		{:else if selection.kind === 'dm'}
			<V2Markdown
				text={selection.dm.summary}
				class="text-xs text-base-content/85 leading-relaxed"
			/>
			{#if selection.dm.action_needed}
				<div class="rounded-lg bg-warning/10 border border-warning/25 px-3 py-2 text-xs text-warning font-medium">
					→ {selection.dm.action_needed}
				</div>
			{/if}
		{:else}
			{#if selection.channel.summary}
				<V2Markdown
					text={selection.channel.summary}
					class="text-xs text-base-content/85 leading-relaxed"
				/>
			{/if}
			{#if selection.channel.messages.length > 0}
				<div class="flex flex-col gap-1.5 pt-1">
					<div class="text-[10px] uppercase tracking-wider font-semibold text-base-content/45">
						Messages ({selection.channel.messages.length})
					</div>
					{#each selection.channel.messages as m (m.id)}
						{@const mUrl = m.link_url || selection.channel.link_url}
						<div class="rounded-lg bg-base-200/55 border border-base-content/10 px-2.5 py-2 flex flex-col gap-1">
							<div class="flex items-center justify-between gap-2 text-xs">
								<span class="font-medium text-base-content/90">{m.author}</span>
								<div class="flex items-center gap-1.5">
									<span class="font-mono text-[11px] text-base-content/45">
										{formatUtcTimeWithAge(m.posted_at, displayZone, briefingDate)}
									</span>
									{#if mUrl}
										<button
											type="button"
											class="btn btn-xs btn-ghost h-5 min-h-5 px-1.5 text-[11px] text-primary gap-1"
											onclick={() => void openUrl(mUrl)}
										>
											<ExternalLink class="w-3 h-3" />
											<span>Open</span>
										</button>
									{/if}
								</div>
							</div>
							<V2Markdown text={m.summary} class="text-xs text-base-content/75 leading-snug" />
						</div>
					{/each}
				</div>
			{/if}
		{/if}
	</section>

	<!-- Follow-up Actions -->
	<section class="flex flex-col gap-2 pt-2 border-t border-base-content/10">
		<div class="flex items-center justify-between">
			<h4 class="text-xs uppercase tracking-wider font-semibold text-base-content/55 flex items-center gap-1.5">
				<CheckSquare class="w-3.5 h-3.5 text-primary" />
				<span>Follow-up Actions</span>
				{#if related && related.related_actions.length > 0}
					<span class="font-mono text-[11px] text-base-content/40">{related.related_actions.length}</span>
				{/if}
			</h4>
			<button type="button" class="btn btn-xs btn-ghost text-primary gap-1" onclick={openAddAction}>
				<Plus class="w-3 h-3" />
				<span>Add task</span>
			</button>
		</div>

		{#if addingAction}
			<form
				class="rounded-lg bg-base-200/70 border border-primary/30 p-2.5 flex flex-col gap-2"
				onsubmit={submitAction}
			>
				<input
					type="text"
					class="input input-xs input-bordered w-full text-xs"
					placeholder="Action title…"
					bind:value={newActionTitle}
				/>
				<div class="flex items-center gap-1.5 flex-wrap">
					<select class="select select-xs select-bordered text-xs" bind:value={newActionUrgency}>
						<option value="normal">Normal</option>
						<option value="high">High</option>
						<option value="critical">Critical</option>
					</select>
					<input
						type="date"
						class="input input-xs input-bordered text-xs font-mono"
						bind:value={newActionDue}
					/>
					<div class="flex-1"></div>
					<button type="button" class="btn btn-xs btn-ghost" onclick={() => (addingAction = false)}>
						Cancel
					</button>
					<button type="submit" class="btn btn-xs btn-primary" disabled={savingAction}>
						{savingAction ? 'Saving…' : 'Save'}
					</button>
				</div>
			</form>
		{/if}

		{#if related && related.related_actions.length > 0}
			<div class="flex flex-col gap-1.5">
				{#each related.related_actions as act (act.id)}
					{@const srcLink = resolveActionSource(act)}
					<div class="rounded-lg bg-base-200/50 border border-base-content/10 px-2.5 py-2 flex items-start gap-2">
						<button
							type="button"
							class="mt-0.5 text-base-content/60 hover:text-primary cursor-pointer"
							onclick={() => {
								onToggleActionDone(act.id, act.status);
								setTimeout(() => void onRefreshRelated(), 250);
							}}
						>
							{#if act.status === 'done'}
								<CheckSquare class="w-3.5 h-3.5 text-success" />
							{:else}
								<Square class="w-3.5 h-3.5" />
							{/if}
						</button>
						<div class="min-w-0 flex-1">
							<div class="flex items-start justify-between gap-2">
								<div class="text-xs font-medium {act.status === 'done' ? 'line-through text-base-content/45' : 'text-base-content/90'}">
									{act.title}
								</div>
								{#if srcLink}
									<button
										type="button"
										class="btn btn-xs btn-ghost h-5 min-h-5 px-1 text-[10px] font-mono text-primary/85 hover:text-primary gap-0.5 shrink-0"
										onclick={() => void openActionSource(srcLink)}
										title="Open source ({srcLink.url})"
									>
										<ExternalLink class="w-2.5 h-2.5" />
										<span>{srcLink.label}</span>
									</button>
								{/if}
							</div>
							<div class="text-[11px] font-mono text-base-content/45">
								{act.source}{act.due_date ? ` · due ${act.due_date}` : ''} · {act.match_reason}
							</div>
						</div>
					</div>
				{/each}
			</div>
		{:else if !loading && !addingAction}
			<p class="text-xs text-base-content/45">No related actions linked yet.</p>
		{/if}
	</section>

	<!-- Cross-Entity Related Context -->
	{#if loading}
		<div class="flex items-center gap-2 text-xs text-base-content/50 py-2">
			<Loader2 class="w-3.5 h-3.5 animate-spin" />
			<span>Finding related meetings, emails &amp; topics…</span>
		</div>
	{:else if error}
		<p class="text-xs text-error">{error}</p>
	{:else if related}
		{#if related.related_events.length > 0}
			<section class="flex flex-col gap-1.5 pt-2 border-t border-base-content/10">
				<h4 class="text-xs uppercase tracking-wider font-semibold text-base-content/55 flex items-center gap-1.5">
					<Calendar class="w-3.5 h-3.5 text-primary" />
					<span>Related Meetings ({related.related_events.length})</span>
				</h4>
				{#each related.related_events as ev (ev.id)}
					<button
						type="button"
						class="w-full text-left rounded-lg bg-base-200/50 hover:bg-base-200 border border-base-content/10 px-2.5 py-2 flex items-center justify-between gap-2 transition-colors cursor-pointer"
						onclick={() => onInspectEvent(ev.id)}
					>
						<div class="min-w-0">
							<div class="text-xs font-medium text-base-content/90 truncate">{ev.title}</div>
							<div class="text-[11px] font-mono text-base-content/45">
								{ev.date} · {formatUtcTime(ev.start_at, displayZone)}
							</div>
						</div>
						<span class="text-[11px] text-primary shrink-0">Inspect →</span>
					</button>
				{/each}
			</section>
		{/if}

		{#if related.related_emails.length > 0}
			<section class="flex flex-col gap-1.5 pt-2 border-t border-base-content/10">
				<h4 class="text-xs uppercase tracking-wider font-semibold text-base-content/55 flex items-center gap-1.5">
					<Mail class="w-3.5 h-3.5 text-warning" />
					<span>Related Emails ({related.related_emails.length})</span>
				</h4>
				{#each related.related_emails as em (em.id)}
					<div class="rounded-lg bg-base-200/45 border border-base-content/10 px-2.5 py-2 flex flex-col gap-1">
						<div class="flex items-center justify-between gap-2">
							<span class="text-xs font-medium text-base-content/90 truncate">{em.subject}</span>
							{#if em.link_url}
								<button
									type="button"
									class="text-base-content/50 hover:text-primary shrink-0 cursor-pointer"
									onclick={() => void openUrl(em.link_url)}
									title="Open in Gmail"
								>
									<ExternalLink class="w-3 h-3" />
								</button>
							{/if}
						</div>
						<div class="text-[11px] text-base-content/50 font-mono">{em.date} · {em.sender}</div>
						<p class="text-xs text-base-content/75 line-clamp-2">{em.summary}</p>
					</div>
				{/each}
			</section>
		{/if}

		{#if related.related_slack_messages.length > 0}
			<section class="flex flex-col gap-1.5 pt-2 border-t border-base-content/10">
				<h4 class="text-xs uppercase tracking-wider font-semibold text-base-content/55 flex items-center gap-1.5">
					<MessageSquare class="w-3.5 h-3.5 text-info" />
					<span>Other Related Slack ({related.related_slack_messages.length})</span>
				</h4>
				{#each related.related_slack_messages as sm (sm.id)}
					<div class="rounded-lg bg-base-200/45 border border-base-content/10 px-2.5 py-2 flex flex-col gap-1">
						<div class="flex items-center justify-between gap-2 text-[11px]">
							<span class="font-mono font-semibold text-info truncate">{sm.channel_name}</span>
							{#if sm.link_url}
								<button
									type="button"
									class="btn btn-xs btn-ghost h-5 min-h-5 px-1.5 text-[11px] text-primary gap-1"
									onclick={() => void openUrl(sm.link_url)}
								>
									<ExternalLink class="w-3 h-3" />
									<span>Open</span>
								</button>
							{/if}
						</div>
						<p class="text-xs text-base-content/75 leading-snug">
							<span class="font-medium text-base-content/90">{sm.author}:</span> {sm.summary}
						</p>
					</div>
				{/each}
			</section>
		{/if}

		{#if related.related_topics.length > 0}
			<section class="flex flex-col gap-1.5 pt-2 border-t border-base-content/10">
				<h4 class="text-xs uppercase tracking-wider font-semibold text-base-content/55 flex items-center gap-1.5">
					<Compass class="w-3.5 h-3.5 text-secondary" />
					<span>Watchlist Context</span>
				</h4>
				{#each related.related_topics as top (top.id)}
					<button
						type="button"
						class="w-full text-left rounded-lg bg-base-200/50 hover:bg-base-200 border border-base-content/10 px-2.5 py-2 flex items-center justify-between gap-2 transition-colors cursor-pointer"
						onclick={() => onInspectTopic(top.id)}
					>
						<div class="min-w-0">
							<div class="text-xs font-medium text-base-content/90 truncate">{top.title}</div>
							{#if top.latest_headline}
								<div class="text-[11px] text-base-content/60 truncate">{top.latest_headline}</div>
							{/if}
						</div>
						<span class="text-[11px] text-secondary shrink-0">Brief →</span>
					</button>
				{/each}
			</section>
		{/if}
	{/if}

	<!-- Per-item Claude instruction box (#2) -->
	<V2ClaudeInstructionBox
		entityType={selection.kind === 'message'
			? 'slack_message'
			: selection.kind === 'dm'
				? 'slack_dm'
				: 'slack_channel'}
		entityId={selection.kind === 'message'
			? selection.message.id
			: selection.kind === 'dm'
				? selection.dm.id
				: selection.channel.id}
		entityTitle={selection.kind === 'dm'
			? `DM: ${selection.dm.sender}`
			: selection.kind === 'message'
				? `${selection.channel.channel_name} · ${selection.message.author}`
				: selection.channel.channel_name}
	/>
</div>
