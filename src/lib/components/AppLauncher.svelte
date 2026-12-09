<script lang="ts">
	import { onMount } from 'svelte';
	import { Check, LayoutGrid, Plus, RotateCcw } from 'lucide-svelte';
	import type { AppTileConfig, HomeGridPos, HomeShortcut } from '$lib/types';
	import type { AskTrackerRecord } from '$lib/types/trackers';
	import { getSettingsStore } from '$lib/stores/settings.svelte';
	import * as trackerService from '$lib/services/trackers';
	import { isTauri } from '$lib/services/tauri';
	import AppTile from './AppTile.svelte';
	import SearchBar from './SearchBar.svelte';
	import Overlay from './dashboard/Overlay.svelte';

	const COLS = 5;
	const LAYOUT_LS_KEY = 'yarvis.home.gridLayout';
	const SHORTCUTS_LS_KEY = 'yarvis.home.shortcuts';

	const SHORTCUT_ICONS = [
		{ key: 'link', label: 'Link' },
		{ key: 'globe', label: 'Web' },
		{ key: 'file', label: 'Doc' },
		{ key: 'calendar', label: 'Calendar' },
		{ key: 'mail', label: 'Mail' },
		{ key: 'message', label: 'Chat' },
		{ key: 'folder', label: 'Folder' },
		{ key: 'sparkles', label: 'AI' },
		{ key: 'bookmark', label: 'Bookmark' },
		{ key: 'terminal', label: 'Terminal' },
		{ key: 'rocket', label: 'Launch' },
		{ key: 'star', label: 'Star' }
	];

	const ACCENT_PRESETS = [
		{ label: 'Blue', hex: '#8aadf4' },
		{ label: 'Mauve', hex: '#c6a0f6' },
		{ label: 'Green', hex: '#a6da95' },
		{ label: 'Peach', hex: '#f5a97f' },
		{ label: 'Red', hex: '#ed8796' },
		{ label: 'Yellow', hex: '#eed49f' },
		{ label: 'Teal', hex: '#8bd5ca' },
		{ label: 'Pink', hex: '#f5bde6' }
	];

	const settings = getSettingsStore();
	let search = $state('');
	let trackers = $state<AskTrackerRecord[]>([]);
	let editMode = $state(false);
	let layout = $state<Record<string, HomeGridPos>>({});
	let shortcuts = $state<HomeShortcut[]>([]);

	// Pointer-event drag-and-drop (reliable in macOS Tauri WKWebView!) + click-to-move fallback
	let pointerDrag = $state<{
		tile: AppTileConfig;
		startX: number;
		startY: number;
		curX: number;
		curY: number;
		active: boolean;
	} | null>(null);
	let suppressNextClick = $state(false);
	let selectedMoveId = $state<string | null>(null);
	let hoverCell = $state<HomeGridPos | null>(null);

	// Add / Edit Shortcut modal state
	let shortcutModalOpen = $state(false);
	let editingShortcutId = $state<string | null>(null);
	let targetCellForNew = $state<HomeGridPos | null>(null);
	let scLabel = $state('');
	let scDescription = $state('');
	let scTarget = $state('');
	let scIcon = $state('link');
	let scAccent = $state('#8aadf4');
	let scError = $state('');

	function cellKey(row: number, col: number): string {
		return `${row}:${col}`;
	}

	function isExternalTarget(target: string): boolean {
		const t = target.trim();
		return !t.startsWith('/');
	}

	async function persistGrid(
		nextLayout: Record<string, HomeGridPos>,
		nextShortcuts: HomeShortcut[]
	) {
		layout = nextLayout;
		shortcuts = nextShortcuts;
		try {
			localStorage.setItem(LAYOUT_LS_KEY, JSON.stringify(nextLayout));
			localStorage.setItem(SHORTCUTS_LS_KEY, JSON.stringify(nextShortcuts));
		} catch {
			// Ignore storage errors
		}
		if (isTauri()) {
			settings.update({
				home_grid_layout: nextLayout,
				home_shortcuts: nextShortcuts
			});
			await settings.save();
		}
	}

	onMount(() => {
		void settings.load().then(async () => {
			if (isTauri()) {
				layout = { ...(settings.current.home_grid_layout ?? {}) };
				shortcuts = [...(settings.current.home_shortcuts ?? [])];
				try {
					const dbPath = settings.current.db_path || '~/.yarvis/yarvis.db';
					trackers = await trackerService.listAskTrackers(dbPath, true);
				} catch {
					// Non-fatal fallback
				}
			} else {
				try {
					const rawL = localStorage.getItem(LAYOUT_LS_KEY);
					const rawS = localStorage.getItem(SHORTCUTS_LS_KEY);
					if (rawL) layout = JSON.parse(rawL);
					if (rawS) shortcuts = JSON.parse(rawS);
				} catch {
					// Ignore storage errors
				}
			}
		});
	});

	const dashboardTile: AppTileConfig = {
		id: 'dashboard',
		label: 'Dashboard',
		icon: '📊',
		href: '/dashboard',
		accent: '#a6da95',
		available: true,
		description: 'Today at a glance'
	};

	const allTrackersTile = $derived<AppTileConfig>({
		id: 'trackers',
		label: 'All Trackers',
		icon: '🎯',
		href: '/trackers',
		accent: '#c6a0f6',
		available: true,
		description:
			trackers.length > 0
				? `${trackers.length} executive trackers`
				: 'Multi-principal asks'
	});

	const pinnedTrackerTiles = $derived<AppTileConfig[]>(
		trackers
			.filter((t) => t.show_on_home)
			.map((t) => ({
				id: `tracker:${t.slug}`,
				label: t.display_name,
				icon: '🎯',
				href: `/trackers/${t.slug}`,
				accent: t.accent_color || '#ed8796',
				available: true,
				description: t.role_label
					? `${t.role_label}${t.open_count > 0 ? ` · ${t.open_count} open` : ' asks'}`
					: `${t.person_name}${t.open_count > 0 ? ` · ${t.open_count} open` : ''}`
			}))
	);

	const otherTiles: AppTileConfig[] = [
		{
			id: 'learning',
			label: 'Learning',
			icon: '📚',
			href: '/learning',
			accent: '#f5a97f',
			available: true,
			description: 'Self-paced courses'
		},
		{
			id: 'feedback',
			label: 'Feedback',
			icon: '💡',
			href: '/feedback?from=/',
			accent: '#eed49f',
			available: true,
			description: 'Feature & bug backlog'
		},
		{
			id: 'about',
			label: 'About',
			icon: 'ℹ️',
			href: '/about',
			accent: '#91d7e3',
			available: true,
			description: 'About Yarvis'
		}
	];

	const settingsTile: AppTileConfig = {
		id: 'settings',
		label: 'Settings',
		icon: '⚙️',
		href: '/settings',
		accent: '#c6a0f6',
		available: true,
		description: 'Configure Yarvis'
	};

	const customShortcutTiles = $derived<AppTileConfig[]>(
		shortcuts.map((sc) => ({
			id: sc.id,
			label: sc.label,
			icon: '🔗',
			iconKey: sc.icon || 'link',
			href: sc.target,
			accent: sc.accent || '#8aadf4',
			available: true,
			description: sc.description || (isExternalTarget(sc.target) ? sc.target : `Go to ${sc.target}`),
			external: isExternalTarget(sc.target),
			isShortcut: true
		}))
	);

	const allTiles = $derived<AppTileConfig[]>([
		dashboardTile,
		allTrackersTile,
		...pinnedTrackerTiles,
		...otherTiles,
		settingsTile,
		...customShortcutTiles
	]);

	// Resolve every tile onto a unique (row, col) cell in a 5-column sparse grid.
	// Saved placements take priority; unplaced tiles fill the first free cell left-to-right, top-to-bottom.
	const resolvedGrid = $derived.by(() => {
		const occupied = new Map<string, AppTileConfig>();
		const positions = new Map<string, HomeGridPos>();
		const unplaced: AppTileConfig[] = [];

		for (const tile of allTiles) {
			const pos = layout[tile.id];
			if (
				pos &&
				Number.isInteger(pos.row) &&
				pos.row >= 0 &&
				Number.isInteger(pos.col) &&
				pos.col >= 0 &&
				pos.col < COLS &&
				!occupied.has(cellKey(pos.row, pos.col))
			) {
				occupied.set(cellKey(pos.row, pos.col), tile);
				positions.set(tile.id, { row: pos.row, col: pos.col });
			} else {
				unplaced.push(tile);
			}
		}

		let r = 0;
		let c = 0;
		for (const tile of unplaced) {
			while (occupied.has(cellKey(r, c))) {
				c++;
				if (c >= COLS) {
					c = 0;
					r++;
				}
			}
			occupied.set(cellKey(r, c), tile);
			positions.set(tile.id, { row: r, col: c });
		}

		let maxRow = 0;
		for (const pos of positions.values()) {
			if (pos.row > maxRow) maxRow = pos.row;
		}
		// Auto-extend by 1 fresh empty row while editing so users can freely drag to new rows
		const totalRows = editMode ? Math.max(2, maxRow + 2) : maxRow + 1;
		return { occupied, positions, totalRows };
	});

	const filteredTiles = $derived(
		search.trim()
			? allTiles.filter((t) => {
					const q = search.trim().toLowerCase();
					return (
						t.label.toLowerCase().includes(q) ||
						t.description.toLowerCase().includes(q) ||
						t.href.toLowerCase().includes(q)
					);
				})
			: allTiles
	);

	async function placeTileAt(tileId: string, targetRow: number, targetCol: number) {
		// Snapshot current resolved positions for all tiles so swaps & free moves stay exact
		const next: Record<string, HomeGridPos> = {};
		for (const [id, pos] of resolvedGrid.positions.entries()) {
			next[id] = { ...pos };
		}
		const sourcePos = next[tileId];
		if (!sourcePos) return;
		if (sourcePos.row === targetRow && sourcePos.col === targetCol) return;

		const occupant = resolvedGrid.occupied.get(cellKey(targetRow, targetCol));
		if (occupant && occupant.id !== tileId) {
			// Swap cleanly
			next[occupant.id] = { ...sourcePos };
		}
		next[tileId] = { row: targetRow, col: targetCol };
		await persistGrid(next, shortcuts);
	}

	function findGridCellUnderPoint(x: number, y: number): HomeGridPos | null {
		if (typeof document === 'undefined') return null;
		const els = document.elementsFromPoint(x, y);
		for (const el of els) {
			const cell = (el as HTMLElement).closest?.('[data-grid-cell]') as HTMLElement | null;
			if (cell) {
				const r = Number(cell.dataset.gridRow);
				const c = Number(cell.dataset.gridCol);
				if (Number.isInteger(r) && Number.isInteger(c)) {
					return { row: r, col: c };
				}
			}
		}
		return null;
	}

	function startPointerDrag(e: PointerEvent, tile: AppTileConfig) {
		if (!editMode || e.button !== 0) return;
		const targetEl = e.target as HTMLElement | null;
		if (targetEl?.closest('[data-no-drag="true"]')) return;

		const dragState = {
			tile,
			startX: e.clientX,
			startY: e.clientY,
			curX: e.clientX,
			curY: e.clientY,
			active: false
		};
		pointerDrag = dragState;

		const prevCursor = document.body.style.cursor;
		const prevSelect = document.body.style.userSelect;

		const onMove = (ev: PointerEvent) => {
			if (!pointerDrag) return;
			const dx = ev.clientX - pointerDrag.startX;
			const dy = ev.clientY - pointerDrag.startY;
			if (!pointerDrag.active && Math.hypot(dx, dy) > 6) {
				pointerDrag = { ...pointerDrag, active: true, curX: ev.clientX, curY: ev.clientY };
				selectedMoveId = null;
				document.body.style.cursor = 'grabbing';
				document.body.style.userSelect = 'none';
			} else if (pointerDrag.active) {
				pointerDrag = { ...pointerDrag, curX: ev.clientX, curY: ev.clientY };
			}
			if (pointerDrag.active) {
				hoverCell = findGridCellUnderPoint(ev.clientX, ev.clientY);
			}
		};

		const onUp = (ev: PointerEvent) => {
			window.removeEventListener('pointermove', onMove);
			window.removeEventListener('pointerup', onUp);
			window.removeEventListener('pointercancel', onUp);
			document.body.style.cursor = prevCursor;
			document.body.style.userSelect = prevSelect;

			const finished = pointerDrag;
			pointerDrag = null;
			const dropTarget = finished?.active
				? findGridCellUnderPoint(ev.clientX, ev.clientY) ?? hoverCell
				: null;
			hoverCell = null;

			if (finished?.active) {
				suppressNextClick = true;
				setTimeout(() => {
					suppressNextClick = false;
				}, 0);
				if (dropTarget) {
					void placeTileAt(finished.tile.id, dropTarget.row, dropTarget.col);
				}
			}
		};

		window.addEventListener('pointermove', onMove);
		window.addEventListener('pointerup', onUp);
		window.addEventListener('pointercancel', onUp);
	}

	function handleCellClick(row: number, col: number, occupant: AppTileConfig | undefined) {
		if (!editMode) return;
		if (selectedMoveId) {
			const idToMove = selectedMoveId;
			selectedMoveId = null;
			if (!occupant || occupant.id !== idToMove) {
				void placeTileAt(idToMove, row, col);
			}
			return;
		}
		if (!occupant) {
			openNewShortcutModal({ row, col });
		}
	}

	function openNewShortcutModal(cell: HomeGridPos | null) {
		editingShortcutId = null;
		targetCellForNew = cell;
		scLabel = '';
		scDescription = '';
		scTarget = '';
		scIcon = 'link';
		scAccent = '#8aadf4';
		scError = '';
		shortcutModalOpen = true;
	}

	function openEditShortcutModal(id: string) {
		const existing = shortcuts.find((s) => s.id === id);
		if (!existing) return;
		editingShortcutId = existing.id;
		targetCellForNew = null;
		scLabel = existing.label;
		scDescription = existing.description;
		scTarget = existing.target;
		scIcon = existing.icon || 'link';
		scAccent = existing.accent || '#8aadf4';
		scError = '';
		shortcutModalOpen = true;
	}

	async function handleSaveShortcut(e: Event) {
		e.preventDefault();
		const label = scLabel.trim();
		const target = scTarget.trim();
		if (!label || !target) {
			scError = 'Label and URL / route are required.';
			return;
		}
		if (editingShortcutId) {
			const nextShortcuts = shortcuts.map((s) =>
				s.id === editingShortcutId
					? {
							...s,
							label,
							description: scDescription.trim(),
							target,
							icon: scIcon,
							accent: scAccent
						}
					: s
			);
			await persistGrid(layout, nextShortcuts);
		} else {
			const slug = label
				.toLowerCase()
				.replace(/[^a-z0-9]+/g, '-')
				.replace(/^-|-$/g, '');
			const id = `shortcut:${slug || 'item'}-${Date.now().toString(36)}`;
			const nextShortcuts: HomeShortcut[] = [
				...shortcuts,
				{
					id,
					label,
					description: scDescription.trim(),
					target,
					icon: scIcon,
					accent: scAccent
				}
			];
			const nextLayout: Record<string, HomeGridPos> = {};
			for (const [k, pos] of resolvedGrid.positions.entries()) {
				nextLayout[k] = { ...pos };
			}
			if (targetCellForNew && !resolvedGrid.occupied.has(cellKey(targetCellForNew.row, targetCellForNew.col))) {
				nextLayout[id] = { ...targetCellForNew };
			}
			await persistGrid(nextLayout, nextShortcuts);
		}
		shortcutModalOpen = false;
	}

	async function handleDeleteShortcut(id: string) {
		const nextShortcuts = shortcuts.filter((s) => s.id !== id);
		const nextLayout = { ...layout };
		delete nextLayout[id];
		if (selectedMoveId === id) selectedMoveId = null;
		await persistGrid(nextLayout, nextShortcuts);
	}

	async function handleResetLayout() {
		selectedMoveId = null;
		await persistGrid({}, shortcuts);
	}

	function handleWindowKey(e: KeyboardEvent) {
		if (e.key === 'Escape' && editMode && !shortcutModalOpen) {
			e.preventDefault();
			if (selectedMoveId) {
				selectedMoveId = null;
			} else {
				editMode = false;
			}
		}
	}
</script>

<svelte:window onkeydown={handleWindowKey} />

<div class="flex flex-col items-center gap-6 w-full">
	<!-- Search + Grid Customization Controls -->
	<div class="w-full max-w-5xl px-4 flex items-center justify-between gap-3 flex-wrap">
		<div class="flex-1 min-w-[220px]">
			<SearchBar value={search} oninput={(v) => (search = v)} />
		</div>
		<div class="flex items-center gap-1.5 shrink-0">
			{#if editMode}
				<button
					type="button"
					class="btn btn-xs btn-ghost border border-base-content/15 gap-1"
					onclick={() => openNewShortcutModal(null)}
					title="Add a custom link or Yarvis route shortcut"
				>
					<Plus class="w-3.5 h-3.5" />
					<span>Add Shortcut</span>
				</button>
				<button
					type="button"
					class="btn btn-xs btn-ghost border border-base-content/15 gap-1 text-base-content/65"
					onclick={() => void handleResetLayout()}
					title="Reset tile positions to compact default order"
				>
					<RotateCcw class="w-3 h-3" />
					<span>Reset</span>
				</button>
			{/if}
			<button
				type="button"
				class="btn btn-xs gap-1.5 {editMode
					? 'btn-primary'
					: 'btn-ghost border border-base-content/15 text-base-content/70'}"
				onclick={() => {
					editMode = !editMode;
					selectedMoveId = null;
				}}
				title={editMode ? 'Finish editing Home grid (Esc)' : 'Arrange tiles & add custom shortcuts on the 5-column grid'}
			>
				{#if editMode}
					<Check class="w-3.5 h-3.5" />
					<span>Done</span>
				{:else}
					<LayoutGrid class="w-3.5 h-3.5" />
					<span>Customize Grid</span>
				{/if}
			</button>
		</div>
	</div>

	{#if editMode && !search.trim()}
		<p class="text-[11px] font-mono text-base-content/55 -mt-3 text-center px-4">
			{#if selectedMoveId}
				Click any cell to move or swap · Press <kbd class="kbd kbd-xs">Esc</kbd> to cancel
			{:else}
				Drag any tile to any cell (or click a tile then click a cell) · Click <strong>+</strong> on an empty slot to add a shortcut · Rows auto-extend
			{/if}
		</p>
	{/if}

	{#if search.trim()}
		<!-- Compact filtered results while searching -->
		<div class="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-5 gap-4 w-full max-w-5xl px-4">
			{#each filteredTiles as tile (tile.id)}
				<AppTile {tile} />
			{/each}
		</div>
		{#if filteredTiles.length === 0}
			<p class="text-sm text-base-content/40 mt-6">No tools or shortcuts found</p>
		{/if}
	{:else}
		<!-- Strict 5-column sparse grid with free placement & auto-extending rows -->
		<div class="grid grid-cols-5 gap-3 sm:gap-4 w-full max-w-5xl px-4">
			{#each Array.from({ length: resolvedGrid.totalRows }) as _, row (row)}
				{#each Array.from({ length: COLS }) as __, col (`${row}:${col}`)}
					{@const key = cellKey(row, col)}
					{@const tile = resolvedGrid.occupied.get(key)}
					{@const isDropHover =
						editMode &&
						Boolean(pointerDrag?.active) &&
						hoverCell?.row === row &&
						hoverCell?.col === col}
					<!-- svelte-ignore a11y_no_static_element_interactions -->
					<!-- svelte-ignore a11y_click_events_have_key_events -->
					<div
						data-grid-cell="true"
						data-grid-row={row}
						data-grid-col={col}
						class="min-h-[124px] rounded-xl transition-all {isDropHover
							? 'ring-2 ring-primary bg-primary/15 scale-[1.02]'
							: ''}"
						onclick={() => {
							if (suppressNextClick) return;
							if (!tile) handleCellClick(row, col, undefined);
						}}
					>
						{#if tile}
							<div class="h-full">
								<AppTile
									{tile}
									{editMode}
									selectedForMove={selectedMoveId === tile.id}
									isDragging={Boolean(pointerDrag?.active && pointerDrag.tile.id === tile.id)}
									onStartPointerDrag={(e) => startPointerDrag(e, tile)}
									onSelectForMove={() => {
										if (suppressNextClick) return;
										if (selectedMoveId && selectedMoveId !== tile.id) {
											const idToMove = selectedMoveId;
											selectedMoveId = null;
											void placeTileAt(idToMove, row, col);
										} else {
											selectedMoveId = selectedMoveId === tile.id ? null : tile.id;
										}
									}}
									onEditShortcut={() => openEditShortcutModal(tile.id)}
									onDeleteShortcut={() => void handleDeleteShortcut(tile.id)}
								/>
							</div>
						{:else if editMode}
							<button
								type="button"
								class="w-full h-full min-h-[124px] rounded-xl border border-dashed flex flex-col items-center justify-center gap-1 transition-colors cursor-pointer {selectedMoveId
									? 'border-primary/45 bg-primary/5 hover:bg-primary/15 text-primary'
									: 'border-base-content/15 bg-base-200/15 hover:border-primary/40 hover:bg-base-200/35 text-base-content/35 hover:text-primary'}"
								title={selectedMoveId
									? `Move selected tile to row ${row + 1}, col ${col + 1}`
									: `Add shortcut at row ${row + 1}, col ${col + 1}`}
							>
								<Plus class="w-4 h-4" />
								<span class="text-[10px] font-mono">
									{selectedMoveId ? 'Place here' : 'Add'}
								</span>
							</button>
						{:else}
							<div class="w-full h-full min-h-[124px]" aria-hidden="true"></div>
						{/if}
					</div>
				{/each}
			{/each}
		</div>
	{/if}
</div>

<!-- Floating 60fps Drag Ghost (Pointer Events, works natively in macOS Tauri WKWebView) -->
{#if pointerDrag?.active}
	<div
		class="fixed z-50 pointer-events-none w-44 rounded-xl bg-base-100/95 border-2 border-primary shadow-2xl p-3 flex flex-col items-center justify-center gap-1.5 -translate-x-1/2 -translate-y-1/2 opacity-95"
		style:left="{pointerDrag.curX}px"
		style:top="{pointerDrag.curY}px"
	>
		<span class="w-2.5 h-2.5 rounded-full" style:background={pointerDrag.tile.accent}></span>
		<span class="text-xs font-semibold text-base-content truncate max-w-full">
			{pointerDrag.tile.label}
		</span>
		<span class="text-[10px] font-mono text-base-content/55">
			{#if hoverCell}
				Row {hoverCell.row + 1}, Col {hoverCell.col + 1}
			{:else}
				Drop on any grid cell
			{/if}
		</span>
	</div>
{/if}

<!-- Add / Edit Custom Shortcut Modal (closes with Esc via Overlay!) -->
<Overlay
	open={shortcutModalOpen}
	onClose={() => (shortcutModalOpen = false)}
	title={editingShortcutId ? 'Edit Shortcut' : 'Add Shortcut'}
	subtitle={targetCellForNew
		? `Row ${targetCellForNew.row + 1}, Column ${targetCellForNew.col + 1}`
		: 'External URL (https://, obsidian://, slack://) or Yarvis route (/dashboard#calendar)'}
	size="sm"
>
	<form class="p-5 flex flex-col gap-3.5 text-xs" onsubmit={(e) => void handleSaveShortcut(e)}>
		{#if scError}
			<div class="rounded-lg bg-error/10 border border-error/30 px-3 py-2 text-error">
				{scError}
			</div>
		{/if}

		<label class="flex flex-col gap-1">
			<span class="text-[11px] font-medium text-base-content/70">Label</span>
			<input
				type="text"
				class="input input-sm input-bordered text-xs"
				placeholder="e.g. Linear, Datadog, Daily Calendar"
				bind:value={scLabel}
				required
			/>
		</label>

		<label class="flex flex-col gap-1">
			<span class="text-[11px] font-medium text-base-content/70">URL or Yarvis Route</span>
			<input
				type="text"
				class="input input-sm input-bordered font-mono text-xs"
				placeholder="https://... or /dashboard#calendar or /settings#maintenance"
				bind:value={scTarget}
				required
			/>
		</label>

		<label class="flex flex-col gap-1">
			<span class="text-[11px] font-medium text-base-content/70">Short Description (optional)</span>
			<input
				type="text"
				class="input input-sm input-bordered text-xs"
				placeholder="e.g. CorpDev project board"
				bind:value={scDescription}
			/>
		</label>

		<div class="flex flex-col gap-1.5">
			<span class="text-[11px] font-medium text-base-content/70">Icon</span>
			<div class="flex flex-wrap gap-1.5">
				{#each SHORTCUT_ICONS as ic (ic.key)}
					<button
						type="button"
						class="btn btn-xs {scIcon === ic.key
							? 'btn-primary'
							: 'btn-ghost border border-base-content/15'}"
						onclick={() => (scIcon = ic.key)}
					>
						{ic.label}
					</button>
				{/each}
			</div>
		</div>

		<div class="flex flex-col gap-1.5">
			<span class="text-[11px] font-medium text-base-content/70">Accent Color</span>
			<div class="flex items-center gap-2 flex-wrap">
				{#each ACCENT_PRESETS as preset (preset.hex)}
					<button
						type="button"
						class="w-5 h-5 rounded-full border-2 transition-transform cursor-pointer {scAccent === preset.hex
							? 'border-base-content scale-110'
							: 'border-transparent opacity-75 hover:opacity-100'}"
						style:background={preset.hex}
						title={preset.label}
						onclick={() => (scAccent = preset.hex)}
					></button>
				{/each}
			</div>
		</div>

		<div class="flex justify-end gap-2 pt-2 border-t border-base-content/10">
			<button
				type="button"
				class="btn btn-xs btn-ghost"
				onclick={() => (shortcutModalOpen = false)}
			>
				Cancel
			</button>
			<button type="submit" class="btn btn-xs btn-primary">
				{editingShortcutId ? 'Save Changes' : 'Add Shortcut'}
			</button>
		</div>
	</form>
</Overlay>
