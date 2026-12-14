<script lang="ts">
	import {
		ArrowDown,
		ArrowLeft,
		ArrowUp,
		CheckCircle2,
		Database,
		FileText,
		Hash,
		HelpCircle,
		Pause,
		Play,
		Plus,
		Radar,
		Save,
		SlidersHorizontal,
		Tag,
		Trash2,
		Upload,
		X
	} from 'lucide-svelte';
	import { getSettingsStore } from '$lib/stores/settings.svelte';
	import { isTauri } from '$lib/services/tauri';
	import * as v2Service from '$lib/services/dashboardV2';
	import { resolveDisplayTimeZone } from '$lib/dashboard/timezone';
	import V2AnswersManager from '$lib/components/dashboard/v2/V2AnswersManager.svelte';
	import V2TagsManager from '$lib/components/dashboard/v2/V2TagsManager.svelte';
	import type {
		BriefingScheduleConfigV2,
		CalendarClassificationConfigV2,
		EmailAutoFilePatternV2,
		HarnessConfigV2,
		IntelSearchCategoryConfigV2,
		SlackMatcherV2,
		TrackedTopicRecordV2,
		UserProfileConfigV2,
		VipSlackChannelV2
	} from '$lib/types/dashboardV2';

	type SetupTab = 'watchlist' | 'slack' | 'rules' | 'tags' | 'answers';
	type KindFilter = 'all' | 'deal' | 'project' | 'topic';

	const settings = getSettingsStore();
	const inTauri = isTauri();
	const dbPath = $derived(settings.current.db_path || '~/.yarvis/yarvis.db');
	const docsDir = $derived(settings.current.managed_docs_dir || '~/.yarvis/docs');
	const displayTz = $derived(
		resolveDisplayTimeZone(settings.current.timezone_mode, settings.current.pinned_timezone)
	);

	let backHref = $state('/dashboard');
	let backLabel = $state('Dashboard');

	let activeTab = $state<SetupTab>('watchlist');
	let cfg = $state<HarnessConfigV2 | null>(null);
	let loading = $state(false);
	let saving = $state(false);
	let error = $state<string | null>(null);
	let statusMsg = $state<string | null>(null);

	// YAML import state
	let importOpen = $state(false);
	let yamlPath = $state('~/claude-chats/src/daily/briefing_config.yaml');
	let importing = $state(false);

	const CATPPUCCIN_SWATCHES = [
		'#8aadf4',
		'#a6da95',
		'#eed49f',
		'#f5a97f',
		'#ed8796',
		'#c6a0f6',
		'#8bd5ca',
		'#f5bde6',
		'#91d7e3'
	];

	// ── Tab 1: Unified Watchlist (Deals, Projects & Topics) ──────────────────
	let kindFilter = $state<KindFilter>('all');
	let summarizedOnly = $state(false);
	let watchSearch = $state('');
	let editId = $state<number | null>(null);
	let title = $state('');
	let slug = $state('');
	let slugTouched = $state(false);
	let kind = $state<'deal' | 'project' | 'topic'>('project');
	let stage = $state('');
	let tagColor = $state('');
	let description = $state('');
	let searchGuidance = $state('');
	let keywordsText = $state('');
	let slackChannels = $state<SlackMatcherV2[]>([]);
	let newChType = $state<'pattern' | 'name' | 'id'>('pattern');
	let newChValue = $state('');
	let contactsText = $state('');
	let leadsText = $state('');
	let showInLens = $state(true);
	let active = $state(true);

	// Living Brief opt-in fields
	let generateBrief = $state(false);
	let cadence = $state<'every_run' | 'daily' | 'weekly' | 'on_demand'>('daily');
	let trackingPrompt = $state('');
	let srcSlack = $state(true);
	let srcEmail = $state(true);
	let srcCalendar = $state(true);
	let srcWeb = $state(true);
	let srcNotes = $state('');
	let docOwnership = $state<'managed' | 'external'>('managed');
	let docPathOverride = $state('');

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
		timezone: '',
		slack_user_id: ''
	});
	let schedule = $state<BriefingScheduleConfigV2>({
		morning_generation_time: '07:00',
		intraday_updates: true,
		email_lookback_hours: 24,
		slack_lookback_hours: 24,
		vip_slack_lookback_days: 4,
		slack_carryover_max_days: 14,
		intelligence_lookback_days: 3
	});
	let personalKwText = $state('');
	let extDomainsText = $state('');
	let hiPriAttendeesText = $state('');
	let emailPatterns = $state<EmailAutoFilePatternV2[]>([]);
	let newEmailPat = $state('');
	let newEmailCat = $state('automated');
	let intelCategories = $state<IntelSearchCategoryConfigV2[]>([]);

	const effectiveVipSlackHours = $derived(
		Math.max(
			Math.min(30, Math.max(1, schedule.vip_slack_lookback_days || 4)) * 24,
			Math.min(2160, Math.max(1, schedule.slack_lookback_hours || 24))
		)
	);
	const effectiveCarryoverHours = $derived(
		Math.max(
			Math.min(90, Math.max(1, schedule.slack_carryover_max_days || 14)) * 24,
			effectiveVipSlackHours
		)
	);
	const vipExpanded = $derived(
		effectiveVipSlackHours > Math.min(30, Math.max(1, schedule.vip_slack_lookback_days || 4)) * 24
	);
	const carryoverExpanded = $derived(
		effectiveCarryoverHours > Math.min(90, Math.max(1, schedule.slack_carryover_max_days || 14)) * 24
	);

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
		userProfile = { ...c.user_profile, slack_user_id: c.user_profile.slack_user_id ?? '' };
		schedule = {
			...c.briefing_schedule,
			vip_slack_lookback_days: c.briefing_schedule.vip_slack_lookback_days ?? 4,
			slack_carryover_max_days: c.briefing_schedule.slack_carryover_max_days ?? 14
		};
		personalKwText = c.calendar_classification.personal_block_keywords.join('\n');
		extDomainsText = c.calendar_classification.external_indicator_domains.join('\n');
		hiPriAttendeesText = c.calendar_classification.high_priority_attendees.join('\n');
		emailPatterns = c.email_auto_file_patterns.map((p) => ({ ...p }));
		intelCategories = c.intel_search_categories.map((cat) => ({
			...cat,
			search_terms: [...cat.search_terms]
		}));
	}

	let urlHandled = false;

	async function loadConfig() {
		if (!inTauri || !settings.loaded) return;
		loading = true;
		error = null;
		try {
			const res = await v2Service.getHarnessConfig(dbPath, docsDir, false);
			cfg = res;
			syncRulesFromConfig(res);

			if (!urlHandled) {
				urlHandled = true;
				const params = new URLSearchParams(window.location.search);
				const fromParam = params.get('from');
				if (fromParam === 'settings') {
					backHref = '/settings';
					backLabel = 'Settings';
				} else if (fromParam === 'research') {
					backHref = '/dashboard#research';
					backLabel = 'Research';
				} else if (fromParam === 'dashboard') {
					backHref = '/dashboard';
					backLabel = 'Dashboard';
				} else if (document.referrer) {
					try {
						const refPath = new URL(document.referrer).pathname;
						if (refPath.startsWith('/settings')) {
							backHref = '/settings';
							backLabel = 'Settings';
						}
					} catch {
						// ignore invalid referrer
					}
				}
				const tabParam = params.get('tab');
				if (
					tabParam === 'watchlist' ||
					tabParam === 'slack' ||
					tabParam === 'rules' ||
					tabParam === 'tags' ||
					tabParam === 'answers'
				) {
					activeTab = tabParam;
				}
				const f = params.get('filter');
				if (f === 'briefs' || f === 'summarized') {
					summarizedOnly = true;
				} else if (f === 'deal' || f === 'project' || f === 'topic') {
					kindFilter = f;
				}
				const editParam = Number(params.get('edit'));
				if (Number.isFinite(editParam) && editParam > 0) {
					const found = res.watchlist.find((w) => w.id === editParam);
					if (found) loadItemIntoForm(found);
				}
			}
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

	// ── Watchlist item form helpers ──────────────────────────────────────────
	function resetItemForm(defaultBrief = false) {
		editId = null;
		title = '';
		slug = '';
		slugTouched = false;
		kind = defaultBrief ? 'topic' : 'project';
		stage = '';
		tagColor = '';
		description = '';
		searchGuidance = '';
		keywordsText = '';
		slackChannels = [];
		newChType = 'pattern';
		newChValue = '';
		contactsText = '';
		leadsText = '';
		showInLens = true;
		active = true;
		generateBrief = defaultBrief;
		cadence = 'daily';
		trackingPrompt = '';
		srcSlack = true;
		srcEmail = true;
		srcCalendar = true;
		srcWeb = true;
		srcNotes = '';
		docOwnership = 'managed';
		docPathOverride = '';
		error = null;
	}

	function loadItemIntoForm(item: TrackedTopicRecordV2) {
		editId = item.id;
		title = item.title;
		slug = item.slug;
		slugTouched = true;
		kind = (item.kind as typeof kind) || 'topic';
		stage = item.stage ?? '';
		tagColor = item.tag?.color ?? '';
		description = item.description;
		searchGuidance = item.search_guidance ?? '';
		keywordsText = item.keywords.join(', ');
		slackChannels = item.slack_channels.map((c) => ({ ...c }));
		contactsText = item.key_contacts.join(', ');
		leadsText = item.internal_leads.join(', ');
		showInLens = item.show_in_lens;
		active = item.active;
		generateBrief = item.generate_brief;
		cadence = (item.cadence as typeof cadence) || 'daily';
		trackingPrompt = item.tracking_prompt;
		docOwnership = item.doc_ownership === 'external' ? 'external' : 'managed';
		docPathOverride = item.doc_path_override ?? '';
		try {
			const parsed = JSON.parse(item.sources_json || '{}');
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

	function addChannel() {
		const val = newChValue.trim();
		if (!val) return;
		slackChannels = [...slackChannels, { matcher_type: newChType, value: val }];
		newChValue = '';
	}

	function removeChannel(idx: number) {
		slackChannels = slackChannels.filter((_, i) => i !== idx);
	}

	async function saveWatchlistItem(e: SubmitEvent) {
		e.preventDefault();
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
				id: editId,
				slug: slug.trim() || null,
				title: title.trim(),
				kind,
				stage: stage.trim() || null,
				description: description.trim(),
				search_guidance: searchGuidance.trim(),
				keywords: splitList(keywordsText),
				slack_channels: slackChannels,
				key_contacts: splitList(contactsText),
				internal_leads: splitList(leadsText),
				show_in_lens: showInLens,
				generate_brief: generateBrief,
				color: tagColor,
				tracking_prompt: trackingPrompt.trim(),
				sources_json: sourcesJson,
				cadence,
				active,
				doc_ownership: docOwnership,
				doc_path_override: docOwnership === 'external' ? docPathOverride.trim() : null
			});
			await loadConfig();
			loadItemIntoForm(saved);
			statusMsg = `Saved ${saved.kind} “${saved.title}”${saved.generate_brief ? ' (scheduled summary enabled)' : ' (tags & Slack routing only)'}.`;
		} catch (err) {
			error = String(err);
		} finally {
			saving = false;
		}
	}

	async function toggleItemActive(item: TrackedTopicRecordV2) {
		try {
			await v2Service.setTopicActive(dbPath, docsDir, item.id, !item.active);
			await loadConfig();
			if (editId === item.id) active = !item.active;
		} catch (err) {
			error = String(err);
		}
	}

	async function moveWatchlistItem(item: TrackedTopicRecordV2, delta: -1 | 1) {
		const full = cfg?.watchlist;
		if (!full) return;
		const idx = full.findIndex((w) => w.id === item.id);
		const target = idx + delta;
		if (idx < 0 || target < 0 || target >= full.length) return;
		const next = [...full];
		const [moved] = next.splice(idx, 1);
		next.splice(target, 0, moved);
		cfg = { ...cfg!, watchlist: next };
		try {
			await v2Service.reorderTopics(
				dbPath,
				next.map((w) => w.id)
			);
		} catch (err) {
			error = String(err);
			await loadConfig();
		}
	}

	async function handleDeleteItem(item: TrackedTopicRecordV2) {
		try {
			await v2Service.deleteTopic(dbPath, item.id);
			if (editId === item.id) resetItemForm();
			await loadConfig();
			statusMsg = `Deleted “${item.title}”.`;
		} catch (err) {
			error = String(err);
		}
	}

	const filteredWatchlist = $derived.by(() => {
		const list = cfg?.watchlist ?? [];
		const q = watchSearch.trim().toLowerCase();
		return list.filter((w) => {
			if (summarizedOnly && !w.generate_brief) return false;
			if (kindFilter !== 'all' && w.kind !== kindFilter) {
				return false;
			}
			if (!q) return true;
			return (
				w.title.toLowerCase().includes(q) ||
				w.slug.toLowerCase().includes(q) ||
				w.keywords.some((k) => k.toLowerCase().includes(q))
			);
		});
	});

	const summarizedCount = $derived(
		(cfg?.watchlist ?? []).filter((w) => w.generate_brief && w.active).length
	);

	const managedPreviewPath = $derived(
		`${docsDir.replace(/\/$/, '')}/topics/${slug || slugify(title) || 'my-topic'}.md`
	);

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

	function fmtHoursSpan(hours: number): string {
		if (!Number.isFinite(hours) || hours <= 0) return '0h';
		if (hours < 24) return `${hours}h`;
		const days = hours / 24;
		return Number.isInteger(days) ? `${hours}h (${days}d)` : `${hours}h (${days.toFixed(1)}d)`;
	}

	function cutoffDateForHours(hours: number): string {
		const dt = new Date(Date.now() - Math.max(0, hours) * 3_600_000);
		return dt.toISOString().slice(0, 10);
	}

	function cutoffDateForDays(days: number): string {
		const dt = new Date(Date.now() - Math.max(0, days) * 86_400_000);
		return dt.toISOString().slice(0, 10);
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
			const updated = await v2Service.saveHarnessRules(dbPath, docsDir, {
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
			const rep = await v2Service.importConfigYaml(dbPath, docsDir, yamlPath.trim());
			await loadConfig();
			importOpen = false;
			statusMsg = `Imported YAML: ${rep.watchlist_imported} watchlist items, ${rep.vip_channels_imported} VIP Slack rules, ${rep.intel_categories_imported} intel categories, ${rep.email_patterns_imported} email patterns.`;
		} catch (err) {
			error = String(err);
		} finally {
			importing = false;
		}
	}
</script>

<div class="h-[calc(100vh-6rem)] flex flex-col px-4 w-full">
	<!-- Header -->
	<header class="shrink-0 flex items-center justify-between gap-3 py-3 border-b border-base-content/10 flex-wrap">
		<div class="flex items-center gap-3">
			<a
				href={backHref}
				class="btn btn-xs btn-ghost border border-base-content/15 gap-1 text-base-content/75"
			>
				<ArrowLeft class="w-3.5 h-3.5" />
				<span>{backLabel}</span>
			</a>
			<div>
				<h1 class="text-sm font-semibold text-base-content flex items-center gap-1.5">
					<SlidersHorizontal class="w-4 h-4 text-primary" />
					<span>Briefing Setup</span>
				</h1>
				<p class="text-xs text-base-content/50">
					One unified Watchlist for Deals, Projects &amp; Topics — plus VIP Slack rules &amp;
					lookbacks served live by <code>yarvis mcp</code>.
				</p>
			</div>
		</div>

		<button
			type="button"
			class="btn btn-xs btn-ghost border border-base-content/15 gap-1 text-base-content/75"
			onclick={() => (importOpen = !importOpen)}
		>
			<Upload class="w-3.5 h-3.5" />
			<span>Import YAML</span>
		</button>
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
			class="flex items-center gap-1.5 px-3 py-2 text-xs font-medium border-b-2 cursor-pointer transition-colors {activeTab === 'watchlist'
				? 'border-primary text-primary'
				: 'border-transparent text-base-content/60 hover:text-base-content'}"
			onclick={() => (activeTab = 'watchlist')}
		>
			<Radar class="w-3.5 h-3.5" />
			<span>Watchlist ({cfg?.watchlist.length ?? 0} · {summarizedCount} summarized)</span>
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
		<button
			type="button"
			class="flex items-center gap-1.5 px-3 py-2 text-xs font-medium border-b-2 cursor-pointer transition-colors {activeTab === 'tags'
				? 'border-primary text-primary'
				: 'border-transparent text-base-content/60 hover:text-base-content'}"
			onclick={() => (activeTab = 'tags')}
		>
			<Tag class="w-3.5 h-3.5" />
			<span>Tags</span>
		</button>
		<button
			type="button"
			class="flex items-center gap-1.5 px-3 py-2 text-xs font-medium border-b-2 cursor-pointer transition-colors {activeTab === 'answers'
				? 'border-primary text-primary'
				: 'border-transparent text-base-content/60 hover:text-base-content'}"
			onclick={() => (activeTab = 'answers')}
		>
			<HelpCircle class="w-3.5 h-3.5" />
			<span>Answers</span>
		</button>
		<a
			href="/settings#maintenance"
			class="ml-auto flex items-center gap-1.5 px-3 py-2 text-xs font-medium text-base-content/50 hover:text-primary transition-colors no-underline"
			title="Database backup, restore & resets live in general Yarvis Settings"
		>
			<Database class="w-3.5 h-3.5" />
			<span>DB &amp; Backup → Settings</span>
		</a>
	</nav>

	{#if !inTauri}
		<div class="my-6 rounded-xl bg-base-200/50 border border-base-content/10 p-5 text-xs text-base-content/65">
			Run <code>mise run dev</code> to manage Briefing Setup in SQLite.
		</div>
	{:else if activeTab === 'watchlist'}
		<!-- TAB 1: UNIFIED WATCHLIST (DEALS, PROJECTS & TOPICS) -->
		<div class="flex-1 min-h-0 grid grid-cols-1 lg:grid-cols-12 gap-4 py-4 overflow-hidden">
			<!-- List -->
			<section class="lg:col-span-5 flex flex-col min-h-0 border border-base-content/10 rounded-xl bg-base-200/30 overflow-hidden">
				<div class="shrink-0 p-2.5 border-b border-base-content/10 flex flex-col gap-2">
					<div class="flex items-center justify-between gap-2 flex-wrap">
						<div class="join">
							<button
								type="button"
								class="btn btn-xs join-item {kindFilter === 'all' ? 'btn-neutral' : 'btn-ghost'}"
								onclick={() => (kindFilter = 'all')}
							>
								All
							</button>
							<button
								type="button"
								class="btn btn-xs join-item {kindFilter === 'deal' ? 'btn-neutral' : 'btn-ghost'}"
								onclick={() => (kindFilter = 'deal')}
							>
								Deals
							</button>
							<button
								type="button"
								class="btn btn-xs join-item {kindFilter === 'project' ? 'btn-neutral' : 'btn-ghost'}"
								onclick={() => (kindFilter = 'project')}
							>
								Projects
							</button>
							<button
								type="button"
								class="btn btn-xs join-item {kindFilter === 'topic' ? 'btn-neutral' : 'btn-ghost'}"
								onclick={() => (kindFilter = 'topic')}
							>
								Topics
							</button>
						</div>

						<button
							type="button"
							class="btn btn-xs btn-primary gap-1"
							onclick={() => resetItemForm(summarizedOnly || kindFilter === 'topic')}
						>
							<Plus class="w-3 h-3" />
							<span>New</span>
						</button>
					</div>
					<div class="flex items-center gap-2">
						<input
							type="text"
							class="input input-xs input-bordered flex-1 text-xs"
							bind:value={watchSearch}
							placeholder="Filter by name, slug, or keyword…"
						/>
						<label
							class="flex items-center gap-1.5 text-[11px] text-base-content/70 cursor-pointer select-none shrink-0"
							title="Show only items with scheduled LLM summary & rolling .md enabled"
						>
							<input
								type="checkbox"
								class="checkbox checkbox-xs checkbox-primary"
								bind:checked={summarizedOnly}
							/>
							<span>Summarized ({summarizedCount})</span>
						</label>
					</div>
				</div>

				<div class="flex-1 min-h-0 overflow-y-auto overscroll-contain p-2.5 flex flex-col gap-1.5">
					{#if loading && !cfg}
						<div class="py-8 text-center text-xs text-base-content/50">Loading…</div>
					{:else if filteredWatchlist.length === 0}
						<div class="py-8 text-center text-xs text-base-content/50 flex flex-col items-center gap-2">
							<span>No watchlist items match.</span>
							<button
								type="button"
								class="btn btn-xs btn-ghost text-primary"
								onclick={() => (importOpen = true)}
							>
								Import from briefing_config.yaml
							</button>
						</div>
					{:else}
						{#each filteredWatchlist as w (w.id)}
							{@const selected = editId === w.id}
							<!-- svelte-ignore a11y_no_static_element_interactions -->
							<div
								role="button"
								tabindex="0"
								class="rounded-lg border px-3 py-2 flex flex-col gap-1 cursor-pointer transition-colors {selected
									? 'bg-primary/12 border-primary/45'
									: 'bg-base-200/50 border-base-content/10 hover:bg-base-200/80'} {!w.active
									? 'opacity-55'
									: ''}"
								onclick={() => loadItemIntoForm(w)}
								onkeydown={(e) => {
									if (e.key === 'Enter' || e.key === ' ') {
										e.preventDefault();
										loadItemIntoForm(w);
									}
								}}
							>
								<div class="flex items-start justify-between gap-2">
									<div class="min-w-0">
										<div class="flex items-center gap-1.5">
											{#if w.tag?.color}
												<span
													class="w-2 h-2 rounded-full shrink-0"
													style:background-color={w.tag.color}
												></span>
											{/if}
											<span class="text-xs font-semibold text-base-content/95 truncate">
												{w.title}
											</span>
											{#if w.generate_brief}
												<span
													class="badge badge-xs badge-primary badge-soft font-mono shrink-0"
													title="Scheduled LLM summary & rolling .md enabled"
												>
													summary
												</span>
											{/if}
										</div>
										<div class="text-[11px] font-mono text-base-content/45 truncate">
											{w.kind}:{w.slug}{#if w.stage} · {w.stage}{/if}
										</div>
									</div>

									<div class="flex items-center gap-0.5 shrink-0">
										<button
											type="button"
											class="btn btn-ghost btn-xs h-5 min-h-0 px-1 text-base-content/45 hover:text-base-content"
											onclick={(e) => {
												e.stopPropagation();
												void moveWatchlistItem(w, -1);
											}}
											title="Move up"
											aria-label="Move item up"
										>
											<ArrowUp class="w-3 h-3" />
										</button>
										<button
											type="button"
											class="btn btn-ghost btn-xs h-5 min-h-0 px-1 text-base-content/45 hover:text-base-content"
											onclick={(e) => {
												e.stopPropagation();
												void moveWatchlistItem(w, 1);
											}}
											title="Move down"
											aria-label="Move item down"
										>
											<ArrowDown class="w-3 h-3" />
										</button>
										<button
											type="button"
											class="btn btn-ghost btn-xs h-5 min-h-0 px-1 {w.active
												? 'text-success'
												: 'text-base-content/40'}"
											onclick={(e) => {
												e.stopPropagation();
												void toggleItemActive(w);
											}}
											title={w.active ? 'Pause' : 'Activate'}
											aria-label={w.active ? 'Pause item' : 'Activate item'}
										>
											{#if w.active}
												<Pause class="w-3 h-3" />
											{:else}
												<Play class="w-3 h-3" />
											{/if}
										</button>
									</div>
								</div>

								<div class="flex items-center justify-between gap-2 text-[11px] font-mono text-base-content/50">
									<span>{w.keywords.length} kw · {w.slack_channels.length} slack</span>
									{#if w.generate_brief}
										<span>{w.cadence} · {w.update_count} upd</span>
									{:else}
										<span class="opacity-65">tags only</span>
									{/if}
								</div>
							</div>
						{/each}
					{/if}
				</div>
			</section>

			<!-- Unified Watchlist Editor -->
			<section class="lg:col-span-7 flex flex-col min-h-0 border border-base-content/10 rounded-xl bg-base-200/30 overflow-hidden">
				<div class="shrink-0 px-4 py-2.5 border-b border-base-content/10 flex items-center justify-between text-xs">
					<span class="font-semibold text-base-content/85">
						{editId !== null ? `Edit Watchlist Item #${editId}` : 'New Watchlist Item'}
					</span>
					{#if editId !== null}
						{@const cur = cfg?.watchlist.find((x) => x.id === editId)}
						{#if cur}
							<button
								type="button"
								class="btn btn-ghost btn-xs text-error gap-1"
								onclick={() => void handleDeleteItem(cur)}
							>
								<Trash2 class="w-3 h-3" />
								<span>Delete</span>
							</button>
						{/if}
					{/if}
				</div>

				<form
					class="flex-1 min-h-0 overflow-y-auto overscroll-contain p-4 flex flex-col gap-3.5"
					onsubmit={saveWatchlistItem}
				>
					<!-- Identity -->
					<div class="grid grid-cols-1 sm:grid-cols-2 gap-3">
						<label class="flex flex-col gap-1">
							<span class="text-xs font-medium text-base-content/80">Title / Name *</span>
							<input
								type="text"
								required
								class="input input-sm input-bordered text-xs"
								value={title}
								oninput={(e) => {
									title = e.currentTarget.value;
									if (!slugTouched && editId === null) slug = slugify(title);
								}}
								placeholder="e.g. Prowler, AWS re:Invent, EU AI Act"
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
								placeholder="auto-generated"
							/>
						</label>
					</div>

					<div class="grid grid-cols-1 sm:grid-cols-3 gap-3 items-end">
						<label class="flex flex-col gap-1">
							<span class="text-xs font-medium text-base-content/80">Kind</span>
							<select class="select select-sm select-bordered text-xs" bind:value={kind}>
								<option value="deal">Deal (deal: tag)</option>
								<option value="project">Project (topic: tag)</option>
								<option value="topic">Topic (topic: tag)</option>
							</select>
						</label>
						<label class="flex flex-col gap-1">
							<span class="text-xs font-medium text-base-content/80">Stage (optional)</span>
							<input
								type="text"
								class="input input-sm input-bordered text-xs"
								bind:value={stage}
								placeholder="Discovery, Diligence, Active…"
							/>
						</label>
						<div class="flex items-center gap-3 pb-1.5">
							<label class="flex items-center gap-1.5 text-xs cursor-pointer">
								<input type="checkbox" class="toggle toggle-xs toggle-primary" bind:checked={active} />
								<span>Active</span>
							</label>
							<label class="flex items-center gap-1.5 text-xs cursor-pointer">
								<input type="checkbox" class="checkbox checkbox-xs" bind:checked={showInLens} />
								<span>Lens</span>
							</label>
						</div>
					</div>

					<label class="flex flex-col gap-1">
						<span class="text-xs font-medium text-base-content/80">Short Description</span>
						<input
							type="text"
							class="input input-xs input-bordered text-xs"
							bind:value={description}
							placeholder="One-line context shown on cards and in the briefing harness"
						/>
					</label>

					<!-- Linked Tag Color Picker -->
					<div class="flex items-center justify-between gap-3 flex-wrap">
						<div class="flex items-center gap-1.5 flex-wrap">
							<span class="text-xs font-medium text-base-content/75 mr-1">Tag Color:</span>
							{#each CATPPUCCIN_SWATCHES as hex}
								<button
									type="button"
									class="w-4 h-4 rounded-full border cursor-pointer transition-transform {tagColor === hex
										? 'border-base-content scale-115 ring-1 ring-base-content/40'
										: 'border-base-content/20 hover:scale-110'}"
									style:background-color={hex}
									onclick={() => (tagColor = hex)}
									title={hex}
									aria-label="Pick color {hex}"
								></button>
							{/each}
						</div>
						<div class="flex items-center gap-1.5">
							<input
								type="text"
								class="input input-xs input-bordered font-mono w-24 text-xs"
								bind:value={tagColor}
								placeholder="#8aadf4"
							/>
							{#if tagColor}
								<button
									type="button"
									class="btn btn-ghost btn-xs h-5 min-h-0 px-1.5 text-[11px]"
									onclick={() => (tagColor = '')}
								>
									Clear
								</button>
							{/if}
						</div>
					</div>

					<!-- Routing & Ingestion (Keywords + Slack matchers + Contacts) -->
					<div class="rounded-xl bg-base-200/50 border border-base-content/10 p-3 flex flex-col gap-2.5">
						<span class="text-[11px] uppercase tracking-wider font-semibold text-base-content/50">
							Routing &amp; Tag Matching
						</span>

						<label class="flex flex-col gap-1">
							<span class="text-xs font-medium text-base-content/80">
								Keywords (comma or newline — dynamically tags matching Email, Calendar &amp; Slack)
							</span>
							<textarea
								class="textarea textarea-bordered text-xs font-mono min-h-[3.5rem]"
								bind:value={keywordsText}
								placeholder="prowler, cspm, re:invent"
							></textarea>
						</label>

						<label class="flex flex-col gap-1">
							<span class="text-xs font-medium text-base-content/80">
								Search &amp; Agent Guidance (free-form — tells the skill how to find &amp; classify signals)
							</span>
							<textarea
								class="textarea textarea-bordered text-xs leading-relaxed min-h-[4rem]"
								bind:value={searchGuidance}
								placeholder="e.g. Look for stealth codename mentions, prioritize VP Eng threads, ignore automated Jira/GitHub notifications…"
							></textarea>
						</label>

						<div class="flex flex-col gap-1.5">
							<span class="text-xs font-medium text-base-content/80">Linked Slack Channels / Patterns</span>
							{#if slackChannels.length > 0}
								<div class="flex flex-wrap gap-1.5">
									{#each slackChannels as ch, idx (`${ch.matcher_type}-${ch.value}-${idx}`)}
										<span class="inline-flex items-center gap-1.5 px-2 py-0.5 rounded bg-base-300/70 text-xs font-mono">
											<span class="text-base-content/45">{ch.matcher_type}:</span>
											<span>{ch.value}</span>
											<button
												type="button"
												class="text-base-content/45 hover:text-error cursor-pointer"
												onclick={() => removeChannel(idx)}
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
											addChannel();
										}
									}}
								/>
								<button type="button" class="btn btn-xs btn-ghost border border-base-content/15" onclick={addChannel}>
									Add
								</button>
							</div>
						</div>

						<div class="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
							<label class="flex flex-col gap-1">
								<span class="text-xs text-base-content/75">Key Contacts</span>
								<input
									type="text"
									class="input input-xs input-bordered text-xs"
									bind:value={contactsText}
									placeholder="Comma-separated names"
								/>
							</label>
							<label class="flex flex-col gap-1">
								<span class="text-xs text-base-content/75">Internal Leads</span>
								<input
									type="text"
									class="input input-xs input-bordered text-xs"
									bind:value={leadsText}
									placeholder="Comma-separated names"
								/>
							</label>
						</div>
					</div>

					<!-- Living Brief & Executive Delta Toggle -->
					<div
						class="rounded-xl border p-3 flex flex-col gap-3 transition-colors {generateBrief
							? 'bg-primary/8 border-primary/35'
							: 'bg-base-200/40 border-base-content/10'}"
					>
						<label class="flex items-center justify-between gap-3 cursor-pointer select-none">
							<div>
								<div class="text-xs font-semibold text-base-content/95 flex items-center gap-1.5">
									<FileText class="w-3.5 h-3.5 text-primary" />
									<span>Scheduled LLM Summary &amp; Rolling .md</span>
								</div>
								<div class="text-[11px] text-base-content/55">
									When enabled, scheduled runs publish Executive Delta summary cards on the Research
									tab and maintain a rolling Markdown summary file.
								</div>
							</div>
							<input
								type="checkbox"
								class="toggle toggle-sm toggle-primary shrink-0"
								bind:checked={generateBrief}
							/>
						</label>

						{#if generateBrief}
							<div class="flex flex-col gap-3 pt-2 border-t border-base-content/10">
								<div class="grid grid-cols-1 sm:grid-cols-2 gap-3">
									<label class="flex flex-col gap-1">
										<span class="text-xs font-medium text-base-content/80">Update Cadence</span>
										<select class="select select-xs select-bordered text-xs" bind:value={cadence}>
											<option value="every_run">Every run (morning + updates)</option>
											<option value="daily">Daily</option>
											<option value="weekly">Weekly</option>
											<option value="on_demand">On demand only</option>
										</select>
									</label>

									<div class="flex flex-col gap-1">
										<span class="text-xs font-medium text-base-content/80">Rolling .md Storage</span>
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
								</div>

								<label class="flex flex-col gap-1">
									<span class="text-xs font-medium text-base-content/80">
										LLM Tracking Prompt / Focus Instructions
									</span>
									<textarea
										class="textarea textarea-bordered text-xs leading-relaxed min-h-[4.5rem]"
										bind:value={trackingPrompt}
										placeholder="What signals matter, what questions to track, and what noise to ignore…"
									></textarea>
								</label>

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
											<span>Calendar</span>
										</label>
										<label class="flex items-center gap-1.5 cursor-pointer">
											<input type="checkbox" class="checkbox checkbox-xs" bind:checked={srcWeb} />
											<span>Web / News</span>
										</label>
									</div>
									<input
										type="text"
										class="input input-xs input-bordered text-xs"
										bind:value={srcNotes}
										placeholder="Optional source hints (domains, blogs, channels…)"
									/>
								</div>

								{#if docOwnership === 'managed'}
									<div class="text-[11px] font-mono text-base-content/60 break-all">
										Managed file: {managedPreviewPath}
									</div>
								{:else}
									<input
										type="text"
										required
										class="input input-xs input-bordered font-mono text-xs"
										bind:value={docPathOverride}
										placeholder="~/Obsidian/Topics/my-topic.md"
									/>
								{/if}
							</div>
						{/if}
					</div>

					<div class="flex justify-end gap-2 pt-1">
						{#if editId !== null}
							<button type="button" class="btn btn-ghost btn-xs" onclick={() => resetItemForm()}>
								Cancel
							</button>
						{/if}
						<button type="submit" class="btn btn-primary btn-sm gap-1.5" disabled={saving}>
							<Save class="w-3.5 h-3.5" />
							<span>{saving ? 'Saving…' : editId !== null ? 'Update Item' : 'Create Item'}</span>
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
						Org-Wide VIP Slack Rules ({cfg?.vip_slack_channels.length ?? 0})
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
								{v.matcher_type}{#if v.project_slug} · {v.project_slug}{/if}{#if v.description} · {v.description}{/if}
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
							<span class="text-xs font-medium text-base-content/80">Linked Watchlist Item</span>
							<select class="select select-sm select-bordered text-xs" bind:value={vipProjectSlug}>
								<option value="">None (org-wide)</option>
								{#each cfg?.watchlist ?? [] as w (w.id)}
									<option value={w.slug}>{w.title} ({w.kind}:{w.slug})</option>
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
	{:else if activeTab === 'rules'}
		<!-- TAB 3: RULES, PROFILE & LOOKBACKS -->
		<form
			class="flex-1 min-h-0 overflow-y-auto overscroll-contain py-4 flex flex-col gap-4 w-full"
			onsubmit={saveRules}
		>
			<section class="rounded-xl bg-base-200/40 border border-base-content/10 p-4 flex flex-col gap-3">
				<h2 class="text-xs uppercase tracking-wider font-semibold text-base-content/55">
					User Profile &amp; Lookback Windows
				</h2>
				<div class="grid grid-cols-1 sm:grid-cols-4 gap-3">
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
					<label class="flex flex-col gap-1">
						<span class="text-xs text-base-content/75">Slack User ID</span>
						<input
							type="text"
							class="input input-xs input-bordered font-mono"
							placeholder="U01234567"
							bind:value={userProfile.slack_user_id}
						/>
					</label>
				</div>
				<div class="grid grid-cols-1 sm:grid-cols-2 gap-4 pt-2 border-t border-base-content/10">
					<!-- Email lookback slider + free text -->
					<div class="flex flex-col gap-1.5">
						<div class="flex items-center justify-between text-xs">
							<span class="font-medium text-base-content/80">Email lookback</span>
							<span class="font-mono text-[11px] text-primary">
								{fmtHoursSpan(schedule.email_lookback_hours)} · since {cutoffDateForHours(schedule.email_lookback_hours)}
							</span>
						</div>
						<div class="flex items-center gap-2">
							<input
								type="range"
								min="6"
								max="336"
								step="6"
								class="range range-xs range-primary flex-1"
								value={Math.min(336, Math.max(6, schedule.email_lookback_hours))}
								oninput={(e) => (schedule.email_lookback_hours = Number(e.currentTarget.value))}
							/>
							<input
								type="number"
								min="1"
								class="input input-xs input-bordered font-mono w-20 text-xs"
								bind:value={schedule.email_lookback_hours}
								aria-label="Email lookback hours"
							/>
							<span class="font-mono text-[11px] text-base-content/45">h</span>
						</div>
					</div>

					<!-- Slack lookback slider + free text -->
					<div class="flex flex-col gap-1.5">
						<div class="flex items-center justify-between text-xs">
							<span class="font-medium text-base-content/80">Slack lookback</span>
							<span class="font-mono text-[11px] text-primary">
								{fmtHoursSpan(schedule.slack_lookback_hours)} · since {cutoffDateForHours(schedule.slack_lookback_hours)}
							</span>
						</div>
						<div class="flex items-center gap-2">
							<input
								type="range"
								min="6"
								max="336"
								step="6"
								class="range range-xs range-primary flex-1"
								value={Math.min(336, Math.max(6, schedule.slack_lookback_hours))}
								oninput={(e) => (schedule.slack_lookback_hours = Number(e.currentTarget.value))}
							/>
							<input
								type="number"
								min="1"
								class="input input-xs input-bordered font-mono w-20 text-xs"
								bind:value={schedule.slack_lookback_hours}
								aria-label="Slack lookback hours"
							/>
							<span class="font-mono text-[11px] text-base-content/45">h</span>
						</div>
					</div>

					<!-- VIP / Deal Slack rolling lookback -->
					<div class="flex flex-col gap-1.5">
						<div class="flex items-center justify-between text-xs">
							<span class="font-medium text-base-content/80">VIP / Deal Slack lookback</span>
							<span class="font-mono text-[11px] text-primary">
								{fmtHoursSpan(effectiveVipSlackHours)} · since {cutoffDateForHours(effectiveVipSlackHours)}{#if vipExpanded} (expanded to match Slack){/if}
							</span>
						</div>
						<div class="flex items-center gap-2">
							<input
								type="range"
								min="1"
								max="14"
								step="1"
								class="range range-xs range-primary flex-1"
								value={Math.min(14, Math.max(1, schedule.vip_slack_lookback_days))}
								oninput={(e) => {
									const v = Number(e.currentTarget.value);
									schedule.vip_slack_lookback_days = v;
									if (schedule.slack_carryover_max_days < v) {
										schedule.slack_carryover_max_days = v;
									}
								}}
							/>
							<input
								type="number"
								min="1"
								max="30"
								class="input input-xs input-bordered font-mono w-20 text-xs"
								bind:value={schedule.vip_slack_lookback_days}
								onchange={() => {
									if (schedule.slack_carryover_max_days < schedule.vip_slack_lookback_days) {
										schedule.slack_carryover_max_days = schedule.vip_slack_lookback_days;
									}
								}}
								aria-label="VIP Slack lookback days"
							/>
							<span class="font-mono text-[11px] text-base-content/45">d</span>
						</div>
					</div>

					<!-- Unanswered & Saved Slack carryover cap -->
					<div class="flex flex-col gap-1.5">
						<div class="flex items-center justify-between text-xs">
							<span class="font-medium text-base-content/80">Slack unanswered / saved cap</span>
							<span class="font-mono text-[11px] text-primary">
								{fmtHoursSpan(effectiveCarryoverHours)} · since {cutoffDateForHours(effectiveCarryoverHours)}{#if carryoverExpanded} (expanded to match VIP/Slack){/if}
							</span>
						</div>
						<div class="flex items-center gap-2">
							<input
								type="range"
								min="3"
								max="30"
								step="1"
								class="range range-xs range-primary flex-1"
								value={Math.min(30, Math.max(3, schedule.slack_carryover_max_days))}
								oninput={(e) => (schedule.slack_carryover_max_days = Number(e.currentTarget.value))}
							/>
							<input
								type="number"
								min="1"
								max="90"
								class="input input-xs input-bordered font-mono w-20 text-xs"
								bind:value={schedule.slack_carryover_max_days}
								aria-label="Slack carryover max days"
							/>
							<span class="font-mono text-[11px] text-base-content/45">d</span>
						</div>
					</div>

					<!-- Intel lookback slider + free text -->
					<div class="flex flex-col gap-1.5">
						<div class="flex items-center justify-between text-xs">
							<span class="font-medium text-base-content/80">Research / Intel lookback</span>
							<span class="font-mono text-[11px] text-primary">
								{schedule.intelligence_lookback_days}d · since {cutoffDateForDays(schedule.intelligence_lookback_days)}
							</span>
						</div>
						<div class="flex items-center gap-2">
							<input
								type="range"
								min="1"
								max="30"
								step="1"
								class="range range-xs range-primary flex-1"
								value={Math.min(30, Math.max(1, schedule.intelligence_lookback_days))}
								oninput={(e) => (schedule.intelligence_lookback_days = Number(e.currentTarget.value))}
							/>
							<input
								type="number"
								min="1"
								class="input input-xs input-bordered font-mono w-20 text-xs"
								bind:value={schedule.intelligence_lookback_days}
								aria-label="Intel lookback days"
							/>
							<span class="font-mono text-[11px] text-base-content/45">d</span>
						</div>
					</div>

					<!-- Morning time picker -->
					<div class="flex flex-col gap-1.5">
						<span class="text-xs font-medium text-base-content/80">Morning generation time</span>
						<div class="flex items-center gap-2">
							<input
								type="time"
								class="input input-xs input-bordered font-mono w-28 text-xs"
								bind:value={schedule.morning_generation_time}
							/>
							<label class="flex items-center gap-1.5 text-xs text-base-content/75 cursor-pointer select-none">
								<input
									type="checkbox"
									class="checkbox checkbox-xs"
									bind:checked={schedule.intraday_updates}
								/>
								<span>Intraday updates</span>
							</label>
						</div>
					</div>
				</div>
			</section>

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
	{:else if activeTab === 'tags'}
		<!-- TAB 4: TAG MANAGEMENT (HIDE / DELETE / COLOR) -->
		<V2TagsManager
			{dbPath}
			onStatus={(msg) => {
				error = null;
				statusMsg = msg;
			}}
			onError={(err) => {
				statusMsg = null;
				error = err;
			}}
		/>
	{:else if activeTab === 'answers'}
		<!-- TAB 5: LIVE ANSWERS & DECISIONS MANAGER -->
		<V2AnswersManager
			{dbPath}
			displayZone={displayTz.zone}
			onStatus={(msg) => {
				error = null;
				statusMsg = msg;
			}}
			onError={(err) => {
				statusMsg = null;
				error = err;
			}}
		/>
	{/if}
</div>
