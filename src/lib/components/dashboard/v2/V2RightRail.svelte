<script lang="ts">
	import { onMount } from 'svelte';
	import { ArrowLeft, CheckSquare } from 'lucide-svelte';
	import type { RightRailMode } from '$lib/stores/dashboardV2.svelte';
	import type {
		ActionItemPreviewV2,
		CalendarEventDetailV2
	} from '$lib/types/dashboardV2';
	import V2EventInspector from './V2EventInspector.svelte';
	import V2TagPills from './V2TagPills.svelte';

	const STORAGE_KEY = 'yarvis.dashboardV2.rightRailWidth';
	const DEFAULT_WIDTH = 380;
	const MIN_WIDTH = 260;
	const MAX_WIDTH = 720;

	interface Props {
		mode: RightRailMode;
		openActions: ActionItemPreviewV2[];
		eventDetail: CalendarEventDetailV2 | null;
		detailLoading: boolean;
		detailError: string | null;
		selectedTagIds: number[];
		hasActiveFilters: boolean;
		displayZone: string;
		onShowActions: () => void;
		onToggleTag: (id: number) => void;
		onClearTags: () => void;
		onToggleConflictResolved: (id: number, currentResolved: boolean) => void;
		onToggleActionDone: (id: number, currentStatus: string) => void;
		onOpenDocument: (docId: number, title: string) => void;
		onOpenDocumentExternal: (docId: number, reveal: boolean) => void;
	}

	let {
		mode,
		openActions,
		eventDetail,
		detailLoading,
		detailError,
		selectedTagIds,
		hasActiveFilters,
		displayZone,
		onShowActions,
		onToggleTag,
		onClearTags,
		onToggleConflictResolved,
		onToggleActionDone,
		onOpenDocument,
		onOpenDocumentExternal
	}: Props = $props();

	let width = $state(DEFAULT_WIDTH);
	let dragging = $state(false);

	function clampWidth(raw: number): number {
		const viewportCap =
			typeof window !== 'undefined' ? Math.floor(window.innerWidth * 0.65) : MAX_WIDTH;
		const upper = Math.max(MIN_WIDTH, Math.min(MAX_WIDTH, viewportCap));
		return Math.round(Math.min(upper, Math.max(MIN_WIDTH, raw)));
	}

	function persistWidth(w: number) {
		try {
			localStorage.setItem(STORAGE_KEY, String(w));
		} catch {
			// Ignore storage errors
		}
	}

	onMount(() => {
		try {
			const saved = Number(localStorage.getItem(STORAGE_KEY));
			if (Number.isFinite(saved) && saved >= MIN_WIDTH) {
				width = clampWidth(saved);
			}
		} catch {
			// Ignore storage errors
		}

		const onResize = () => {
			width = clampWidth(width);
		};
		window.addEventListener('resize', onResize);
		return () => window.removeEventListener('resize', onResize);
	});

	function startDrag(e: PointerEvent) {
		e.preventDefault();
		const startX = e.clientX;
		const startWidth = width;
		dragging = true;

		const prevCursor = document.body.style.cursor;
		const prevUserSelect = document.body.style.userSelect;
		document.body.style.cursor = 'col-resize';
		document.body.style.userSelect = 'none';

		const onMove = (ev: PointerEvent) => {
			const delta = startX - ev.clientX;
			width = clampWidth(startWidth + delta);
		};

		const onUp = () => {
			dragging = false;
			document.body.style.cursor = prevCursor;
			document.body.style.userSelect = prevUserSelect;
			persistWidth(width);
			window.removeEventListener('pointermove', onMove);
			window.removeEventListener('pointerup', onUp);
			window.removeEventListener('pointercancel', onUp);
		};

		window.addEventListener('pointermove', onMove);
		window.addEventListener('pointerup', onUp);
		window.addEventListener('pointercancel', onUp);
	}

	function resetWidth() {
		width = clampWidth(DEFAULT_WIDTH);
		persistWidth(width);
	}

	function onHandleKeydown(e: KeyboardEvent) {
		if (e.key === 'ArrowLeft') {
			e.preventDefault();
			width = clampWidth(width + 24);
			persistWidth(width);
		} else if (e.key === 'ArrowRight') {
			e.preventDefault();
			width = clampWidth(width - 24);
			persistWidth(width);
		} else if (e.key === 'Home') {
			e.preventDefault();
			resetWidth();
		}
	}
</script>

<aside
	class="relative shrink-0 border-l border-base-content/10 bg-base-200/30 flex flex-col min-h-0"
	style:width="{width}px"
>
	<!-- Left-edge drag-resize handle -->
	<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
	<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
	<div
		role="separator"
		aria-orientation="vertical"
		aria-label="Resize right rail"
		aria-valuemin={MIN_WIDTH}
		aria-valuemax={MAX_WIDTH}
		aria-valuenow={width}
		tabindex="0"
		class="group absolute left-0 top-0 bottom-0 -ml-1 w-2.5 z-20 cursor-col-resize flex items-center justify-center focus:outline-none"
		onpointerdown={startDrag}
		ondblclick={resetWidth}
		onkeydown={onHandleKeydown}
		title="Drag to resize · Double-click to reset ({width}px)"
	>
		<div
			class="w-0.5 h-full transition-colors {dragging
				? 'bg-primary'
				: 'bg-transparent group-hover:bg-primary/60 group-focus:bg-primary/60'}"
		></div>
	</div>

	{#if mode === 'inspector'}
		<div
			class="flex items-center justify-between gap-2 px-3.5 py-2.5 border-b border-base-content/10 shrink-0"
		>
			<button
				type="button"
				class="btn btn-ghost btn-xs gap-1 text-base-content/70"
				onclick={onShowActions}
			>
				<ArrowLeft class="w-3.5 h-3.5" />
				<span>Actions ({openActions.length})</span>
			</button>
			<span class="text-xs font-mono uppercase tracking-wider text-base-content/45">
				Event Inspector
			</span>
		</div>

		<V2EventInspector
			detail={eventDetail}
			loading={detailLoading}
			error={detailError}
			{selectedTagIds}
			{displayZone}
			{onToggleTag}
			{onToggleConflictResolved}
			{onToggleActionDone}
			{onOpenDocument}
			{onOpenDocumentExternal}
		/>
	{:else}
		<div
			class="flex items-center justify-between gap-2 px-3.5 py-2.5 border-b border-base-content/10 shrink-0"
		>
			<div class="flex items-center gap-1.5 text-xs font-semibold text-base-content/85">
				<CheckSquare class="w-3.5 h-3.5 text-primary" />
				<span>Open Actions</span>
			</div>
			<span class="font-mono text-xs text-base-content/50">{openActions.length}</span>
		</div>

		<div class="p-3 flex flex-col gap-2 overflow-y-auto flex-1 min-h-0">
			{#if openActions.length === 0}
				<div class="text-xs text-base-content/50 py-6 text-center flex flex-col items-center gap-2">
					<span>
						{hasActiveFilters ? 'No open actions match active filters.' : 'No open actions.'}
					</span>
					{#if hasActiveFilters}
						<button type="button" class="btn btn-xs btn-ghost text-primary" onclick={onClearTags}>
							Clear filters
						</button>
					{/if}
				</div>
			{:else}
				{#each openActions as action (action.id)}
					<div
						class="rounded-lg bg-base-200/60 border border-base-content/10 px-3 py-2 flex flex-col gap-1.5"
					>
						<div class="text-xs font-medium text-base-content/90 leading-snug">
							{action.title}
						</div>
						<V2TagPills tags={action.tags} {selectedTagIds} {onToggleTag} max={3} />
						<div class="flex items-center justify-between gap-2 text-xs font-mono text-base-content/45">
							<span>{action.source} · {action.urgency}</span>
							<span>since {action.first_seen_date}</span>
						</div>
					</div>
				{/each}
			{/if}
			<p class="text-xs text-base-content/40 pt-1">
				Full interactive Actions rail + Things export arrive in Slice 3. Click any Calendar event
				to inspect its full details.
			</p>
		</div>
	{/if}
</aside>
