<script lang="ts">
	import {
		Check,
		CheckCircle2,
		HelpCircle,
		Pencil,
		Trash2,
		X
	} from 'lucide-svelte';
	import * as v2Service from '$lib/services/dashboardV2';
	import { formatUtcClockWithZone } from '$lib/dashboard/timezone';
	import type { QuestionPreviewV2 } from '$lib/types/dashboardV2';

	interface Props {
		dbPath: string;
		displayZone: string;
		onStatus: (msg: string) => void;
		onError: (err: string) => void;
	}

	let { dbPath, displayZone, onStatus, onError }: Props = $props();

	let questions = $state<QuestionPreviewV2[]>([]);
	let loading = $state(false);
	let statusFilter = $state<'all' | 'answered' | 'pending' | 'processed'>('all');
	let search = $state('');

	let editingId = $state<number | null>(null);
	let draftAnswer = $state('');
	let saving = $state(false);
	let confirmDeleteId = $state<number | null>(null);

	// Purge old answers state: slider (days) + optional free-text override (Nd or YYYY-MM-DD)
	let purgeDays = $state(30);
	let purgeCustomText = $state('30d');
	let purgeIncludePending = $state(false);
	let confirmPurge = $state(false);

	function utcDateOffset(daysAgo: number): string {
		const d = new Date();
		const utc = new Date(Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate() - daysAgo, 12));
		return utc.toISOString().slice(0, 10);
	}

	function prevDay(iso: string): string {
		const parts = iso.split('-').map(Number);
		if (parts.length !== 3 || parts.some(Number.isNaN)) return iso;
		const dt = new Date(Date.UTC(parts[0], parts[1] - 1, parts[2] - 1, 12));
		return dt.toISOString().slice(0, 10);
	}

	function syncFromSlider(days: number) {
		purgeDays = days;
		purgeCustomText = `${days}d`;
		confirmPurge = false;
	}

	function onCustomPurgeInput(val: string) {
		purgeCustomText = val;
		confirmPurge = false;
		const m = val.trim().match(/^(\d+)\s*[dD]?$/);
		if (m) {
			const n = Number(m[1]);
			if (Number.isFinite(n) && n >= 1 && n <= 365) {
				purgeDays = Math.min(180, Math.max(1, n));
			}
		}
	}

	const purgePreview = $derived.by(() => {
		const raw = purgeCustomText.trim();
		let cutoff: string | null = null;
		const dm = raw.match(/^(\d+)\s*[dD]?$/);
		if (dm) {
			cutoff = utcDateOffset(Number(dm[1]));
		} else if (/^\d{4}-\d{2}-\d{2}$/.test(raw)) {
			cutoff = raw;
		}
		if (!cutoff) {
			return { valid: false, cutoff: null, youngestDeleted: null, matchCount: 0, spec: raw };
		}
		const youngestDeleted = prevDay(cutoff);
		const matchCount = questions.filter((q) => {
			if (!purgeIncludePending && q.status === 'pending') return false;
			const refDate =
				purgeIncludePending
					? q.asked_date
					: (q.answered_at ? q.answered_at.slice(0, 10) : q.asked_date);
			return refDate < cutoff!;
		}).length;
		const spec = dm ? `${dm[1]}d` : cutoff;
		return { valid: true, cutoff, youngestDeleted, matchCount, spec };
	});

	async function loadQuestions() {
		loading = true;
		try {
			questions = await v2Service.listAllQuestions(dbPath);
		} catch (e) {
			onError(String(e));
		} finally {
			loading = false;
		}
	}

	$effect(() => {
		void dbPath;
		void loadQuestions();
	});

	const filtered = $derived.by(() => {
		const q = search.trim().toLowerCase();
		return questions.filter((item) => {
			if (statusFilter === 'answered' && item.status !== 'answered' && item.status !== 'processed') {
				return false;
			}
			if (statusFilter === 'pending' && item.status !== 'pending') return false;
			if (statusFilter === 'processed' && item.status !== 'processed') return false;
			if (!q) return true;
			return (
				item.title.toLowerCase().includes(q) ||
				item.context.toLowerCase().includes(q) ||
				(item.answer ?? '').toLowerCase().includes(q)
			);
		});
	});

	function startEdit(q: QuestionPreviewV2) {
		editingId = q.id;
		draftAnswer = q.answer ?? '';
		confirmDeleteId = null;
	}

	async function saveEdit(id: number) {
		saving = true;
		try {
			await v2Service.answerQuestion(dbPath, id, draftAnswer);
			editingId = null;
			await loadQuestions();
			onStatus(
				draftAnswer.trim()
					? 'Updated live answer — reflected immediately on the next briefing run.'
					: 'Cleared answer and reverted question to pending.'
			);
		} catch (e) {
			onError(String(e));
		} finally {
			saving = false;
		}
	}

	async function confirmDelete(id: number) {
		try {
			await v2Service.deleteQuestion(dbPath, id);
			confirmDeleteId = null;
			await loadQuestions();
			onStatus('Deleted question & answer.');
		} catch (e) {
			onError(String(e));
		}
	}

	async function handlePurge() {
		if (!confirmPurge || !purgePreview.valid) return;
		saving = true;
		try {
			const removed = await v2Service.purgeQuestions(
				dbPath,
				purgePreview.spec,
				purgeIncludePending
			);
			confirmPurge = false;
			await loadQuestions();
			onStatus(
				`Purged ${removed} question(s) on or before ${purgePreview.youngestDeleted} (${purgePreview.spec}).`
			);
		} catch (e) {
			onError(String(e));
		} finally {
			saving = false;
		}
	}
</script>

<div class="flex-1 min-h-0 flex flex-col py-4 gap-3 overflow-hidden max-w-5xl">
	<!-- Controls -->
	<div class="shrink-0 flex items-center justify-between gap-2 flex-wrap">
		<div class="join">
			<button
				type="button"
				class="btn btn-xs join-item {statusFilter === 'all' ? 'btn-neutral' : 'btn-ghost border border-base-content/10'}"
				onclick={() => (statusFilter = 'all')}
			>
				All ({questions.length})
			</button>
			<button
				type="button"
				class="btn btn-xs join-item {statusFilter === 'answered' ? 'btn-neutral' : 'btn-ghost border border-base-content/10'}"
				onclick={() => (statusFilter = 'answered')}
			>
				Answered ({questions.filter((q) => q.status !== 'pending').length})
			</button>
			<button
				type="button"
				class="btn btn-xs join-item {statusFilter === 'pending' ? 'btn-neutral' : 'btn-ghost border border-base-content/10'}"
				onclick={() => (statusFilter = 'pending')}
			>
				Pending ({questions.filter((q) => q.status === 'pending').length})
			</button>
			<button
				type="button"
				class="btn btn-xs join-item {statusFilter === 'processed' ? 'btn-neutral' : 'btn-ghost border border-base-content/10'}"
				onclick={() => (statusFilter = 'processed')}
			>
				Seen ({questions.filter((q) => q.status === 'processed').length})
			</button>
		</div>

		<input
			type="text"
			class="input input-xs input-bordered w-56 text-xs"
			bind:value={search}
			placeholder="Search questions or answers…"
		/>
	</div>

	<p class="shrink-0 text-xs text-base-content/55">
		These answers are the <strong>live source of truth</strong> read directly by
		<code>yarvis mcp</code> on every run (never copied into <code>memory.md</code>). Edit or delete
		any answer here and the next run reflects it immediately.
	</p>

	<!-- Scrollable Questions List -->
	<div class="flex-1 min-h-0 overflow-y-auto overscroll-contain flex flex-col gap-2 pr-1">
		{#if loading && questions.length === 0}
			<div class="py-8 text-center text-xs text-base-content/50">Loading answers…</div>
		{:else if filtered.length === 0}
			<div class="py-8 text-center text-xs text-base-content/50">No questions match.</div>
		{:else}
			{#each filtered as q (q.id)}
				<article
					class="rounded-xl border px-3.5 py-2.5 flex flex-col gap-2 {q.status === 'pending'
						? 'bg-warning/5 border-warning/25'
						: 'bg-base-200/50 border-base-content/10'}"
				>
					<div class="flex items-start justify-between gap-3">
						<div class="min-w-0 flex flex-col gap-0.5">
							<div class="flex items-center gap-2 flex-wrap">
								<HelpCircle class="w-3.5 h-3.5 text-primary shrink-0" />
								<span class="text-xs font-semibold text-base-content/95">{q.title}</span>
								<span
									class="badge badge-xs font-mono {q.status === 'pending'
										? 'badge-warning badge-soft'
										: q.status === 'answered'
											? 'badge-success badge-soft'
											: 'badge-ghost'}"
								>
									{q.status === 'processed' ? 'seen' : q.status}
								</span>
							</div>
							{#if q.context}
								<p class="text-[11px] text-base-content/55 leading-snug">{q.context}</p>
							{/if}
						</div>

						<div class="flex items-center gap-1 shrink-0">
							<button
								type="button"
								class="btn btn-ghost btn-xs px-1.5 text-base-content/60 hover:text-primary"
								onclick={() => startEdit(q)}
								title="Edit answer"
								aria-label="Edit answer"
							>
								<Pencil class="w-3.5 h-3.5" />
							</button>
							{#if confirmDeleteId === q.id}
								<button
									type="button"
									class="btn btn-xs btn-error"
									onclick={() => void confirmDelete(q.id)}
								>
									Delete
								</button>
								<button
									type="button"
									class="btn btn-xs btn-ghost px-1"
									onclick={() => (confirmDeleteId = null)}
								>
									<X class="w-3 h-3" />
								</button>
							{:else}
								<button
									type="button"
									class="btn btn-ghost btn-xs px-1.5 text-base-content/45 hover:text-error"
									onclick={() => (confirmDeleteId = q.id)}
									title="Delete question & answer"
									aria-label="Delete question"
								>
									<Trash2 class="w-3.5 h-3.5" />
								</button>
							{/if}
						</div>
					</div>

					{#if editingId === q.id}
						<div class="flex flex-col gap-2">
							<textarea
								class="textarea textarea-bordered text-xs leading-relaxed min-h-[4.5rem]"
								bind:value={draftAnswer}
								placeholder="Enter answer (leave blank to revert to pending)…"
								disabled={saving}
							></textarea>
							<div class="flex items-center justify-end gap-1.5">
								<button
									type="button"
									class="btn btn-ghost btn-xs"
									onclick={() => (editingId = null)}
									disabled={saving}
								>
									Cancel
								</button>
								<button
									type="button"
									class="btn btn-primary btn-xs gap-1"
									onclick={() => void saveEdit(q.id)}
									disabled={saving}
								>
									<Check class="w-3 h-3" />
									<span>{saving ? 'Saving…' : 'Save Answer'}</span>
								</button>
							</div>
						</div>
					{:else if q.answer}
						<div class="rounded-lg bg-success/10 border border-success/25 px-3 py-2 flex flex-col gap-0.5">
							<div class="flex items-center justify-between text-[11px] font-semibold text-success">
								<span class="flex items-center gap-1">
									<CheckCircle2 class="w-3 h-3" />
									<span>Answer</span>
								</span>
								{#if q.answered_at}
									<span class="font-mono font-normal opacity-80">
										{formatUtcClockWithZone(q.answered_at, displayZone)}
									</span>
								{/if}
							</div>
							<p class="text-xs text-base-content/85 whitespace-pre-wrap leading-relaxed">
								{q.answer}
							</p>
						</div>
					{/if}

					<div class="text-[11px] font-mono text-base-content/40">
						asked {q.asked_date}{#if q.processed_at} · last seen {q.processed_at.slice(0, 10)}{/if}
					</div>
				</article>
			{/each}
		{/if}
	</div>

	<!-- Purge Old Answers Bar (Slider + Live Youngest-Deleted Preview + Free Text) -->
	<footer class="shrink-0 rounded-xl bg-base-200/45 border border-base-content/10 px-3.5 py-3 flex flex-col gap-2.5">
		<div class="flex items-center justify-between gap-3 flex-wrap">
			<div class="flex items-center gap-2 text-xs">
				<span class="font-semibold text-base-content/85">Purge answers older than</span>
				{#if purgePreview.valid && purgePreview.youngestDeleted}
					<span class="font-mono text-primary font-semibold">{purgePreview.spec}</span>
					<span class="text-base-content/55">
						· deletes up through
						<code class="font-mono text-base-content/90">{purgePreview.youngestDeleted}</code>
					</span>
					<span class="badge badge-xs font-mono {purgePreview.matchCount > 0 ? 'badge-error badge-soft' : 'badge-ghost'}">
						{purgePreview.matchCount} match{purgePreview.matchCount === 1 ? '' : 'es'}
					</span>
				{:else}
					<span class="text-error text-[11px]">Enter e.g. 30d or YYYY-MM-DD</span>
				{/if}
			</div>

			<label class="flex items-center gap-1.5 text-[11px] text-base-content/65 cursor-pointer select-none">
				<input
					type="checkbox"
					class="checkbox checkbox-xs"
					bind:checked={purgeIncludePending}
					onchange={() => (confirmPurge = false)}
				/>
				<span>Include unanswered</span>
			</label>
		</div>

		<div class="flex items-center gap-3 flex-wrap">
			<div class="flex-1 min-w-44 flex items-center gap-2">
				<span class="font-mono text-[10px] text-base-content/45">1d</span>
				<input
					type="range"
					min="1"
					max="180"
					step="1"
					class="range range-xs range-primary flex-1"
					value={purgeDays}
					oninput={(e) => syncFromSlider(Number(e.currentTarget.value))}
					aria-label="Purge age in days"
				/>
				<span class="font-mono text-[10px] text-base-content/45">180d</span>
			</div>

			<input
				type="text"
				class="input input-xs input-bordered font-mono w-28 text-xs {!purgePreview.valid ? 'input-error' : ''}"
				value={purgeCustomText}
				oninput={(e) => onCustomPurgeInput(e.currentTarget.value)}
				placeholder="30d or YYYY-MM-DD"
				title="Type days (e.g. 45d) or an explicit cutoff date (YYYY-MM-DD)"
			/>

			<div class="flex items-center gap-1.5 shrink-0">
				{#if confirmPurge}
					<button
						type="button"
						class="btn btn-xs btn-error"
						disabled={saving || !purgePreview.valid}
						onclick={() => void handlePurge()}
					>
						Delete {purgePreview.matchCount} (≤ {purgePreview.youngestDeleted})
					</button>
					<button type="button" class="btn btn-xs btn-ghost" onclick={() => (confirmPurge = false)}>
						Cancel
					</button>
				{:else}
					<button
						type="button"
						class="btn btn-xs btn-ghost border border-error/35 text-error hover:bg-error/10 gap-1"
						disabled={!purgePreview.valid || purgePreview.matchCount === 0}
						onclick={() => (confirmPurge = true)}
					>
						<Trash2 class="w-3 h-3" />
						<span>Purge ({purgePreview.matchCount})</span>
					</button>
				{/if}
			</div>
		</div>
	</footer>
</div>
