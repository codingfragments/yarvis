<script lang="ts">
	import {
		ArrowLeft,
		Briefcase,
		CheckCircle2,
		Hash,
		Pause,
		Play,
		Plus,
		Radar,
		Save,
		SlidersHorizontal,
		Trash2,
		Upload,
		X
	} from 'lucide-svelte';
	import { getSettingsStore } from '$lib/stores/settings.svelte';
	import { isTauri } from '$lib/services/tauri';
	import * as v2Service from '$lib/services/dashboardV2';
	import type {
		BriefingScheduleConfigV2,
		CalendarClassificationConfigV2,
		EmailAutoFilePatternV2,
		HarnessConfigV2,
		HarnessProjectV2,
		IntelSearchCategoryConfigV2,
		SlackMatcherV2,
		UserProfileConfigV2,
		VipSlackChannelV2
	} from '$lib/types/dashboardV2';

	type SetupTab = 'projects' | 'slack' | 'rules';

	const settings = getSettingsStore();
	const inTauri = isTauri();
	const dbPath = $derived(settings.current.db_path || '~/.yarvis/yarvis.db');

	let activeTab = $state<SetupTab>('projects');
	let cfg = $state<HarnessConfigV2 | null>(null);
	let loading = $state(false);
	let saving = $state(false);
	let error = $state<string | null>(null);
	let statusMsg = $state<string | null>(null);

	// YAML import state
	let importOpen = $state(false);
	let yamlPath = $state('~/claude-chats/src/daily/briefing_config.yaml');
	let importing = $state(false);

	// ── Tab 1: Projects & Deals editor state ─────────────────────────────────
	let projectFilter = $state<'all' | 'deal' | 'initiative'>('all');
	let projSearch = $state('');
	let editProjId = $state<number | null>(null);
	let projName = $state('');
	let projSlug = $state('');
	let projSlugTouched = $state(false);
	let projKind = $state<'deal' | 'project' | 'initiative'>('project');
	let projStage = $state('');
	let projKeywordsText = $state('');
	let projChannels = $state<SlackMatcherV2[]>([]);
	let newChType = $state<'pattern' | 'name' | 'id'>('pattern');
	let newChValue = $state('');
	let projContactsText = $state('');
	let projLeadsText = $state('');
	let projShowInLens = $state(true);
	let projActive = $state(true);
	let projNotes = $state('');

	// ── Tab 2: VIP Slack channels editor state ───────────────────────────────
	let editVipId = $state<number | null>(null);
	let vipType = $state<'pattern' | 'name' | 'id'>('pattern');
	let vipValue = $state('');
	let vipPriority = $state<'critical' | 'high' | 'normal' | 'low'>('high');
	let vipProjectSlug = $state('');
	let vipDesc = $state('');
	let vipActive = $state(true);

	// ── Tab 3: Rules & Lookbacks editor state ────────────────────────────────
	let userProfile = $state<UserProfileConfigV2>({
		name: '',
		email: '',
		role: '',
		company: '',
		timezone: ''
	});
	let schedule = $state<BriefingScheduleConfigV2>({
		morning_generation_time: '07:00',
		intraday_updates: true,
		email_lookback_hours: 24,
		slack_lookback_hours: 24,
		intelligence_lookback_days: 3
	});
	let personalKwText = $state('');
	let extDomainsText = $state('');
	let hiPriAttendeesText = $state('');
	let emailPatterns = $state<EmailAutoFilePatternV2[]>([]);
	let newEmailPat = $state('');
	let newEmailCat = $state('automated');
	let intelCategories = $state<IntelSearchCategoryConfigV2[]>([]);

	function slugify(raw: string): string {
		return raw
			.trim()
			.toLowerCase()
			.replace(/[^a-z0-9]+/g, '-')
			.replace(/^-+|-+$/g, '');
	}

	function splitList(raw: string): string[] {
		return raw
			.split(/[,\n]/)
			.map((s) => s.trim())
			.filter(Boolean);
	}

	function syncRulesFromConfig(c: HarnessConfigV2) {
		userProfile = { ...c.user_profile };
		schedule = { ...c.briefing_schedule };
		personalKwText = c.calendar_classification.personal_block_keywords.join('\n');
		extDomainsText = c.calendar_classification.external_indicator_domains.join('\n');
		hiPriAttendeesText = c.calendar_classification.high_priority_attendees.join('\n');
		emailPatterns = c.email_auto_file_patterns.map((p) => ({ ...p }));
		intelCategories = c.intel_search_categories.map((cat) => ({
			...cat,
			search_terms: [...cat.search_terms]
		}));
	}

	async function loadConfig() {
		if (!inTauri || !settings.loaded) return;
		loading = true;
		error = null;
		try {
			const res = await v2Service.getHarnessConfig(dbPath, false);
			cfg = res;
			syncRulesFromConfig(res);
		} catch (e) {
			error = String(e);
		} finally {
			loading = false;
		}
	}

	$effect(() => {
		if (settings.loaded && inTauri) {
			void loadConfig();
		}
	});

	// ── Project actions ──────────────────────────────────────────────────────
	function resetProjectForm() {
		editProjId = null;
		projName = '';
		projSlug = '';
		projSlugTouched = false;
		projKind = 'project';
		projStage = '';
		projKeywordsText = '';
		projChannels = [];
		newChType = 'pattern';
		newChValue = '';
		projContactsText = '';
		projLeadsText = '';
		projShowInLens = true;
		projActive = true;
		projNotes = '';
		error = null;
	}

	function loadProjectIntoForm(p: HarnessProjectV2) {
		editProjId = p.id;
		projName = p.name;
		projSlug = p.slug;
		projSlugTouched = true;
		projKind = (p.kind as typeof projKind) || 'project';
		projStage = p.stage ?? '';
		projKeywordsText = p.keywords.join(', ');
		projChannels = p.slack_channels.map((c) => ({ ...c }));
		projContactsText = p.key_contacts.join(', ');
		projLeadsText = p.internal_leads.join(', ');
		projShowInLens = p.show_in_lens;
		projActive = p.active;
		projNotes = p.notes;
		error = null;
		statusMsg = null;
	}

	function addProjectChannel() {
		const val = newChValue.trim();
		if (!val) return;
		projChannels = [...projChannels, { matcher_type: newChType, value: val }];
		newChValue = '';
	}

	function removeProjectChannel(idx: number) {
		projChannels = projChannels.filter((_, i) => i !== idx);
	}

	async function saveProject(e: SubmitEvent) {
		e.preventDefault();
		saving = true;
		error = null;
		statusMsg = null;
		try {
			const saved = await v2Service.upsertProject(dbPath, {
				id: editProjId,
				slug: projSlug.trim() || null,
				name: projName.trim(),
				kind: projKind,
				stage: projStage.trim() || null,
				keywords: splitList(projKeywordsText),
				slack_channels: projChannels,
				key_contacts: splitList(projContactsText),
				internal_leads: splitList(projLeadsText),
				show_in_lens: projShowInLens,
				active: projActive,
				notes: projNotes.trim()
			});
			await loadConfig();
			loadProjectIntoForm(saved);
			statusMsg = `Saved ${saved.kind} “${saved.name}” (${saved.keywords.length} keywords, ${saved.slack_channels.length} Slack matchers).`;
		} catch (err) {
			error = String(err);
		} finally {
			saving = false;
		}
	}

	async function toggleProjectActive(p: HarnessProjectV2) {
		try {
			await v2Service.setProjectActive(dbPath, p.id, !p.active);
			await loadConfig();
			if (editProjId === p.id) projActive = !p.active;
		} catch (err) {
			error = String(err);
		}
	}

	async function handleDeleteProject(p: HarnessProjectV2) {
		try {
			await v2Service.deleteProject(dbPath, p.id);
			if (editProjId === p.id) resetProjectForm();
			await loadConfig();
			statusMsg = `Deleted “${p.name}”.`;
		} catch (err) {
			error = String(err);
		}
	}

	const filteredProjects = $derived.by(() => {
		const list = cfg?.projects ?? [];
		const q = projSearch.trim().toLowerCase();
		return list.filter((p) => {
			if (projectFilter === 'deal' && p.kind !== 'deal') return false;
			if (projectFilter === 'initiative' && p.kind === 'deal') return false;
			if (!q) return true;
			return (
				p.name.toLowerCase().includes(q) ||
				p.slug.toLowerCase().includes(q) ||
				p.keywords.some((k) => k.toLowerCase().includes(q))
			);
		});
	});

	// ── VIP Slack actions ────────────────────────────────────────────────────
	function resetVipForm() {
		editVipId = null;
		vipType = 'pattern';
		vipValue = '';
		vipPriority = 'high';
		vipProjectSlug = '';
		vipDesc = '';
		vipActive = true;
		error = null;
	}

	function loadVipIntoForm(v: VipSlackChannelV2) {
		editVipId = v.id;
		vipType = (v.matcher_type as typeof vipType) || 'pattern';
		vipValue = v.matcher_value;
		vipPriority = (v.priority as typeof vipPriority) || 'normal';
		vipProjectSlug = v.project_slug ?? '';
		vipDesc = v.description;
		vipActive = v.active;
		error = null;
		statusMsg = null;
	}

	async function saveVip(e: SubmitEvent) {
		e.preventDefault();
		saving = true;
		error = null;
		statusMsg = null;
		try {
			const saved = await v2Service.upsertVipChannel(dbPath, {
				id: editVipId,
				matcher_type: vipType,
				matcher_value: vipValue.trim(),
				priority: vipPriority,
				description: vipDesc.trim(),
				project_slug: vipProjectSlug.trim() || null,
				active: vipActive
			});
			await loadConfig();
			loadVipIntoForm(saved);
			statusMsg = `Saved VIP Slack channel “${saved.matcher_value}”.`;
		} catch (err) {
			error = String(err);
		} finally {
			saving = false;
		}
	}

	async function toggleVipActive(v: VipSlackChannelV2) {
		try {
			await v2Service.setVipChannelActive(dbPath, v.id, !v.active);
			await loadConfig();
			if (editVipId === v.id) vipActive = !v.active;
		} catch (err) {
			error = String(err);
		}
	}

	async function handleDeleteVip(v: VipSlackChannelV2) {
		try {
			await v2Service.deleteVipChannel(dbPath, v.id);
			if (editVipId === v.id) resetVipForm();
			await loadConfig();
			statusMsg = `Deleted VIP Slack channel “${v.matcher_value}”.`;
		} catch (err) {
			error = String(err);
		}
	}

	// ── Rules & Lookbacks actions ────────────────────────────────────────────
	function addEmailPattern() {
		const pat = newEmailPat.trim();
		if (!pat) return;
		emailPatterns = [...emailPatterns, { pattern: pat, category: newEmailCat.trim() || 'noise' }];
		newEmailPat = '';
	}

	function removeEmailPattern(idx: number) {
		emailPatterns = emailPatterns.filter((_, i) => i !== idx);
	}

	async function saveRules(e: SubmitEvent) {
		e.preventDefault();
		saving = true;
		error = null;
		statusMsg = null;
		try {
			const cal: CalendarClassificationConfigV2 = {
				personal_block_keywords: splitList(personalKwText),
				external_indicator_domains: splitList(extDomainsText),
				high_priority_attendees: splitList(hiPriAttendeesText)
			};
			const updated = await v2Service.saveHarnessRules(dbPath, {
				user_profile: userProfile,
				briefing_schedule: schedule,
				email_auto_file_patterns: emailPatterns,
				calendar_classification: cal,
				intel_search_categories: intelCategories
			});
			cfg = updated;
			syncRulesFromConfig(updated);
			statusMsg = 'Saved briefing rules, lookbacks, and classification settings.';
		} catch (err) {
			error = String(err);
		} finally {
			saving = false;
		}
	}

	async function handleImportYaml() {
		if (!yamlPath.trim()) return;
		importing = true;
		error = null;
		statusMsg = null;
		try {
			const rep = await v2Service.importConfigYaml(dbPath, yamlPath.trim());
			await loadConfig();
			importOpen = false;
			statusMsg = `Imported YAML: ${rep.projects_imported} deals/projects, ${rep.vip_channels_imported} VIP Slack rules, ${rep.intel_categories_imported} intel categories, ${rep.email_patterns_imported} email patterns.`;
		} catch (err) {
			error = String(err);
		} finally {
			importing = false;
		}
	}
</script>

<div class="h-[calc(100vh-6rem)] flex flex-col px-4 max-w-6xl mx-auto">
	<!-- Header -->
	<header class="shrink-0 flex items-center justify-between gap-3 py-3 border-b border-base-content/10 flex-wrap">
		<div class="flex items-center gap-3">
			<a
				href="/dashboard"
				class="btn btn-xs btn-ghost border border-base-content/15 gap-1 text-base-content/75"
			>
				<ArrowLeft class="w-3.5 h-3.5" />
				<span>Dashboard</span>
			</a>
			<div>
				<h1 class="text-sm font-semibold text-base-content flex items-center gap-1.5">
					<SlidersHorizontal class="w-4 h-4 text-primary" />
					<span>Briefing Setup</span>
				</h1>
				<p class="text-xs text-base-content/50">
					Stored in SQLite — <code>yarvis mcp</code> reads projects, keywords, Slack matchers &amp;
					rules via <code>get_harness_config</code>.
				</p>
			</div>
		</div>

		<div class="flex items-center gap-2">
			<a
				href="/dashboard/topics"
				class="btn btn-xs btn-ghost border border-base-content/15 gap-1 text-base-content/75"
			>
				<Radar class="w-3.5 h-3.5 text-primary" />
				<span>Tracked Topics</span>
			</a>
			<button
				type="button"
				class="btn btn-xs btn-ghost border border-base-content/15 gap-1 text-base-content/75"
				onclick={() => (importOpen = !importOpen)}
			>
				<Upload class="w-3.5 h-3.5" />
				<span>Import YAML</span>
			</button>
		</div>
	</header>

	<!-- Collapsible one-shot YAML importer bar -->
	{#if importOpen}
		<div class="shrink-0 mt-3 rounded-xl bg-base-200/60 border border-primary/30 p-3 flex items-center gap-2 flex-wrap">
			<span class="text-xs font-medium text-base-content/85 shrink-0">briefing_config.yaml:</span>
			<input
				type="text"
				class="input input-xs input-bordered font-mono flex-1 min-w-56"
				bind:value={yamlPath}
				placeholder="~/claude-chats/src/daily/briefing_config.yaml"
			/>
			<button
				type="button"
				class="btn btn-xs btn-primary"
				disabled={importing}
				onclick={() => void handleImportYaml()}
			>
				{importing ? 'Importing…' : 'Import into SQLite'}
			</button>
			<button
				type="button"
				class="btn btn-xs btn-ghost px-1.5"
				onclick={() => (importOpen = false)}
				aria-label="Close importer"
			>
				<X class="w-3.5 h-3.5" />
			</button>
		</div>
	{/if}

	<!-- Alerts -->
	{#if error}
		<div class="shrink-0 mt-3 rounded-lg bg-error/10 border border-error/30 px-3 py-2 text-xs text-error">
			{error}
		</div>
	{/if}
	{#if statusMsg}
		<div class="shrink-0 mt-3 rounded-lg bg-success/10 border border-success/30 px-3 py-2 text-xs text-success flex items-center gap-1.5">
			<CheckCircle2 class="w-3.5 h-3.5 shrink-0" />
			<span>{statusMsg}</span>
		</div>
	{/if}

	<!-- Sub-tabs -->
	<nav class="shrink-0 flex items-center gap-1 border-b border-base-content/10 mt-2">
		<button
			type="button"
			class="flex items-center gap-1.5 px-3 py-2 text-xs font-medium border-b-2 cursor-pointer transition-colors {activeTab === 'projects'
				? 'border-primary text-primary'
				: 'border-transparent text-base-content/60 hover:text-base-content'}"
			onclick={() => (activeTab = 'projects')}
		>
			<Briefcase class="w-3.5 h-3.5" />
			<span>Projects &amp; Deals ({cfg?.projects.length ?? 0})</span>
		</button>
		<button
			type="button"
			class="flex items-center gap-1.5 px-3 py-2 text-xs font-medium border-b-2 cursor-pointer transition-colors {activeTab === 'slack'
				? 'border-primary text-primary'
				: 'border-transparent text-base-content/60 hover:text-base-content'}"
			onclick={() => (activeTab = 'slack')}
		>
			<Hash class="w-3.5 h-3.5" />
			<span>VIP Slack Channels ({cfg?.vip_slack_channels.length ?? 0})</span>
		</button>
		<button
			type="button"
			class="flex items-center gap-1.5 px-3 py-2 text-xs font-medium border-b-2 cursor-pointer transition-colors {activeTab === 'rules'
				? 'border-primary text-primary'
				: 'border-transparent text-base-content/60 hover:text-base-content'}"
			onclick={() => (activeTab = 'rules')}
		>
			<SlidersHorizontal class="w-3.5 h-3.5" />
			<span>Rules &amp; Lookbacks</span>
		</button>
	</nav>

	{#if !inTauri}
		<div class="my-6 rounded-xl bg-base-200/50 border border-base-content/10 p-5 text-xs text-base-content/65">
			Run <code>mise run dev</code> to manage Briefing Setup in SQLite.
		</div>
	{:else if activeTab === 'projects'}
		<!-- TAB 1: PROJECTS & DEALS -->
		<div class="flex-1 min-h-0 grid grid-cols-1 lg:grid-cols-12 gap-4 py-4 overflow-hidden">
			<!-- List -->
			<section class="lg:col-span-5 flex flex-col min-h-0 border border-base-content/10 rounded-xl bg-base-200/30 overflow-hidden">
				<div class="shrink-0 p-2.5 border-b border-base-content/10 flex flex-col gap-2">
					<div class="flex items-center justify-between gap-2">
						<div class="join">
							<button
								type="button"
								class="btn btn-xs join-item {projectFilter === 'all' ? 'btn-neutral' : 'btn-ghost'}"
								onclick={() => (projectFilter = 'all')}
							>
								All
							</button>
							<button
								type="button"
								class="btn btn-xs join-item {projectFilter === 'deal' ? 'btn-neutral' : 'btn-ghost'}"
								onclick={() => (projectFilter = 'deal')}
							>
								Deals
							</button>
							<button
								type="button"
								class="btn btn-xs join-item {projectFilter === 'initiative' ? 'btn-neutral' : 'btn-ghost'}"
								onclick={() => (projectFilter = 'initiative')}
							>
								Projects
							</button>
						</div>
						<button type="button" class="btn btn-xs btn-primary gap-1" onclick={resetProjectForm}>
							<Plus class="w-3 h-3" />
							<span>New</span>
						</button>
					</div>
					<input
						type="text"
						class="input input-xs input-bordered w-full text-xs"
						bind:value={projSearch}
						placeholder="Filter projects or keywords…"
					/>
				</div>

				<div class="flex-1 min-h-0 overflow-y-auto overscroll-contain p-2.5 flex flex-col gap-1.5">
					{#if loading && !cfg}
						<div class="py-8 text-center text-xs text-base-content/50">Loading…</div>
					{:else if filteredProjects.length === 0}
						<div class="py-8 text-center text-xs text-base-content/50 flex flex-col items-center gap-2">
							<span>No projects configured yet.</span>
							<button
								type="button"
								class="btn btn-xs btn-ghost text-primary"
								onclick={() => (importOpen = true)}
							>
								Import from briefing_config.yaml
							</button>
						</div>
					{:else}
						{#each filteredProjects as p (p.id)}
							{@const selected = editProjId === p.id}
							<!-- svelte-ignore a11y_no_static_element_interactions -->
							<div
								role="button"
								tabindex="0"
								class="rounded-lg border px-3 py-2 flex flex-col gap-1 cursor-pointer transition-colors {selected
									? 'bg-primary/12 border-primary/45'
									: 'bg-base-200/50 border-base-content/10 hover:bg-base-200/80'} {!p.active
									? 'opacity-55'
									: ''}"
								onclick={() => loadProjectIntoForm(p)}
								onkeydown={(e) => {
									if (e.key === 'Enter' || e.key === ' ') {
										e.preventDefault();
										loadProjectIntoForm(p);
									}
								}}
							>
								<div class="flex items-start justify-between gap-2">
									<div class="min-w-0">
										<div class="text-xs font-semibold text-base-content/95 truncate">{p.name}</div>
										<div class="text-[11px] font-mono text-base-content/45">
											{p.kind}:{p.slug}{#if p.stage} · {p.stage}{/if}
										</div>
									</div>
									<button
										type="button"
										class="btn btn-ghost btn-xs h-5 min-h-0 px-1 {p.active
											? 'text-success'
											: 'text-base-content/40'}"
										onclick={(e) => {
											e.stopPropagation();
											void toggleProjectActive(p);
										}}
										title={p.active ? 'Pause' : 'Activate'}
										aria-label={p.active ? 'Pause project' : 'Activate project'}
									>
										{#if p.active}
											<Pause class="w-3 h-3" />
										{:else}
											<Play class="w-3 h-3" />
										{/if}
									</button>
								</div>
								<div class="text-[11px] font-mono text-base-content/50">
									{p.keywords.length} kw · {p.slack_channels.length} slack
								</div>
							</div>
						{/each}
					{/if}
				</div>
			</section>

			<!-- Project Editor -->
			<section class="lg:col-span-7 flex flex-col min-h-0 border border-base-content/10 rounded-xl bg-base-200/30 overflow-hidden">
				<div class="shrink-0 px-4 py-2.5 border-b border-base-content/10 flex items-center justify-between text-xs">
					<span class="font-semibold text-base-content/85">
						{editProjId !== null ? `Edit #${editProjId}` : 'New Deal / Project / Initiative'}
					</span>
					{#if editProjId !== null}
						{@const cur = cfg?.projects.find((x) => x.id === editProjId)}
						{#if cur}
							<button
								type="button"
								class="btn btn-ghost btn-xs text-error gap-1"
								onclick={() => void handleDeleteProject(cur)}
							>
								<Trash2 class="w-3 h-3" />
								<span>Delete</span>
							</button>
						{/if}
					{/if}
				</div>

				<form
					class="flex-1 min-h-0 overflow-y-auto overscroll-contain p-4 flex flex-col gap-3"
					onsubmit={saveProject}
				>
					<div class="grid grid-cols-1 sm:grid-cols-2 gap-3">
						<label class="flex flex-col gap-1">
							<span class="text-xs font-medium text-base-content/80">Name *</span>
							<input
								type="text"
								required
								class="input input-sm input-bordered text-xs"
								value={projName}
								oninput={(e) => {
									projName = e.currentTarget.value;
									if (!projSlugTouched && editProjId === null) projSlug = slugify(projName);
								}}
								placeholder="e.g. Prowler, AWS re:Invent"
							/>
						</label>
						<label class="flex flex-col gap-1">
							<span class="text-xs font-medium text-base-content/80">Slug</span>
							<input
								type="text"
								class="input input-sm input-bordered font-mono text-xs"
								value={projSlug}
								oninput={(e) => {
									projSlugTouched = true;
									projSlug = e.currentTarget.value;
								}}
								placeholder="auto-generated"
							/>
						</label>
					</div>

					<div class="grid grid-cols-1 sm:grid-cols-3 gap-3 items-end">
						<label class="flex flex-col gap-1">
							<span class="text-xs font-medium text-base-content/80">Kind</span>
							<select class="select select-sm select-bordered text-xs" bind:value={projKind}>
								<option value="deal">Deal (deal: tag)</option>
								<option value="project">Project (topic: tag)</option>
								<option value="initiative">Initiative (topic: tag)</option>
							</select>
						</label>
						<label class="flex flex-col gap-1">
							<span class="text-xs font-medium text-base-content/80">Stage (optional)</span>
							<input
								type="text"
								class="input input-sm input-bordered text-xs"
								bind:value={projStage}
								placeholder="Discovery, Diligence, Active…"
							/>
						</label>
						<div class="flex items-center gap-3 pb-1.5">
							<label class="flex items-center gap-1.5 text-xs cursor-pointer">
								<input type="checkbox" class="toggle toggle-xs toggle-primary" bind:checked={projActive} />
								<span>Active</span>
							</label>
							<label class="flex items-center gap-1.5 text-xs cursor-pointer">
								<input type="checkbox" class="checkbox checkbox-xs" bind:checked={projShowInLens} />
								<span>Lens</span>
							</label>
						</div>
					</div>

					<label class="flex flex-col gap-1">
						<span class="text-xs font-medium text-base-content/80">
							Keywords (comma or newline separated — matched across Email, Calendar &amp; Slack)
						</span>
						<textarea
							class="textarea textarea-bordered text-xs font-mono min-h-[4rem]"
							bind:value={projKeywordsText}
							placeholder="prowler, open-source-cspm, toni"
						></textarea>
					</label>

					<!-- Linked Slack channels -->
					<div class="rounded-lg bg-base-200/55 border border-base-content/10 p-3 flex flex-col gap-2">
						<span class="text-xs font-medium text-base-content/85">Linked Slack Channels / Patterns</span>
						{#if projChannels.length > 0}
							<div class="flex flex-wrap gap-1.5">
								{#each projChannels as ch, idx (`${ch.matcher_type}-${ch.value}-${idx}`)}
									<span class="inline-flex items-center gap-1.5 px-2 py-0.5 rounded bg-base-300/70 text-xs font-mono">
										<span class="text-base-content/45">{ch.matcher_type}:</span>
										<span>{ch.value}</span>
										<button
											type="button"
											class="text-base-content/45 hover:text-error cursor-pointer"
											onclick={() => removeProjectChannel(idx)}
											aria-label="Remove channel"
										>
											<X class="w-3 h-3" />
										</button>
									</span>
								{/each}
							</div>
						{/if}
						<div class="flex items-center gap-1.5">
							<select class="select select-xs select-bordered text-xs" bind:value={newChType}>
								<option value="pattern">pattern</option>
								<option value="name">name</option>
								<option value="id">id</option>
							</select>
							<input
								type="text"
								class="input input-xs input-bordered font-mono flex-1 text-xs"
								bind:value={newChValue}
								placeholder="#*prowler* or #deal-acme or C0123456"
								onkeydown={(e) => {
									if (e.key === 'Enter') {
										e.preventDefault();
										addProjectChannel();
									}
								}}
							/>
							<button type="button" class="btn btn-xs btn-ghost border border-base-content/15" onclick={addProjectChannel}>
								Add
							</button>
						</div>
					</div>

					<div class="grid grid-cols-1 sm:grid-cols-2 gap-3">
						<label class="flex flex-col gap-1">
							<span class="text-xs font-medium text-base-content/80">Key Contacts</span>
							<input
								type="text"
								class="input input-xs input-bordered text-xs"
								bind:value={projContactsText}
								placeholder="Comma-separated names"
							/>
						</label>
						<label class="flex flex-col gap-1">
							<span class="text-xs font-medium text-base-content/80">Internal Leads</span>
							<input
								type="text"
								class="input input-xs input-bordered text-xs"
								bind:value={projLeadsText}
								placeholder="Comma-separated names"
							/>
						</label>
					</div>

					<label class="flex flex-col gap-1">
						<span class="text-xs font-medium text-base-content/80">Notes</span>
						<input
							type="text"
							class="input input-xs input-bordered text-xs"
							bind:value={projNotes}
							placeholder="Optional context for the briefing agent"
						/>
					</label>

					<div class="flex justify-end gap-2 pt-1">
						{#if editProjId !== null}
							<button type="button" class="btn btn-ghost btn-xs" onclick={resetProjectForm}>
								Cancel
							</button>
						{/if}
						<button type="submit" class="btn btn-primary btn-sm gap-1.5" disabled={saving}>
							<Save class="w-3.5 h-3.5" />
							<span>{saving ? 'Saving…' : editProjId !== null ? 'Update' : 'Create'}</span>
						</button>
					</div>
				</form>
			</section>
		</div>
	{:else if activeTab === 'slack'}
		<!-- TAB 2: VIP SLACK CHANNELS -->
		<div class="flex-1 min-h-0 grid grid-cols-1 lg:grid-cols-12 gap-4 py-4 overflow-hidden">
			<section class="lg:col-span-5 flex flex-col min-h-0 border border-base-content/10 rounded-xl bg-base-200/30 overflow-hidden">
				<div class="shrink-0 px-3.5 py-2.5 border-b border-base-content/10 flex items-center justify-between text-xs">
					<span class="font-semibold text-base-content/85">
						Standing Slack Rules ({cfg?.vip_slack_channels.length ?? 0})
					</span>
					<button type="button" class="btn btn-xs btn-primary gap-1" onclick={resetVipForm}>
						<Plus class="w-3 h-3" />
						<span>New</span>
					</button>
				</div>

				<div class="flex-1 min-h-0 overflow-y-auto overscroll-contain p-2.5 flex flex-col gap-1.5">
					{#each cfg?.vip_slack_channels ?? [] as v (v.id)}
						{@const selected = editVipId === v.id}
						<!-- svelte-ignore a11y_no_static_element_interactions -->
						<div
							role="button"
							tabindex="0"
							class="rounded-lg border px-3 py-2 flex flex-col gap-1 cursor-pointer transition-colors {selected
								? 'bg-primary/12 border-primary/45'
								: 'bg-base-200/50 border-base-content/10 hover:bg-base-200/80'} {!v.active
								? 'opacity-55'
								: ''}"
							onclick={() => loadVipIntoForm(v)}
							onkeydown={(e) => {
								if (e.key === 'Enter' || e.key === ' ') {
									e.preventDefault();
									loadVipIntoForm(v);
								}
							}}
						>
							<div class="flex items-center justify-between gap-2">
								<span class="text-xs font-mono font-semibold text-base-content/95 truncate">
									{v.matcher_value}
								</span>
								<div class="flex items-center gap-1 shrink-0">
									<span class="badge badge-xs font-mono badge-ghost">{v.priority}</span>
									<button
										type="button"
										class="btn btn-ghost btn-xs h-5 min-h-0 px-1 {v.active
											? 'text-success'
											: 'text-base-content/40'}"
										onclick={(e) => {
											e.stopPropagation();
											void toggleVipActive(v);
										}}
										aria-label={v.active ? 'Pause channel' : 'Activate channel'}
									>
										{#if v.active}
											<Pause class="w-3 h-3" />
										{:else}
											<Play class="w-3 h-3" />
										{/if}
									</button>
								</div>
							</div>
							<div class="text-[11px] text-base-content/55 truncate">
								{v.matcher_type}{#if v.project_slug} · project:{v.project_slug}{/if}{#if v.description} · {v.description}{/if}
							</div>
						</div>
					{/each}
				</div>
			</section>

			<section class="lg:col-span-7 flex flex-col min-h-0 border border-base-content/10 rounded-xl bg-base-200/30 overflow-hidden">
				<div class="shrink-0 px-4 py-2.5 border-b border-base-content/10 flex items-center justify-between text-xs">
					<span class="font-semibold text-base-content/85">
						{editVipId !== null ? `Edit VIP Rule #${editVipId}` : 'New VIP Slack Channel / Pattern'}
					</span>
					{#if editVipId !== null}
						{@const cur = cfg?.vip_slack_channels.find((x) => x.id === editVipId)}
						{#if cur}
							<button
								type="button"
								class="btn btn-ghost btn-xs text-error gap-1"
								onclick={() => void handleDeleteVip(cur)}
							>
								<Trash2 class="w-3 h-3" />
								<span>Delete</span>
							</button>
						{/if}
					{/if}
				</div>

				<form class="p-4 flex flex-col gap-3 overflow-y-auto overscroll-contain" onsubmit={saveVip}>
					<div class="grid grid-cols-1 sm:grid-cols-3 gap-3">
						<label class="flex flex-col gap-1">
							<span class="text-xs font-medium text-base-content/80">Matcher Type</span>
							<select class="select select-sm select-bordered text-xs" bind:value={vipType}>
								<option value="pattern">Glob Pattern</option>
								<option value="name">Exact Name</option>
								<option value="id">Channel ID</option>
							</select>
						</label>
						<label class="flex flex-col gap-1 sm:col-span-2">
							<span class="text-xs font-medium text-base-content/80">Channel / Pattern *</span>
							<input
								type="text"
								required
								class="input input-sm input-bordered font-mono text-xs"
								bind:value={vipValue}
								placeholder="#*corpdev* or #exec-team or C0123456"
							/>
						</label>
					</div>

					<div class="grid grid-cols-1 sm:grid-cols-3 gap-3 items-end">
						<label class="flex flex-col gap-1">
							<span class="text-xs font-medium text-base-content/80">Priority</span>
							<select class="select select-sm select-bordered text-xs" bind:value={vipPriority}>
								<option value="critical">Critical</option>
								<option value="high">High</option>
								<option value="normal">Normal</option>
								<option value="low">Low</option>
							</select>
						</label>
						<label class="flex flex-col gap-1">
							<span class="text-xs font-medium text-base-content/80">Linked Project</span>
							<select class="select select-sm select-bordered text-xs" bind:value={vipProjectSlug}>
								<option value="">None</option>
								{#each cfg?.projects ?? [] as p (p.id)}
									<option value={p.slug}>{p.name} ({p.slug})</option>
								{/each}
							</select>
						</label>
						<label class="flex items-center gap-2 pb-1.5 cursor-pointer text-xs">
							<input type="checkbox" class="toggle toggle-xs toggle-primary" bind:checked={vipActive} />
							<span>{vipActive ? 'Active' : 'Paused'}</span>
						</label>
					</div>

					<label class="flex flex-col gap-1">
						<span class="text-xs font-medium text-base-content/80">Description</span>
						<input
							type="text"
							class="input input-sm input-bordered text-xs"
							bind:value={vipDesc}
							placeholder="Why this channel is watched"
						/>
					</label>

					<div class="flex justify-end gap-2 pt-1">
						{#if editVipId !== null}
							<button type="button" class="btn btn-ghost btn-xs" onclick={resetVipForm}>
								Cancel
							</button>
						{/if}
						<button type="submit" class="btn btn-primary btn-sm gap-1.5" disabled={saving}>
							<Save class="w-3.5 h-3.5" />
							<span>{saving ? 'Saving…' : editVipId !== null ? 'Update' : 'Add Channel'}</span>
						</button>
					</div>
				</form>
			</section>
		</div>
	{:else}
		<!-- TAB 3: RULES, PROFILE & LOOKBACKS -->
		<form
			class="flex-1 min-h-0 overflow-y-auto overscroll-contain py-4 flex flex-col gap-4 max-w-4xl"
			onsubmit={saveRules}
		>
			<!-- Profile & Lookbacks -->
			<section class="rounded-xl bg-base-200/40 border border-base-content/10 p-4 flex flex-col gap-3">
				<h2 class="text-xs uppercase tracking-wider font-semibold text-base-content/55">
					User Profile &amp; Lookback Windows
				</h2>
				<div class="grid grid-cols-1 sm:grid-cols-3 gap-3">
					<label class="flex flex-col gap-1">
						<span class="text-xs text-base-content/75">Name</span>
						<input type="text" class="input input-xs input-bordered" bind:value={userProfile.name} />
					</label>
					<label class="flex flex-col gap-1">
						<span class="text-xs text-base-content/75">Email</span>
						<input type="text" class="input input-xs input-bordered font-mono" bind:value={userProfile.email} />
					</label>
					<label class="flex flex-col gap-1">
						<span class="text-xs text-base-content/75">Role</span>
						<input type="text" class="input input-xs input-bordered" bind:value={userProfile.role} />
					</label>
				</div>
				<div class="grid grid-cols-2 sm:grid-cols-4 gap-3 pt-1">
					<label class="flex flex-col gap-1">
						<span class="text-xs text-base-content/75">Email lookback (h)</span>
						<input type="number" min="1" class="input input-xs input-bordered font-mono" bind:value={schedule.email_lookback_hours} />
					</label>
					<label class="flex flex-col gap-1">
						<span class="text-xs text-base-content/75">Slack lookback (h)</span>
						<input type="number" min="1" class="input input-xs input-bordered font-mono" bind:value={schedule.slack_lookback_hours} />
					</label>
					<label class="flex flex-col gap-1">
						<span class="text-xs text-base-content/75">Intel lookback (d)</span>
						<input type="number" min="1" class="input input-xs input-bordered font-mono" bind:value={schedule.intelligence_lookback_days} />
					</label>
					<label class="flex flex-col gap-1">
						<span class="text-xs text-base-content/75">Morning time</span>
						<input type="text" class="input input-xs input-bordered font-mono" bind:value={schedule.morning_generation_time} />
					</label>
				</div>
			</section>

			<!-- Calendar Classification -->
			<section class="rounded-xl bg-base-200/40 border border-base-content/10 p-4 flex flex-col gap-3">
				<h2 class="text-xs uppercase tracking-wider font-semibold text-base-content/55">
					Calendar Classification (one per line or comma-separated)
				</h2>
				<div class="grid grid-cols-1 sm:grid-cols-3 gap-3">
					<label class="flex flex-col gap-1">
						<span class="text-xs text-base-content/75">Personal Block Keywords</span>
						<textarea class="textarea textarea-bordered text-xs font-mono min-h-[5rem]" bind:value={personalKwText}></textarea>
					</label>
					<label class="flex flex-col gap-1">
						<span class="text-xs text-base-content/75">External Indicator Domains</span>
						<textarea class="textarea textarea-bordered text-xs font-mono min-h-[5rem]" bind:value={extDomainsText}></textarea>
					</label>
					<label class="flex flex-col gap-1">
						<span class="text-xs text-base-content/75">High-Priority Attendees</span>
						<textarea class="textarea textarea-bordered text-xs font-mono min-h-[5rem]" bind:value={hiPriAttendeesText}></textarea>
					</label>
				</div>
			</section>

			<!-- Email Auto-File Patterns -->
			<section class="rounded-xl bg-base-200/40 border border-base-content/10 p-4 flex flex-col gap-2.5">
				<h2 class="text-xs uppercase tracking-wider font-semibold text-base-content/55">
					Email Auto-File / Noise Patterns ({emailPatterns.length})
				</h2>
				<div class="flex flex-wrap gap-1.5">
					{#each emailPatterns as ep, idx (`${ep.pattern}-${idx}`)}
						<span class="inline-flex items-center gap-1.5 px-2 py-0.5 rounded bg-base-300/60 text-xs font-mono">
							<span>{ep.pattern}</span>
							<span class="text-base-content/45">({ep.category})</span>
							<button
								type="button"
								class="text-base-content/45 hover:text-error cursor-pointer"
								onclick={() => removeEmailPattern(idx)}
								aria-label="Remove pattern"
							>
								<X class="w-3 h-3" />
							</button>
						</span>
					{/each}
				</div>
				<div class="flex items-center gap-2">
					<input
						type="text"
						class="input input-xs input-bordered font-mono flex-1"
						bind:value={newEmailPat}
						placeholder="Sender or subject pattern (e.g. noreply@github.com)"
					/>
					<input
						type="text"
						class="input input-xs input-bordered font-mono w-32"
						bind:value={newEmailCat}
						placeholder="category"
					/>
					<button type="button" class="btn btn-xs btn-ghost border border-base-content/15" onclick={addEmailPattern}>
						Add
					</button>
				</div>
			</section>

			<div class="flex justify-end">
				<button type="submit" class="btn btn-primary btn-sm gap-1.5" disabled={saving}>
					<Save class="w-3.5 h-3.5" />
					<span>{saving ? 'Saving…' : 'Save Rules & Lookbacks'}</span>
				</button>
			</div>
		</form>
	{/if}
</div>
