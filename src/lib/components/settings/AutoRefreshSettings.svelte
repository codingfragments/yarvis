<script lang="ts">
	import { onMount } from 'svelte';
	import { CalendarSync, Check, RefreshCw } from 'lucide-svelte';
	import { getSettingsStore } from '$lib/stores/settings.svelte';
	import {
		calendarSyncNow,
		getCalendarSyncStatus,
		listenCalendarSynced,
		type CalendarSyncStatusV2
	} from '$lib/services/dashboardV2';
	import { isTauri } from '$lib/services/tauri';
	import SettingsSection from './SettingsSection.svelte';
	import SettingsToggleField from './SettingsToggleField.svelte';
	import SettingsRangeField from './SettingsRangeField.svelte';

	const settings = getSettingsStore();

	let syncStatus = $state<CalendarSyncStatusV2 | null>(null);
	let syncingNow = $state(false);
	let syncFeedback = $state<{ ok: boolean; text: string } | null>(null);

	onMount(() => {
		if (!isTauri()) return;
		void getCalendarSyncStatus()
			.then((st) => (syncStatus = st))
			.catch(() => {});
		let unlisten: (() => void) | null = null;
		void listenCalendarSynced((st) => {
			syncStatus = st;
		}).then((fn) => (unlisten = fn));
		return () => unlisten?.();
	});

	async function handleSyncNow() {
		if (!isTauri()) return;
		syncingNow = true;
		syncFeedback = null;
		try {
			const tz =
				settings.current.timezone_mode === 'pinned'
					? settings.current.pinned_timezone
					: null;
			const st = await calendarSyncNow(tz);
			syncStatus = st;
			syncFeedback = {
				ok: true,
				text: `Synced ${st.last_events_synced} calendar events (${st.last_conflicts} conflicts).`
			};
		} catch (e) {
			syncFeedback = { ok: false, text: String(e) };
		} finally {
			syncingNow = false;
		}
	}
</script>

<SettingsSection title="Auto-refresh & Background Sync">
	<SettingsToggleField
		label="Refresh UI automatically"
		checked={settings.current.auto_refresh_enabled}
		onChange={(v) => settings.update({ auto_refresh_enabled: v })}
	>
		{#snippet hint()}
			Polls local data without changing the page or losing focus.
		{/snippet}
	</SettingsToggleField>

	<SettingsRangeField
		label="UI refresh every"
		display={`${settings.current.auto_refresh_interval_minutes} min`}
		value={settings.current.auto_refresh_interval_minutes}
		min={1}
		max={60}
		disabled={!settings.current.auto_refresh_enabled}
		onChange={(v) => settings.update({ auto_refresh_interval_minutes: v })}
	/>

	<div class="divider my-1"></div>

	<!-- Zero-cost local Google Calendar sync via gws -->
	<div class="flex items-center justify-between gap-2">
		<div class="flex items-center gap-2 text-xs font-medium text-base-content">
			<CalendarSync class="w-4 h-4 text-primary" />
			<span>Background Google Calendar Sync (Zero LLM Cost)</span>
		</div>
		<button
			type="button"
			class="btn btn-xs btn-outline gap-1.5"
			onclick={() => void handleSyncNow()}
			disabled={syncingNow || syncStatus?.running}
		>
			<RefreshCw class="w-3 h-3 {syncingNow || syncStatus?.running ? 'animate-spin' : ''}" />
			{syncingNow || syncStatus?.running ? 'Syncing…' : 'Sync Calendar Now'}
		</button>
	</div>

	<SettingsToggleField
		label="Sync Google Calendar in background via gws"
		checked={settings.current.calendar_sync_enabled}
		onChange={(v) => settings.update({ calendar_sync_enabled: v })}
	>
		{#snippet hint()}
			Runs locally inside Yarvis.app (even when hidden in the menu bar) using read-only <code class="font-mono">gws</code>. Keeps today + tomorrow meetings, RSVPs, conflicts, and Tray Next Meeting live with zero LLM tokens.
		{/snippet}
	</SettingsToggleField>

	<SettingsRangeField
		label="Calendar sync every"
		display={`${settings.current.calendar_sync_interval_minutes} min`}
		value={settings.current.calendar_sync_interval_minutes}
		min={5}
		max={60}
		disabled={!settings.current.calendar_sync_enabled}
		onChange={(v) => settings.update({ calendar_sync_interval_minutes: v })}
	/>

	{#if syncFeedback}
		<div class="text-xs flex items-center gap-1.5 {syncFeedback.ok ? 'text-success' : 'text-error'}">
			{#if syncFeedback.ok}<Check class="w-3.5 h-3.5" />{/if}
			<span>{syncFeedback.text}</span>
		</div>
	{:else if syncStatus?.last_sync_at}
		<div class="text-[11px] font-mono text-base-content/55">
			Last calendar sync: {syncStatus.last_sync_at.slice(0, 19).replace('T', ' ')}Z · {syncStatus.last_events_synced} events · {syncStatus.last_conflicts} conflicts
		</div>
	{:else if syncStatus?.last_error}
		<div class="text-[11px] text-warning/90">
			Last calendar sync error: {syncStatus.last_error}
		</div>
	{/if}
</SettingsSection>
