<script lang="ts">
	import { onMount } from 'svelte';
	import { ArrowLeft } from 'lucide-svelte';
	import type { RightRailMode } from '$lib/stores/dashboardV2.svelte';
	import type {
		ActionItemPreviewV2,
		CalendarEventDetailV2,
		CreateManualActionInputV2,
		EmailPreviewV2,
		RelatedContextV2,
		SlackInspectSelectionV2,
		TrackedTopicDetailV2
	} from '$lib/types/dashboardV2';
	import V2ActionsRail from './V2ActionsRail.svelte';
	import V2EmailInspector from './V2EmailInspector.svelte';
	import V2EventInspector from './V2EventInspector.svelte';
	import V2SlackInspector from './V2SlackInspector.svelte';
	import V2TopicInspector from './V2TopicInspector.svelte';

	const STORAGE_KEY = 'yarvis.dashboardV2.rightRailWidth';
	const DEFAULT_WIDTH = 380;
	const MIN_WIDTH = 260;
	const MAX_WIDTH = 960;

	interface Props {
		mode: RightRailMode;
		openActions: ActionItemPreviewV2[];
		completedActions: ActionItemPreviewV2[];
		highlightedItem?: { entityType: string; entityId: number } | null;
		eventDetail: CalendarEventDetailV2 | null;
		detailLoading: boolean;
		detailError: string | null;
		topicDetail: TrackedTopicDetailV2 | null;
		topicDetailLoading: boolean;
		topicDetailError: string | null;
		inspectedEmail: EmailPreviewV2 | null;
		inspectedSlack: SlackInspectSelectionV2 | null;
		relatedContext: RelatedContextV2 | null;
		relatedLoading: boolean;
		relatedError: string | null;
		selectedTagIds: number[];
		hasActiveFilters: boolean;
		displayZone: string;
		briefingDate?: string | null;
		onShowActions: () => void;
		onInspectEvent: (eventId: number) => void;
		onInspectTopic: (topicId: number) => void;
		onRefreshRelated: () => Promise<void>;
		onToggleTag: (id: number) => void;
		onClearTags: () => void;
		onToggleConflictResolved: (id: number, currentResolved: boolean) => void;
		onCreateAction: (input: CreateManualActionInputV2) => Promise<unknown>;
		onToggleActionDone: (id: number, currentStatus: string) => void;
		onDismissAction: (id: number) => void;
		onSendActionToThings: (
			action: ActionItemPreviewV2
		) => Promise<{ status: 'created' | 'exists' } | null>;
		onOpenDocument: (docId: number, title: string) => void;
		onOpenDocumentExternal: (docId: number, reveal: boolean) => void;
	}

	let {
		mode,
		openActions,
		completedActions,
		highlightedItem = null,
		eventDetail,
		detailLoading,
		detailError,
		topicDetail,
		topicDetailLoading,
		topicDetailError,
		inspectedEmail,
		inspectedSlack,
		relatedContext,
		relatedLoading,
		relatedError,
		selectedTagIds,
		hasActiveFilters,
		displayZone,
		briefingDate = null,
		onShowActions,
		onInspectEvent,
		onInspectTopic,
		onRefreshRelated,
		onToggleTag,
		onClearTags,
		onToggleConflictResolved,
		onCreateAction,
		onToggleActionDone,
		onDismissAction,
		onSendActionToThings,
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
			{onCreateAction}
			{onToggleTag}
			{onToggleConflictResolved}
			{onToggleActionDone}
			{onOpenDocument}
			{onOpenDocumentExternal}
		/>
	{:else if mode === 'topic'}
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
				Topic Summary
			</span>
		</div>

		<V2TopicInspector
			detail={topicDetail}
			loading={topicDetailLoading}
			error={topicDetailError}
			{selectedTagIds}
			{displayZone}
			{onToggleTag}
			{onOpenDocument}
			{onOpenDocumentExternal}
		/>
	{:else if mode === 'email' && inspectedEmail}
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
				Email Inspector
			</span>
		</div>

		<div class="flex-1 min-h-0 overflow-y-auto overscroll-contain">
			<V2EmailInspector
				email={inspectedEmail}
				related={relatedContext}
				loading={relatedLoading}
				error={relatedError}
				{selectedTagIds}
				{displayZone}
				{onToggleTag}
				{onInspectEvent}
				{onInspectTopic}
				{onCreateAction}
				{onToggleActionDone}
				{onRefreshRelated}
			/>
		</div>
	{:else if mode === 'slack' && inspectedSlack}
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
				Slack Inspector
			</span>
		</div>

		<div class="flex-1 min-h-0 overflow-y-auto overscroll-contain">
			<V2SlackInspector
				selection={inspectedSlack}
				related={relatedContext}
				loading={relatedLoading}
				error={relatedError}
				{selectedTagIds}
				{displayZone}
				{briefingDate}
				{onToggleTag}
				{onInspectEvent}
				{onInspectTopic}
				{onCreateAction}
				{onToggleActionDone}
				{onRefreshRelated}
			/>
		</div>
	{:else}
		<V2ActionsRail
			{openActions}
			{completedActions}
			{highlightedItem}
			{selectedTagIds}
			{hasActiveFilters}
			{onCreateAction}
			onToggleDone={onToggleActionDone}
			onDismiss={onDismissAction}
			onSendToThings={onSendActionToThings}
			{onInspectEvent}
			{onToggleTag}
			{onClearTags}
		/>
	{/if}
</aside>
