<script lang="ts">
	import { tick } from 'svelte';
	import { goto } from '$app/navigation';
	import {
		Bug,
		Camera,
		Check,
		Lightbulb,
		ListTodo,
		MessageSquarePlus,
		Sparkles,
		Trash2,
		Wrench,
		X
	} from 'lucide-svelte';
	import { getFeedbackStore } from '$lib/stores/feedback.svelte';
	import { getSettingsStore } from '$lib/stores/settings.svelte';
	import * as feedbackService from '$lib/services/feedback';
	import { isTauri } from '$lib/services/tauri';
	import type { FeedbackKind, FeedbackPriority } from '$lib/types/feedback';

	const feedbackStore = getFeedbackStore();
	const settingsStore = getSettingsStore();

	let titleInput = $state<HTMLInputElement | null>(null);
	let kind = $state<FeedbackKind>('feature');
	let priority = $state<FeedbackPriority>('normal');
	let title = $state('');
	let notes = $state('');
	let screenshotPath = $state<string | null>(null);
	let screenshotDataUrl = $state<string | null>(null);
	let capturingHidden = $state(false);
	let capturing = $state(false);
	let saving = $state(false);
	let savedFlash = $state(false);
	let error = $state<string | null>(null);

	const kindOptions: { value: FeedbackKind; label: string; icon: typeof Sparkles }[] = [
		{ value: 'feature', label: 'Feature', icon: Sparkles },
		{ value: 'bug', label: 'Bug', icon: Bug },
		{ value: 'polish', label: 'Polish', icon: Wrench },
		{ value: 'idea', label: 'Idea', icon: Lightbulb }
	];

	const priorityOptions: { value: FeedbackPriority; label: string }[] = [
		{ value: 'low', label: 'Low' },
		{ value: 'normal', label: 'Normal' },
		{ value: 'high', label: 'High' }
	];

	$effect(() => {
		if (feedbackStore.modalOpen) {
			error = null;
			savedFlash = false;
			void tick().then(() => titleInput?.focus());
		}
	});

	async function handleClose(discardUnsavedShot = true) {
		if (discardUnsavedShot && screenshotPath) {
			void feedbackService.discardScreenshot(screenshotPath);
		}
		title = '';
		notes = '';
		kind = 'feature';
		priority = 'normal';
		screenshotPath = null;
		screenshotDataUrl = null;
		error = null;
		feedbackStore.closeCapture();
	}

	async function handleCaptureScreenshot() {
		if (!isTauri()) {
			error = 'Screenshots require the desktop Yarvis app.';
			return;
		}
		error = null;
		capturing = true;
		// Hide the modal briefly so the screenshot captures the screen underneath cleanly
		capturingHidden = true;
		await tick();
		await new Promise((r) => setTimeout(r, 140));
		try {
			if (screenshotPath) {
				await feedbackService.discardScreenshot(screenshotPath);
			}
			const path = await feedbackService.captureFeedbackScreenshot();
			screenshotPath = path;
			screenshotDataUrl = await feedbackService.readScreenshotDataUrl(path);
		} catch (e) {
			error = String(e);
		} finally {
			capturingHidden = false;
			capturing = false;
			await tick();
			titleInput?.focus();
		}
	}

	async function handleRemoveScreenshot() {
		if (screenshotPath) {
			await feedbackService.discardScreenshot(screenshotPath);
		}
		screenshotPath = null;
		screenshotDataUrl = null;
	}

	async function handleSubmit() {
		const trimmed = title.trim();
		if (!trimmed) {
			error = 'Please enter a short summary first.';
			return;
		}
		if (!isTauri()) {
			error = 'Saving feedback requires the desktop Yarvis app.';
			return;
		}

		saving = true;
		error = null;
		try {
			const dbPath = settingsStore.current.db_path || '~/.yarvis/yarvis.db';
			const ctx = feedbackStore.capturedContext;
			await feedbackService.createFeedback(dbPath, {
				kind,
				priority,
				title: trimmed,
				notes: notes.trim(),
				route: ctx?.route ?? '/',
				context_json: JSON.stringify(ctx ?? {}),
				screenshot_path: screenshotPath,
				app_version: ctx?.app_version ?? ''
			});
			await feedbackStore.refreshCounts(dbPath);
			savedFlash = true;
			setTimeout(() => {
				void handleClose(false);
			}, 450);
		} catch (e) {
			error = String(e);
		} finally {
			saving = false;
		}
	}

	function handleKeyDown(e: KeyboardEvent) {
		if (!feedbackStore.modalOpen) return;
		if (e.key === 'Escape') {
			e.preventDefault();
			void handleClose(true);
		} else if ((e.metaKey || e.ctrlKey) && e.key === 'Enter') {
			e.preventDefault();
			void handleSubmit();
		}
	}

	async function openBacklog() {
		const origin = feedbackStore.capturedContext?.route;
		await handleClose(true);
		const target =
			origin && origin.startsWith('/') && !origin.startsWith('/feedback')
				? `/feedback?from=${encodeURIComponent(origin)}`
				: '/feedback';
		await goto(target);
	}
</script>

<svelte:window onkeydown={handleKeyDown} />

{#if feedbackStore.modalOpen && !capturingHidden}
	{@const ctx = feedbackStore.capturedContext}
	<div class="fixed inset-0 z-50 flex items-center justify-center p-4">
		<button
			type="button"
			class="absolute inset-0 bg-base-300/65 backdrop-blur-xs cursor-default"
			aria-label="Close feedback modal"
			onclick={() => void handleClose(true)}
		></button>

		<div
			role="dialog"
			aria-modal="true"
			aria-labelledby="feedback-capture-title"
			class="relative w-full max-w-lg rounded-xl bg-base-100 border border-base-content/15 shadow-2xl overflow-hidden flex flex-col"
		>
			<!-- Header -->
			<div class="flex items-center justify-between px-5 py-3.5 border-b border-base-content/10 bg-base-200/40">
				<div class="flex items-center gap-2">
					<MessageSquarePlus class="w-4 h-4 text-primary" />
					<h2 id="feedback-capture-title" class="text-sm font-semibold text-base-content">
						Capture Contextual Feedback
					</h2>
				</div>
				<div class="flex items-center gap-1.5">
					<button
						type="button"
						class="btn btn-ghost btn-xs gap-1 text-base-content/65 hover:text-base-content"
						onclick={() => void openBacklog()}
					>
						<ListTodo class="w-3.5 h-3.5" />
						Backlog
						{#if feedbackStore.counts.new_count + feedbackStore.counts.approved_count > 0}
							<span class="badge badge-xs badge-primary">
								{feedbackStore.counts.new_count + feedbackStore.counts.approved_count}
							</span>
						{/if}
					</button>
					<button
						type="button"
						class="btn btn-ghost btn-xs btn-square"
						aria-label="Close"
						onclick={() => void handleClose(true)}
					>
						<X class="w-4 h-4" />
					</button>
				</div>
			</div>

			<!-- Body -->
			<div class="px-5 py-4 flex flex-col gap-3.5 max-h-[75vh] overflow-y-auto">
				<!-- Auto-captured screen context chips -->
				{#if ctx}
					<div class="rounded-lg bg-base-200/50 border border-base-content/10 px-3 py-2 flex flex-col gap-1.5">
						<div class="text-[10px] uppercase tracking-wider font-semibold text-base-content/45">
							Captured Screen Context
						</div>
						<div class="flex flex-wrap gap-1.5 text-[11px] font-mono">
							<span class="badge badge-sm badge-ghost">{ctx.route}</span>
							{#if ctx.dashboard_tab}
								<span class="badge badge-sm badge-primary badge-outline">tab:{ctx.dashboard_tab}</span>
							{/if}
							{#if ctx.selected_date}
								<span class="badge badge-sm badge-ghost">{ctx.selected_date}</span>
							{/if}
							{#if ctx.inspected_event}
								<span class="badge badge-sm badge-info badge-outline truncate max-w-[220px]">
									event: {ctx.inspected_event.title}
								</span>
							{/if}
							{#if ctx.inspected_topic}
								<span class="badge badge-sm badge-secondary badge-outline truncate max-w-[220px]">
									topic: {ctx.inspected_topic.name}
								</span>
							{/if}
							{#if ctx.active_tags && ctx.active_tags.length > 0}
								<span class="badge badge-sm badge-accent badge-outline">
									{ctx.active_tags.length} {ctx.active_tags.length === 1 ? 'tag' : 'tags'}
								</span>
							{/if}
							<span class="badge badge-sm badge-ghost text-base-content/50">{ctx.viewport}</span>
							<span class="badge badge-sm badge-ghost text-base-content/50">{ctx.timezone}</span>
						</div>
					</div>
				{/if}

				<!-- Kind & Priority -->
				<div class="flex items-center justify-between gap-2 flex-wrap">
					<div class="flex items-center gap-1">
						{#each kindOptions as opt (opt.value)}
							{@const Icon = opt.icon}
							<button
								type="button"
								class="btn btn-xs gap-1 {kind === opt.value
									? 'btn-primary'
									: 'btn-ghost border border-base-content/10'}"
								onclick={() => (kind = opt.value)}
							>
								<Icon class="w-3 h-3" />
								{opt.label}
							</button>
						{/each}
					</div>
					<div class="flex items-center gap-1">
						{#each priorityOptions as p (p.value)}
							<button
								type="button"
								class="btn btn-xs {priority === p.value
									? p.value === 'high'
										? 'btn-warning'
										: 'btn-neutral'
									: 'btn-ghost text-base-content/55'}"
								onclick={() => (priority = p.value)}
							>
								{p.label}
							</button>
						{/each}
					</div>
				</div>

				<!-- Title -->
				<div class="flex flex-col gap-1">
					<input
						bind:this={titleInput}
						type="text"
						class="input input-bordered input-sm w-full text-sm"
						placeholder="What would make this screen better? (short title)"
						bind:value={title}
					/>
				</div>

				<!-- Notes -->
				<textarea
					class="textarea textarea-bordered w-full text-sm min-h-[84px] leading-relaxed"
					placeholder="Optional details, friction observed, or desired behavior…"
					bind:value={notes}
				></textarea>

				<!-- Optional Screenshot Attachment -->
				<div class="flex flex-col gap-2">
					<div class="flex items-center justify-between">
						<button
							type="button"
							class="btn btn-xs btn-outline gap-1.5"
							onclick={() => void handleCaptureScreenshot()}
							disabled={capturing}
						>
							<Camera class="w-3.5 h-3.5" />
							{capturing ? 'Capturing…' : screenshotPath ? 'Retake Window Screenshot' : 'Attach Window Screenshot'}
						</button>
						{#if screenshotPath}
							<button
								type="button"
								class="btn btn-xs btn-ghost text-error gap-1"
								onclick={() => void handleRemoveScreenshot()}
							>
								<Trash2 class="w-3 h-3" />
								Remove
							</button>
						{/if}
					</div>

					{#if screenshotDataUrl}
						<div class="rounded-lg border border-base-content/15 overflow-hidden bg-base-200/50">
							<img
								src={screenshotDataUrl}
								alt="Captured Yarvis screen preview"
								class="w-full max-h-40 object-contain"
							/>
						</div>
					{/if}
				</div>

				{#if error}
					<p class="text-xs text-error">{error}</p>
				{/if}
			</div>

			<!-- Footer -->
			<div class="flex items-center justify-between px-5 py-3 border-t border-base-content/10 bg-base-200/30">
				<span class="text-[11px] text-base-content/45">
					<kbd class="kbd kbd-xs">⌘↵</kbd> save · <kbd class="kbd kbd-xs">Esc</kbd> cancel
				</span>
				<div class="flex items-center gap-2">
					<button
						type="button"
						class="btn btn-sm btn-ghost"
						onclick={() => void handleClose(true)}
					>
						Cancel
					</button>
					<button
						type="button"
						class="btn btn-sm btn-primary gap-1.5"
						onclick={() => void handleSubmit()}
						disabled={saving || savedFlash}
					>
						{#if savedFlash}
							<Check class="w-3.5 h-3.5" />
							Saved!
						{:else}
							{saving ? 'Saving…' : 'Save Feedback'}
						{/if}
					</button>
				</div>
			</div>
		</div>
	</div>
{/if}
