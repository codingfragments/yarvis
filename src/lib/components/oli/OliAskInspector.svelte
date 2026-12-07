<script lang="ts">
	import {
		BellOff,
		Check,
		CheckCircle2,
		Clock,
		ExternalLink,
		Flame,
		MessageSquare,
		Pin,
		Plus,
		Quote,
		RotateCcw,
		StickyNote
	} from 'lucide-svelte';
	import { openUrl } from '$lib/services/tauri';
	import type {
		OliAskRecord,
		OliSetAskTriageInput,
		OliUpdateRecord
	} from '$lib/types/oli';

	interface Props {
		ask: OliAskRecord;
		topicUpdates: OliUpdateRecord[];
		onSetTriage: (input: OliSetAskTriageInput) => Promise<void>;
		onPromoteToAction: (ask: OliAskRecord) => Promise<void>;
	}

	let { ask, topicUpdates, onSetTriage, onPromoteToAction }: Props = $props();

	let draftNote = $state('');
	let savingTriage = $state(false);
	let promoting = $state(false);
	let promotedFlash = $state(false);

	$effect(() => {
		draftNote = ask.triage_note || '';
		promotedFlash = false;
	});

	function stateBadgeClass(st: string): string {
		switch (st) {
			case 'open':
				return 'badge-error badge-soft';
			case 'in_progress':
				return 'badge-warning badge-soft';
			case 'answered':
				return 'badge-success badge-soft';
			case 'passed':
				return 'badge-ghost opacity-65';
			default:
				return 'badge-info badge-soft';
		}
	}

	function snooze7DaysDate(): string {
		const d = new Date(Date.now() + 7 * 86400 * 1000);
		return d.toISOString().slice(0, 10);
	}

	async function updateTriage(patch: Omit<OliSetAskTriageInput, 'id'>) {
		savingTriage = true;
		try {
			await onSetTriage({ id: ask.id, ...patch });
		} finally {
			savingTriage = false;
		}
	}

	async function saveNote() {
		await updateTriage({ triage_note: draftNote });
	}

	async function handlePromote() {
		promoting = true;
		try {
			await onPromoteToAction(ask);
			promotedFlash = true;
			setTimeout(() => (promotedFlash = false), 2200);
		} finally {
			promoting = false;
		}
	}
</script>

<div class="flex flex-col gap-3.5 p-3.5">
	<!-- Header -->
	<div class="flex flex-col gap-2 pb-3 border-b border-base-content/10">
		<div class="flex items-center justify-between gap-2 flex-wrap">
			<div class="flex items-center gap-1.5 flex-wrap">
				<span class="badge badge-xs font-mono {stateBadgeClass(ask.state)}">
					{ask.state.replace('_', ' ')}
				</span>
				{#if ask.interest === 'high'}
					<span class="badge badge-xs badge-warning gap-0.5">
						<Flame class="w-2.5 h-2.5" />
						high
					</span>
				{/if}
				<span class="badge badge-xs badge-ghost font-mono">{ask.owner_group}</span>
				<span class="badge badge-xs badge-ghost">{ask.theme}</span>
			</div>

			{#if ask.url}
				<button
					type="button"
					class="btn btn-xs btn-primary gap-1"
					onclick={() => void openUrl(ask.url)}
				>
					<ExternalLink class="w-3 h-3" />
					<span>{ask.source === 'slack' ? 'Slack' : 'Gmail'}</span>
				</button>
			{/if}
		</div>

		<h3 class="text-sm font-semibold text-base-content leading-snug">
			{ask.topic || ask.subject}
		</h3>
		{#if ask.subject && ask.subject !== ask.topic}
			<div class="text-xs text-base-content/60">{ask.subject}</div>
		{/if}

		<div class="text-[11px] font-mono text-base-content/50 flex items-center gap-2 flex-wrap">
			<span>asked {ask.ask_date}</span>
			{#if ask.owner}
				<span>· owner: <strong class="text-base-content/80">{ask.owner}</strong></span>
			{/if}
			{#if ask.first_response_days !== null}
				<span>· 1st resp: {ask.first_response_days}d</span>
			{/if}
			<span class="text-base-content/35">{ask.id}</span>
		</div>
	</div>

	<!-- Triage Controls Bar -->
	<section class="flex flex-col gap-2">
		<div class="flex items-center gap-1.5 flex-wrap">
			<button
				type="button"
				class="btn btn-xs gap-1 {ask.triage_pinned ? 'btn-primary' : 'btn-ghost border border-base-content/15'}"
				disabled={savingTriage}
				onclick={() => void updateTriage({ triage_pinned: !ask.triage_pinned })}
			>
				<Pin class="w-3 h-3" />
				<span>{ask.triage_pinned ? 'Pinned' : 'Pin'}</span>
			</button>

			<button
				type="button"
				class="btn btn-xs gap-1 {ask.triage_state === 'snooze' ? 'btn-warning' : 'btn-ghost border border-base-content/15'}"
				disabled={savingTriage}
				onclick={() =>
					void updateTriage(
						ask.triage_state === 'snooze'
							? { triage_state: null, triage_snooze_until: null }
							: { triage_state: 'snooze', triage_snooze_until: snooze7DaysDate() }
					)}
			>
				<Clock class="w-3 h-3" />
				<span>{ask.triage_state === 'snooze' ? `Snoozed (${ask.triage_snooze_until ?? '7d'})` : 'Snooze 7d'}</span>
			</button>

			<button
				type="button"
				class="btn btn-xs gap-1 {ask.triage_state === 'mute' ? 'btn-neutral' : 'btn-ghost border border-base-content/15'}"
				disabled={savingTriage}
				onclick={() =>
					void updateTriage({ triage_state: ask.triage_state === 'mute' ? null : 'mute' })}
			>
				<BellOff class="w-3 h-3" />
				<span>{ask.triage_state === 'mute' ? 'Muted' : 'Mute'}</span>
			</button>

			<button
				type="button"
				class="btn btn-xs gap-1 {ask.triage_state === 'answered' ? 'btn-success' : 'btn-ghost border border-base-content/15'}"
				disabled={savingTriage}
				onclick={() =>
					void updateTriage({
						triage_state: ask.triage_state === 'answered' ? null : 'answered'
					})}
			>
				<CheckCircle2 class="w-3 h-3" />
				<span>Answered</span>
			</button>

			{#if ask.triage_state}
				<button
					type="button"
					class="btn btn-xs btn-ghost text-base-content/50"
					disabled={savingTriage}
					onclick={() => void updateTriage({ triage_state: null, triage_snooze_until: null })}
					title="Clear triage flag"
				>
					<RotateCcw class="w-3 h-3" />
				</button>
			{/if}
		</div>

		<!-- Promote to Dashboard Todos -->
		<button
			type="button"
			class="btn btn-xs btn-outline gap-1.5 self-start"
			disabled={promoting}
			onclick={() => void handlePromote()}
		>
			{#if promotedFlash}
				<Check class="w-3 h-3 text-success" />
				<span class="text-success">Added to Dashboard Todos!</span>
			{:else}
				<Plus class="w-3 h-3" />
				<span>Add to Dashboard Todos</span>
			{/if}
		</button>
	</section>

	<!-- Oli's Quote & Summary -->
	{#if ask.quote}
		<blockquote class="rounded-lg bg-primary/10 border-l-2 border-primary px-3 py-2 text-xs text-base-content/90 italic leading-relaxed">
			<Quote class="w-3 h-3 text-primary inline mr-1 -mt-0.5" />
			{ask.quote}
		</blockquote>
	{/if}

	{#if ask.summary}
		<p class="text-xs text-base-content/85 leading-relaxed whitespace-pre-line">{ask.summary}</p>
	{/if}

	{#if ask.next_step}
		<div class="rounded-lg bg-warning/10 border border-warning/25 px-3 py-2 text-xs text-warning font-medium">
			Next: {ask.next_step}
		</div>
	{/if}

	<!-- Stefan's Note for Next Refresh -->
	<section class="flex flex-col gap-1.5 pt-2 border-t border-base-content/10">
		<div class="flex items-center justify-between">
			<h4 class="text-xs uppercase tracking-wider font-semibold text-base-content/55 flex items-center gap-1.5">
				<StickyNote class="w-3.5 h-3.5 text-secondary" />
				<span>Note for Next Refresh</span>
			</h4>
			{#if ask.triage_note && ask.triage_note_seen_at}
				<span class="text-[10px] font-mono text-success">seen by refresh</span>
			{:else if ask.triage_note}
				<span class="text-[10px] font-mono text-warning">pending next refresh</span>
			{/if}
		</div>
		<textarea
			class="textarea textarea-bordered textarea-xs w-full text-xs leading-snug min-h-[56px]"
			placeholder="Correction or status note for the next Mon/Thu refresh (e.g. 'Answered live by Gabriel')…"
			bind:value={draftNote}
		></textarea>
		{#if draftNote.trim() !== (ask.triage_note || '').trim()}
			<button
				type="button"
				class="btn btn-xs btn-secondary self-end"
				disabled={savingTriage}
				onclick={() => void saveNote()}
			>
				{savingTriage ? 'Saving…' : 'Save Note'}
			</button>
		{/if}
	</section>

	<!-- Oli Follow-Ups -->
	{#if ask.followup_notes.length > 0}
		<section class="flex flex-col gap-1.5 pt-2 border-t border-base-content/10">
			<h4 class="text-xs uppercase tracking-wider font-semibold text-warning flex items-center gap-1.5">
				<Flame class="w-3.5 h-3.5" />
				<span>Oli Follow-ups ({ask.followup_notes.length})</span>
			</h4>
			{#each ask.followup_notes as fn}
				<div class="rounded-lg bg-warning/10 border border-warning/20 px-2.5 py-1.5 text-xs text-base-content/85">
					{fn}
				</div>
			{/each}
		</section>
	{/if}

	<!-- Responses Timeline -->
	{#if ask.responses.length > 0}
		<section class="flex flex-col gap-1.5 pt-2 border-t border-base-content/10">
			<h4 class="text-xs uppercase tracking-wider font-semibold text-base-content/55 flex items-center gap-1.5">
				<MessageSquare class="w-3.5 h-3.5 text-info" />
				<span>Responses ({ask.responses.length})</span>
			</h4>
			{#each ask.responses as resp}
				<div class="rounded-lg bg-base-200/55 border border-base-content/10 px-2.5 py-2 flex flex-col gap-0.5">
					<div class="flex items-center justify-between gap-2 text-xs">
						<span class="font-medium text-base-content/90">{resp.who}</span>
						<span class="font-mono text-[11px] text-base-content/45">
							{resp.date}{resp.group ? ` · ${resp.group}` : ''}
						</span>
					</div>
					<p class="text-xs text-base-content/75 leading-snug">{resp.summary}</p>
				</div>
			{/each}
		</section>
	{/if}

	<!-- Related Topic Progress Updates -->
	{#if topicUpdates.length > 0}
		<section class="flex flex-col gap-1.5 pt-2 border-t border-base-content/10">
			<h4 class="text-xs uppercase tracking-wider font-semibold text-base-content/55">
				Topic Progress Traces ({topicUpdates.length})
			</h4>
			{#each topicUpdates.slice(0, 6) as upd (upd.id)}
				<div class="rounded-lg bg-base-200/45 border border-base-content/10 px-2.5 py-2 flex flex-col gap-1">
					<div class="flex items-center justify-between gap-2 text-[11px] font-mono">
						<span class="text-base-content/75">{upd.who} ({upd.source})</span>
						<div class="flex items-center gap-1.5">
							<span class="text-base-content/45">{upd.update_date}</span>
							{#if upd.url}
								<button
									type="button"
									class="text-primary hover:underline cursor-pointer"
									onclick={() => void openUrl(upd.url)}
								>
									<ExternalLink class="w-3 h-3" />
								</button>
							{/if}
						</div>
					</div>
					<p class="text-xs text-base-content/75 leading-snug">{upd.summary}</p>
				</div>
			{/each}
		</section>
	{/if}
</div>
