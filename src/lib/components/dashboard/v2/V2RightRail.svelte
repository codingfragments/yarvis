<script lang="ts">
	import {
		AlertTriangle,
		ArrowLeft,
		BookOpen,
		CheckSquare,
		FileText,
		MessageSquare,
		Users
	} from 'lucide-svelte';
	import { formatUtcClockWithZone, formatUtcTime } from '$lib/dashboard/timezone';
	import type { RightRailMode } from '$lib/stores/dashboardV2.svelte';
	import type {
		ActionItemPreviewV2,
		CalendarEventPreviewV2
	} from '$lib/types/dashboardV2';
	import V2TagPills from './V2TagPills.svelte';

	interface Props {
		mode: RightRailMode;
		openActions: ActionItemPreviewV2[];
		selectedEvent: CalendarEventPreviewV2 | null;
		selectedTagIds: number[];
		hasActiveFilters: boolean;
		displayZone: string;
		onShowActions: () => void;
		onToggleTag: (id: number) => void;
		onClearTags: () => void;
	}

	let {
		mode,
		openActions,
		selectedEvent,
		selectedTagIds,
		hasActiveFilters,
		displayZone,
		onShowActions,
		onToggleTag,
		onClearTags
	}: Props = $props();
</script>

<aside
	class="w-80 xl:w-96 shrink-0 border-l border-base-content/10 bg-base-200/30 flex flex-col min-h-0"
>
	{#if mode === 'inspector' && selectedEvent}
		<div class="flex items-center justify-between gap-2 px-3.5 py-2.5 border-b border-base-content/10">
			<button
				type="button"
				class="btn btn-ghost btn-xs gap-1 text-base-content/70"
				onclick={onShowActions}
			>
				<ArrowLeft class="w-3.5 h-3.5" />
				<span>Actions ({openActions.length})</span>
			</button>
			<span class="text-xs font-mono uppercase tracking-wider text-base-content/45">
				Inspector
			</span>
		</div>

		<div class="p-3.5 flex flex-col gap-3 overflow-y-auto">
			<div>
				<h3 class="text-sm font-semibold text-base-content leading-snug">
					{selectedEvent.title}
				</h3>
				<div class="mt-1 flex items-center gap-2 text-xs font-mono text-base-content/65">
					<span>
						{formatUtcTime(selectedEvent.start_at, displayZone)}–{formatUtcClockWithZone(
							selectedEvent.end_at,
							displayZone
						)}
					</span>
				</div>
				<div class="mt-0.5 text-xs font-mono text-base-content/40">
					UTC: {selectedEvent.start_at}
				</div>
				{#if selectedEvent.tags.length > 0}
					<div class="mt-2">
						<V2TagPills
							tags={selectedEvent.tags}
							{selectedTagIds}
							{onToggleTag}
							max={8}
						/>
					</div>
				{/if}
			</div>

			{#if selectedEvent.has_conflict}
				<div
					class="rounded-lg bg-warning/10 border border-warning/30 px-3 py-2 flex items-center gap-2 text-xs text-warning"
				>
					<AlertTriangle class="w-3.5 h-3.5 shrink-0" />
					<span>Unresolved schedule conflict attached (full controls in Slice 2).</span>
				</div>
			{/if}

			<div class="grid grid-cols-2 gap-2">
				<div class="rounded-lg bg-base-200/70 border border-base-content/10 px-2.5 py-2">
					<div class="flex items-center gap-1.5 text-xs text-base-content/55">
						<Users class="w-3.5 h-3.5" />
						<span>Attendees</span>
					</div>
					<div class="mt-0.5 text-sm font-semibold text-base-content/90">
						{selectedEvent.attendee_count}
						{#if selectedEvent.external_attendee_count > 0}
							<span class="text-xs font-normal text-primary">
								({selectedEvent.external_attendee_count} ext)
							</span>
						{/if}
					</div>
				</div>

				<div class="rounded-lg bg-base-200/70 border border-base-content/10 px-2.5 py-2">
					<div class="flex items-center gap-1.5 text-xs text-base-content/55">
						<BookOpen class="w-3.5 h-3.5" />
						<span>Deep Briefs</span>
					</div>
					<div class="mt-0.5 text-sm font-semibold text-base-content/90">
						{selectedEvent.deep_brief_count}
					</div>
				</div>

				<div class="rounded-lg bg-base-200/70 border border-base-content/10 px-2.5 py-2">
					<div class="flex items-center gap-1.5 text-xs text-base-content/55">
						<FileText class="w-3.5 h-3.5" />
						<span>Meeting Prep</span>
					</div>
					<div class="mt-0.5 text-sm font-semibold text-base-content/90">
						{selectedEvent.has_prep ? 'Linked' : 'None'}
					</div>
				</div>

				<div class="rounded-lg bg-base-200/70 border border-base-content/10 px-2.5 py-2">
					<div class="flex items-center gap-1.5 text-xs text-base-content/55">
						<MessageSquare class="w-3.5 h-3.5" />
						<span>Live Updates</span>
					</div>
					<div class="mt-0.5 text-sm font-semibold text-base-content/90">
						{selectedEvent.update_count}
					</div>
				</div>
			</div>

			{#if selectedEvent.latest_update_summary}
				<div class="rounded-lg bg-info/10 border border-info/25 px-3 py-2.5 flex flex-col gap-1">
					<div class="flex items-center justify-between text-xs font-semibold text-info">
						<span>Latest Update</span>
						{#if selectedEvent.latest_update_at}
							<span class="font-mono font-normal opacity-80">
								{formatUtcClockWithZone(selectedEvent.latest_update_at, displayZone)}
							</span>
						{/if}
					</div>
					<p class="text-xs text-base-content/80 leading-relaxed">
						{selectedEvent.latest_update_summary}
					</p>
				</div>
			{/if}

			<p class="text-xs text-base-content/45 leading-relaxed">
				Slice 2 expands this inspector with full RSVP attendees, inline prep markdown viewer,
				company/candidate deep briefs, and cross-linked actions.
			</p>
		</div>
	{:else}
		<div class="flex items-center justify-between gap-2 px-3.5 py-2.5 border-b border-base-content/10">
			<div class="flex items-center gap-1.5 text-xs font-semibold text-base-content/85">
				<CheckSquare class="w-3.5 h-3.5 text-primary" />
				<span>Open Actions</span>
			</div>
			<span class="font-mono text-xs text-base-content/50">{openActions.length}</span>
		</div>

		<div class="p-3 flex flex-col gap-2 overflow-y-auto">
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
				Interactive check-off & Things export wire up in Slice 3. Click any Calendar event to open
				the Detail Inspector.
			</p>
		</div>
	{/if}
</aside>
