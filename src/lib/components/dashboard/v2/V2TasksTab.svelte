<script lang="ts">
	import {
		Check,
		CheckSquare,
		ExternalLink,
		HelpCircle,
		Plus,
		Send,
		Square,
		X
	} from 'lucide-svelte';
	import type {
		ActionItemPreviewV2,
		CreateManualActionInputV2,
		QuestionPreviewV2
	} from '$lib/types/dashboardV2';
	import { openActionSource, resolveActionSource } from '$lib/dashboard/actionSource';
	import V2TagPills from './V2TagPills.svelte';

	interface Props {
		openActions: ActionItemPreviewV2[];
		completedActions: ActionItemPreviewV2[];
		questions: QuestionPreviewV2[];
		allQuestions: QuestionPreviewV2[];
		selectedTagIds: number[];
		hasActiveFilters: boolean;
		onToggleTag: (id: number) => void;
		onClearTags: () => void;
		onCreateAction: (input: CreateManualActionInputV2) => Promise<unknown>;
		onToggleActionDone: (id: number, currentStatus: string) => void;
		onDismissAction: (id: number) => void;
		onSendActionToThings: (
			action: ActionItemPreviewV2
		) => Promise<{ status: 'created' | 'exists' } | null>;
		onOpenQuestion: (q: QuestionPreviewV2) => void;
		onDismissQuestion?: (questionId: number) => void;
	}

	let {
		openActions,
		completedActions,
		questions,
		allQuestions,
		selectedTagIds,
		hasActiveFilters,
		onToggleTag,
		onClearTags,
		onCreateAction,
		onToggleActionDone,
		onDismissAction,
		onSendActionToThings,
		onOpenQuestion,
		onDismissQuestion
	}: Props = $props();

	let todoFilter = $state<'open' | 'completed' | 'all'>('open');
	let qFilter = $state<'pending' | 'answered' | 'all'>('all');
	let qScope = $state<'all_days' | 'today'>('all_days');

	let newTitle = $state('');
	let newSourceUrl = $state('');
	let newUrgency = $state<'low' | 'normal' | 'high' | 'critical'>('normal');
	let newDue = $state('');
	let creating = $state(false);
	let thingsSendingId = $state<number | null>(null);

	const urgencyRank: Record<string, number> = {
		critical: 0,
		high: 1,
		normal: 2,
		low: 3
	};

	const visibleTodos = $derived.by(() => {
		const list =
			todoFilter === 'open'
				? openActions
				: todoFilter === 'completed'
					? completedActions
					: [...openActions, ...completedActions];
		return [...list].sort((a, b) => {
			if (a.status !== b.status) return a.status === 'open' ? -1 : 1;
			return (urgencyRank[a.urgency] ?? 2) - (urgencyRank[b.urgency] ?? 2);
		});
	});

	const baseQuestions = $derived(
		qScope === 'all_days' && allQuestions.length > 0 ? allQuestions : questions
	);

	const visibleQuestions = $derived.by(() => {
		if (qFilter === 'pending') return baseQuestions.filter((q) => q.status === 'pending');
		if (qFilter === 'answered') {
			return baseQuestions.filter((q) => q.status === 'answered' || q.status === 'processed');
		}
		return baseQuestions.filter((q) => q.status !== 'dismissed' && q.status !== 'expired');
	});

	const pendingQCount = $derived(baseQuestions.filter((q) => q.status === 'pending').length);

	async function handleAddTodo(e: SubmitEvent) {
		e.preventDefault();
		const title = newTitle.trim();
		if (!title) return;
		creating = true;
		try {
			await onCreateAction({
				title,
				source_url: newSourceUrl.trim() || null,
				urgency: newUrgency,
				due_date: newDue.trim() || null,
				tag_ids: selectedTagIds.length > 0 ? [...selectedTagIds] : undefined
			});
			newTitle = '';
			newSourceUrl = '';
			newDue = '';
			newUrgency = 'normal';
		} finally {
			creating = false;
		}
	}

	async function handleThings(act: ActionItemPreviewV2) {
		thingsSendingId = act.id;
		try {
			await onSendActionToThings(act);
		} finally {
			thingsSendingId = null;
		}
	}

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

<div class="grid grid-cols-1 min-[1800px]:grid-cols-2 gap-6 w-full">
	<!-- LEFT COLUMN: Collected Todos & Actions -->
	<section class="flex flex-col gap-3">
		<div class="flex items-center justify-between gap-2 flex-wrap">
			<h2 class="text-sm font-semibold text-base-content flex items-center gap-2">
				<CheckSquare class="w-4 h-4 text-primary" />
				<span>Collected Todos</span>
				<span class="font-mono text-xs text-base-content/45 font-normal">
					({openActions.length} open · {completedActions.length} done)
				</span>
			</h2>

			<div class="join">
				{#each [
					['open', `Open (${openActions.length})`],
					['completed', `Done (${completedActions.length})`],
					['all', 'All']
				] as [key, label] (key)}
					<button
						type="button"
						class="btn btn-xs join-item {todoFilter === key
							? 'btn-primary'
							: 'btn-ghost border border-base-content/10'}"
						onclick={() => (todoFilter = key as 'open' | 'completed' | 'all')}
					>
						{label}
					</button>
				{/each}
			</div>
		</div>

		<!-- Quick Add Todo -->
		<form
			class="rounded-xl bg-base-200/50 border border-base-content/10 p-3 flex flex-col gap-2"
			onsubmit={handleAddTodo}
		>
			<div class="flex items-center gap-2">
				<input
					type="text"
					class="input input-sm input-bordered flex-1 text-xs"
					placeholder="Add a new todo (inherits active tag filters)…"
					bind:value={newTitle}
				/>
				<button type="submit" class="btn btn-sm btn-primary gap-1 text-xs" disabled={creating || !newTitle.trim()}>
					<Plus class="w-3.5 h-3.5" />
					<span>Add</span>
				</button>
			</div>
			<div class="flex items-center gap-2 flex-wrap text-xs">
				<select class="select select-xs select-bordered text-xs" bind:value={newUrgency}>
					<option value="low">Low</option>
					<option value="normal">Normal</option>
					<option value="high">High</option>
					<option value="critical">Critical</option>
				</select>
				<input
					type="date"
					class="input input-xs input-bordered text-xs font-mono"
					bind:value={newDue}
				/>
				<input
					type="url"
					class="input input-xs input-bordered text-xs font-mono flex-1 min-w-[180px]"
					placeholder="Optional source link (Slack, Gmail, Doc…)"
					bind:value={newSourceUrl}
				/>
				{#if hasActiveFilters}
					<span class="text-[11px] text-primary">Auto-tagged with active filters</span>
				{/if}
			</div>
		</form>

		{#if visibleTodos.length === 0}
			<div class="rounded-xl bg-base-200/35 border border-base-content/10 px-4 py-6 text-xs text-base-content/50 flex items-center justify-between">
				<span>No {todoFilter === 'all' ? '' : todoFilter + ' '}todos{hasActiveFilters ? ' matching active filters' : ''}.</span>
				{#if hasActiveFilters}
					<button type="button" class="btn btn-xs btn-ghost text-primary" onclick={onClearTags}>
						Clear filters
					</button>
				{/if}
			</div>
		{:else}
			<div class="flex flex-col gap-2">
				{#each visibleTodos as act (act.id)}
					{@const isDone = act.status === 'done'}
					{@const srcLink = resolveActionSource(act)}
					<article
						class="rounded-xl bg-base-200/50 border border-base-content/10 px-3.5 py-2.5 flex items-start gap-2.5 transition-all"
					>
						<button
							type="button"
							class="mt-0.5 text-base-content/60 hover:text-primary shrink-0 cursor-pointer"
							onclick={() => onToggleActionDone(act.id, act.status)}
							title={isDone ? 'Reopen todo' : 'Mark done'}
						>
							{#if isDone}
								<CheckSquare class="w-4 h-4 text-success" />
							{:else}
								<Square class="w-4 h-4" />
							{/if}
						</button>

						<div class="min-w-0 flex-1 flex flex-col gap-1">
							<div class="flex items-start justify-between gap-2">
								<div class="flex items-center gap-1.5 min-w-0">
									<span class="w-2 h-2 rounded-full shrink-0 {urgencyDot(act.urgency)}" title={act.urgency}></span>
									<span class="text-sm font-medium leading-snug {isDone ? 'line-through text-base-content/45' : 'text-base-content/95'}">
										{act.title}
									</span>
								</div>
								<div class="flex items-center gap-1 shrink-0">
									{#if srcLink}
										<button
											type="button"
											class="btn btn-xs btn-ghost text-primary/85 hover:text-primary gap-1"
											onclick={() => void openActionSource(srcLink)}
											title="Open source ({srcLink.url})"
										>
											<ExternalLink class="w-3 h-3" />
											<span class="text-[11px] font-mono">{srcLink.label}</span>
										</button>
									{/if}
									{#if !isDone}
										<button
											type="button"
											class="btn btn-xs btn-ghost text-base-content/55 hover:text-primary gap-1"
											disabled={thingsSendingId === act.id}
											onclick={() => void handleThings(act)}
											title={act.things_dedup_key ? 'Already sent to Things' : 'Send to Things 3'}
										>
											{#if act.things_dedup_key}
												<Check class="w-3 h-3 text-success" />
												<span class="text-[11px]">Things</span>
											{:else}
												<Send class="w-3 h-3" />
												<span class="text-[11px]">Things</span>
											{/if}
										</button>
										<button
											type="button"
											class="btn btn-xs btn-ghost text-base-content/40 hover:text-error btn-square"
											title="Dismiss todo"
											onclick={() => onDismissAction(act.id)}
										>
											<X class="w-3 h-3" />
										</button>
									{/if}
								</div>
							</div>

							{#if act.details}
								<p class="text-xs text-base-content/65 leading-snug">{act.details}</p>
							{/if}

							<div class="flex items-center justify-between gap-2 flex-wrap pt-0.5">
								<span class="text-[11px] font-mono text-base-content/45">
									{act.source}{act.due_date ? ` · due ${act.due_date}` : ''} · seen {act.first_seen_date}
								</span>
								<V2TagPills tags={act.tags} {selectedTagIds} {onToggleTag} max={4} />
							</div>
						</div>
					</article>
				{/each}
			</div>
		{/if}
	</section>

	<!-- RIGHT COLUMN: Collected Questions & Live Decisions -->
	<section class="flex flex-col gap-3">
		<div class="flex items-center justify-between gap-2 flex-wrap">
			<h2 class="text-sm font-semibold text-base-content flex items-center gap-2">
				<HelpCircle class="w-4 h-4 text-secondary" />
				<span>Questions &amp; Decisions</span>
				<span class="font-mono text-xs text-base-content/45 font-normal">
					({pendingQCount} pending)
				</span>
			</h2>

			<div class="flex items-center gap-1.5 flex-wrap">
				<div class="join">
					<button
						type="button"
						class="btn btn-xs join-item {qScope === 'all_days'
							? 'btn-neutral'
							: 'btn-ghost border border-base-content/10'}"
						onclick={() => (qScope = 'all_days')}
					>
						All Days
					</button>
					<button
						type="button"
						class="btn btn-xs join-item {qScope === 'today'
							? 'btn-neutral'
							: 'btn-ghost border border-base-content/10'}"
						onclick={() => (qScope = 'today')}
					>
						Through Day
					</button>
				</div>

				<div class="join">
					{#each [
						['pending', 'Pending'],
						['answered', 'Answered'],
						['all', 'All']
					] as [key, label] (key)}
						<button
							type="button"
							class="btn btn-xs join-item {qFilter === key
								? 'btn-secondary'
								: 'btn-ghost border border-base-content/10'}"
							onclick={() => (qFilter = key as 'pending' | 'answered' | 'all')}
						>
							{label}
						</button>
					{/each}
				</div>
			</div>
		</div>

		{#if visibleQuestions.length === 0}
			<div class="rounded-xl bg-base-200/35 border border-base-content/10 px-4 py-6 text-xs text-base-content/50">
				No {qFilter === 'all' ? '' : qFilter + ' '}questions recorded{qScope === 'today' ? ' for this day' : ''}.
			</div>
		{:else}
			<div class="flex flex-col gap-2">
				{#each visibleQuestions as q (q.id)}
					<article class="rounded-xl bg-base-200/50 border {q.status === 'pending' ? 'border-warning/30' : 'border-base-content/10'} px-3.5 py-3 flex flex-col gap-1.5">
						<div class="flex items-start justify-between gap-2">
							<div class="flex items-center gap-2 flex-wrap">
								<span class="badge badge-xs font-mono {q.status === 'pending'
									? 'badge-warning badge-soft'
									: q.status === 'processed'
										? 'badge-success badge-soft'
										: 'badge-info badge-soft'}">
									{q.status}
								</span>
								<span class="text-sm font-medium text-base-content/95">{q.title}</span>
							</div>
							<div class="flex items-center gap-1 shrink-0">
								{#if q.status === 'pending' && onDismissQuestion}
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
									class="btn btn-xs btn-ghost text-primary"
									onclick={() => onOpenQuestion(q)}
								>
									{q.answer ? 'Edit' : 'Answer'}
								</button>
							</div>
						</div>

						{#if q.context}
							<p class="text-xs text-base-content/65 leading-relaxed">{q.context}</p>
						{/if}

						{#if q.answer}
							<div class="rounded-lg bg-success/10 border border-success/20 px-2.5 py-1.5 text-xs text-base-content/90">
								<span class="font-semibold text-success mr-1">Answer:</span>
								{q.answer}
							</div>
						{/if}

						<div class="flex items-center justify-between gap-2 pt-0.5">
							<span class="text-[11px] font-mono text-base-content/40">asked {q.asked_date}</span>
							<V2TagPills tags={q.tags} {selectedTagIds} {onToggleTag} max={4} />
						</div>
					</article>
				{/each}
			</div>
		{/if}
	</section>
</div>
