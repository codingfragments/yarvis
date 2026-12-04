<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { Bookmark, BookmarkPlus, Check, Filter, Pin, Search, Tag, X } from 'lucide-svelte';
	import type { FilterPresetRecordV2, TagRecordV2 } from '$lib/types/dashboardV2';

	interface Props {
		allTags: TagRecordV2[];
		presets?: FilterPresetRecordV2[];
		selectedTagIds: number[];
		activeDayTags: number;
		totalTags: number;
		onToggleTag: (id: number) => void;
		onClearTags: () => void;
		onTogglePin: (id: number, currentPinned: boolean) => void;
		onApplyPreset?: (tagIds: number[]) => void;
		onSavePreset?: (name: string) => void;
		onDeletePreset?: (id: number) => void;
	}

	let {
		allTags,
		presets = [],
		selectedTagIds,
		activeDayTags,
		totalTags,
		onToggleTag,
		onClearTags,
		onTogglePin,
		onApplyPreset,
		onSavePreset,
		onDeletePreset
	}: Props = $props();

	let savingPreset = $state(false);
	let presetName = $state('');

	function submitPreset(e: SubmitEvent) {
		e.preventDefault();
		const clean = presetName.trim();
		if (!clean || !onSavePreset) return;
		onSavePreset(clean);
		presetName = '';
		savingPreset = false;
	}

	function isPresetActive(p: FilterPresetRecordV2): boolean {
		if (p.tag_ids.length !== selectedTagIds.length) return false;
		return p.tag_ids.every((id) => selectedSet.has(id));
	}

	const NAMESPACE_META: Record<string, { label: string; dotClass: string }> = {
		deal: { label: 'Deals', dotClass: 'bg-primary' },
		topic: { label: 'Topics', dotClass: 'bg-accent' },
		person: { label: 'People', dotClass: 'bg-secondary' },
		category: { label: 'Categories', dotClass: 'bg-info' },
		custom: { label: 'Custom', dotClass: 'bg-base-content/50' }
	};
	const NAMESPACE_ORDER = ['deal', 'topic', 'person', 'category', 'custom'];

	let open = $state(false);
	let query = $state('');
	let todayOnly = $state(false);
	let highlightIndex = $state(0);

	let containerEl: HTMLDivElement | null = $state(null);
	let searchInputEl: HTMLInputElement | null = $state(null);

	const selectedSet = $derived(new Set(selectedTagIds));

	const activeTags = $derived(
		allTags.filter((t) => selectedSet.has(t.id))
	);

	// Distinct selected namespaces — used to show a concise filter-logic hint when 2+ tags active
	const activeNamespaces = $derived(new Set(activeTags.map((t) => t.namespace)));

	// Capped single-row quick pills: pinned first, then highest day count, excluding already active tags
	const quickTags = $derived.by(() => {
		const candidates = allTags.filter(
			(t) => !selectedSet.has(t.id) && (t.pinned || t.day_item_count > 0)
		);
		candidates.sort((a, b) => {
			if (a.pinned !== b.pinned) return a.pinned ? -1 : 1;
			if (a.day_item_count !== b.day_item_count) return b.day_item_count - a.day_item_count;
			return a.label.localeCompare(b.label);
		});
		return candidates.slice(0, 5);
	});

	// Filtered list inside the popover
	const filteredTags = $derived.by(() => {
		const q = query.trim().toLowerCase();
		return allTags.filter((t) => {
			if (todayOnly && t.day_item_count === 0 && !selectedSet.has(t.id)) return false;
			if (!q) return true;
			const full = `${t.namespace}:${t.slug}`.toLowerCase();
			return (
				t.label.toLowerCase().includes(q) ||
				t.slug.toLowerCase().includes(q) ||
				t.namespace.toLowerCase().includes(q) ||
				full.includes(q)
			);
		});
	});

	// Grouped by namespace in canonical order + flattened array for keyboard arrow navigation
	const groupedTags = $derived.by(() => {
		const byNs = new Map<string, TagRecordV2[]>();
		for (const t of filteredTags) {
			const list = byNs.get(t.namespace) ?? [];
			list.push(t);
			byNs.set(t.namespace, list);
		}
		const groups: { namespace: string; label: string; items: TagRecordV2[] }[] = [];
		for (const ns of NAMESPACE_ORDER) {
			const items = byNs.get(ns);
			if (items && items.length > 0) {
				groups.push({
					namespace: ns,
					label: NAMESPACE_META[ns]?.label ?? ns,
					items
				});
			}
		}
		return groups;
	});

	const flatVisible = $derived(groupedTags.flatMap((g) => g.items));

	$effect(() => {
		// Clamp highlight when search results shrink
		if (highlightIndex >= flatVisible.length) {
			highlightIndex = Math.max(0, flatVisible.length - 1);
		}
	});

	async function openPopover() {
		open = true;
		highlightIndex = 0;
		await tick();
		searchInputEl?.focus();
	}

	function closePopover() {
		open = false;
		query = '';
	}

	function togglePopover() {
		if (open) closePopover();
		else void openPopover();
	}

	function handleInputKeydown(e: KeyboardEvent) {
		if (e.key === 'Escape') {
			e.preventDefault();
			closePopover();
		} else if (e.key === 'ArrowDown') {
			e.preventDefault();
			if (flatVisible.length > 0) {
				highlightIndex = (highlightIndex + 1) % flatVisible.length;
			}
		} else if (e.key === 'ArrowUp') {
			e.preventDefault();
			if (flatVisible.length > 0) {
				highlightIndex = (highlightIndex - 1 + flatVisible.length) % flatVisible.length;
			}
		} else if (e.key === 'Enter') {
			e.preventDefault();
			const target = flatVisible[highlightIndex];
			if (target) onToggleTag(target.id);
		}
	}

	function isTypingTarget(el: EventTarget | null): boolean {
		if (!(el instanceof HTMLElement)) return false;
		const tag = el.tagName;
		return (
			tag === 'INPUT' ||
			tag === 'TEXTAREA' ||
			tag === 'SELECT' ||
			el.isContentEditable
		);
	}

	onMount(() => {
		const onGlobalKey = (e: KeyboardEvent) => {
			if (e.metaKey || e.ctrlKey || e.altKey) return;
			if (e.key === 'f' || e.key === 'F') {
				if (isTypingTarget(e.target)) return;
				e.preventDefault();
				togglePopover();
			} else if (e.key === 'Escape' && open) {
				e.preventDefault();
				closePopover();
			}
		};

		const onPointerDown = (e: MouseEvent) => {
			if (!open || !containerEl) return;
			if (!containerEl.contains(e.target as Node)) {
				closePopover();
			}
		};

		window.addEventListener('keydown', onGlobalKey);
		window.addEventListener('mousedown', onPointerDown);
		return () => {
			window.removeEventListener('keydown', onGlobalKey);
			window.removeEventListener('mousedown', onPointerDown);
		};
	});

	function flatIndexOf(tagId: number): number {
		return flatVisible.findIndex((t) => t.id === tagId);
	}
</script>

<div
	bind:this={containerEl}
	class="relative flex items-center gap-2 py-2 border-b border-base-content/10"
	aria-label="Tag filter bar"
>
	<!-- Trigger button -->
	<button
		type="button"
		class="btn btn-xs gap-1.5 shrink-0 border {open || activeTags.length > 0
			? 'border-primary/40 bg-primary/10 text-primary'
			: 'btn-ghost border-base-content/15 text-base-content/75'}"
		onclick={togglePopover}
		aria-expanded={open}
		title="Filter by tags across namespaces (press F)"
	>
		<Filter class="w-3 h-3" />
		<span>Filter</span>
		{#if activeTags.length > 0}
			<span class="badge badge-xs badge-primary font-mono">{activeTags.length}</span>
		{:else}
			<kbd class="kbd kbd-xs opacity-60">F</kbd>
		{/if}
	</button>

	<!-- Single-row active filter pills + quick-access strip -->
	<div class="flex items-center gap-1.5 min-w-0 flex-1 overflow-x-auto no-scrollbar">
		{#if activeTags.length > 0}
			{#each activeTags as t (t.id)}
				<button
					type="button"
					class="inline-flex items-center gap-1.5 px-2 py-0.5 rounded-md bg-primary/15 border border-primary/35 text-xs text-base-content shrink-0 hover:bg-primary/25 transition-colors cursor-pointer"
					onclick={() => onToggleTag(t.id)}
					title="Remove filter {t.namespace}:{t.slug}"
				>
					<span
						class="w-1.5 h-1.5 rounded-full shrink-0 {!t.color
							? (NAMESPACE_META[t.namespace]?.dotClass ?? 'bg-primary')
							: ''}"
						style:background-color={t.color ?? undefined}
					></span>
					<span class="font-mono text-base-content/55">{t.namespace}:</span>
					<span class="font-medium text-base-content/95">{t.label}</span>
					<X class="w-3 h-3 text-base-content/55 hover:text-base-content" />
				</button>
			{/each}

			<button
				type="button"
				class="btn btn-ghost btn-xs text-base-content/55 hover:text-base-content shrink-0 px-1.5"
				onclick={onClearTags}
				title={activeTags.length > 1
					? activeNamespaces.size > 1
						? 'OR within same namespace · AND across namespaces — click to clear'
						: 'OR across selected tags in this namespace — click to clear'
					: 'Clear active filter'}
			>
				Clear
			</button>

			{#if onSavePreset}
				{#if savingPreset}
					<form class="inline-flex items-center gap-1 shrink-0" onsubmit={submitPreset}>
						<input
							type="text"
							class="input input-xs input-bordered h-5 min-h-0 w-28 text-[11px]"
							bind:value={presetName}
							placeholder="Preset name…"
						/>
						<button type="submit" class="btn btn-xs btn-primary h-5 min-h-0 px-1.5 text-[11px]">
							Save
						</button>
						<button
							type="button"
							class="btn btn-ghost btn-xs h-5 min-h-0 px-1"
							onclick={() => {
								savingPreset = false;
								presetName = '';
							}}
						>
							<X class="w-3 h-3" />
						</button>
					</form>
				{:else}
					<button
						type="button"
						class="btn btn-ghost btn-xs h-5 min-h-0 px-1.5 gap-1 text-base-content/60 hover:text-primary shrink-0"
						onclick={() => (savingPreset = true)}
						title="Save active tag combination as a 1-click preset"
					>
						<BookmarkPlus class="w-3 h-3" />
						<span class="text-[11px]">Save</span>
					</button>
				{/if}
			{/if}

			{#if quickTags.length > 0}
				<div class="h-3.5 w-px bg-base-content/10 shrink-0 mx-0.5"></div>
			{/if}
		{:else if presets.length > 0 && onApplyPreset}
			<!-- Quick 1-click saved presets strip when no tags active -->
			{#each presets.slice(0, 4) as preset (preset.id)}
				<span
					class="group inline-flex items-center gap-1 px-2 py-0.5 rounded-md bg-secondary/12 border border-secondary/30 text-xs text-base-content/85 shrink-0"
				>
					<button
						type="button"
						class="inline-flex items-center gap-1 hover:text-secondary cursor-pointer"
						onclick={() => onApplyPreset(preset.tag_ids)}
						title="Apply preset ({preset.tag_ids.length} tags)"
					>
						<Bookmark class="w-2.5 h-2.5 text-secondary" />
						<span class="font-medium">{preset.name}</span>
					</button>
					{#if onDeletePreset}
						<button
							type="button"
							class="text-base-content/35 hover:text-error opacity-0 group-hover:opacity-100 transition-opacity cursor-pointer"
							onclick={() => onDeletePreset(preset.id)}
							title="Delete preset"
							aria-label="Delete preset {preset.name}"
						>
							<X class="w-2.5 h-2.5" />
						</button>
					{/if}
				</span>
			{/each}
			{#if quickTags.length > 0}
				<div class="h-3.5 w-px bg-base-content/10 shrink-0 mx-0.5"></div>
			{/if}
		{/if}

		<!-- Quick pinned / hot-today strip (strictly capped at 5) -->
		{#each quickTags as t (t.id)}
			<button
				type="button"
				class="inline-flex items-center gap-1.5 px-2 py-0.5 rounded-md bg-base-200/60 border border-base-content/10 text-xs text-base-content/70 hover:bg-base-200 hover:text-base-content hover:border-base-content/20 transition-colors shrink-0 cursor-pointer"
				onclick={() => onToggleTag(t.id)}
				title="Filter by {t.namespace}:{t.slug} ({t.day_item_count} items today)"
			>
				<span
					class="w-1.5 h-1.5 rounded-full shrink-0 {!t.color
						? (NAMESPACE_META[t.namespace]?.dotClass ?? 'bg-base-content/40')
						: ''}"
					style:background-color={t.color ?? undefined}
				></span>
				{#if t.pinned}
					<Pin class="w-2.5 h-2.5 text-base-content/40" />
				{/if}
				<span class="font-medium">{t.label}</span>
				{#if t.day_item_count > 0}
					<span class="font-mono text-base-content/40">{t.day_item_count}</span>
				{/if}
			</button>
		{/each}
	</div>

	<!-- Right compact tag counter -->
	<button
		type="button"
		class="hidden sm:inline-flex items-center gap-1 text-xs font-mono text-base-content/45 hover:text-base-content/75 shrink-0 cursor-pointer"
		onclick={togglePopover}
		title="Browse all {totalTags} tags ({activeDayTags} active today)"
	>
		<Tag class="w-3 h-3" />
		<span>{activeDayTags}/{totalTags}</span>
	</button>

	<!-- Searchable Namespace-Grouped Popover -->
	{#if open}
		<div
			class="absolute left-0 top-full mt-1.5 z-40 w-[26rem] max-w-[calc(100vw-2rem)] rounded-xl bg-base-200 border border-base-content/15 shadow-xl flex flex-col overflow-hidden"
			role="dialog"
			aria-label="Filter by tags"
		>
			<!-- Search + Today-only header -->
			<div class="flex items-center gap-2 px-3 py-2 border-b border-base-content/10 bg-base-300/40">
				<Search class="w-3.5 h-3.5 text-base-content/45 shrink-0" />
				<input
					bind:this={searchInputEl}
					type="text"
					class="bg-transparent border-0 outline-none text-xs text-base-content placeholder:text-base-content/40 flex-1 min-w-0"
					placeholder="Search {totalTags} tags (e.g. deal:acme, security)…"
					bind:value={query}
					onkeydown={handleInputKeydown}
				/>
				{#if query}
					<button
						type="button"
						class="text-base-content/45 hover:text-base-content"
						onclick={() => {
							query = '';
							searchInputEl?.focus();
						}}
						aria-label="Clear search"
					>
						<X class="w-3.5 h-3.5" />
					</button>
				{/if}
				<button
					type="button"
					class="btn btn-xs h-5 min-h-0 px-1.5 text-[11px] border {todayOnly
						? 'btn-primary'
						: 'btn-ghost border-base-content/15 text-base-content/60'}"
					onclick={() => {
						todayOnly = !todayOnly;
						highlightIndex = 0;
						searchInputEl?.focus();
					}}
					title="Show only tags with items on the selected day"
				>
					Today
				</button>
			</div>

			<!-- Grouped scrollable tag list -->
			<div class="max-h-80 overflow-y-auto p-1.5 flex flex-col gap-2">
				{#if presets.length > 0 && onApplyPreset && !query}
					<div class="flex flex-col gap-1 pb-1.5 border-b border-base-content/10">
						<div class="px-2 py-0.5 text-[11px] uppercase tracking-wider font-semibold text-base-content/45">
							Saved Presets
						</div>
						<div class="flex flex-wrap gap-1 px-1.5">
							{#each presets as p (p.id)}
								{@const activePreset = isPresetActive(p)}
								<span
									class="inline-flex items-center gap-1 px-2 py-0.5 rounded-md text-xs border {activePreset
										? 'bg-secondary/20 border-secondary/50 text-secondary font-medium'
										: 'bg-base-300/50 border-base-content/10 text-base-content/80'}"
								>
									<button
										type="button"
										class="inline-flex items-center gap-1 cursor-pointer"
										onclick={() => {
											onApplyPreset(p.tag_ids);
											closePopover();
										}}
									>
										<Bookmark class="w-2.5 h-2.5 text-secondary" />
										<span>{p.name}</span>
										<span class="font-mono text-[10px] opacity-60">({p.tag_ids.length})</span>
									</button>
									{#if onDeletePreset}
										<button
											type="button"
											class="text-base-content/40 hover:text-error cursor-pointer"
											onclick={() => onDeletePreset(p.id)}
											aria-label="Delete preset {p.name}"
										>
											<X class="w-2.5 h-2.5" />
										</button>
									{/if}
								</span>
							{/each}
						</div>
					</div>
				{/if}

				{#if groupedTags.length === 0}
					<div class="py-6 text-center text-xs text-base-content/50">
						No matching tags{todayOnly ? ' active today' : ''}.
					</div>
				{:else}
					{#each groupedTags as group (group.namespace)}
						<div class="flex flex-col gap-0.5">
							<div
								class="flex items-center justify-between px-2 py-1 text-[11px] uppercase tracking-wider font-semibold text-base-content/45"
							>
								<span>{group.label}</span>
								<span class="font-mono font-normal">{group.items.length}</span>
							</div>

							{#each group.items as t (t.id)}
								{@const isSelected = selectedSet.has(t.id)}
								{@const idx = flatIndexOf(t.id)}
								{@const isHighlighted = idx === highlightIndex}
								<div
									class="group flex items-center justify-between gap-2 rounded-lg px-2 py-1.5 text-xs transition-colors {isHighlighted
										? 'bg-base-300/90'
										: isSelected
											? 'bg-primary/10'
											: 'hover:bg-base-300/60'}"
									onmouseenter={() => (highlightIndex = idx)}
									role="option"
									aria-selected={isSelected}
									tabindex="-1"
								>
									<button
										type="button"
										class="flex items-center gap-2 min-w-0 flex-1 text-left cursor-pointer"
										onclick={() => {
											onToggleTag(t.id);
											searchInputEl?.focus();
										}}
									>
										<span
											class="w-3.5 h-3.5 rounded flex items-center justify-center border shrink-0 {isSelected
												? 'bg-primary border-primary text-primary-content'
												: 'border-base-content/25'}"
										>
											{#if isSelected}
												<Check class="w-2.5 h-2.5" />
											{/if}
										</span>
										<span
											class="w-2 h-2 rounded-full shrink-0 {!t.color
												? (NAMESPACE_META[t.namespace]?.dotClass ?? 'bg-base-content/40')
												: ''}"
											style:background-color={t.color ?? undefined}
										></span>
										<span class="truncate font-medium text-base-content/90">
											{t.label}
										</span>
										{#if query}
											<span class="font-mono text-[11px] text-base-content/40 truncate">
												{t.namespace}:{t.slug}
											</span>
										{/if}
									</button>

									<div class="flex items-center gap-1.5 shrink-0">
										<span
											class="font-mono text-[11px] px-1.5 py-0.2 rounded {t.day_item_count > 0
												? 'bg-base-content/10 text-base-content/75'
												: 'text-base-content/30'}"
											title="{t.day_item_count} today / {t.total_item_count} total"
										>
											{t.day_item_count}
										</span>
										<button
											type="button"
											class="p-1 rounded hover:bg-base-content/10 transition-opacity cursor-pointer {t.pinned
												? 'text-primary opacity-100'
												: 'text-base-content/35 opacity-0 group-hover:opacity-100 hover:text-base-content/80'}"
											onclick={(e) => {
												e.stopPropagation();
												onTogglePin(t.id, t.pinned);
												searchInputEl?.focus();
											}}
											title={t.pinned ? 'Unpin from quick bar' : 'Pin to quick bar'}
											aria-label={t.pinned ? 'Unpin tag' : 'Pin tag'}
										>
											<Pin class="w-3 h-3" />
										</button>
									</div>
								</div>
							{/each}
						</div>
					{/each}
				{/if}
			</div>

			<!-- Footer keyboard & semantics hint -->
			<div
				class="flex items-center justify-between gap-2 px-3 py-1.5 border-t border-base-content/10 bg-base-300/30 text-[11px] text-base-content/50"
			>
				<span>OR within group · AND across groups</span>
				<span class="font-mono">↑↓ · ↵ toggle · Esc</span>
			</div>
		</div>
	{/if}
</div>
