<script lang="ts">
	import {
		BellOff,
		Check,
		CheckCircle2,
		Clock,
		ExternalLink,
		Pin,
		Plus,
		RotateCcw
	} from 'lucide-svelte';
	import { openUrl } from '$lib/services/tauri';
	import type {
		TrackerAskRecord,
		SetTrackerAskTriageInput,
		TrackerUpdateRecord
	} from '$lib/types/trackers';

	interface Props {
		ask: TrackerAskRecord;
		topicUpdates?: TrackerUpdateRecord[];
		compact?: boolean;
		principalLabel?: string;
		onSetTriage: (input: SetTrackerAskTriageInput) => Promise<void>;
		onPromoteToAction: (ask: TrackerAskRecord) => Promise<void>;
		onSelectPerson?: (name: string) => void;
	}

	let {
		ask,
		topicUpdates = [],
		compact = false,
		principalLabel = 'Oli',
		onSetTriage,
		onPromoteToAction,
		onSelectPerson
	}: Props = $props();

	const DAY = 86_400_000;
	const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

	let draftNote = $state('');
	let savingTriage = $state(false);
	let promoting = $state(false);
	let promotedFlash = $state(false);

	$effect(() => {
		draftNote = ask.triage_note || '';
		promotedFlash = false;
	});

	function parseMs(d: string): number {
		const ms = Date.parse(d + 'T12:00:00Z');
		return Number.isNaN(ms) ? Date.now() : ms;
	}

	function fmtShort(d: string): string {
		const p = d.split('-');
		if (p.length !== 3) return d;
		const m = Number(p[1]) - 1;
		const day = Number(p[2]);
		return m >= 0 && m <= 11 && !Number.isNaN(day) ? `${MONTHS[m]} ${day}` : d;
	}

	function daysSince(d: string): number {
		return Math.max(0, Math.round((Date.now() - parseMs(d)) / DAY));
	}

	function deltaDays(baseIso: string, targetIso: string): number {
		return Math.max(0, Math.round((parseMs(targetIso) - parseMs(baseIso)) / DAY));
	}

	function snoozeDaysDate(n: number): string {
		return new Date(Date.now() + n * DAY).toISOString().slice(0, 10);
	}

	function groupMeta(g: string): { letter: string; cls: string; label: string } {
		switch (g) {
			case 'corpdev':
				return { letter: 'C', cls: 'bg-info text-info-content', label: 'Corp Dev' };
			case 'product':
				return { letter: 'P', cls: 'bg-secondary text-secondary-content', label: 'Product' };
			case 'eng':
				return { letter: 'E', cls: 'bg-accent text-accent-content', label: 'Engineering' };
			case 'sales':
				return { letter: 'S', cls: 'bg-warning text-warning-content', label: 'Sales' };
			default:
				return { letter: 'O', cls: 'bg-neutral text-neutral-content', label: 'Other' };
		}
	}

	function sourceLabel(src: string): string {
		const s = (src || '').toLowerCase();
		if (s === 'slack') return 'Slack';
		if (s === 'granola') return 'Granola';
		if (s === 'gmail') return 'Gmail';
		return 'Source';
	}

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

	const loopGroups = $derived.by(() => {
		const order = ['corpdev', 'product', 'eng', 'sales', 'other'];
		const set = new Set<string>();
		if (ask.owner_group) set.add(ask.owner_group);
		for (const r of ask.responses) {
			if (r.group) set.add(r.group);
		}
		return order.filter((g) => set.has(g));
	});

	interface TimelineEntry {
		date: string;
		deltaLabel: string;
		badgeLetter: string;
		badgeClass: string;
		actor: string;
		actorClickable: boolean;
		text: string;
		isPrincipal: boolean;
	}

	const timeline = $derived.by(() => {
		const entries: TimelineEntry[] = [];

		// 1. Original ask entry
		const recipients = ask.to.length > 0 ? ask.to.join(', ') : ask.owner || 'team';
		entries.push({
			date: ask.ask_date,
			deltaLabel: 'ask',
			badgeLetter: 'O',
			badgeClass: 'border-2 border-primary text-primary bg-base-100',
			actor: `${principalLabel} ${ask.ask_type} to ${recipients}`,
			actorClickable: false,
			text: '',
			isPrincipal: true
		});

		// 2. Team responses
		for (const r of ask.responses) {
			const gm = groupMeta(r.group || ask.owner_group);
			const d = deltaDays(ask.ask_date, r.date);
			entries.push({
				date: r.date,
				deltaLabel: d > 0 ? `+${d}d` : 'same day',
				badgeLetter: gm.letter,
				badgeClass: gm.cls,
				actor: r.who,
				actorClickable: true,
				text: r.summary,
				isPrincipal: false
			});
		}

		// 3. Oli follow-ups (interleaved chronologically!)
		for (const note of ask.followup_notes) {
			const m = note.match(/^(\d{4}-\d{2}-\d{2}):?\s*(.*)$/);
			const fuDate = m ? m[1] : ask.last_activity || ask.ask_date;
			const fuText = m ? m[2] : note;
			const d = deltaDays(ask.ask_date, fuDate);
			entries.push({
				date: fuDate,
				deltaLabel: d > 0 ? `+${d}d` : 'same day',
				badgeLetter: 'O',
				badgeClass: 'border-2 border-primary text-primary bg-base-100',
				actor: `${principalLabel} follow-up`,
				actorClickable: false,
				text: fuText,
				isPrincipal: true
			});
		}

		// Sort chronologically (keeping original ask first on same day)
		entries.sort((a, b) => {
			const cmp = a.date.localeCompare(b.date);
			if (cmp !== 0) return cmp;
			if (a.deltaLabel === 'ask') return -1;
			if (b.deltaLabel === 'ask') return 1;
			return a.isPrincipal === b.isPrincipal ? 0 : a.isPrincipal ? -1 : 1;
		});

		return entries;
	});

	const stateLogText = $derived.by(() => {
		const parts: string[] = [];
		for (const h of ask.history) {
			if (!h || typeof h !== 'object') continue;
			const obj = h as Record<string, unknown>;
			const at = String(obj.at ?? obj.date ?? '').slice(0, 10);
			const from = String(obj.from ?? '').replace('_', ' ');
			const to = String(obj.to ?? '').replace('_', ' ');
			if (from && to) {
				parts.push(`${at ? fmtShort(at) + ': ' : ''}${from} → ${to}`);
			}
		}
		return parts.join(' · ');
	});

	async function updateTriage(patch: Omit<SetTrackerAskTriageInput, 'id'>) {
		savingTriage = true;
		try {
			await onSetTriage({ id: ask.id, ...patch });
		} finally {
			savingTriage = false;
		}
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

<div class="flex flex-col gap-3.5 {compact ? 'p-3' : 'p-4'}">
	<!-- Top Row: Date + Subject + Owner/Loop + State/Idle -->
	<div class="flex items-start justify-between gap-3 flex-wrap pb-3 border-b border-base-content/10">
		<div class="min-w-0 flex-1 flex flex-col gap-1">
			<div class="flex items-center gap-1.5 flex-wrap">
				<span class="text-xs font-mono text-base-content/55">
					{fmtShort(ask.ask_date)} · {daysSince(ask.ask_date)}d ago
				</span>
				<span class="badge badge-xs badge-ghost uppercase font-mono">{ask.ask_type}</span>
				<span class="badge badge-xs badge-ghost">{ask.theme}</span>
				{#if ask.url}
					<button
						type="button"
						class="btn btn-xs btn-ghost h-5 min-h-5 px-1.5 gap-1 text-[11px] font-mono text-primary hover:bg-primary/10"
						onclick={() => void openUrl(ask.url)}
						title="Open original source message / thread ({ask.url})"
					>
						<ExternalLink class="w-3 h-3" />
						<span>Open in {sourceLabel(ask.source)}</span>
					</button>
				{/if}
			</div>
			<h3 class="text-sm font-semibold text-base-content leading-snug">
				{ask.topic || ask.subject}
			</h3>
			{#if ask.summary}
				<p class="text-xs text-base-content/75 leading-relaxed">{ask.summary}</p>
			{/if}
		</div>

		<div class="flex flex-col items-end gap-1 shrink-0 text-right">
			<span class="badge badge-sm font-mono {stateBadgeClass(ask.state)}">
				{ask.state.replace('_', ' ')}
			</span>
			{#if ask.owner}
				<button
					type="button"
					class="text-xs font-medium text-base-content/85 hover:text-primary cursor-pointer"
					onclick={() => onSelectPerson?.(ask.owner)}
				>
					{ask.owner}
				</button>
			{/if}
			<div class="flex items-center gap-1 text-[10px] font-mono text-base-content/50">
				<span>LOOP</span>
				{#each loopGroups as lg}
					{@const gm = groupMeta(lg)}
					<span class="w-4 h-4 rounded text-[10px] font-bold inline-flex items-center justify-center {gm.cls}">
						{gm.letter}
					</span>
				{/each}
			</div>
			<div class="text-[11px] font-mono text-base-content/45">
				idle {daysSince(ask.last_activity || ask.ask_date)}d
				{#if ask.first_response_days !== null}
					· 1st reply +{ask.first_response_days}d
				{/if}
			</div>
		</div>
	</div>

	<!-- Triage Box (Pin / Snooze 7d / Snooze 30d / Mute / Answered / Note) -->
	<section class="rounded-xl bg-base-200/55 border border-base-content/10 p-3 flex flex-col gap-2.5">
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
					void updateTriage({ triage_state: 'snooze', triage_snooze_until: snoozeDaysDate(7) })}
			>
				<Clock class="w-3 h-3" />
				<span>Snooze 7d</span>
			</button>

			<button
				type="button"
				class="btn btn-xs gap-1 btn-ghost border border-base-content/15"
				disabled={savingTriage}
				onclick={() =>
					void updateTriage({ triage_state: 'snooze', triage_snooze_until: snoozeDaysDate(30) })}
			>
				<span>Snooze 30d</span>
			</button>

			<button
				type="button"
				class="btn btn-xs gap-1 {ask.triage_state === 'mute' ? 'btn-neutral' : 'btn-ghost border border-base-content/15'}"
				disabled={savingTriage}
				title="Silence this ask until any new activity is tracked"
				onclick={() =>
					void updateTriage({ triage_state: ask.triage_state === 'mute' ? null : 'mute' })}
			>
				<BellOff class="w-3 h-3" />
				<span>{ask.triage_state === 'mute' ? 'Silenced' : 'Silence'}</span>
			</button>

			<button
				type="button"
				class="btn btn-xs gap-1 {ask.triage_state === 'answered' ? 'btn-success' : 'btn-ghost border border-base-content/15'}"
				disabled={savingTriage}
				title="Mark manually answered (automatically wakes back to active if new activity is tracked)"
				onclick={() =>
					void updateTriage({
						triage_state: ask.triage_state === 'answered' ? null : 'answered'
					})}
			>
				<CheckCircle2 class="w-3 h-3" />
				<span>Mark answered</span>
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

		<div class="flex flex-col gap-1">
			<div class="flex items-center justify-between text-[10px] uppercase tracking-wider font-semibold text-base-content/45">
				<span>Note for the next refresh</span>
				{#if ask.triage_note && ask.triage_note_seen_at}
					<span class="text-success font-mono normal-case">seen by refresh</span>
				{:else if ask.triage_note}
					<span class="text-warning font-mono normal-case">pending refresh</span>
				{/if}
			</div>
			<textarea
				class="textarea textarea-bordered textarea-xs w-full text-xs leading-snug min-h-[46px]"
				placeholder="e.g. answered in person by Gabriel, or: belongs to Scuba"
				bind:value={draftNote}
			></textarea>
			<div class="flex items-center justify-between gap-2 pt-0.5">
				<button
					type="button"
					class="btn btn-xs btn-outline gap-1"
					disabled={promoting}
					onclick={() => void handlePromote()}
				>
					{#if promotedFlash}
						<Check class="w-3 h-3 text-success" />
						<span class="text-success">Added to Todos</span>
					{:else}
						<Plus class="w-3 h-3" />
						<span>+ Add Dashboard Todo</span>
					{/if}
				</button>
				<button
					type="button"
					class="btn btn-xs btn-secondary"
					disabled={savingTriage || draftNote.trim() === (ask.triage_note || '').trim()}
					onclick={() => void updateTriage({ triage_note: draftNote })}
				>
					Save note
				</button>
			</div>
		</div>
	</section>

	<!-- Oli's Quote Banner -->
	{#if ask.quote}
		<div class="rounded-lg bg-primary/10 border-l-3 border-primary px-3 py-2 text-xs text-base-content/90 leading-relaxed">
			<span class="font-mono font-semibold text-primary mr-1.5">{principalLabel}:</span>
			{ask.quote}
		</div>
	{/if}

	<!-- Unified Chronological Timeline (Original Ask + Team Responses + Oli Follow-ups) -->
	<section class="flex flex-col gap-2.5 py-1">
		{#each timeline as row}
			<div class="grid grid-cols-[56px_22px_1fr] gap-2 items-start text-xs">
				<div class="font-mono text-[11px] leading-tight text-base-content/50">
					<div>{fmtShort(row.date)}</div>
					<div class="text-[10px] text-base-content/40">{row.deltaLabel}</div>
				</div>
				<div class="pt-0.5">
					<span class="w-5 h-5 rounded text-[10px] font-bold inline-flex items-center justify-center {row.badgeClass}">
						{row.badgeLetter}
					</span>
				</div>
				<div class="leading-relaxed text-base-content/85">
					{#if row.actorClickable && onSelectPerson}
						<button
							type="button"
							class="font-semibold text-base-content hover:text-primary mr-1 cursor-pointer"
							onclick={() => onSelectPerson?.(row.actor)}
						>
							{row.actor}
						</button>
					{:else}
						<span class="font-semibold text-base-content mr-1">{row.actor}</span>
					{/if}
					<span>{row.text}</span>
				</div>
			</div>
		{/each}
	</section>

	<!-- Metadata Table (Reaction / Next Step / Company / Thread / State Log / Last Activity) -->
	<section class="pt-2.5 border-t border-base-content/10 grid grid-cols-[96px_1fr] gap-x-3 gap-y-1.5 text-xs">
		{#if ask.reaction}
			<span class="font-mono text-[10px] uppercase tracking-wider text-base-content/45 pt-0.5">Reaction</span>
			<span class="text-base-content/85">{ask.reaction}</span>
		{/if}
		{#if ask.next_step}
			<span class="font-mono text-[10px] uppercase tracking-wider text-base-content/45 pt-0.5">Next Step</span>
			<span class="text-base-content/85">{ask.next_step}</span>
		{/if}
		{#if ask.company}
			<span class="font-mono text-[10px] uppercase tracking-wider text-base-content/45 pt-0.5">Company</span>
			<span class="text-base-content/85">{ask.company}</span>
		{/if}
		{#if ask.subject}
			<span class="font-mono text-[10px] uppercase tracking-wider text-base-content/45 pt-0.5">Thread</span>
			<span class="text-base-content/75">{ask.subject}</span>
		{/if}
		{#if stateLogText}
			<span class="font-mono text-[10px] uppercase tracking-wider text-base-content/45 pt-0.5">State Log</span>
			<span class="text-base-content/70 font-mono text-[11px]">{stateLogText}</span>
		{/if}
		<span class="font-mono text-[10px] uppercase tracking-wider text-base-content/45 pt-0.5">Last Activity</span>
		<span class="text-base-content/75 font-mono text-[11px]">
			{fmtShort(ask.last_activity || ask.ask_date)} · {daysSince(ask.last_activity || ask.ask_date)}d ago
		</span>
	</section>

	<!-- Optional Topic Progress Updates (when opened standalone, not inside Topic Inspector) -->
	{#if !compact && topicUpdates.length > 0}
		<section class="flex flex-col gap-1.5 pt-2.5 border-t border-base-content/10">
			<h4 class="text-[11px] uppercase tracking-wider font-semibold text-base-content/50">
				Related Topic Updates ({topicUpdates.length})
			</h4>
			{#each topicUpdates.slice(0, 5) as upd (upd.id)}
				<div class="rounded-lg bg-base-200/45 border border-base-content/10 px-2.5 py-2 flex flex-col gap-0.5 text-xs">
					<div class="flex items-center justify-between gap-2 text-[11px] font-mono">
						<button
							type="button"
							class="text-base-content/80 hover:text-primary cursor-pointer"
							onclick={() => onSelectPerson?.(upd.who)}
						>
							{upd.who} ({upd.source})
						</button>
						<div class="flex items-center gap-1.5">
							<span class="text-base-content/45">{fmtShort(upd.update_date)}</span>
							{#if upd.url}
								<button
									type="button"
									class="text-primary cursor-pointer"
									onclick={() => void openUrl(upd.url)}
								>
									<ExternalLink class="w-3 h-3" />
								</button>
							{/if}
						</div>
					</div>
					<p class="text-base-content/75 leading-snug">{upd.summary}</p>
				</div>
			{/each}
		</section>
	{/if}

	<!-- Footer: Open in Gmail/Slack + Ask ID -->
	<div class="flex items-center justify-between gap-2 pt-2 border-t border-base-content/10">
		{#if ask.url}
			<button
				type="button"
				class="btn btn-xs btn-outline btn-primary gap-1.5"
				onclick={() => void openUrl(ask.url)}
			>
				<ExternalLink class="w-3 h-3" />
				<span>Open in {ask.source === 'slack' ? 'Slack' : 'Gmail'}</span>
			</button>
		{:else}
			<span></span>
		{/if}
		<span class="text-[10px] font-mono text-base-content/40">{ask.id}</span>
	</div>
</div>
