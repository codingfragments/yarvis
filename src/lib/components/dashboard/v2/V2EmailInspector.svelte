<script lang="ts">
	import {
		Calendar,
		CheckSquare,
		Compass,
		ExternalLink,
		Loader2,
		Mail,
		MailWarning,
		MessageSquare,
		Plus,
		Square
	} from 'lucide-svelte';
	import { formatUtcTime } from '$lib/dashboard/timezone';
	import { openUrl } from '$lib/services/tauri';
	import { openActionSource, resolveActionSource } from '$lib/dashboard/actionSource';
	import type {
		CreateManualActionInputV2,
		EmailPreviewV2,
		RelatedContextV2
	} from '$lib/types/dashboardV2';
	import V2TagPills from './V2TagPills.svelte';
	import V2ClaudeInstructionBox from './V2ClaudeInstructionBox.svelte';
	import V2Markdown from './V2Markdown.svelte';

	interface Props {
		email: EmailPreviewV2;
		related: RelatedContextV2 | null;
		loading: boolean;
		error: string | null;
		selectedTagIds: number[];
		displayZone: string;
		onToggleTag: (id: number) => void;
		onInspectEvent: (eventId: number) => void;
		onInspectTopic: (topicId: number) => void;
		onCreateAction: (input: CreateManualActionInputV2) => Promise<unknown>;
		onToggleActionDone: (id: number, currentStatus: string) => void;
		onRefreshRelated: () => Promise<void>;
	}

	let {
		email,
		related,
		loading,
		error,
		selectedTagIds,
		displayZone,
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

	function openAddAction() {
		newActionTitle = email.action_needed?.trim() || `Follow up: ${email.subject}`;
		newActionUrgency = email.urgency === 'critical' || email.urgency === 'high' ? email.urgency : 'normal';
		newActionDue = '';
		addingAction = true;
	}

	async function submitAction(e: SubmitEvent) {
		e.preventDefault();
		const title = newActionTitle.trim();
		if (!title) return;
		savingAction = true;
		try {
			await onCreateAction({
				title,
				details: `From email: ${email.subject} (${email.sender})`,
				source: 'email',
				source_url: email.link_url || null,
				source_label: 'Gmail',
				urgency: newActionUrgency,
				due_date: newActionDue.trim() || null,
				tag_ids: email.tags.map((t) => t.id)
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
	<!-- Email Header -->
	<div class="flex flex-col gap-2 pb-3 border-b border-base-content/10">
		<div class="flex items-center justify-between gap-2 flex-wrap">
			<div class="flex items-center gap-1.5">
				{#if email.bucket === 'act_today'}
					<span class="badge badge-xs badge-warning badge-soft gap-1">
						<MailWarning class="w-3 h-3" />
						Act Today
					</span>
				{:else}
					<span class="badge badge-xs badge-ghost gap-1">
						<Mail class="w-3 h-3" />
						FYI
					</span>
				{/if}
				<span class="badge badge-xs font-mono {email.urgency === 'critical'
					? 'badge-error badge-soft'
					: email.urgency === 'high'
						? 'badge-warning badge-soft'
						: 'badge-ghost'}">
					{email.urgency}
				</span>
			</div>

			{#if email.link_url}
				<button
					type="button"
					class="btn btn-xs btn-primary gap-1"
					onclick={() => void openUrl(email.link_url)}
				>
					<ExternalLink class="w-3 h-3" />
					<span>Open in Gmail</span>
				</button>
			{/if}
		</div>

		<h3 class="text-sm font-semibold text-base-content leading-snug">{email.subject}</h3>

		<div class="text-xs text-base-content/60 flex items-center gap-2 flex-wrap">
			<span>{email.sender}</span>
			{#if email.received_at}
				<span class="font-mono text-[11px] text-base-content/45">
					· {formatUtcTime(email.received_at, displayZone)}
				</span>
			{/if}
		</div>

		<V2TagPills tags={email.tags} {selectedTagIds} {onToggleTag} />
	</div>

	<!-- Summary & Action Needed -->
	<section class="flex flex-col gap-2">
		<V2Markdown text={email.summary} class="text-xs text-base-content/85 leading-relaxed" />
		{#if email.action_needed}
			<div class="rounded-lg bg-warning/10 border border-warning/25 px-3 py-2 text-xs text-warning font-medium">
				→ {email.action_needed}
			</div>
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
			<button
				type="button"
				class="btn btn-xs btn-ghost text-primary gap-1"
				onclick={openAddAction}
			>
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
							title={act.status === 'done' ? 'Reopen action' : 'Mark done'}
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
			<p class="text-xs text-base-content/45">No related follow-up tasks yet.</p>
		{/if}
	</section>

	<!-- Related Context Loading / Error -->
	{#if loading}
		<div class="flex items-center gap-2 text-xs text-base-content/50 py-2">
			<Loader2 class="w-3.5 h-3.5 animate-spin" />
			<span>Finding related Slack messages, meetings &amp; history…</span>
		</div>
	{:else if error}
		<p class="text-xs text-error">{error}</p>
	{:else if related}
		<!-- Related Slack Messages -->
		{#if related.related_slack_messages.length > 0}
			<section class="flex flex-col gap-1.5 pt-2 border-t border-base-content/10">
				<h4 class="text-xs uppercase tracking-wider font-semibold text-base-content/55 flex items-center gap-1.5">
					<MessageSquare class="w-3.5 h-3.5 text-info" />
					<span>Related Slack ({related.related_slack_messages.length})</span>
				</h4>
				{#each related.related_slack_messages as sm (sm.id)}
					<div class="rounded-lg bg-base-200/50 border border-base-content/10 px-2.5 py-2 flex flex-col gap-1">
						<div class="flex items-center justify-between gap-2 text-[11px]">
							<span class="font-mono font-semibold text-info truncate">{sm.channel_name}</span>
							<div class="flex items-center gap-1.5 shrink-0">
								<span class="font-mono text-base-content/45">{sm.date}</span>
								{#if sm.link_url}
									<button
										type="button"
										class="btn btn-xs btn-ghost h-5 min-h-5 px-1.5 text-[11px] text-primary gap-1"
										onclick={() => void openUrl(sm.link_url)}
									>
										<ExternalLink class="w-3 h-3" />
										<span>Slack</span>
									</button>
								{/if}
							</div>
						</div>
						<div class="text-xs text-base-content/80 leading-snug">
							<span class="font-medium text-base-content/95">{sm.author}:</span> {sm.summary}
						</div>
					</div>
				{/each}
			</section>
		{/if}

		<!-- Related Meetings -->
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
								{ev.date} · {formatUtcTime(ev.start_at, displayZone)} · {ev.match_reason}
							</div>
						</div>
						<span class="text-[11px] text-primary shrink-0">Inspect →</span>
					</button>
				{/each}
			</section>
		{/if}

		<!-- Related Earlier Emails -->
		{#if related.related_emails.length > 0}
			<section class="flex flex-col gap-1.5 pt-2 border-t border-base-content/10">
				<h4 class="text-xs uppercase tracking-wider font-semibold text-base-content/55 flex items-center gap-1.5">
					<Mail class="w-3.5 h-3.5 text-warning" />
					<span>Related Email History ({related.related_emails.length})</span>
				</h4>
				{#each related.related_emails as re (re.id)}
					<div class="rounded-lg bg-base-200/45 border border-base-content/10 px-2.5 py-2 flex flex-col gap-1">
						<div class="flex items-center justify-between gap-2">
							<span class="text-xs font-medium text-base-content/90 truncate">{re.subject}</span>
							{#if re.link_url}
								<button
									type="button"
									class="text-base-content/50 hover:text-primary shrink-0 cursor-pointer"
									onclick={() => void openUrl(re.link_url)}
									title="Open in Gmail"
								>
									<ExternalLink class="w-3 h-3" />
								</button>
							{/if}
						</div>
						<div class="text-[11px] text-base-content/50 font-mono">
							{re.date} · {re.sender}
						</div>
						<p class="text-xs text-base-content/75 line-clamp-2">{re.summary}</p>
					</div>
				{/each}
			</section>
		{/if}

		<!-- Related Topics -->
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
							<div class="text-xs font-medium text-base-content/90 truncate">
								{top.title}
								{#if top.stage}
									<span class="text-[11px] font-mono text-base-content/45 ml-1">({top.stage})</span>
								{/if}
							</div>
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
		entityType="email_item"
		entityId={email.id}
		entityTitle={email.subject}
	/>
</div>
