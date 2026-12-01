<script lang="ts">
	import { HelpCircle, Info } from 'lucide-svelte';
	import Overlay from '$lib/components/dashboard/Overlay.svelte';
	import type { QuestionPreviewV2 } from '$lib/types/dashboardV2';

	interface Props {
		open: boolean;
		question: QuestionPreviewV2 | null;
		saving: boolean;
		error: string | null;
		onSave: (answer: string) => void;
		onClose: () => void;
	}

	let { open, question, saving, error, onSave, onClose }: Props = $props();

	let draft = $state('');
	let textareaEl: HTMLTextAreaElement | undefined = $state();

	const isProcessed = $derived(question?.status === 'processed');

	$effect(() => {
		if (open && question) {
			draft = question.answer ?? '';
			queueMicrotask(() => textareaEl?.focus());
		}
	});

	function handleSave() {
		if (saving || isProcessed) return;
		onSave(draft);
	}

	function handleKey(e: KeyboardEvent) {
		if ((e.metaKey || e.ctrlKey) && e.key === 'Enter') {
			e.preventDefault();
			handleSave();
		}
	}
</script>

{#if question}
	<Overlay {open} {onClose} onKeydown={handleKey} ariaLabel="Answer briefing question">
		{#snippet header()}
			<header class="shrink-0 px-5 py-3.5 border-b border-base-content/10">
				<div class="flex items-center gap-2 mb-1.5 flex-wrap">
					<HelpCircle class="w-4 h-4 text-primary" />
					<span
						class="badge badge-xs font-mono {question.status === 'pending'
							? 'badge-warning badge-soft'
							: question.status === 'answered'
								? 'badge-success badge-soft'
								: 'badge-ghost'}"
					>
						{question.status}
					</span>
					<span class="text-xs font-mono text-base-content/45">asked {question.asked_date}</span>
				</div>
				<h2 class="text-base font-semibold text-base-content leading-snug">{question.title}</h2>
			</header>
		{/snippet}

		<div class="flex-1 min-h-0 overflow-y-auto px-5 py-4 flex flex-col gap-3">
			{#if question.context}
				<div
					class="rounded-lg bg-info/10 border border-info/25 px-3 py-2.5 flex items-start gap-2 text-xs text-base-content/80"
				>
					<Info class="w-3.5 h-3.5 text-info shrink-0 mt-0.5" />
					<p class="leading-relaxed">{question.context}</p>
				</div>
			{/if}

			<div class="flex flex-col gap-1.5">
				<label
					for="v2-question-answer"
					class="text-xs uppercase tracking-wider text-base-content/55 font-semibold"
				>
					Your answer
				</label>
				<textarea
					id="v2-question-answer"
					bind:this={textareaEl}
					bind:value={draft}
					class="textarea textarea-bordered w-full font-sans text-sm leading-relaxed min-h-[8rem] resize-y"
					placeholder="Type your answer for the next briefing run…"
					disabled={saving || isProcessed}
				></textarea>
				<span class="text-xs text-base-content/45">
					{#if isProcessed}
						This question has already been processed by the briefing harness and is read-only.
					{:else}
						⌘/Ctrl + Enter to save · Esc to cancel · Save empty text to revert to pending
					{/if}
				</span>
			</div>

			{#if error}
				<div class="rounded-lg bg-error/10 text-error border border-error/25 px-3 py-2 text-xs font-mono">
					{error}
				</div>
			{/if}
		</div>

		{#snippet footer()}
			<footer class="px-5 py-3 border-t border-base-content/10 shrink-0 flex items-center justify-end gap-2">
				<button type="button" class="btn btn-ghost btn-sm text-xs" onclick={onClose} disabled={saving}>
					{isProcessed ? 'Close' : 'Cancel'}
				</button>
				{#if !isProcessed}
					<button
						type="button"
						class="btn btn-primary btn-sm text-xs"
						onclick={handleSave}
						disabled={saving}
					>
						{saving ? 'Saving…' : 'Save Answer'}
					</button>
				{/if}
			</footer>
		{/snippet}
	</Overlay>
{/if}
