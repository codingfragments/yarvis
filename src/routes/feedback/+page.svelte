<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import {
		ArrowLeft,
		Bug,
		Check,
		CheckCircle2,
		ClipboardCopy,
		Eye,
		Lightbulb,
		MessageSquarePlus,
		PlayCircle,
		Rocket,
		Sparkles,
		Trash2,
		Wrench,
		X,
		XCircle
	} from 'lucide-svelte';
	import { getSettingsStore } from '$lib/stores/settings.svelte';
	import { getFeedbackStore } from '$lib/stores/feedback.svelte';
	import * as feedbackService from '$lib/services/feedback';
	import { isTauri } from '$lib/services/tauri';
	import type {
		FeedbackContextSnapshot,
		FeedbackItem,
		FeedbackKind,
		FeedbackStatus
	} from '$lib/types/feedback';
	import pkg from '../../../package.json';

	const settings = getSettingsStore();
	const feedbackStore = getFeedbackStore();

	let items = $state<FeedbackItem[]>([]);
	let loading = $state(false);
	let statusFilter = $state<FeedbackStatus | 'all'>('new');
	let kindFilter = $state<FeedbackKind | 'all'>('all');
	let expandedId = $state<number | null>(null);
	let editingNoteId = $state<number | null>(null);
	let draftNote = $state('');
	let lightboxUrl = $state<string | null>(null);
	let lightboxTitle = $state('');
	let copiedBanner = $state('');
	let error = $state<string | null>(null);

	const dbPath = $derived(settings.current.db_path || '~/.yarvis/yarvis.db');

	const backTarget = $derived.by(() => {
		const raw = page.url.searchParams.get('from');
		if (raw && raw.startsWith('/') && !raw.startsWith('//') && !raw.startsWith('/feedback')) {
			return raw;
		}
		return '/dashboard';
	});

	const backLabel = $derived.by(() => {
		if (backTarget === '/') return 'Home';
		if (backTarget.startsWith('/dashboard/review')) return 'Review';
		if (backTarget.startsWith('/dashboard/config')) return 'Setup';
		if (backTarget.startsWith('/dashboard')) return 'Dashboard';
		if (backTarget.startsWith('/learning')) return 'Learning';
		if (backTarget.startsWith('/settings')) return 'Settings';
		if (backTarget.startsWith('/about')) return 'About';
		return 'Back';
	});

	const statusTabs: { key: FeedbackStatus | 'all'; label: string }[] = [
		{ key: 'new', label: 'New' },
		{ key: 'approved', label: 'Approved' },
		{ key: 'in_progress', label: 'In Progress' },
		{ key: 'shipped', label: 'Shipped' },
		{ key: 'dismissed', label: 'Dismissed' },
		{ key: 'all', label: 'All' }
	];

	function countForTab(key: FeedbackStatus | 'all'): number {
		const c = feedbackStore.counts;
		switch (key) {
			case 'new':
				return c.new_count;
			case 'approved':
				return c.approved_count;
			case 'in_progress':
				return c.in_progress_count;
			case 'shipped':
				return c.shipped_count;
			case 'dismissed':
				return c.dismissed_count;
			default:
				return c.total;
		}
	}

	async function loadAll() {
		if (!isTauri()) return;
		loading = true;
		error = null;
		try {
			const [list] = await Promise.all([
				feedbackService.listFeedback(dbPath, statusFilter, kindFilter),
				feedbackStore.refreshCounts(dbPath)
			]);
			items = list;
		} catch (e) {
			error = String(e);
		} finally {
			loading = false;
		}
	}

	onMount(() => {
		void settings.load().then(() => loadAll());
	});

	$effect(() => {
		// Refresh automatically whenever the capture modal closes after saving
		if (!feedbackStore.modalOpen && settings.loaded) {
			void loadAll();
		}
	});

	async function setStatus(item: FeedbackItem, status: FeedbackStatus) {
		try {
			await feedbackService.updateFeedback(dbPath, item.id, { status });
			await loadAll();
		} catch (e) {
			error = String(e);
		}
	}

	async function saveResolutionNote(item: FeedbackItem) {
		try {
			await feedbackService.updateFeedback(dbPath, item.id, { resolution_note: draftNote });
			editingNoteId = null;
			await loadAll();
		} catch (e) {
			error = String(e);
		}
	}

	async function handleDelete(item: FeedbackItem) {
		try {
			await feedbackService.deleteFeedback(dbPath, item.id);
			await loadAll();
		} catch (e) {
			error = String(e);
		}
	}

	async function openScreenshot(item: FeedbackItem) {
		if (!item.screenshot_path) return;
		try {
			lightboxUrl = await feedbackService.readScreenshotDataUrl(item.screenshot_path);
			lightboxTitle = `#${item.id} — ${item.title}`;
		} catch (e) {
			error = String(e);
		}
	}

	async function copyForAgent(scope: FeedbackStatus | 'all') {
		try {
			const md = await feedbackService.exportFeedbackMarkdown(dbPath, scope, null);
			await navigator.clipboard.writeText(md);
			copiedBanner = `Copied ${scope} feedback Markdown to clipboard!`;
			setTimeout(() => (copiedBanner = ''), 2400);
		} catch (e) {
			error = String(e);
		}
	}

	function parseContext(raw: string): FeedbackContextSnapshot | null {
		try {
			const parsed = JSON.parse(raw);
			return parsed && typeof parsed === 'object' ? (parsed as FeedbackContextSnapshot) : null;
		} catch {
			return null;
		}
	}

	function kindBadge(kind: FeedbackKind) {
		switch (kind) {
			case 'feature':
				return { icon: Sparkles, cls: 'badge-primary' };
			case 'bug':
				return { icon: Bug, cls: 'badge-error' };
			case 'polish':
				return { icon: Wrench, cls: 'badge-info' };
			default:
				return { icon: Lightbulb, cls: 'badge-secondary' };
		}
	}

	function statusBadgeClass(status: FeedbackStatus): string {
		switch (status) {
			case 'approved':
				return 'badge-success';
			case 'in_progress':
				return 'badge-info';
			case 'shipped':
				return 'badge-primary';
			case 'dismissed':
				return 'badge-ghost opacity-60';
			default:
				return 'badge-warning';
		}
	}
</script>

<div class="h-[calc(100vh-6rem)] flex flex-col px-4 w-full">
	<!-- Header -->
	<div class="shrink-0 flex items-center justify-between gap-3 py-3 border-b border-base-content/10 flex-wrap">
		<div class="flex items-center gap-3">
			<a href={backTarget} class="btn btn-ghost btn-xs gap-1">
				<ArrowLeft class="w-3.5 h-3.5" />
				{backLabel}
			</a>
			<div>
				<h1 class="text-base font-semibold text-base-content flex items-center gap-2">
					Feedback &amp; Feature Backlog
					<span class="text-xs font-mono text-base-content/45">({feedbackStore.counts.total})</span>
				</h1>
				<p class="text-xs text-base-content/55">
					Triage captured ideas in context, approve the winners, then pull via <code class="font-mono">yarvis feedback export</code> or MCP <code class="font-mono">list_feedback</code>.
				</p>
			</div>
		</div>

		<div class="flex items-center gap-2">
			<button
				type="button"
				class="btn btn-xs btn-outline gap-1.5"
				onclick={() => void copyForAgent('approved')}
				disabled={feedbackStore.counts.approved_count === 0}
			>
				<ClipboardCopy class="w-3.5 h-3.5" />
				Copy Approved for Agent ({feedbackStore.counts.approved_count})
			</button>
			<button
				type="button"
				class="btn btn-xs btn-primary gap-1.5"
				onclick={() => feedbackStore.openCapture('/feedback', pkg.version)}
			>
				<MessageSquarePlus class="w-3.5 h-3.5" />
				Capture Feedback
			</button>
		</div>
	</div>

	<!-- Filter Strip -->
	<div class="shrink-0 flex items-center justify-between gap-3 py-2.5 border-b border-base-content/10 flex-wrap">
		<div class="flex items-center gap-1 flex-wrap">
			{#each statusTabs as tab (tab.key)}
				{@const count = countForTab(tab.key)}
				<button
					type="button"
					class="btn btn-xs gap-1.5 {statusFilter === tab.key ? 'btn-primary' : 'btn-ghost'}"
					onclick={() => {
						statusFilter = tab.key;
						void loadAll();
					}}
				>
					{tab.label}
					<span class="font-mono text-[10px] opacity-75">{count}</span>
				</button>
			{/each}
		</div>

		<div class="flex items-center gap-1">
			{#each ['all', 'feature', 'bug', 'polish', 'idea'] as k (k)}
				<button
					type="button"
					class="btn btn-xs capitalize {kindFilter === k ? 'btn-neutral' : 'btn-ghost text-base-content/55'}"
					onclick={() => {
						kindFilter = k as FeedbackKind | 'all';
						void loadAll();
					}}
				>
					{k}
				</button>
			{/each}
		</div>
	</div>

	{#if copiedBanner}
		<div class="mt-2 px-3 py-1.5 rounded-lg bg-success/15 border border-success/30 text-xs text-success flex items-center gap-1.5">
			<Check class="w-3.5 h-3.5" />
			{copiedBanner}
		</div>
	{/if}

	{#if error}
		<div class="mt-2 px-3 py-1.5 rounded-lg bg-error/15 border border-error/30 text-xs text-error">
			{error}
		</div>
	{/if}

	<!-- Backlog List -->
	<div class="flex-1 min-h-0 overflow-y-auto overscroll-contain py-4 flex flex-col gap-2.5">
		{#if loading}
			<div class="py-12 text-center text-xs text-base-content/45">Loading feedback backlog…</div>
		{:else if items.length === 0}
			<div class="py-16 text-center flex flex-col items-center gap-2 text-base-content/45">
				<MessageSquarePlus class="w-7 h-7 opacity-40" />
				<p class="text-xs">No feedback items in “{statusFilter}”.</p>
				<p class="text-[11px] text-base-content/35">
					Press <kbd class="kbd kbd-xs">⌘⇧F</kbd> on any Yarvis screen to log an idea with automatic screen context.
				</p>
			</div>
		{:else}
			{#each items as item (item.id)}
				{@const kb = kindBadge(item.kind)}
				{@const KindIcon = kb.icon}
				{@const ctx = parseContext(item.context_json)}
				<div class="rounded-lg bg-base-200/40 border border-base-content/10 px-4 py-3 flex flex-col gap-2">
					<!-- Row Header -->
					<div class="flex items-start justify-between gap-3 flex-wrap">
						<div class="flex items-center gap-2 flex-wrap min-w-0">
							<span class="text-xs font-mono text-base-content/45">#{item.id}</span>
							<span class="badge badge-xs gap-1 {kb.cls}">
								<KindIcon class="w-2.5 h-2.5" />
								{item.kind}
							</span>
							<span class="badge badge-xs {statusBadgeClass(item.status)}">
								{item.status.replace('_', ' ')}
							</span>
							{#if item.priority === 'high'}
								<span class="badge badge-xs badge-warning">high</span>
							{/if}
							<span class="text-sm font-semibold text-base-content">{item.title}</span>
						</div>

						<!-- Triage Quick Actions -->
						<div class="flex items-center gap-1 shrink-0">
							{#if item.status !== 'approved'}
								<button
									type="button"
									class="btn btn-xs btn-ghost text-success gap-1"
									title="Approve for development"
									onclick={() => void setStatus(item, 'approved')}
								>
									<CheckCircle2 class="w-3.5 h-3.5" />
									Approve
								</button>
							{/if}
							{#if item.status === 'approved'}
								<button
									type="button"
									class="btn btn-xs btn-ghost text-info gap-1"
									title="Mark in progress"
									onclick={() => void setStatus(item, 'in_progress')}
								>
									<PlayCircle class="w-3.5 h-3.5" />
									Start
								</button>
							{/if}
							{#if item.status !== 'shipped'}
								<button
									type="button"
									class="btn btn-xs btn-ghost text-primary gap-1"
									title="Mark shipped"
									onclick={() => void setStatus(item, 'shipped')}
								>
									<Rocket class="w-3.5 h-3.5" />
									Shipped
								</button>
							{/if}
							{#if item.status !== 'dismissed'}
								<button
									type="button"
									class="btn btn-xs btn-ghost text-base-content/50"
									title="Dismiss"
									onclick={() => void setStatus(item, 'dismissed')}
								>
									<XCircle class="w-3.5 h-3.5" />
								</button>
							{/if}
							<button
								type="button"
								class="btn btn-xs btn-ghost text-error/70 hover:text-error"
								title="Delete permanently"
								onclick={() => void handleDelete(item)}
							>
								<Trash2 class="w-3.5 h-3.5" />
							</button>
						</div>
					</div>

					<!-- Notes -->
					{#if item.notes}
						<p class="text-xs text-base-content/80 whitespace-pre-wrap leading-relaxed">{item.notes}</p>
					{/if}

					<!-- Context chips + Screenshot button -->
					<div class="flex items-center justify-between gap-2 flex-wrap">
						<div class="flex items-center gap-1.5 flex-wrap text-[11px] font-mono">
							<span class="badge badge-xs badge-ghost">{item.route}</span>
							{#if ctx?.dashboard_tab}
								<span class="badge badge-xs badge-primary badge-outline">tab:{ctx.dashboard_tab}</span>
							{/if}
							{#if ctx?.selected_date}
								<span class="badge badge-xs badge-ghost">{ctx.selected_date}</span>
							{/if}
							{#if ctx?.inspected_event}
								<span class="badge badge-xs badge-info badge-outline">event: {ctx.inspected_event.title}</span>
							{/if}
							{#if ctx?.inspected_topic}
								<span class="badge badge-xs badge-secondary badge-outline">topic: {ctx.inspected_topic.name}</span>
							{/if}
							{#if ctx?.viewport}
								<span class="badge badge-xs badge-ghost text-base-content/45">{ctx.viewport}</span>
							{/if}
							<span class="text-[10px] text-base-content/40">
								{item.created_at.slice(0, 16).replace('T', ' ')}Z
								{#if item.app_version}· v{item.app_version}{/if}
							</span>
						</div>

						<div class="flex items-center gap-2">
							{#if item.screenshot_path}
								<button
									type="button"
									class="btn btn-xs btn-outline gap-1"
									onclick={() => void openScreenshot(item)}
								>
									<Eye class="w-3 h-3" />
									Screenshot
								</button>
							{/if}
							<button
								type="button"
								class="btn btn-xs btn-ghost text-base-content/55"
								onclick={() => (expandedId = expandedId === item.id ? null : item.id)}
							>
								{expandedId === item.id ? 'Hide context' : 'Details'}
							</button>
						</div>
					</div>

					<!-- Resolution note -->
					{#if editingNoteId === item.id}
						<div class="flex items-center gap-2 pt-1">
							<input
								type="text"
								class="input input-bordered input-xs flex-1 text-xs"
								placeholder="Decision, sprint target, or PR link…"
								bind:value={draftNote}
								onkeydown={(e) => {
									if (e.key === 'Enter') void saveResolutionNote(item);
									if (e.key === 'Escape') editingNoteId = null;
								}}
							/>
							<button type="button" class="btn btn-xs btn-primary" onclick={() => void saveResolutionNote(item)}>
								Save
							</button>
							<button type="button" class="btn btn-xs btn-ghost" onclick={() => (editingNoteId = null)}>
								Cancel
							</button>
						</div>
					{:else if item.resolution_note}
						<div class="text-xs text-success/90 flex items-center gap-2">
							<span>Note: {item.resolution_note}</span>
							<button
								type="button"
								class="text-[11px] text-primary hover:underline cursor-pointer"
								onclick={() => {
									editingNoteId = item.id;
									draftNote = item.resolution_note;
								}}
							>
								edit
							</button>
						</div>
					{:else if expandedId === item.id}
						<button
							type="button"
							class="text-[11px] text-primary hover:underline self-start cursor-pointer"
							onclick={() => {
								editingNoteId = item.id;
								draftNote = '';
							}}
						>
							+ Add triage / PR note
						</button>
					{/if}

					<!-- Expanded Raw Context JSON -->
					{#if expandedId === item.id}
						<pre class="text-[11px] font-mono bg-base-300/40 rounded-md p-2.5 overflow-x-auto text-base-content/70">{JSON.stringify(ctx ?? {}, null, 2)}</pre>
					{/if}
				</div>
			{/each}
		{/if}
	</div>
</div>

<svelte:window
	onkeydown={(e) => {
		if (e.key === 'Escape' && lightboxUrl) {
			e.preventDefault();
			lightboxUrl = null;
		}
	}}
/>

<!-- Screenshot Lightbox -->
{#if lightboxUrl}
	<div class="fixed inset-0 z-50 flex items-center justify-center p-6">
		<button
			type="button"
			class="absolute inset-0 bg-base-300/80 backdrop-blur-xs cursor-default"
			aria-label="Close screenshot preview"
			onclick={() => (lightboxUrl = null)}
		></button>
		<div class="relative max-w-5xl max-h-[85vh] bg-base-100 rounded-xl border border-base-content/15 shadow-2xl overflow-hidden flex flex-col">
			<div class="flex items-center justify-between px-4 py-2.5 border-b border-base-content/10">
				<span class="text-xs font-semibold text-base-content">{lightboxTitle}</span>
				<button type="button" class="btn btn-xs btn-ghost btn-square" onclick={() => (lightboxUrl = null)}>
					<X class="w-4 h-4" />
				</button>
			</div>
			<div class="p-3 overflow-auto">
				<img src={lightboxUrl} alt={lightboxTitle} class="max-w-full max-h-[75vh] object-contain rounded" />
			</div>
		</div>
	</div>
{/if}
