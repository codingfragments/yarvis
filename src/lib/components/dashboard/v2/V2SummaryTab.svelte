<script lang="ts">
	import {
		AlertTriangle,
		Calendar,
		CheckCircle2,
		Compass,
		HelpCircle,
		Mail,
		MessageSquare,
		Pencil,
		RefreshCw,
		Sparkles,
		Zap
	} from 'lucide-svelte';
	import { formatUtcClockWithZone } from '$lib/dashboard/timezone';
	import type { V2TabKey } from '$lib/stores/dashboardV2.svelte';
	import type {
		BriefingDayV2,
		BriefingRunV2,
		DayCountsV2,
		QuestionPreviewV2
	} from '$lib/types/dashboardV2';
	import V2TagPills from './V2TagPills.svelte';
	import V2Markdown from './V2Markdown.svelte';

	interface Props {
		day: BriefingDayV2;
		runs: BriefingRunV2[];
		counts: DayCountsV2;
		questions: QuestionPreviewV2[];
		selectedTagIds: number[];
		hasActiveFilters: boolean;
		displayZone: string;
		seeding: boolean;
		onSelectTab: (tab: V2TabKey) => void;
		onOpenQuestion: (q: QuestionPreviewV2) => void;
		onDismissQuestion?: (questionId: number) => void;
		onToggleTag: (id: number) => void;
		onClearTags: () => void;
		onSimulateMiddayUpdate: () => void;
	}

	let {
		day,
		runs,
		counts,
		questions,
		selectedTagIds,
		hasActiveFilters,
		displayZone,
		seeding,
		onSelectTab,
		onOpenQuestion,
		onDismissQuestion,
		onToggleTag,
		onClearTags,
		onSimulateMiddayUpdate
	}: Props = $props();

	let qFilter = $state<'all' | 'pending' | 'answered'>('all');
	let funShowJoke = $state(false);

	const filteredQuestions = $derived(
		qFilter === 'all'
			? questions
			: qFilter === 'pending'
				? questions.filter((q) => q.status === 'pending')
				: questions.filter((q) => q.status === 'answered' || q.status === 'processed')
	);

	const answeredCount = $derived(
		questions.filter((q) => q.status === 'answered' || q.status === 'processed').length
	);
</script>

<div class="flex flex-col gap-4 w-full">
	<!-- Focus Hero Card -->
	<section
		class="rounded-xl bg-base-200/55 border border-base-content/10 p-4 flex flex-col gap-2"
	>
		<div class="flex items-center justify-between gap-2 flex-wrap">
			<span class="text-xs uppercase tracking-wider font-semibold text-primary">
				Today’s Focus
			</span>
			<button
				type="button"
				class="btn btn-xs btn-ghost border border-base-content/15 gap-1 text-base-content/70"
				disabled={seeding}
				onclick={onSimulateMiddayUpdate}
				title="Simulate a midday update run to verify live SQLite WAL push"
			>
				<Zap class="w-3 h-3 text-info" />
				<span>Simulate midday update</span>
			</button>
		</div>
		{#if day.focus_text}
			<V2Markdown
				text={day.focus_text}
				allowTables={false}
				class="text-sm font-medium text-base-content leading-relaxed"
			/>
		{:else}
			<p class="text-sm font-medium text-base-content leading-relaxed">
				No focus note recorded for this day.
			</p>
		{/if}
		{#if day.greeting}
			<p class="text-xs text-base-content/65 leading-relaxed">{day.greeting}</p>
		{/if}
	</section>

	<!-- Quick-Jump Overview Strip -->
	<section class="grid grid-cols-2 sm:grid-cols-4 gap-2">
		<button
			type="button"
			class="text-left rounded-xl bg-base-200/45 hover:bg-base-200/80 border border-base-content/10 px-3 py-2.5 transition-colors cursor-pointer"
			onclick={() => onSelectTab('calendar')}
		>
			<div class="flex items-center justify-between text-xs text-base-content/55">
				<span class="flex items-center gap-1.5">
					<Calendar class="w-3.5 h-3.5 text-primary" />
					<span>Calendar</span>
				</span>
				{#if counts.conflicts > 0}
					<AlertTriangle class="w-3.5 h-3.5 text-warning" />
				{/if}
			</div>
			<div class="mt-1 flex items-baseline gap-1.5">
				<span class="text-base font-semibold text-base-content">{counts.calendar}</span>
				<span class="text-[11px] text-base-content/50">
					{counts.conflicts > 0 ? `${counts.conflicts} conflict` : 'events'}
				</span>
			</div>
		</button>

		<button
			type="button"
			class="text-left rounded-xl bg-base-200/45 hover:bg-base-200/80 border border-base-content/10 px-3 py-2.5 transition-colors cursor-pointer"
			onclick={() => onSelectTab('email')}
		>
			<div class="flex items-center gap-1.5 text-xs text-base-content/55">
				<Mail class="w-3.5 h-3.5 text-warning" />
				<span>Email</span>
			</div>
			<div class="mt-1 flex items-baseline gap-1.5">
				<span class="text-base font-semibold text-base-content">{counts.email_act_today}</span>
				<span class="text-[11px] text-base-content/50">act today / {counts.email}</span>
			</div>
		</button>

		<button
			type="button"
			class="text-left rounded-xl bg-base-200/45 hover:bg-base-200/80 border border-base-content/10 px-3 py-2.5 transition-colors cursor-pointer"
			onclick={() => onSelectTab('slack')}
		>
			<div class="flex items-center gap-1.5 text-xs text-base-content/55">
				<MessageSquare class="w-3.5 h-3.5 text-info" />
				<span>Slack</span>
			</div>
			<div class="mt-1 flex items-baseline gap-1.5">
				<span class="text-base font-semibold text-base-content">{counts.slack_channels}</span>
				<span class="text-[11px] text-base-content/50">
					ch{counts.slack_dms > 0 ? ` · ${counts.slack_dms} DM` : ''}
				</span>
			</div>
		</button>

		<button
			type="button"
			class="text-left rounded-xl bg-base-200/45 hover:bg-base-200/80 border border-base-content/10 px-3 py-2.5 transition-colors cursor-pointer"
			onclick={() => onSelectTab('research')}
		>
			<div class="flex items-center gap-1.5 text-xs text-base-content/55">
				<Compass class="w-3.5 h-3.5 text-secondary" />
				<span>Research</span>
			</div>
			<div class="mt-1 flex items-baseline gap-1.5">
				<span class="text-base font-semibold text-base-content">{counts.research}</span>
				<span class="text-[11px] text-base-content/50">signals</span>
			</div>
		</button>
	</section>

	<!-- Interactive Questions Loop -->
	<section class="flex flex-col gap-2">
		<div class="flex items-center justify-between gap-2 flex-wrap">
			<h2 class="text-sm font-semibold text-base-content flex items-center gap-1.5">
				<HelpCircle class="w-4 h-4 text-primary" />
				<span>Questions</span>
				<span class="font-mono text-xs text-base-content/45 font-normal">
					({counts.pending_questions} pending)
				</span>
			</h2>

			<div class="join">
				<button
					type="button"
					class="btn btn-xs join-item {qFilter === 'all'
						? 'btn-neutral'
						: 'btn-ghost border border-base-content/10 text-base-content/60'}"
					onclick={() => (qFilter = 'all')}
				>
					All ({questions.length})
				</button>
				<button
					type="button"
					class="btn btn-xs join-item {qFilter === 'pending'
						? 'btn-warning btn-soft border border-warning/30'
						: 'btn-ghost border border-base-content/10 text-base-content/60'}"
					onclick={() => (qFilter = 'pending')}
				>
					Pending ({counts.pending_questions})
				</button>
				<button
					type="button"
					class="btn btn-xs join-item {qFilter === 'answered'
						? 'btn-success btn-soft border border-success/30'
						: 'btn-ghost border border-base-content/10 text-base-content/60'}"
					onclick={() => (qFilter = 'answered')}
				>
					Answered ({answeredCount})
				</button>
			</div>
		</div>

		{#if filteredQuestions.length === 0}
			<div
				class="rounded-lg bg-base-200/35 border border-base-content/10 px-4 py-5 text-xs text-base-content/50 flex items-center justify-between"
			>
				<span>
					{hasActiveFilters
						? 'No questions match the active tag filters.'
						: qFilter === 'pending'
							? 'No pending questions — all caught up.'
							: 'No questions recorded.'}
				</span>
				{#if hasActiveFilters}
					<button type="button" class="btn btn-xs btn-ghost text-primary" onclick={onClearTags}>
						Clear filters
					</button>
				{/if}
			</div>
		{:else}
			<div class="flex flex-col gap-2">
				{#each filteredQuestions as q (q.id)}
					{@const isPending = q.status === 'pending'}
					{@const isProcessed = q.status === 'processed'}
					<div
						class="rounded-xl border px-3.5 py-3 flex flex-col gap-2 transition-colors {isPending
							? 'bg-warning/5 border-warning/25'
							: 'bg-base-200/45 border-base-content/10'}"
					>
						<div class="flex items-start justify-between gap-3">
							<div class="flex flex-col gap-1 min-w-0">
								<div class="flex items-center gap-2 flex-wrap">
									<span class="text-sm font-medium text-base-content/95 leading-snug">
										{q.title}
									</span>
									<span
										class="badge badge-xs font-mono {isPending
											? 'badge-warning badge-soft'
											: q.status === 'answered'
												? 'badge-success badge-soft'
												: 'badge-ghost'}"
									>
										{q.status}
									</span>
								</div>
								{#if q.context}
									<p class="text-xs text-base-content/60 leading-snug">{q.context}</p>
								{/if}
							</div>

							<div class="flex items-center gap-1 shrink-0">
								{#if isPending && onDismissQuestion}
									<button
										type="button"
										class="btn btn-xs btn-ghost text-base-content/50 hover:text-error"
										onclick={() => onDismissQuestion(q.id)}
										title="Dismiss question without answering"
									>
										Dismiss
									</button>
								{/if}
								<button
									type="button"
									class="btn btn-xs gap-1 {isPending
										? 'btn-primary'
										: 'btn-ghost border border-base-content/15 text-base-content/70'}"
									onclick={() => onOpenQuestion(q)}
								>
									<Pencil class="w-3 h-3" />
									<span>{isPending ? 'Answer' : 'Edit'}</span>
								</button>
							</div>
						</div>

						{#if q.answer}
							<div
								class="rounded-lg bg-success/10 border border-success/25 px-3 py-2 flex flex-col gap-0.5"
							>
								<div class="flex items-center justify-between text-[11px] font-semibold text-success">
									<span class="flex items-center gap-1">
										<CheckCircle2 class="w-3 h-3" />
										<span>Your answer</span>
									</span>
									{#if q.answered_at}
										<span class="font-mono font-normal opacity-80">
											{formatUtcClockWithZone(q.answered_at, displayZone)}
										</span>
									{/if}
								</div>
								<p class="text-xs text-base-content/85 leading-relaxed whitespace-pre-wrap">
									{q.answer}
								</p>
							</div>
						{/if}

						<div class="flex items-center justify-between gap-2 flex-wrap">
							<V2TagPills tags={q.tags} {selectedTagIds} {onToggleTag} />
							<span class="text-[11px] font-mono text-base-content/40">asked {q.asked_date}</span>
						</div>
					</div>
				{/each}
			</div>
		{/if}
	</section>

	<!-- Briefing Runs Timeline -->
	<section class="flex flex-col gap-2">
		<div class="flex items-center justify-between">
			<h2 class="text-sm font-semibold text-base-content">Briefing Runs</h2>
			<span class="text-xs font-mono text-base-content/45">{displayZone}</span>
		</div>
		<div class="flex flex-col gap-1.5">
			{#each runs as run (run.id)}
				<div
					class="rounded-lg bg-base-200/40 border border-base-content/10 px-3 py-2 flex items-center justify-between gap-3 text-xs"
				>
					<div class="flex items-center gap-2 min-w-0">
						<span class="badge badge-xs badge-ghost font-mono uppercase">{run.run_type}</span>
						<span class="text-base-content/80 truncate">{run.summary}</span>
					</div>
					<span class="font-mono text-base-content/55 shrink-0">
						{formatUtcClockWithZone(run.completed_at ?? run.started_at, displayZone)}
					</span>
				</div>
			{/each}
		</div>
	</section>

	<!-- Compact Flippable Fun Card -->
	{#if day.fun_fact || day.fun_joke}
		<section
			class="rounded-xl bg-base-200/35 border border-base-content/10 px-3.5 py-2.5 flex items-start justify-between gap-3"
		>
			<div class="flex items-start gap-2 min-w-0 text-xs text-base-content/70 leading-relaxed">
				<Sparkles class="w-3.5 h-3.5 text-accent shrink-0 mt-0.5" />
				<div>
					<span class="font-semibold text-base-content/85">
						{funShowJoke && day.fun_joke ? 'Joke:' : 'Fun fact:'}
					</span>
					{funShowJoke && day.fun_joke ? day.fun_joke : (day.fun_fact ?? day.fun_joke)}
				</div>
			</div>
			{#if day.fun_fact && day.fun_joke}
				<button
					type="button"
					class="btn btn-ghost btn-xs h-5 min-h-0 px-1.5 text-[11px] text-base-content/50 hover:text-base-content gap-1 shrink-0"
					onclick={() => (funShowJoke = !funShowJoke)}
					title="Flip between fun fact and joke"
				>
					<RefreshCw class="w-3 h-3" />
					<span>{funShowJoke ? 'Fact' : 'Joke'}</span>
				</button>
			{/if}
		</section>
	{/if}
</div>
