<script lang="ts">
	import {
		ExternalLink,
		FileText,
		FolderOpen,
		History,
		Radar,
		SlidersHorizontal
	} from 'lucide-svelte';
	import { formatUtcClockWithZone } from '$lib/dashboard/timezone';
	import { openUrl } from '$lib/services/tauri';
	import type { TrackedTopicDetailV2 } from '$lib/types/dashboardV2';
	import V2TagPills from './V2TagPills.svelte';
	import V2ClaudeInstructionBox from './V2ClaudeInstructionBox.svelte';
	import V2Markdown from './V2Markdown.svelte';

	interface Props {
		detail: TrackedTopicDetailV2 | null;
		loading: boolean;
		error: string | null;
		selectedTagIds: number[];
		displayZone: string;
		onToggleTag: (id: number) => void;
		onOpenDocument: (docId: number, title: string) => void;
		onOpenDocumentExternal: (docId: number, reveal: boolean) => void;
	}

	let {
		detail,
		loading,
		error,
		selectedTagIds,
		displayZone,
		onToggleTag,
		onOpenDocument,
		onOpenDocumentExternal
	}: Props = $props();

	function signalBadge(level: string): { label: string; cls: string } {
		switch (level) {
			case 'action_needed':
				return { label: 'Action needed', cls: 'badge-warning badge-soft' };
			case 'notable':
				return { label: 'Notable', cls: 'badge-info badge-soft' };
			default:
				return { label: 'Quiet', cls: 'badge-ghost opacity-70' };
		}
	}
</script>

{#if loading && !detail}
	<div class="p-6 flex items-center justify-center text-xs text-base-content/50">
		Loading topic history…
	</div>
{:else if error}
	<div class="p-4 text-xs text-error">
		Failed to load topic detail: <span class="font-mono">{error}</span>
	</div>
{:else if detail}
	{@const topic = detail.topic}
	<div class="p-3.5 flex flex-col gap-4 overflow-y-auto overscroll-contain flex-1 min-h-0">
		<!-- Header -->
		<section class="flex flex-col gap-2">
			<div class="flex items-start justify-between gap-2">
				<h3 class="text-sm font-semibold text-base-content leading-snug">{topic.title}</h3>
				<a
					href="/dashboard/config?edit={topic.id}&from=research"
					class="btn btn-xs btn-ghost border border-base-content/15 gap-1 shrink-0 text-base-content/70"
					title="Configure this watchlist item"
				>
					<SlidersHorizontal class="w-3 h-3" />
					<span>Edit</span>
				</a>
			</div>

			<div class="flex items-center gap-2 flex-wrap text-[11px] font-mono text-base-content/50">
				<span>slug:{topic.slug}</span>
				<span>· {topic.cadence}</span>
				<span>· {topic.doc_ownership}</span>
			</div>

			{#if topic.description}
				<p class="text-xs text-base-content/75 leading-relaxed">{topic.description}</p>
			{/if}

			{#if topic.tag}
				<V2TagPills tags={[topic.tag]} {selectedTagIds} {onToggleTag} max={4} />
			{/if}
		</section>

		<!-- Living Markdown Brief Card -->
		<section class="rounded-lg bg-base-200/60 border border-base-content/10 px-3 py-2.5 flex flex-col gap-2">
			<div class="flex items-center justify-between gap-2">
				<span class="text-xs font-semibold text-base-content/85 flex items-center gap-1.5">
					<FileText class="w-3.5 h-3.5 text-primary" />
					<span>Rolling Markdown Summary</span>
				</span>
				<span
					class="badge badge-xs font-mono {topic.doc_exists
						? 'badge-success badge-soft'
						: 'badge-ghost'}"
				>
					{topic.doc_exists ? 'on disk' : 'pending write'}
				</span>
			</div>
			<div class="text-[11px] font-mono text-base-content/45 break-all">
				{topic.resolved_doc_path}
			</div>
			{#if topic.doc_id}
				<div class="flex items-center gap-1.5 pt-0.5">
					<button
						type="button"
						class="btn btn-xs btn-primary btn-soft gap-1"
						disabled={!topic.doc_exists}
						onclick={() => onOpenDocument(topic.doc_id!, topic.title)}
					>
						<FileText class="w-3 h-3" />
						<span>{topic.doc_exists ? 'Open Summary' : 'Not written yet'}</span>
					</button>
					{#if topic.doc_exists}
						<button
							type="button"
							class="btn btn-xs btn-ghost px-1.5 text-base-content/60"
							onclick={() => onOpenDocumentExternal(topic.doc_id!, false)}
							title="Open in default Markdown app"
						>
							<ExternalLink class="w-3 h-3" />
						</button>
						<button
							type="button"
							class="btn btn-xs btn-ghost px-1.5 text-base-content/60"
							onclick={() => onOpenDocumentExternal(topic.doc_id!, true)}
							title="Reveal in Finder"
						>
							<FolderOpen class="w-3 h-3" />
						</button>
					{/if}
				</div>
			{/if}
		</section>

		<!-- Tracking Prompt -->
		{#if topic.tracking_prompt}
			<section class="flex flex-col gap-1">
				<h4 class="text-xs uppercase tracking-wider font-semibold text-base-content/50 flex items-center gap-1.5">
					<Radar class="w-3.5 h-3.5" />
					<span>Tracking Prompt</span>
				</h4>
				<p class="text-xs text-base-content/70 bg-base-200/40 border border-base-content/10 rounded-lg px-3 py-2 leading-relaxed">
					{topic.tracking_prompt}
				</p>
			</section>
		{/if}

		<!-- Chronological Executive Delta History -->
		<section class="flex flex-col gap-2">
			<div class="flex items-center justify-between">
				<h4 class="text-xs uppercase tracking-wider font-semibold text-base-content/55 flex items-center gap-1.5">
					<History class="w-3.5 h-3.5" />
					<span>Update History</span>
				</h4>
				<span class="font-mono text-[11px] text-base-content/45">{detail.updates.length}</span>
			</div>

			{#if detail.updates.length === 0}
				<p class="text-xs text-base-content/50 py-3">
					No scheduled LLM updates recorded yet.
				</p>
			{:else}
				<div class="flex flex-col gap-2.5">
					{#each detail.updates as upd (upd.id)}
						{@const sig = signalBadge(upd.signal_level)}
						<article
							class="rounded-lg bg-base-200/50 border border-base-content/10 px-3 py-2.5 flex flex-col gap-1.5"
						>
							<div class="flex items-center justify-between gap-2">
								<span class="badge badge-xs font-mono {sig.cls}">{sig.label}</span>
								<span class="font-mono text-[11px] text-base-content/50">
									{upd.date} · {formatUtcClockWithZone(upd.created_at, displayZone)}
								</span>
							</div>
							<div class="text-xs font-semibold text-base-content/95 leading-snug">
								{upd.headline}
							</div>
							{#if upd.delta_note}
								<div class="text-xs text-primary/90 leading-snug">
									Δ <V2Markdown text={upd.delta_note} inline={true} allowTables={false} />
								</div>
							{/if}
							{#if upd.bullets.length > 0}
								<ul class="flex flex-col gap-0.5 pt-0.5">
									{#each upd.bullets as b}
										<li class="text-xs text-base-content/75 flex items-start gap-1.5 leading-snug">
											<span class="text-base-content/40">•</span>
											<V2Markdown text={b} inline={true} allowTables={false} />
										</li>
									{/each}
								</ul>
							{/if}
							{#if upd.sources.length > 0}
								<div class="flex items-center gap-2 flex-wrap pt-1">
									{#each upd.sources as src}
										<button
											type="button"
											class="inline-flex items-center gap-1 text-[11px] text-primary hover:underline cursor-pointer"
											onclick={() => void openUrl(src.url)}
										>
											<ExternalLink class="w-3 h-3" />
											<span>{src.label}</span>
										</button>
									{/each}
								</div>
							{/if}
						</article>
					{/each}
				</div>
			{/if}
		</section>

		<!-- Per-item Claude instruction box (#2) -->
		<V2ClaudeInstructionBox
			entityType="tracked_topic"
			entityId={detail.topic.id}
			entityTitle={detail.topic.title}
		/>
	</div>
{/if}
