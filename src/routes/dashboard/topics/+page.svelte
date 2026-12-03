<script lang="ts">
	import { onMount } from 'svelte';
	import {
		ArrowDown,
		ArrowLeft,
		ArrowUp,
		CheckCircle2,
		FileText,
		Pause,
		Play,
		Plus,
		Radar,
		Save,
		Trash2
	} from 'lucide-svelte';
	import { getSettingsStore } from '$lib/stores/settings.svelte';
	import { isTauri } from '$lib/services/tauri';
	import * as v2Service from '$lib/services/dashboardV2';
	import type { TagRecordV2, TrackedTopicRecordV2 } from '$lib/types/dashboardV2';

	const settings = getSettingsStore();
	const inTauri = isTauri();

	let topics = $state<TrackedTopicRecordV2[]>([]);
	let tags = $state<TagRecordV2[]>([]);
	let loading = $state(false);
	let saving = $state(false);
	let error = $state<string | null>(null);
	let statusMsg = $state<string | null>(null);

	// Editor form state
	let editingId = $state<number | null>(null);
	let title = $state('');
	let slug = $state('');
	let slugTouched = $state(false);
	let description = $state('');
	let tagId = $state<number | null>(null);
	let trackingPrompt = $state('');
	let cadence = $state<'every_run' | 'daily' | 'weekly' | 'on_demand'>('daily');
	let active = $state(true);
	let docOwnership = $state<'managed' | 'external'>('managed');
	let docPathOverride = $state('');

	// Structured source hints
	let srcSlack = $state(true);
	let srcEmail = $state(true);
	let srcCalendar = $state(true);
	let srcWeb = $state(true);
	let srcNotes = $state('');

	const dbPath = $derived(settings.current.db_path || '~/.yarvis/yarvis.db');
	const docsDir = $derived(settings.current.managed_docs_dir || '~/.yarvis/docs');

	function slugify(raw: string): string {
		return raw
			.trim()
			.toLowerCase()
			.replace(/[^a-z0-9]+/g, '-')
			.replace(/^-+|-+$/g, '');
	}

	function resetForm() {
		editingId = null;
		title = '';
		slug = '';
		slugTouched = false;
		description = '';
		tagId = null;
		trackingPrompt = '';
		cadence = 'daily';
		active = true;
		docOwnership = 'managed';
		docPathOverride = '';
		srcSlack = true;
		srcEmail = true;
		srcCalendar = true;
		srcWeb = true;
		srcNotes = '';
		error = null;
	}

	function loadIntoForm(t: TrackedTopicRecordV2) {
		editingId = t.id;
		title = t.title;
		slug = t.slug;
		slugTouched = true;
		description = t.description;
		tagId = t.tag_id;
		trackingPrompt = t.tracking_prompt;
		cadence = (t.cadence as typeof cadence) || 'daily';
		active = t.active;
		docOwnership = t.doc_ownership === 'external' ? 'external' : 'managed';
		docPathOverride = t.doc_path_override ?? '';
		try {
			const parsed = JSON.parse(t.sources_json || '{}');
			srcSlack = parsed.slack ?? true;
			srcEmail = parsed.email ?? true;
			srcCalendar = parsed.calendar ?? true;
			srcWeb = parsed.web ?? true;
			srcNotes = parsed.notes ?? '';
		} catch {
			srcSlack = true;
			srcEmail = true;
			srcCalendar = true;
			srcWeb = true;
			srcNotes = '';
		}
		error = null;
		statusMsg = null;
	}

	async function loadAll() {
		if (!inTauri || !settings.loaded) return;
		loading = true;
		error = null;
		try {
			const [topicList, tagList] = await Promise.all([
				v2Service.listTopics(dbPath, docsDir, false),
				v2Service.listTags(dbPath, null, false)
			]);
			topics = topicList;
			tags = tagList;

			// Support ?edit=<id> deep link from Inspector
			const params = new URLSearchParams(window.location.search);
			const editParam = Number(params.get('edit'));
			if (Number.isFinite(editParam) && editParam > 0 && editingId === null) {
				const found = topics.find((t) => t.id === editParam);
				if (found) loadIntoForm(found);
			}
		} catch (e) {
			error = String(e);
		} finally {
			loading = false;
		}
	}

	$effect(() => {
		if (settings.loaded && inTauri) {
			void loadAll();
		}
	});

	onMount(() => {
		resetForm();
	});

	function onTitleInput(val: string) {
		title = val;
		if (!slugTouched && editingId === null) {
			slug = slugify(val);
		}
	}

	async function handleSave(e: SubmitEvent) {
		e.preventDefault();
		if (!inTauri) return;
		saving = true;
		error = null;
		statusMsg = null;
		try {
			const sourcesJson = JSON.stringify({
				slack: srcSlack,
				email: srcEmail,
				calendar: srcCalendar,
				web: srcWeb,
				notes: srcNotes.trim()
			});
			const saved = await v2Service.upsertTopic(dbPath, docsDir, {
				id: editingId,
				slug: slug.trim() || null,
				title: title.trim(),
				description: description.trim(),
				tag_id: tagId,
				tracking_prompt: trackingPrompt.trim(),
				sources_json: sourcesJson,
				cadence,
				active,
				doc_ownership: docOwnership,
				doc_path_override: docOwnership === 'external' ? docPathOverride.trim() : null
			});
			await loadAll();
			loadIntoForm(saved);
			statusMsg = `Saved “${saved.title}” — live for yarvis mcp immediately.`;
		} catch (err) {
			error = String(err);
		} finally {
			saving = false;
		}
	}

	async function handleToggleActive(t: TrackedTopicRecordV2) {
		try {
			await v2Service.setTopicActive(dbPath, docsDir, t.id, !t.active);
			await loadAll();
			if (editingId === t.id) active = !t.active;
		} catch (err) {
			error = String(err);
		}
	}

	async function handleMove(index: number, delta: -1 | 1) {
		const target = index + delta;
		if (target < 0 || target >= topics.length) return;
		const reordered = [...topics];
		const [moved] = reordered.splice(index, 1);
		reordered.splice(target, 0, moved);
		topics = reordered;
		try {
			await v2Service.reorderTopics(
				dbPath,
				reordered.map((t) => t.id)
			);
		} catch (err) {
			error = String(err);
			await loadAll();
		}
	}

	async function handleDelete(t: TrackedTopicRecordV2) {
		try {
			await v2Service.deleteTopic(dbPath, t.id);
			if (editingId === t.id) resetForm();
			await loadAll();
			statusMsg = `Deleted “${t.title}”.`;
		} catch (err) {
			error = String(err);
		}
	}

	const managedPreviewPath = $derived(
		`${docsDir.replace(/\/$/, '')}/topics/${slug || slugify(title) || 'my-topic'}.md`
	);
</script>

<div class="h-[calc(100vh-6rem)] flex flex-col px-4 max-w-6xl mx-auto">
	<!-- Header -->
	<header class="shrink-0 flex items-center justify-between gap-3 py-3 border-b border-base-content/10">
		<div class="flex items-center gap-3">
			<a
				href="/dashboard#research"
				class="btn btn-xs btn-ghost border border-base-content/15 gap-1 text-base-content/75"
			>
				<ArrowLeft class="w-3.5 h-3.5" />
				<span>Dashboard</span>
			</a>
			<div>
				<h1 class="text-sm font-semibold text-base-content flex items-center gap-1.5">
					<Radar class="w-4 h-4 text-primary" />
					<span>Manage Tracked Topics</span>
				</h1>
				<p class="text-xs text-base-content/50">
					Stored in SQLite — <code>yarvis mcp</code> reads active topics, prompts, and cadences live.
				</p>
			</div>
		</div>

		<div class="flex items-center gap-2">
			<a
				href="/dashboard/config"
				class="btn btn-xs btn-ghost border border-base-content/15 text-base-content/75"
			>
				Projects &amp; Slack Setup →
			</a>
			<button type="button" class="btn btn-xs btn-primary gap-1" onclick={resetForm}>
				<Plus class="w-3.5 h-3.5" />
				<span>New Topic</span>
			</button>
		</div>
	</header>

	{#if !inTauri}
		<div class="my-6 rounded-xl bg-base-200/50 border border-base-content/10 p-5 text-xs text-base-content/65">
			Run <code>mise run dev</code> to configure Tracked Topics backed by SQLite.
		</div>
	{:else}
		<div class="flex-1 min-h-0 grid grid-cols-1 lg:grid-cols-12 gap-4 py-4 overflow-hidden">
			<!-- Left: Configured Topics List -->
			<section class="lg:col-span-5 flex flex-col min-h-0 border border-base-content/10 rounded-xl bg-base-200/30 overflow-hidden">
				<div class="shrink-0 px-3.5 py-2.5 border-b border-base-content/10 flex items-center justify-between text-xs">
					<span class="font-semibold text-base-content/85">Watchlist ({topics.length})</span>
					<span class="font-mono text-base-content/45">
						{topics.filter((t) => t.active).length} active
					</span>
				</div>

				<div class="flex-1 min-h-0 overflow-y-auto overscroll-contain p-2.5 flex flex-col gap-2">
					{#if loading && topics.length === 0}
						<div class="py-8 text-center text-xs text-base-content/50">Loading topics…</div>
					{:else if topics.length === 0}
						<div class="py-8 text-center text-xs text-base-content/50">
							No tracked topics yet — create one on the right.
						</div>
					{:else}
						{#each topics as t, idx (t.id)}
							{@const selected = editingId === t.id}
							<!-- svelte-ignore a11y_no_static_element_interactions -->
							<div
								role="button"
								tabindex="0"
								class="rounded-lg border px-3 py-2.5 flex flex-col gap-1.5 transition-colors cursor-pointer {selected
									? 'bg-primary/12 border-primary/45'
									: 'bg-base-200/50 border-base-content/10 hover:bg-base-200/80'} {!t.active
									? 'opacity-60'
									: ''}"
								onclick={() => loadIntoForm(t)}
								onkeydown={(e) => {
									if (e.key === 'Enter' || e.key === ' ') {
										e.preventDefault();
										loadIntoForm(t);
									}
								}}
							>
								<div class="flex items-start justify-between gap-2">
									<div class="min-w-0">
										<div class="text-xs font-semibold text-base-content/95 truncate">
											{t.title}
										</div>
										<div class="text-[11px] font-mono text-base-content/45">
											{t.slug} · {t.cadence}
										</div>
									</div>

									<div class="flex items-center gap-0.5 shrink-0">
										<button
											type="button"
											class="btn btn-ghost btn-xs h-5 min-h-0 px-1 text-base-content/50"
											disabled={idx === 0}
											onclick={(e) => {
												e.stopPropagation();
												void handleMove(idx, -1);
											}}
											title="Move up"
											aria-label="Move topic up"
										>
											<ArrowUp class="w-3 h-3" />
										</button>
										<button
											type="button"
											class="btn btn-ghost btn-xs h-5 min-h-0 px-1 text-base-content/50"
											disabled={idx === topics.length - 1}
											onclick={(e) => {
												e.stopPropagation();
												void handleMove(idx, 1);
											}}
											title="Move down"
											aria-label="Move topic down"
										>
											<ArrowDown class="w-3 h-3" />
										</button>
										<button
											type="button"
											class="btn btn-ghost btn-xs h-5 min-h-0 px-1 {t.active
												? 'text-success'
												: 'text-base-content/45'}"
											onclick={(e) => {
												e.stopPropagation();
												void handleToggleActive(t);
											}}
											title={t.active ? 'Pause topic' : 'Resume topic'}
											aria-label={t.active ? 'Pause topic' : 'Resume topic'}
										>
											{#if t.active}
												<Pause class="w-3 h-3" />
											{:else}
												<Play class="w-3 h-3" />
											{/if}
										</button>
									</div>
								</div>

								<div class="flex items-center justify-between gap-2 text-[11px] font-mono">
									<span class="text-base-content/50">
										{t.doc_ownership} ·
										<span class={t.doc_exists ? 'text-success' : 'text-base-content/40'}>
											{t.doc_exists ? 'md on disk' : 'md pending'}
										</span>
									</span>
									<span class="text-base-content/45">{t.update_count} upd</span>
								</div>
							</div>
						{/each}
					{/if}
				</div>
			</section>

			<!-- Right: Create / Edit Topic Form -->
			<section class="lg:col-span-7 flex flex-col min-h-0 border border-base-content/10 rounded-xl bg-base-200/30 overflow-hidden">
				<div class="shrink-0 px-4 py-2.5 border-b border-base-content/10 flex items-center justify-between text-xs">
					<span class="font-semibold text-base-content/85">
						{editingId !== null ? `Edit Topic #${editingId}` : 'New Tracked Topic'}
					</span>
					{#if editingId !== null}
						{@const current = topics.find((t) => t.id === editingId)}
						{#if current}
							<button
								type="button"
								class="btn btn-ghost btn-xs text-error gap-1"
								onclick={() => void handleDelete(current)}
							>
								<Trash2 class="w-3 h-3" />
								<span>Delete</span>
							</button>
						{/if}
					{/if}
				</div>

				<form
					class="flex-1 min-h-0 overflow-y-auto overscroll-contain p-4 flex flex-col gap-3.5"
					onsubmit={handleSave}
				>
					{#if error}
						<div class="rounded-lg bg-error/10 border border-error/30 px-3 py-2 text-xs text-error">
							{error}
						</div>
					{/if}
					{#if statusMsg}
						<div class="rounded-lg bg-success/10 border border-success/30 px-3 py-2 text-xs text-success flex items-center gap-1.5">
							<CheckCircle2 class="w-3.5 h-3.5 shrink-0" />
							<span>{statusMsg}</span>
						</div>
					{/if}

					<!-- Title & Slug -->
					<div class="grid grid-cols-1 sm:grid-cols-2 gap-3">
						<label class="flex flex-col gap-1">
							<span class="text-xs font-medium text-base-content/80">Title *</span>
							<input
								type="text"
								required
								class="input input-sm input-bordered text-xs"
								value={title}
								oninput={(e) => onTitleInput(e.currentTarget.value)}
								placeholder="e.g. EU AI Act Compliance"
							/>
						</label>

						<label class="flex flex-col gap-1">
							<span class="text-xs font-medium text-base-content/80">Slug</span>
							<input
								type="text"
								class="input input-sm input-bordered font-mono text-xs"
								value={slug}
								oninput={(e) => {
									slugTouched = true;
									slug = e.currentTarget.value;
								}}
								placeholder="auto-generated-from-title"
							/>
						</label>
					</div>

					<!-- Description -->
					<label class="flex flex-col gap-1">
						<span class="text-xs font-medium text-base-content/80">Short Description</span>
						<input
							type="text"
							class="input input-sm input-bordered text-xs"
							bind:value={description}
							placeholder="One-line context shown on the topic card and inspector"
						/>
					</label>

					<!-- Linked Tag, Cadence & Active -->
					<div class="grid grid-cols-1 sm:grid-cols-3 gap-3 items-end">
						<label class="flex flex-col gap-1">
							<span class="text-xs font-medium text-base-content/80">Linked Tag</span>
							<select
								class="select select-sm select-bordered text-xs"
								value={tagId ?? ''}
								onchange={(e) => {
									const v = e.currentTarget.value;
									tagId = v ? Number(v) : null;
								}}
							>
								<option value="">None</option>
								{#each tags as tg (tg.id)}
									<option value={tg.id}>{tg.namespace}:{tg.slug} ({tg.label})</option>
								{/each}
							</select>
						</label>

						<label class="flex flex-col gap-1">
							<span class="text-xs font-medium text-base-content/80">Update Cadence</span>
							<select class="select select-sm select-bordered text-xs" bind:value={cadence}>
								<option value="every_run">Every run (morning + updates)</option>
								<option value="daily">Daily</option>
								<option value="weekly">Weekly</option>
								<option value="on_demand">On demand only</option>
							</select>
						</label>

						<label class="flex items-center gap-2 pb-1.5 cursor-pointer select-none">
							<input type="checkbox" class="toggle toggle-xs toggle-primary" bind:checked={active} />
							<span class="text-xs font-medium text-base-content/85">
								{active ? 'Active' : 'Paused'}
							</span>
						</label>
					</div>

					<!-- LLM Tracking Prompt -->
					<label class="flex flex-col gap-1">
						<span class="text-xs font-medium text-base-content/80">
							LLM Tracking Prompt / Focus Instructions
						</span>
						<textarea
							class="textarea textarea-bordered text-xs leading-relaxed min-h-[5.5rem] resize-y"
							bind:value={trackingPrompt}
							placeholder="Tell the briefing LLM what signals matter, which angles to emphasize, and what noise to ignore…"
						></textarea>
					</label>

					<!-- Watched Sources -->
					<div class="flex flex-col gap-1.5">
						<span class="text-xs font-medium text-base-content/80">Watched Sources</span>
						<div class="flex items-center gap-4 flex-wrap text-xs text-base-content/80">
							<label class="flex items-center gap-1.5 cursor-pointer">
								<input type="checkbox" class="checkbox checkbox-xs" bind:checked={srcSlack} />
								<span>Slack</span>
							</label>
							<label class="flex items-center gap-1.5 cursor-pointer">
								<input type="checkbox" class="checkbox checkbox-xs" bind:checked={srcEmail} />
								<span>Email</span>
							</label>
							<label class="flex items-center gap-1.5 cursor-pointer">
								<input type="checkbox" class="checkbox checkbox-xs" bind:checked={srcCalendar} />
								<span>Calendar / Notes</span>
							</label>
							<label class="flex items-center gap-1.5 cursor-pointer">
								<input type="checkbox" class="checkbox checkbox-xs" bind:checked={srcWeb} />
								<span>Web / News</span>
							</label>
						</div>
						<input
							type="text"
							class="input input-xs input-bordered text-xs mt-1"
							bind:value={srcNotes}
							placeholder="Optional hints: specific Slack channels, domains, or RSS feeds…"
						/>
					</div>

					<!-- Living Markdown Document Target -->
					<div class="rounded-lg bg-base-200/60 border border-base-content/10 p-3 flex flex-col gap-2">
						<div class="flex items-center justify-between gap-2 flex-wrap">
							<span class="text-xs font-medium text-base-content/85 flex items-center gap-1.5">
								<FileText class="w-3.5 h-3.5 text-primary" />
								<span>Living Markdown Brief Target</span>
							</span>
							<div class="join">
								<button
									type="button"
									class="btn btn-xs join-item {docOwnership === 'managed'
										? 'btn-primary'
										: 'btn-ghost border border-base-content/15'}"
									onclick={() => (docOwnership = 'managed')}
								>
									Managed
								</button>
								<button
									type="button"
									class="btn btn-xs join-item {docOwnership === 'external'
										? 'btn-primary'
										: 'btn-ghost border border-base-content/15'}"
									onclick={() => (docOwnership = 'external')}
								>
									External
								</button>
							</div>
						</div>

						{#if docOwnership === 'managed'}
							<p class="text-[11px] text-base-content/55 leading-snug">
								<code>yarvis mcp</code> atomically writes and updates the living brief at:
								<code class="block mt-1 font-mono text-base-content/80 break-all"
									>{managedPreviewPath}</code
								>
							</p>
						{:else}
							<div class="flex flex-col gap-1">
								<input
									type="text"
									required
									class="input input-xs input-bordered font-mono text-xs"
									bind:value={docPathOverride}
									placeholder="~/Obsidian/Topics/eu-ai-act.md"
								/>
								<span class="text-[11px] text-base-content/50">
									Stays where it lives on disk; <code>yarvis mcp</code> links and indexes it without
									overwriting external vault files.
								</span>
							</div>
						{/if}
					</div>

					<!-- Submit -->
					<div class="flex items-center justify-end gap-2 pt-1">
						{#if editingId !== null}
							<button type="button" class="btn btn-ghost btn-xs" onclick={resetForm}>
								Cancel edit
							</button>
						{/if}
						<button type="submit" class="btn btn-primary btn-sm gap-1.5" disabled={saving}>
							<Save class="w-3.5 h-3.5" />
							<span>{saving ? 'Saving…' : editingId !== null ? 'Update Topic' : 'Create Topic'}</span>
						</button>
					</div>
				</form>
			</section>
		</div>
	{/if}
</div>
