<script lang="ts">
	import { tick } from 'svelte';
	import {
		BookOpen,
		Calendar,
		CheckSquare,
		Compass,
		CornerDownLeft,
		ExternalLink,
		FileText,
		HelpCircle,
		History,
		Mail,
		MessageSquare,
		Radar,
		Search,
		X
	} from 'lucide-svelte';
	import Overlay from '$lib/components/dashboard/Overlay.svelte';
	import type { SearchHitV2 } from '$lib/types/dashboardV2';

	interface Props {
		open: boolean;
		selectedDate: string | null;
		onSearch: (query: string, allHistory: boolean) => Promise<SearchHitV2[]>;
		onSelect: (hit: SearchHitV2, openExternal: boolean) => void;
		onClose: () => void;
	}

	let { open, selectedDate, onSearch, onSelect, onClose }: Props = $props();

	let query = $state('');
	let allHistory = $state(false);
	let results = $state<SearchHitV2[]>([]);
	let loading = $state(false);
	let activeIdx = $state(0);
	let inputEl: HTMLInputElement | undefined = $state();
	let listEl: HTMLDivElement | undefined = $state();
	let debounceTimer: ReturnType<typeof setTimeout> | null = null;
	let reqSeq = 0;

	$effect(() => {
		if (open) {
			query = '';
			results = [];
			activeIdx = 0;
			void tick().then(() => inputEl?.focus());
		}
	});

	// Reliable global keyboard navigation while the palette is open
	$effect(() => {
		if (!open) return;

		const onWinKey = (e: KeyboardEvent) => {
			if (e.key === 'ArrowDown') {
				e.preventDefault();
				e.stopPropagation();
				if (results.length > 0) {
					activeIdx = (activeIdx + 1) % results.length;
					scrollActiveIntoView();
				}
			} else if (e.key === 'ArrowUp') {
				e.preventDefault();
				e.stopPropagation();
				if (results.length > 0) {
					activeIdx = (activeIdx - 1 + results.length) % results.length;
					scrollActiveIntoView();
				}
			} else if (e.key === 'Enter') {
				const hit = results[activeIdx];
				if (hit) {
					e.preventDefault();
					e.stopPropagation();
					onSelect(hit, e.metaKey || e.ctrlKey);
				}
			} else if (e.key === 'Escape') {
				e.preventDefault();
				e.stopPropagation();
				onClose();
			}
		};

		window.addEventListener('keydown', onWinKey, true);
		return () => window.removeEventListener('keydown', onWinKey, true);
	});

	function scrollActiveIntoView() {
		void tick().then(() => {
			const row = listEl?.querySelector(`[data-hit-idx="${activeIdx}"]`) as HTMLElement | null;
			row?.scrollIntoView({ block: 'nearest' });
		});
	}

	$effect(() => {
		if (!open) return;
		const q = query.trim();
		const scope = allHistory;
		if (debounceTimer) clearTimeout(debounceTimer);

		if (q.length < 2) {
			results = [];
			loading = false;
			return;
		}

		const seq = ++reqSeq;
		loading = true;
		debounceTimer = setTimeout(async () => {
			try {
				const hits = await onSearch(q, scope);
				if (seq === reqSeq) {
					results = hits;
					activeIdx = 0;
				}
			} finally {
				if (seq === reqSeq) loading = false;
			}
		}, 100);
	});

	const queryTokens = $derived(
		query
			.trim()
			.split(/[^a-zA-Z0-9_]+/)
			.map((t) => t.trim())
			.filter((t) => t.length >= 2)
	);

	function highlightParts(text: string): { text: string; match: boolean }[] {
		if (!text || queryTokens.length === 0) return [{ text, match: false }];
		const escaped = queryTokens.map((t) => t.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'));
		const re = new RegExp(`(${escaped.join('|')})`, 'gi');
		const parts: { text: string; match: boolean }[] = [];
		let last = 0;
		for (const m of text.matchAll(re)) {
			const idx = m.index ?? 0;
			if (idx > last) {
				parts.push({ text: text.slice(last, idx), match: false });
			}
			parts.push({ text: m[0], match: true });
			last = idx + m[0].length;
		}
		if (last < text.length) {
			parts.push({ text: text.slice(last), match: false });
		}
		return parts.length > 0 ? parts : [{ text, match: false }];
	}

	function kindLabel(t: string): string {
		switch (t) {
			case 'calendar_event':
				return 'Event';
			case 'deep_brief':
				return 'Deep Brief';
			case 'document':
				return 'Doc';
			case 'action_item':
				return 'Action';
			case 'question':
				return 'Question';
			case 'email_item':
				return 'Email';
			case 'slack_channel':
			case 'slack_message':
			case 'slack_dm':
				return 'Slack';
			case 'intel_item':
				return 'Research';
			case 'tracked_topic':
				return 'Topic';
			default:
				return t;
		}
	}
</script>

<Overlay {open} {onClose} placement="top" ariaLabel="Search dashboard">
	{#snippet header()}
		<div class="flex items-center gap-2.5 px-4 py-3 border-b border-base-content/10 shrink-0">
			<Search class="w-4 h-4 text-primary shrink-0" />
			<input
				bind:this={inputEl}
				bind:value={query}
				type="text"
				class="bg-transparent border-0 outline-none text-sm text-base-content placeholder:text-base-content/40 flex-1 min-w-0"
				placeholder="Search events, attendees, deep briefs, Slack, emails, docs…"
			/>
			{#if query}
				<button
					type="button"
					class="text-base-content/45 hover:text-base-content cursor-pointer"
					onclick={() => {
						query = '';
						inputEl?.focus();
					}}
					aria-label="Clear search"
				>
					<X class="w-4 h-4" />
				</button>
			{/if}
			<button
				type="button"
				class="btn btn-xs gap-1 shrink-0 {allHistory
					? 'btn-primary'
					: 'btn-ghost border border-base-content/15 text-base-content/65'}"
				onclick={() => {
					allHistory = !allHistory;
					inputEl?.focus();
				}}
				title={allHistory
					? 'Searching across all stored briefing history'
					: `Scoped to ${selectedDate ?? 'selected day'} — click for full history`}
			>
				<History class="w-3 h-3" />
				<span>{allHistory ? 'All history' : selectedDate ?? 'Today'}</span>
			</button>
		</div>
	{/snippet}

	<div bind:this={listEl} class="flex-1 min-h-0 overflow-y-auto overscroll-contain p-2 max-h-[26rem]">
		{#if query.trim().length < 2}
			<div class="py-10 text-center text-xs text-base-content/45 flex flex-col items-center gap-1.5">
				<span>Type at least 2 characters to search SQLite FTS5.</span>
				<span class="font-mono text-[11px] opacity-75">
					Try an attendee (“Elena”), deep brief (“Maya”), or topic (“KMS”).
				</span>
			</div>
		{:else if loading && results.length === 0}
			<div class="py-10 text-center text-xs text-base-content/50">Searching…</div>
		{:else if results.length === 0}
			<div class="py-10 text-center text-xs text-base-content/50 flex flex-col items-center gap-2">
				<span>No matches for “{query.trim()}”{allHistory ? '' : ' on this day'}.</span>
				{#if !allHistory}
					<button
						type="button"
						class="btn btn-xs btn-ghost text-primary"
						onclick={() => (allHistory = true)}
					>
						Search all history
					</button>
				{/if}
			</div>
		{:else}
			<div class="flex flex-col gap-1" role="listbox" aria-label="Search results">
				{#each results as hit, idx (`${hit.entity_type}-${hit.entity_id}`)}
					{@const active = idx === activeIdx}
					<button
						type="button"
						role="option"
						aria-selected={active}
						data-hit-idx={idx}
						class="w-full text-left rounded-lg px-3 py-2 flex items-start justify-between gap-3 transition-colors cursor-pointer {active
							? 'bg-primary/20 border border-primary/50 ring-1 ring-primary/35'
							: 'border border-transparent hover:bg-base-200/70'}"
						onmouseenter={() => (activeIdx = idx)}
						onclick={(e) => onSelect(hit, e.metaKey || e.ctrlKey)}
					>
						<div class="flex items-start gap-2.5 min-w-0 flex-1">
							<span class="mt-0.5 text-base-content/55 shrink-0">
								{#if hit.entity_type === 'calendar_event'}
									<Calendar class="w-4 h-4 text-primary" />
								{:else if hit.entity_type === 'deep_brief'}
									<BookOpen class="w-4 h-4 text-secondary" />
								{:else if hit.entity_type === 'document'}
									<FileText class="w-4 h-4 text-primary" />
								{:else if hit.entity_type === 'action_item'}
									<CheckSquare class="w-4 h-4 text-success" />
								{:else if hit.entity_type === 'question'}
									<HelpCircle class="w-4 h-4 text-warning" />
								{:else if hit.entity_type === 'email_item'}
									<Mail class="w-4 h-4 text-warning" />
								{:else if hit.entity_type.startsWith('slack_')}
									<MessageSquare class="w-4 h-4 text-info" />
								{:else if hit.entity_type === 'tracked_topic'}
									<Radar class="w-4 h-4 text-primary" />
								{:else}
									<Compass class="w-4 h-4 text-secondary" />
								{/if}
							</span>

							<div class="min-w-0 flex-1">
								<div class="flex items-center gap-2">
									<span class="text-xs font-semibold text-base-content/95 truncate">
										{#each highlightParts(hit.title) as seg}
											{#if seg.match}
												<mark class="bg-warning/35 text-base-content rounded px-0.5 font-semibold"
													>{seg.text}</mark
												>
											{:else}
												{seg.text}
											{/if}
										{/each}
									</span>
									<span class="badge badge-xs badge-ghost font-mono shrink-0">
										{kindLabel(hit.entity_type)}
									</span>
								</div>
								<div class="text-[11px] text-base-content/55 truncate mt-0.5">{hit.subtitle}</div>
								{#if hit.snippet}
									<p class="text-[11px] text-base-content/75 line-clamp-1 mt-0.5">
										{#each highlightParts(hit.snippet) as seg}
											{#if seg.match}
												<mark class="bg-warning/35 text-base-content rounded px-0.5 font-medium"
													>{seg.text}</mark
												>
											{:else}
												{seg.text}
											{/if}
										{/each}
									</p>
								{/if}
							</div>
						</div>

						<div class="flex items-center gap-1.5 shrink-0 pt-0.5">
							{#if hit.link_url}
								<span class="text-base-content/35" title="⌘+Enter to open external URL">
									<ExternalLink class="w-3.5 h-3.5" />
								</span>
							{/if}
							{#if active}
								<span class="text-primary" aria-hidden="true">
									<CornerDownLeft class="w-3.5 h-3.5" />
								</span>
							{/if}
						</div>
					</button>
				{/each}
			</div>
		{/if}
	</div>

	{#snippet footer()}
		<footer
			class="px-4 py-2 border-t border-base-content/10 shrink-0 flex items-center justify-between text-[11px] text-base-content/45"
		>
			<span>SQLite FTS5 · {results.length} hit{results.length === 1 ? '' : 's'}</span>
			<span class="font-mono">↑↓ move · ↵ jump · ⌘↵ link · Esc</span>
		</footer>
	{/snippet}
</Overlay>
