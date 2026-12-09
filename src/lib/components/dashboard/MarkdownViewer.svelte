<script lang="ts">
	import { onDestroy, tick } from 'svelte';
	import { ChevronDown, ChevronUp, List, Search, X } from 'lucide-svelte';
	import MarkdownRenderer from '$lib/components/MarkdownRenderer.svelte';
	import Overlay from './Overlay.svelte';
	import EmptyState from './EmptyState.svelte';
	import Loading from './Loading.svelte';

	interface Props {
		open: boolean;
		title: string;
		subtitle?: string | null;
		icon?: string;
		content: string | null;
		loading?: boolean;
		error?: string | null;
		onClose: () => void;
		onOpenSource?: () => void;
		onRevealSource?: () => void;
	}

	let {
		open,
		title,
		subtitle = null,
		icon = '📄',
		content,
		loading = false,
		error = null,
		onClose,
		onOpenSource,
		onRevealSource
	}: Props = $props();

	const MIN_QUERY_LENGTH = 2;
	const DEBOUNCE_MS = 200;

	let bodyEl: HTMLDivElement | undefined = $state();
	let searchInputEl: HTMLInputElement | undefined = $state();
	let navOpen = $state(false);
	let searchOpen = $state(false);
	let query = $state('');
	let effectiveQuery = $state('');
	let matches: HTMLElement[] = $state([]);
	let currentIdx = $state(0);
	let searching = $state(false);
	let headings = $state<Array<{ id: string; text: string; level: number }>>([]);

	// Cached text-node index, rebuilt only when the document is (re)rendered.
	// Each entry's `node` is the text node currently in the DOM. When marks are
	// applied, the entry is split into multiple new text nodes — so we reset
	// the cache at the start of every search and rebuild after clearing marks.
	let textIndex: Array<{ node: Text; lower: string }> = [];

	let debounceTimer: ReturnType<typeof setTimeout> | undefined;
	let rafHandle: number | undefined;

	onDestroy(() => {
		if (debounceTimer) clearTimeout(debounceTimer);
		if (rafHandle !== undefined) cancelAnimationFrame(rafHandle);
	});

	// Build the outline + text-node index whenever the document content is
	// (re)rendered into the body element.
	$effect(() => {
		content;
		open;
		// Wait for MarkdownRenderer's wireInteractions() to assign heading ids.
		requestAnimationFrame(() => {
			if (!bodyEl || !open) return;
			headings = Array.from(bodyEl.querySelectorAll('h1, h2, h3')).map((h) => ({
				id: h.id,
				text: h.textContent?.trim() ?? '',
				level: parseInt(h.tagName.slice(1), 10)
			}));
			rebuildTextIndex();
			// Reapply highlight to the freshly rendered content
			if (effectiveQuery) scheduleHighlight();
		});
	});

	// Reset transient state when opening / closing
	$effect(() => {
		if (!open) {
			searchOpen = false;
			query = '';
			effectiveQuery = '';
			matches = [];
			currentIdx = 0;
			searching = false;
			textIndex = [];
		}
	});

	// Debounce typed query into effectiveQuery.
	$effect(() => {
		const raw = query.trim();
		if (debounceTimer) clearTimeout(debounceTimer);

		if (raw.length < MIN_QUERY_LENGTH) {
			searching = false;
			if (effectiveQuery !== '') effectiveQuery = '';
			return;
		}

		searching = true;
		debounceTimer = setTimeout(() => {
			effectiveQuery = raw;
			searching = false;
		}, DEBOUNCE_MS);
	});

	// Run the highlight when the *debounced* term changes.
	$effect(() => {
		effectiveQuery;
		if (open && bodyEl) scheduleHighlight();
	});

	function scheduleHighlight() {
		if (rafHandle !== undefined) cancelAnimationFrame(rafHandle);
		rafHandle = requestAnimationFrame(() => {
			rafHandle = undefined;
			applyHighlight();
		});
	}

	function rebuildTextIndex() {
		textIndex = [];
		if (!bodyEl) return;
		const walker = document.createTreeWalker(bodyEl, NodeFilter.SHOW_TEXT, {
			acceptNode(node) {
				let p = node.parentElement;
				while (p && p !== bodyEl) {
					if (p.tagName === 'PRE' || p.tagName === 'CODE') return NodeFilter.FILTER_REJECT;
					p = p.parentElement;
				}
				return (node.nodeValue ?? '').length > 0
					? NodeFilter.FILTER_ACCEPT
					: NodeFilter.FILTER_REJECT;
			}
		});
		let n: Node | null;
		while ((n = walker.nextNode())) {
			const t = n as Text;
			textIndex.push({ node: t, lower: (t.nodeValue ?? '').toLowerCase() });
		}
	}

	function clearMarks() {
		if (!bodyEl) return;
		bodyEl.querySelectorAll('mark.md-search-hit').forEach((m) => {
			const parent = m.parentNode;
			if (!parent) return;
			while (m.firstChild) parent.insertBefore(m.firstChild, m);
			parent.removeChild(m);
		});
		bodyEl.normalize();
	}

	function applyHighlight() {
		if (!bodyEl) return;
		clearMarks();
		matches = [];
		currentIdx = 0;
		const q = effectiveQuery.trim();
		if (q.length < MIN_QUERY_LENGTH) return;

		// `clearMarks()` may have re-merged text nodes via .normalize(); rebuild
		// the index so we work on live nodes.
		rebuildTextIndex();
		const lowerQ = q.toLowerCase();
		const collected: HTMLElement[] = [];

		for (const entry of textIndex) {
			if (!entry.lower.includes(lowerQ)) continue;
			const value = entry.node.nodeValue ?? '';
			const lower = entry.lower;
			const frag = document.createDocumentFragment();
			let last = 0;
			let pos = lower.indexOf(lowerQ);
			while (pos !== -1) {
				if (pos > last) frag.appendChild(document.createTextNode(value.slice(last, pos)));
				const mark = document.createElement('mark');
				mark.className = 'md-search-hit';
				mark.textContent = value.slice(pos, pos + q.length);
				frag.appendChild(mark);
				collected.push(mark);
				last = pos + q.length;
				pos = lower.indexOf(lowerQ, last);
			}
			if (last < value.length) frag.appendChild(document.createTextNode(value.slice(last)));
			entry.node.parentNode?.replaceChild(frag, entry.node);
		}

		matches = collected;
		if (matches.length > 0) {
			currentIdx = 0;
			markCurrent();
		}
	}

	function markCurrent() {
		matches.forEach((m, i) => m.classList.toggle('current', i === currentIdx));
		matches[currentIdx]?.scrollIntoView({ behavior: 'smooth', block: 'center' });
	}

	function nextMatch() {
		if (matches.length === 0) return;
		currentIdx = (currentIdx + 1) % matches.length;
		markCurrent();
	}

	function prevMatch() {
		if (matches.length === 0) return;
		currentIdx = (currentIdx - 1 + matches.length) % matches.length;
		markCurrent();
	}

	async function openSearch() {
		searchOpen = true;
		await tick();
		searchInputEl?.focus();
		searchInputEl?.select();
	}

	function closeSearch() {
		searchOpen = false;
		query = '';
	}

	function scrollToHeading(id: string) {
		bodyEl?.querySelector(`#${CSS.escape(id)}`)?.scrollIntoView({ behavior: 'smooth', block: 'start' });
	}

	function handleKeydown(e: KeyboardEvent) {
		if (!open) return;
		if (e.key === 'Escape' && searchOpen) {
			e.preventDefault();
			e.stopPropagation();
			closeSearch();
			return;
		}
		if ((e.metaKey || e.ctrlKey) && e.key === 'k') {
			e.preventDefault();
			e.stopPropagation();
			if (searchOpen) closeSearch();
			else void openSearch();
			return;
		}
		if (searchOpen && (e.key === 'Enter' || e.key === 'F3')) {
			e.preventDefault();
			if (e.shiftKey) prevMatch();
			else nextMatch();
		}
	}
</script>

<svelte:window onkeydown={handleKeydown} />

<Overlay {open} {onClose} size="xl" {title} {subtitle} {icon} ariaLabel={title}>
	{#snippet actions()}
		{#if onRevealSource}
			<button
				class="btn btn-ghost btn-sm h-8 min-h-8 w-8 px-0 text-base"
				onclick={onRevealSource}
				title="Reveal in Finder"
			>
				📂
			</button>
		{/if}
		{#if onOpenSource}
			<button
				class="btn btn-ghost btn-sm h-8 min-h-8 w-8 px-0 text-base"
				onclick={onOpenSource}
				title="Open in default app"
			>
				📑
			</button>
		{/if}
		<button
			class="btn btn-ghost btn-sm h-8 min-h-8 w-8 px-0 text-base"
			class:btn-active={navOpen}
			onclick={() => (navOpen = !navOpen)}
			aria-pressed={navOpen}
			title="Toggle outline"
		>
			<List class="w-4 h-4" />
		</button>
		<button
			class="btn btn-ghost btn-sm h-8 min-h-8 w-8 px-0"
			class:btn-active={searchOpen}
			onclick={() => (searchOpen ? closeSearch() : void openSearch())}
			aria-pressed={searchOpen}
			title="Search (⌘K)"
		>
			<Search class="w-4 h-4" />
		</button>
	{/snippet}

	{#if searchOpen}
				{@const tooShort = query.trim().length > 0 && query.trim().length < MIN_QUERY_LENGTH}
				<div class="shrink-0 flex items-center gap-2 px-5 py-2 border-b border-base-content/10 bg-base-200/40">
					<Search class="w-3.5 h-3.5 text-base-content/50 shrink-0" />
					<input
						bind:this={searchInputEl}
						bind:value={query}
						type="text"
						class="flex-1 bg-transparent outline-none text-sm placeholder:text-base-content/40"
						placeholder="Search in document (≥{MIN_QUERY_LENGTH} chars)…"
					/>
					<span class="text-xs font-mono text-base-content/50 shrink-0 w-16 text-right">
						{#if searching}
							…
						{:else if tooShort}
							type more
						{:else if effectiveQuery === ''}
							0
						{:else}
							{currentIdx + 1}/{matches.length}
						{/if}
					</span>
					<button
						class="btn btn-ghost btn-xs h-7 min-h-7 w-7 px-0"
						onclick={prevMatch}
						disabled={matches.length === 0}
						title="Previous (Shift+Enter)"
						aria-label="Previous match"
					><ChevronUp class="w-3.5 h-3.5" /></button>
					<button
						class="btn btn-ghost btn-xs h-7 min-h-7 w-7 px-0"
						onclick={nextMatch}
						disabled={matches.length === 0}
						title="Next (Enter)"
						aria-label="Next match"
					><ChevronDown class="w-3.5 h-3.5" /></button>
					<button
						class="btn btn-ghost btn-xs h-7 min-h-7 w-7 px-0"
						onclick={closeSearch}
						title="Close search bar"
						aria-label="Close search"
					><X class="w-3.5 h-3.5" /></button>
				</div>
			{/if}

			<div class="flex-1 min-h-0 flex overflow-hidden">
				{#if navOpen}
					<aside class="w-60 shrink-0 border-r border-base-content/10 overflow-y-auto py-3 px-2 bg-base-200/20">
						<div class="text-xs uppercase tracking-wider text-base-content/40 font-semibold px-2 mb-2">
							Outline
						</div>
						{#if headings.length === 0}
							<div class="px-2"><EmptyState message="No headings." /></div>
						{:else}
							<ul class="flex flex-col gap-0.5">
								{#each headings as h}
									<li>
										<button
											class="text-left text-xs w-full hover:bg-base-300/50 rounded px-2 py-1 leading-snug transition-colors text-base-content/75 hover:text-base-content"
											style:padding-left="{(h.level - 1) * 0.875 + 0.5}rem"
											onclick={() => scrollToHeading(h.id)}
											title={h.text}
										>
											{h.text}
										</button>
									</li>
								{/each}
							</ul>
						{/if}
					</aside>
				{/if}

				<div bind:this={bodyEl} class="flex-1 min-h-0 overflow-y-auto px-6 py-5">
					{#if loading}
						<Loading inset="lg" />
					{:else if error}
						<div class="rounded-lg bg-error/10 text-error border border-error/20 px-4 py-3 text-xs font-mono whitespace-pre-wrap">
							{error}
						</div>
					{:else if content}
						<MarkdownRenderer markdown={content} />
					{:else}
						<EmptyState message="No content." />
					{/if}
				</div>
			</div>
</Overlay>

<style>
	/*
	 * Hardcoded colors with !important so the marks render the same way in
	 * every theme — Catppuccin's CSS variables don't always resolve cleanly
	 * inside dynamically-inserted <mark> nodes that came from {@html}.
	 */
	:global(mark.md-search-hit) {
		background-color: #fde047 !important; /* yellow-300 */
		color: #1f2937 !important;            /* slate-800 */
		border-radius: 3px;
		padding: 1px 3px;
		margin: 0 1px;
		font-weight: 600;
		box-shadow:
			0 0 0 1px #ca8a04,                /* yellow-600 ring */
			0 1px 4px rgba(0, 0, 0, 0.25);
		transition: background-color 0.18s ease, color 0.18s ease, box-shadow 0.18s ease;
		position: relative;
		z-index: 1;
	}
	:global(mark.md-search-hit.current) {
		background-color: #ef4444 !important; /* red-500 */
		color: #ffffff !important;
		box-shadow:
			0 0 0 2px #b91c1c,                /* red-700 ring */
			0 0 18px rgba(239, 68, 68, 0.65),
			0 2px 6px rgba(0, 0, 0, 0.35);
		z-index: 2;
	}
</style>
