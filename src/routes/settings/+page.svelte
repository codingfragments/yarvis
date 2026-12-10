<script lang="ts">
	import { onMount } from 'svelte';
	import { Activity, Cpu, Database, SlidersHorizontal } from 'lucide-svelte';
	import { getSettingsStore } from '$lib/stores/settings.svelte';
	import AppearanceSettings from '$lib/components/settings/AppearanceSettings.svelte';
	import SystemSettings from '$lib/components/settings/SystemSettings.svelte';
	import DashboardSettings from '$lib/components/settings/DashboardSettings.svelte';
	import NotificationsSettings from '$lib/components/settings/NotificationsSettings.svelte';
	import AutoRefreshSettings from '$lib/components/settings/AutoRefreshSettings.svelte';
	import AskTrackersSettings from '$lib/components/settings/AskTrackersSettings.svelte';
	import DatabaseMaintenanceSettings from '$lib/components/settings/DatabaseMaintenanceSettings.svelte';
	import UpdateLogSettings from '$lib/components/settings/UpdateLogSettings.svelte';
	import LearningSettings from '$lib/components/settings/LearningSettings.svelte';
	import SystemStatusSection from '$lib/components/settings/SystemStatusSection.svelte';

	type SettingsTab = 'general' | 'data' | 'logs' | 'system';

	const TABS: { id: SettingsTab; label: string; icon: typeof SlidersHorizontal }[] = [
		{ id: 'general', label: 'General', icon: SlidersHorizontal },
		{ id: 'data', label: 'Data & Backups', icon: Database },
		{ id: 'logs', label: 'Update Log', icon: Activity },
		{ id: 'system', label: 'System', icon: Cpu }
	];

	const settings = getSettingsStore();

	let activeTab = $state<SettingsTab>('general');
	let saveMessage = $state('');

	function resolveTabFromUrl(): SettingsTab | null {
		if (typeof window === 'undefined') return null;
		const params = new URLSearchParams(window.location.search);
		const tabParam = params.get('tab')?.toLowerCase();
		const hash = window.location.hash.replace(/^#/, '').toLowerCase();
		const key = tabParam || hash;
		if (key === 'maintenance' || key === 'data' || key === 'backups') return 'data';
		if (key === 'logs' || key === 'log' || key === 'activity') return 'logs';
		if (key === 'system' || key === 'status') return 'system';
		if (key === 'general') return 'general';
		return null;
	}

	function selectTab(tab: SettingsTab) {
		activeTab = tab;
		if (typeof window !== 'undefined') {
			const nextHash = tab === 'data' ? '#maintenance' : `#${tab}`;
			window.history.replaceState(null, '', `${window.location.pathname}${nextHash}`);
		}
	}

	onMount(() => {
		const initial = resolveTabFromUrl();
		if (initial) activeTab = initial;

		const onHashChange = () => {
			const next = resolveTabFromUrl();
			if (next) activeTab = next;
		};
		window.addEventListener('hashchange', onHashChange);
		return () => window.removeEventListener('hashchange', onHashChange);
	});

	function flash(msg: string) {
		saveMessage = msg;
		setTimeout(() => (saveMessage = ''), 2500);
	}

	async function handleSave() {
		await settings.save();
		if (!settings.error) flash('Settings saved!');
	}

	async function handleReset() {
		await settings.reset();
		flash('Settings reset to defaults!');
	}
</script>

<div class="max-w-5xl mx-auto px-4 py-6 flex flex-col gap-5">
	<!-- Header + quick Save/Reset -->
	<div class="flex items-center justify-between gap-3 flex-wrap">
		<div class="flex items-center gap-3">
			<a href="/" class="btn btn-ghost btn-sm text-xs">← Back</a>
			<h1 class="text-lg font-semibold text-base-content">Settings</h1>
			{#if saveMessage}
				<span class="text-success text-xs">{saveMessage}</span>
			{/if}
			{#if settings.error}
				<span class="text-error text-xs">{settings.error}</span>
			{/if}
		</div>

		<div class="flex items-center gap-2">
			<button
				type="button"
				class="btn btn-primary btn-xs"
				onclick={handleSave}
				disabled={settings.saving}
			>
				{settings.saving ? 'Saving...' : 'Save Settings'}
			</button>
			<button type="button" class="btn btn-ghost btn-xs" onclick={handleReset}>
				Reset Defaults
			</button>
		</div>
	</div>

	<!-- Top-level tab strip -->
	<div
		role="tablist"
		aria-label="Settings sections"
		class="flex items-center gap-1 p-1 rounded-lg bg-base-200/60 border border-base-content/10 overflow-x-auto"
	>
		{#each TABS as tab (tab.id)}
			{@const Icon = tab.icon}
			{@const selected = activeTab === tab.id}
			<button
				type="button"
				role="tab"
				aria-selected={selected}
				class="btn btn-xs gap-1.5 flex-1 sm:flex-none px-3 font-medium transition-colors {selected
					? 'btn-primary shadow-xs'
					: 'btn-ghost text-base-content/70 hover:text-base-content'}"
				onclick={() => selectTab(tab.id)}
			>
				<Icon class="w-3.5 h-3.5" />
				<span>{tab.label}</span>
			</button>
		{/each}
	</div>

	<!-- Tab panels -->
	{#if activeTab === 'general'}
		<div class="flex flex-col gap-5">
			<AppearanceSettings />
			<DashboardSettings />
			<NotificationsSettings />
			<AutoRefreshSettings />
			<LearningSettings onMessage={flash} />
		</div>
	{:else if activeTab === 'data'}
		<div class="flex flex-col gap-5">
			<DatabaseMaintenanceSettings onMessage={flash} />
			<AskTrackersSettings onMessage={flash} />
		</div>
	{:else if activeTab === 'logs'}
		<UpdateLogSettings onMessage={flash} />
	{:else if activeTab === 'system'}
		<div class="flex flex-col gap-5">
			<SystemSettings />
			<SystemStatusSection />
		</div>
	{/if}
</div>
