<script lang="ts">
	import {
		AlertTriangle,
		BookOpen,
		Calendar,
		Check,
		CheckCircle2,
		Clock,
		ExternalLink,
		FileText,
		FolderOpen,
		HelpCircle,
		Mail,
		MapPin,
		MessageSquare,
		Plus,
		Square,
		SquareCheck,
		Users,
		Video,
		XCircle
	} from 'lucide-svelte';
	import { formatUtcClockWithZone, formatUtcTime } from '$lib/dashboard/timezone';
	import { openUrl } from '$lib/services/tauri';
	import type {
		CalendarEventDetailV2,
		CreateManualActionInputV2
	} from '$lib/types/dashboardV2';
	import { openActionSource, resolveActionSource } from '$lib/dashboard/actionSource';
	import V2TagPills from './V2TagPills.svelte';
	import V2ClaudeInstructionBox from './V2ClaudeInstructionBox.svelte';
	import V2Markdown from './V2Markdown.svelte';

	interface Props {
		detail: CalendarEventDetailV2 | null;
		loading: boolean;
		error: string | null;
		selectedTagIds: number[];
		displayZone: string;
		onCreateAction?: (input: CreateManualActionInputV2) => Promise<unknown>;
		onToggleTag: (id: number) => void;
		onToggleConflictResolved: (id: number, currentResolved: boolean) => void;
		onToggleActionDone: (id: number, currentStatus: string) => void;
		onOpenDocument: (docId: number, title: string) => void;
		onOpenDocumentExternal: (docId: number, reveal: boolean) => void;
	}

	let {
		detail,
		loading,
		error,
		selectedTagIds,
		displayZone,
		onCreateAction,
		onToggleTag,
		onToggleConflictResolved,
		onToggleActionDone,
		onOpenDocument,
		onOpenDocumentExternal
	}: Props = $props();

	let followUpTitle = $state('');
	let addingFollowUp = $state(false);

	async function handleAddFollowUp(e: SubmitEvent) {
		e.preventDefault();
		const title = followUpTitle.trim();
		if (!title || !detail || !onCreateAction || addingFollowUp) return;
		addingFollowUp = true;
		try {
			await onCreateAction({
				title,
				urgency: 'normal',
				event_id: detail.id,
				first_seen_date: detail.date,
				tag_ids: detail.tags.map((t) => t.id)
			});
			followUpTitle = '';
		} finally {
			addingFollowUp = false;
		}
	}

	function rsvpMeta(status: string): { label: string; cls: string } {
		switch (status) {
			case 'accepted':
				return { label: 'Accepted', cls: 'text-success' };
			case 'tentative':
				return { label: 'Tentative', cls: 'text-warning' };
			case 'declined':
				return { label: 'Declined', cls: 'text-error' };
			default:
				return { label: 'No response', cls: 'text-base-content/45' };
		}
	}
</script>

{#if loading && !detail}
	<div class="p-6 flex items-center justify-center text-xs text-base-content/50">
		Loading event details…
	</div>
{:else if error}
	<div class="p-4 text-xs text-error">
		Failed to load event detail: <span class="font-mono">{error}</span>
	</div>
{:else if detail}
	<div class="p-3.5 flex flex-col gap-4 overflow-y-auto overscroll-contain flex-1 min-h-0">
		<!-- 1. Header & Quick Actions -->
		<section class="flex flex-col gap-2">
			<h3 class="text-sm font-semibold text-base-content leading-snug">
				{detail.title}
			</h3>

			<div class="flex flex-col gap-0.5 text-xs font-mono text-base-content/70">
				<span>
					{formatUtcTime(detail.start_at, displayZone)}–{formatUtcClockWithZone(
						detail.end_at,
						displayZone
					)}
				</span>
				<span class="text-[11px] text-base-content/40">
					UTC {detail.start_at.slice(11, 16)}–{detail.end_at.slice(11, 16)}Z
				</span>
			</div>

			{#if detail.location}
				<div class="flex items-center gap-1.5 text-xs text-base-content/65">
					<MapPin class="w-3.5 h-3.5 shrink-0 text-base-content/45" />
					<span>{detail.location}</span>
				</div>
			{/if}

			<V2TagPills tags={detail.tags} {selectedTagIds} {onToggleTag} max={10} />

			<!-- Quick action buttons -->
			<div class="flex items-center gap-1.5 flex-wrap pt-0.5">
				{#if detail.meeting_url}
					<button
						type="button"
						class="btn btn-xs btn-primary gap-1"
						onclick={() => void openUrl(detail.meeting_url)}
					>
						<Video class="w-3 h-3" />
						<span>Join</span>
					</button>
				{/if}
				{#if detail.calendar_url}
					<button
						type="button"
						class="btn btn-xs btn-ghost border border-base-content/15 gap-1"
						onclick={() => void openUrl(detail.calendar_url)}
					>
						<Calendar class="w-3 h-3" />
						<span>Calendar</span>
					</button>
				{/if}
				{#if detail.doc_url}
					<button
						type="button"
						class="btn btn-xs btn-ghost border border-base-content/15 gap-1"
						onclick={() => void openUrl(detail.doc_url)}
					>
						<ExternalLink class="w-3 h-3" />
						<span>Doc</span>
					</button>
				{/if}
			</div>
		</section>

		<!-- 2. Conflicts -->
		{#if detail.conflicts.length > 0}
			<section class="flex flex-col gap-2">
				{#each detail.conflicts as c (c.id)}
					<div
						class="rounded-lg border px-3 py-2.5 flex flex-col gap-1.5 {c.resolved
							? 'bg-base-200/40 border-base-content/10 opacity-70'
							: 'bg-warning/10 border-warning/30'}"
					>
						<div class="flex items-center justify-between gap-2">
							<span
								class="flex items-center gap-1.5 text-xs font-semibold {c.resolved
									? 'text-base-content/60'
									: 'text-warning'}"
							>
								<AlertTriangle class="w-3.5 h-3.5" />
								<span>
									{c.resolved ? 'Resolved conflict' : 'Schedule conflict'} ·
									{formatUtcTime(c.conflict_time, displayZone)}
								</span>
							</span>
							<button
								type="button"
								class="btn btn-xs btn-ghost h-5 min-h-0 px-1.5 text-[11px]"
								onclick={() => onToggleConflictResolved(c.id, c.resolved)}
							>
								{c.resolved ? 'Reopen' : 'Resolve'}
							</button>
						</div>
						<p class="text-xs text-base-content/75 leading-snug">{c.description}</p>
						{#if c.action_needed && !c.resolved}
							<p class="text-xs font-medium text-base-content/90">→ {c.action_needed}</p>
						{/if}
					</div>
				{/each}
			</section>
		{/if}

		<!-- 3. Incremental Updates (e.g. midday Slack summaries) -->
		{#if detail.updates.length > 0}
			<section class="flex flex-col gap-2">
				<div class="flex items-center justify-between">
					<h4 class="text-xs uppercase tracking-wider font-semibold text-info flex items-center gap-1.5">
						<MessageSquare class="w-3.5 h-3.5" />
						<span>Live Updates</span>
					</h4>
					<span class="font-mono text-[11px] text-base-content/45">{detail.updates.length}</span>
				</div>

				<div class="flex flex-col gap-2">
					{#each detail.updates as upd (upd.id)}
						<div class="rounded-lg bg-info/10 border border-info/25 px-3 py-2 flex flex-col gap-1">
							<div class="flex items-center justify-between gap-2 text-xs">
								<span class="font-semibold text-info truncate">{upd.title}</span>
								<span class="font-mono text-[11px] text-info/75 shrink-0">
									{formatUtcClockWithZone(upd.created_at, displayZone)}
								</span>
							</div>
							<V2Markdown text={upd.summary} class="text-xs text-base-content/85 leading-relaxed" />
							{#if upd.link_url}
								<button
									type="button"
									class="self-start inline-flex items-center gap-1 text-[11px] text-primary hover:underline cursor-pointer mt-0.5"
									onclick={() => void openUrl(upd.link_url)}
								>
									<ExternalLink class="w-3 h-3" />
									<span>Open {upd.source} thread</span>
								</button>
							{/if}
						</div>
					{/each}
				</div>
			</section>
		{/if}

		<!-- 4. Deep Briefs (Companies / Candidates / People) -->
		{#if detail.deep_briefs.length > 0}
			<section class="flex flex-col gap-2">
				<h4 class="text-xs uppercase tracking-wider font-semibold text-secondary flex items-center gap-1.5">
					<BookOpen class="w-3.5 h-3.5" />
					<span>Deep Briefs</span>
				</h4>

				<div class="flex flex-col gap-2">
					{#each detail.deep_briefs as brief (brief.id)}
						<div class="rounded-lg bg-secondary/10 border border-secondary/25 px-3 py-2.5 flex flex-col gap-1.5">
							<div class="flex items-center justify-between gap-2">
								<span class="text-xs font-semibold text-base-content/95">
									{brief.subject_name}
								</span>
								<span class="badge badge-xs badge-secondary badge-soft font-mono uppercase">
									{brief.subject_type}
								</span>
							</div>
							<V2Markdown text={brief.summary} class="text-xs text-base-content/80 leading-relaxed" />

							{#if brief.docs && brief.docs.length > 0}
								<div class="flex flex-col gap-1.5 pt-1 border-t border-secondary/20">
									{#each brief.docs as doc, i (doc.id)}
										<div class="flex items-center justify-between gap-2">
											<div class="min-w-0 flex-1">
												<div class="text-xs font-medium text-base-content/90 truncate" title={doc.path}>
													{doc.title}
												</div>
												<div class="text-[11px] font-mono text-base-content/45">
													{i === 0 && brief.docs.length > 1 ? 'primary · ' : ''}{doc.ownership} · {doc.exists ? 'on disk' : 'missing'}
												</div>
											</div>
											<div class="flex items-center gap-1 shrink-0">
												<button
													type="button"
													class="btn btn-xs btn-secondary btn-soft gap-1"
													disabled={!doc.exists}
													onclick={() => onOpenDocument(doc.id, doc.title)}
												>
													<FileText class="w-3 h-3" />
													<span>{doc.exists ? 'Read' : 'Missing'}</span>
												</button>
												{#if doc.exists}
													<button
														type="button"
														class="btn btn-xs btn-ghost px-1.5 text-base-content/60"
														onclick={() => onOpenDocumentExternal(doc.id, true)}
														title="Reveal brief in Finder"
														aria-label="Reveal brief in Finder"
													>
														<FolderOpen class="w-3 h-3" />
													</button>
												{/if}
											</div>
										</div>
									{/each}
								</div>
							{:else if brief.doc_id}
								<div class="flex items-center gap-1.5 flex-wrap pt-0.5">
									<button
										type="button"
										class="btn btn-xs btn-secondary btn-soft gap-1"
										disabled={!brief.doc_exists}
										onclick={() => onOpenDocument(brief.doc_id!, `Deep Brief: ${brief.subject_name}`)}
										title={brief.doc_exists
											? `Read ${brief.doc_ownership ?? ''} brief (${brief.doc_path ?? ''})`
											: `File missing on disk: ${brief.doc_path ?? ''}`}
									>
										<FileText class="w-3 h-3" />
										<span>{brief.doc_exists ? 'Read Brief' : 'Brief Missing'}</span>
									</button>
									{#if brief.doc_exists}
										<button
											type="button"
											class="btn btn-xs btn-ghost px-1.5 text-base-content/60"
											onclick={() => onOpenDocumentExternal(brief.doc_id!, true)}
											title="Reveal brief in Finder"
											aria-label="Reveal brief in Finder"
										>
											<FolderOpen class="w-3 h-3" />
										</button>
									{/if}
								</div>
							{/if}

							{#if brief.external_url}
								<div class="flex items-center gap-1.5 pt-0.5">
									<button
										type="button"
										class="btn btn-xs btn-ghost border border-base-content/15 gap-1"
										onclick={() => void openUrl(brief.external_url)}
									>
										<ExternalLink class="w-3 h-3" />
										<span>External link</span>
									</button>
								</div>
							{/if}
						</div>
					{/each}
				</div>
			</section>
		{/if}

		<!-- 5. Meeting Prep & Objectives -->
		{#if detail.objective || detail.talking_points.length > 0 || detail.prior_recap || detail.notes || detail.prep_doc}
			<section class="flex flex-col gap-2">
				<h4 class="text-xs uppercase tracking-wider font-semibold text-base-content/55 flex items-center gap-1.5">
					<FileText class="w-3.5 h-3.5" />
					<span>Prep & Objectives</span>
				</h4>

				<div class="rounded-lg bg-base-200/60 border border-base-content/10 px-3 py-2.5 flex flex-col gap-2">
					{#if detail.objective}
						<div>
							<div class="text-[11px] uppercase tracking-wider text-base-content/45 font-semibold">
								Summary &amp; Objective
							</div>
							<V2Markdown
								text={detail.objective}
								allowTables={false}
								class="text-xs text-base-content/85 leading-relaxed mt-0.5"
							/>
						</div>
					{/if}

					{#if detail.talking_points.length > 0}
						<div>
							<div class="text-[11px] uppercase tracking-wider text-base-content/45 font-semibold">
								Talking Points
							</div>
							<ul class="mt-0.5 flex flex-col gap-1">
								{#each detail.talking_points as tp}
									<li class="text-xs text-base-content/80 leading-snug flex items-start gap-1.5">
										<span class="text-primary mt-0.5">•</span>
										<V2Markdown text={tp} inline={true} allowTables={false} />
									</li>
								{/each}
							</ul>
						</div>
					{/if}

					{#if detail.prior_recap}
						<div>
							<div class="text-[11px] uppercase tracking-wider text-base-content/45 font-semibold">
								Background &amp; History
							</div>
							<V2Markdown
								text={detail.prior_recap}
								class="text-xs text-base-content/80 leading-relaxed mt-0.5"
							/>
						</div>
					{/if}

					{#if detail.notes}
						<div>
							<div class="text-[11px] uppercase tracking-wider text-base-content/45 font-semibold">
								Invite Notes
							</div>
							<p class="text-xs text-base-content/65 leading-snug mt-0.5 whitespace-pre-line">{detail.notes}</p>
						</div>
					{/if}

					{#if detail.prep_doc}
						{@const pd = detail.prep_doc}
						<div class="pt-1.5 border-t border-base-content/10 flex items-center justify-between gap-2">
							<div class="min-w-0">
								<div class="text-xs font-medium text-base-content/90 truncate">{pd.title}</div>
								<div class="text-[11px] font-mono text-base-content/45">
									{pd.ownership} · {pd.exists ? 'on disk' : 'missing'}
								</div>
							</div>
							<div class="flex items-center gap-1 shrink-0">
								<button
									type="button"
									class="btn btn-xs btn-primary btn-soft gap-1"
									disabled={!pd.exists}
									onclick={() => onOpenDocument(pd.id, pd.title)}
								>
									<FileText class="w-3 h-3" />
									<span>Open</span>
								</button>
								{#if pd.exists}
									<button
										type="button"
										class="btn btn-xs btn-ghost px-1.5 text-base-content/60"
										onclick={() => onOpenDocumentExternal(pd.id, true)}
										title="Reveal in Finder"
										aria-label="Reveal prep in Finder"
									>
										<FolderOpen class="w-3 h-3" />
									</button>
								{/if}
							</div>
						</div>
					{/if}
				</div>
			</section>
		{/if}

		<!-- 6. Rich Attendees -->
		{#if detail.attendees.length > 0}
			<section class="flex flex-col gap-2">
				<div class="flex items-center justify-between">
					<h4 class="text-xs uppercase tracking-wider font-semibold text-base-content/55 flex items-center gap-1.5">
						<Users class="w-3.5 h-3.5" />
						<span>Attendees</span>
					</h4>
					<span class="font-mono text-[11px] text-base-content/45">{detail.attendees.length}</span>
				</div>

				<div class="flex flex-col gap-1.5">
					{#each detail.attendees as att (att.id)}
						{@const rsvp = rsvpMeta(att.rsvp_status)}
						<div
							class="rounded-lg bg-base-200/50 border border-base-content/10 px-2.5 py-2 flex items-start justify-between gap-2"
						>
							<div class="flex items-start gap-2 min-w-0">
								<span class="mt-0.5 shrink-0 {rsvp.cls}" title={rsvp.label}>
									{#if att.rsvp_status === 'accepted'}
										<CheckCircle2 class="w-3.5 h-3.5" />
									{:else if att.rsvp_status === 'tentative'}
										<HelpCircle class="w-3.5 h-3.5" />
									{:else if att.rsvp_status === 'declined'}
										<XCircle class="w-3.5 h-3.5" />
									{:else}
										<Clock class="w-3.5 h-3.5" />
									{/if}
								</span>
								<div class="min-w-0">
									<div class="flex items-center gap-1.5 flex-wrap">
										<span class="text-xs font-medium text-base-content/90">{att.name}</span>
										{#if att.is_external}
											<span class="badge badge-xs badge-primary badge-soft font-mono">ext</span>
										{/if}
										{#if att.is_organizer}
											<span class="badge badge-xs badge-ghost font-mono">host</span>
										{/if}
									</div>
									{#if att.role || att.company}
										<div class="text-[11px] text-base-content/55 truncate">
											{[att.role, att.company].filter(Boolean).join(' · ')}
										</div>
									{/if}
									{#if att.notes}
										<div class="text-[11px] text-base-content/60 italic mt-0.5">{att.notes}</div>
									{/if}
								</div>
							</div>
						</div>
					{/each}
				</div>
			</section>
		{/if}

		<!-- 7. Cross-Linked Context (Inline Checkable Actions + Quick Follow-up, Related Emails & Slack) -->
		{#if detail.related_actions.length > 0 || detail.related_emails.length > 0 || detail.related_slack.length > 0 || onCreateAction}
			<section class="flex flex-col gap-2.5">
				<h4 class="text-xs uppercase tracking-wider font-semibold text-base-content/55">
					Related Context &amp; Follow-Ups
				</h4>

				<div class="flex flex-col gap-1.5">
					{#if detail.related_actions.length > 0}
						<div class="text-[11px] font-semibold text-base-content/50">Actions</div>
						{#each detail.related_actions as act (act.id)}
							{@const isDone = act.status === 'done'}
							{@const srcLink = resolveActionSource(act)}
							<div
								class="rounded-lg bg-base-200/50 border border-base-content/10 hover:border-base-content/20 px-2.5 py-2 flex items-start gap-2 transition-colors {isDone
									? 'opacity-55'
									: ''}"
							>
								<button
									type="button"
									class="mt-0.5 text-base-content/45 hover:text-success cursor-pointer shrink-0"
									onclick={() => onToggleActionDone(act.id, act.status)}
									title={isDone ? 'Mark open' : 'Mark done'}
								>
									{#if isDone}
										<SquareCheck class="w-3.5 h-3.5 text-success" />
									{:else}
										<Square class="w-3.5 h-3.5" />
									{/if}
								</button>
								<span
									class="flex-1 text-xs text-base-content/85 leading-snug {isDone ? 'line-through' : ''}"
								>
									{act.title}
								</span>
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
						{/each}
					{/if}

					{#if onCreateAction}
						<form class="flex items-center gap-1.5 mt-0.5" onsubmit={handleAddFollowUp}>
							<input
								type="text"
								class="input input-xs input-bordered flex-1 text-xs"
								bind:value={followUpTitle}
								placeholder="+ Add follow-up action for this meeting…"
								disabled={addingFollowUp}
							/>
							<button
								type="submit"
								class="btn btn-xs btn-ghost border border-base-content/15 px-1.5"
								disabled={addingFollowUp || !followUpTitle.trim()}
								title="Add follow-up action"
								aria-label="Add follow-up action"
							>
								<Plus class="w-3 h-3" />
							</button>
						</form>
					{/if}
				</div>

				{#if detail.related_emails.length > 0}
					<div class="flex flex-col gap-1.5">
						<div class="text-[11px] font-semibold text-base-content/50 flex items-center gap-1">
							<Mail class="w-3 h-3" />
							<span>Related Emails</span>
						</div>
						{#each detail.related_emails as em (em.id)}
							<div class="rounded-lg bg-base-200/40 border border-base-content/10 px-2.5 py-1.5">
								<div class="text-xs font-medium text-base-content/85 truncate">{em.subject}</div>
								<div class="text-[11px] text-base-content/55 line-clamp-2 mt-0.5">{em.summary}</div>
							</div>
						{/each}
					</div>
				{/if}

				{#if detail.related_slack.length > 0}
					<div class="flex flex-col gap-1.5">
						<div class="text-[11px] font-semibold text-base-content/50 flex items-center gap-1">
							<MessageSquare class="w-3 h-3" />
							<span>Related Slack</span>
						</div>
						{#each detail.related_slack as ch (ch.id)}
							<div class="rounded-lg bg-base-200/40 border border-base-content/10 px-2.5 py-1.5">
								<div class="text-xs font-mono font-medium text-base-content/85">
									{ch.channel_name}
								</div>
								<div class="text-[11px] text-base-content/55 line-clamp-2 mt-0.5">{ch.summary}</div>
							</div>
						{/each}
					</div>
				{/if}
			</section>
		{/if}

		<!-- Per-item Claude instruction box (#2) -->
		<V2ClaudeInstructionBox
			entityType="calendar_event"
			entityId={detail.id}
			entityTitle={detail.title}
			date={detail.date}
		/>
	</div>
{/if}
