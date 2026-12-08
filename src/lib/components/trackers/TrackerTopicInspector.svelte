<script lang="ts">
	import {
		BellOff,
		ChevronDown,
		ChevronRight,
		ExternalLink,
		Filter,
		Pin,
		StickyNote
	} from 'lucide-svelte';
	import { openUrl } from '$lib/services/tauri';
	import TrackerAskInspector from './TrackerAskInspector.svelte';
	import TrackerTopicSparkline from './TrackerTopicSparkline.svelte';
	import type {
		TrackerAskRecord,
		SetTrackerAskTriageInput,
		SetTrackerTopicTriageInput,
		TrackerTopicTriageRecord,
		TrackerUpdateRecord
	} from '$lib/types/trackers';

	interface Props {
		topic: string;
		asks: TrackerAskRecord[];
		updates: TrackerUpdateRecord[];
		triage: TrackerTopicTriageRecord | null;
		isTopicFiltered: boolean;
		sparkStartIso: string;
		sparkTodayIso: string;
		onToggleTopicFilter: (topic: string) => void;
		onSetTopicTriage: (input: SetTrackerTopicTriageInput) => Promise<void>;
		onSetAskTriage: (input: SetTrackerAskTriageInput) => Promise<void>;
		onPromoteToAction: (ask: TrackerAskRecord) => Promise<void>;
		onSelectPerson: (name: string) => void;
	}

	let {
		topic,
		asks,
		updates,
		triage,
		isTopicFiltered,
		sparkStartIso,
		sparkTodayIso,
		onToggleTopicFilter,
		onSetTopicTriage,
		onSetAskTriage,
		onPromoteToAction,
		onSelectPerson
	}: Props = $props();

	let expandedIds = $state<Set<string>>(new Set());
	let draftNote = $state('');
	let savingNote = $state(false);
	let showNoteBox = $state(false);

	// Auto-expand the newest active ask whenever the inspected topic changes
	$effect(() => {
		topic;
		draftNote = triage?.note ?? '';
		showNoteBox = Boolean(triage?.note);
		const first =
			asks.find((a) => a.state === 'open' || a.state === 'in_progress') ?? asks[0];
		expandedIds = first ? new Set([first.id]) : new Set();
	});

	function toggleAsk(id: string) {
		const next = new Set(expandedIds);
		if (next.has(id)) next.delete(id);
		else next.add(id);
		expandedIds = next;
	}

	function expandAll() {
		expandedIds = new Set(asks.map((a) => a.id));
	}

	function collapseAll() {
		expandedIds = new Set();
	}

	async function saveTopicNote() {
		savingNote = true;
		try {
			await onSetTopicTriage({ topic, note: draftNote });
		} finally {
			savingNote = false;
		}
	}

	type StackItem =
		| { kind: 'ask'; sortDate: string; ask: TrackerAskRecord }
		| { kind: 'update'; sortDate: string; update: TrackerUpdateRecord };

	const mergedStack = $derived.by(() => {
		const out: StackItem[] = [
			...asks.map((a) => ({
				kind: 'ask' as const,
				sortDate: a.last_activity || a.ask_date,
				ask: a
			})),
			...updates.map((u) => ({
				kind: 'update' as const,
				sortDate: u.update_date,
				update: u
			}))
		];
		return out.sort((a, b) => b.sortDate.localeCompare(a.sortDate));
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
</script>

<div class="flex flex-col gap-3 p-4">
	<!-- Topic Header -->
	<div class="flex flex-col gap-2 pb-3 border-b border-base-content/10">
		<div class="flex items-start justify-between gap-2">
			<div class="min-w-0">
				<h2 class="text-base font-semibold text-base-content leading-snug">{topic}</h2>
				<div class="text-[11px] font-mono text-base-content/50 mt-0.5">
					{asks.length} ask{asks.length === 1 ? '' : 's'} · {updates.length} update{updates.length === 1 ? '' : 's'}
				</div>
			</div>
			<TrackerTopicSparkline
				{asks}
				{updates}
				startDateIso={sparkStartIso}
				todayIso={sparkTodayIso}
			/>
		</div>

		<!-- Topic Actions -->
		<div class="flex items-center gap-1.5 flex-wrap">
			<button
				type="button"
				class="btn btn-xs gap-1 {triage?.pinned ? 'btn-primary' : 'btn-ghost border border-base-content/15'}"
				onclick={() => void onSetTopicTriage({ topic, pinned: !triage?.pinned })}
				title="Pin topic to universal filter bar across all tabs"
			>
				<Pin class="w-3 h-3" />
				<span>{triage?.pinned ? 'Pinned' : 'Pin Topic'}</span>
			</button>

			<button
				type="button"
				class="btn btn-xs gap-1 {isTopicFiltered ? 'btn-secondary' : 'btn-ghost border border-base-content/15'}"
				onclick={() => onToggleTopicFilter(topic)}
				title="Filter Asks, Updates & People tabs to this topic"
			>
				<Filter class="w-3 h-3" />
				<span>{isTopicFiltered ? 'Filtered Across Tabs' : 'Filter All Tabs'}</span>
			</button>

			<button
				type="button"
				class="btn btn-xs gap-1 {triage?.muted ? 'btn-neutral' : 'btn-ghost border border-base-content/15'}"
				onclick={() => void onSetTopicTriage({ topic, muted: !triage?.muted })}
			>
				<BellOff class="w-3 h-3" />
				<span>{triage?.muted ? 'Muted' : 'Mute'}</span>
			</button>

			<button
				type="button"
				class="btn btn-xs gap-1 btn-ghost border border-base-content/15"
				onclick={() => (showNoteBox = !showNoteBox)}
			>
				<StickyNote class="w-3 h-3" />
				<span>Note</span>
			</button>

			{#if asks.length > 1}
				<div class="ml-auto flex items-center gap-1">
					<button type="button" class="btn btn-xs btn-ghost text-[11px]" onclick={expandAll}>
						Expand all
					</button>
					<button type="button" class="btn btn-xs btn-ghost text-[11px]" onclick={collapseAll}>
						Collapse
					</button>
				</div>
			{/if}
		</div>

		{#if showNoteBox}
			<div class="rounded-lg bg-base-200/60 border border-base-content/10 p-2.5 flex flex-col gap-1.5 mt-1">
				<div class="flex items-center justify-between text-[10px] uppercase tracking-wider text-base-content/45 font-semibold">
					<span>Topic Note (sent to next refresh)</span>
					{#if triage?.note && triage?.note_seen_at}
						<span class="text-success font-mono normal-case">seen</span>
					{:else if triage?.note}
						<span class="text-warning font-mono normal-case">pending</span>
					{/if}
				</div>
				<textarea
					class="textarea textarea-bordered textarea-xs w-full text-xs min-h-[46px]"
					placeholder="Topic-level guidance or merge hint for next refresh…"
					bind:value={draftNote}
				></textarea>
				{#if draftNote.trim() !== (triage?.note ?? '').trim()}
					<button
						type="button"
						class="btn btn-xs btn-secondary self-end"
						disabled={savingNote}
						onclick={() => void saveTopicNote()}
					>
						Save Topic Note
					</button>
				{/if}
			</div>
		{/if}
	</div>

	<!-- Interleaved Chronological Stack of Expandable Asks & Progress Updates -->
	<div class="flex flex-col gap-2.5">
		{#each mergedStack as item (item.kind === 'ask' ? `a-${item.ask.id}` : `u-${item.update.id}`)}
			{#if item.kind === 'ask'}
				{@const a = item.ask}
				{@const isOpen = expandedIds.has(a.id)}
				<div class="rounded-xl border border-base-content/12 bg-base-100/70 overflow-hidden">
					<button
						type="button"
						class="w-full text-left px-3 py-2.5 flex items-start justify-between gap-2 hover:bg-base-200/50 transition-colors cursor-pointer"
						onclick={() => toggleAsk(a.id)}
					>
						<div class="flex items-start gap-2 min-w-0">
							{#if isOpen}
								<ChevronDown class="w-4 h-4 text-base-content/50 shrink-0 mt-0.5" />
							{:else}
								<ChevronRight class="w-4 h-4 text-base-content/50 shrink-0 mt-0.5" />
							{/if}
							<div class="min-w-0">
								<div class="flex items-center gap-1.5 flex-wrap">
									<span class="badge badge-xs font-mono {stateBadgeClass(a.state)}">
										{a.state.replace('_', ' ')}
									</span>
									<span class="text-xs font-semibold text-base-content truncate">{a.subject}</span>
								</div>
								{#if !isOpen}
									<p class="text-[11px] text-base-content/60 line-clamp-1 mt-0.5">
										{a.quote || a.summary}
									</p>
								{/if}
							</div>
						</div>
						<div class="flex items-center gap-1.5 text-[11px] font-mono text-base-content/45 shrink-0">
							{#if a.url}
								<span
									role="link"
									tabindex="0"
									class="inline-flex items-center gap-0.5 text-primary/80 hover:text-primary px-1 rounded hover:bg-primary/10"
									title="Open original source thread ({a.url})"
									onclick={(e) => {
										e.stopPropagation();
										void openUrl(a.url);
									}}
									onkeydown={(e) => {
										if (e.key === 'Enter' || e.key === ' ') {
											e.preventDefault();
											e.stopPropagation();
											void openUrl(a.url);
										}
									}}
								>
									<ExternalLink class="w-3 h-3" />
								</span>
							{/if}
							<span>{a.ask_date}</span>
						</div>
					</button>

					{#if isOpen}
						<div class="border-t border-base-content/10">
							<TrackerAskInspector
								ask={a}
								compact={true}
								onSetTriage={onSetAskTriage}
								{onPromoteToAction}
								{onSelectPerson}
							/>
						</div>
					{/if}
				</div>
			{:else}
				{@const u = item.update}
				<div class="rounded-xl border border-info/20 bg-info/5 px-3 py-2 flex flex-col gap-1 text-xs">
					<div class="flex items-center justify-between gap-2 text-[11px] font-mono">
						<div class="flex items-center gap-1.5">
							<span class="badge badge-xs badge-info badge-soft">{u.source} update</span>
							<button
								type="button"
								class="font-semibold text-base-content/85 hover:text-primary cursor-pointer"
								onclick={() => onSelectPerson(u.who)}
							>
								{u.who}
							</button>
							<span class="text-base-content/45">({u.owner_group})</span>
						</div>
						<div class="flex items-center gap-1.5 text-base-content/45">
							<span>{u.update_date}</span>
							{#if u.url}
								<button
									type="button"
									class="text-primary cursor-pointer"
									onclick={() => void openUrl(u.url)}
								>
									<ExternalLink class="w-3 h-3" />
								</button>
							{/if}
						</div>
					</div>
					<p class="text-xs text-base-content/80 leading-relaxed">{u.summary}</p>
				</div>
			{/if}
		{/each}
	</div>
</div>
