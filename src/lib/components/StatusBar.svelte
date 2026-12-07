<script lang="ts">
	import { onMount } from 'svelte';
	import { CalendarSync, RefreshCw } from 'lucide-svelte';
	import PomodoroTimer from './PomodoroTimer.svelte';
	import { getRefreshStore } from '$lib/stores/refresh.svelte';
	import { getSettingsStore } from '$lib/stores/settings.svelte';
	import {
		calendarSyncNow,
		getCalendarSyncStatus,
		listenCalendarSynced,
		type CalendarSyncStatusV2
	} from '$lib/services/dashboardV2';
	import { isTauri } from '$lib/services/tauri';

	interface Props {
		version?: string;
		status?: string;
	}

	let { version = '0.1.0', status = 'READY' }: Props = $props();

	let time = $state(new Date().toLocaleTimeString('en-US', { hour12: false }));
	let now = $state(Date.now());
	let calSync = $state<CalendarSyncStatusV2 | null>(null);
	let calTriggering = $state(false);

	const refresh = getRefreshStore();
	const settings = getSettingsStore();
	const inTauri = isTauri();

	onMount(() => {
		if (!inTauri) return;
		void getCalendarSyncStatus()
			.then((st) => (calSync = st))
			.catch(() => {});
		let unlisten: (() => void) | null = null;
		void listenCalendarSynced((st) => {
			calSync = st;
		}).then((fn) => (unlisten = fn));
		return () => unlisten?.();
	});

	$effect(() => {
		const interval = setInterval(() => {
			time = new Date().toLocaleTimeString('en-US', { hour12: false });
			now = Date.now();
		}, 1000);
		return () => clearInterval(interval);
	});

	function ageLabel(at: Date | null): string {
		if (!at) return 'never';
		const sec = Math.max(0, Math.round((now - at.getTime()) / 1000));
		if (sec < 10) return 'just now';
		if (sec < 60) return `${sec}s ago`;
		const min = Math.floor(sec / 60);
		if (min < 60) return `${min}m ago`;
		const h = Math.floor(min / 60);
		const m = min % 60;
		return m === 0 ? `${h}h ago` : `${h}h ${m}m ago`;
	}

	const refreshLabel = $derived(
		refresh.running
			? 'refreshing…'
			: settings.current.auto_refresh_enabled
				? ageLabel(refresh.lastTickAt)
				: 'paused'
	);

	const refreshTitle = $derived(
		settings.current.auto_refresh_enabled
			? `Auto-refresh every ${settings.current.auto_refresh_interval_minutes}m · click or ⌘R to refresh now`
			: 'Auto-refresh disabled · click or ⌘R to refresh now'
	);

	const calSyncBusy = $derived(calTriggering || Boolean(calSync?.running));
	const calSyncAge = $derived(
		calSync?.last_sync_at ? ageLabel(new Date(calSync.last_sync_at)) : null
	);
	const calSyncLabel = $derived(
		calSyncBusy
			? 'cal sync…'
			: calSync?.last_error
				? 'cal err'
				: calSyncAge
					? `cal ${calSyncAge}`
					: 'cal sync'
	);
	const calSyncTitle = $derived(
		calSync?.last_error
			? `Calendar sync error: ${calSync.last_error} · click to retry`
			: calSyncAge
				? `Google Calendar synced ${calSyncAge} (${calSync?.last_events_synced ?? 0} events, ${calSync?.last_conflicts ?? 0} conflicts; every ${settings.current.calendar_sync_interval_minutes}m) · click to sync now`
				: `Zero-cost gws Calendar sync (${settings.current.calendar_sync_enabled ? `every ${settings.current.calendar_sync_interval_minutes}m` : 'manual only'}) · click to sync now`
	);

	async function triggerCalendarSync() {
		if (!inTauri || calSyncBusy) return;
		calTriggering = true;
		try {
			const tz =
				settings.current.timezone_mode === 'pinned'
					? settings.current.pinned_timezone
					: null;
			calSync = await calendarSyncNow(tz);
		} catch (e) {
			calSync = {
				running: false,
				last_sync_at: calSync?.last_sync_at ?? null,
				last_events_synced: calSync?.last_events_synced ?? 0,
				last_conflicts: calSync?.last_conflicts ?? 0,
				last_error: String(e)
			};
		} finally {
			calTriggering = false;
		}
	}
</script>

<footer class="fixed bottom-0 left-0 right-0 bg-base-200/55 backdrop-blur-sm border-t border-base-content/10 px-4 py-1 z-40">
	<div class="flex items-center justify-between text-[11px] text-base-content/50">
		<div class="flex items-center gap-2">
			<span class="w-1.5 h-1.5 rounded-full bg-success inline-block"></span>
			<span class="font-mono">Yarvis v{version}</span>
			<span class="text-base-content/20">·</span>
			<span class="font-mono">{status}</span>
		</div>
		<div class="flex items-center gap-2.5">
			{#if inTauri}
				<button
					type="button"
					class="inline-flex items-center gap-1 font-mono transition-colors cursor-pointer {calSync?.last_error
						? 'text-warning hover:text-warning'
						: calSyncBusy
							? 'text-primary'
							: 'text-base-content/45 hover:text-primary'}"
					title={calSyncTitle}
					disabled={calSyncBusy}
					onclick={() => void triggerCalendarSync()}
				>
					<CalendarSync class="w-3 h-3 {calSyncBusy ? 'animate-spin text-primary' : calSync?.last_error ? 'text-warning' : 'text-info/80'}" />
					<span>{calSyncLabel}</span>
				</button>
				<span class="text-base-content/20">·</span>
			{/if}
			<button
				type="button"
				class="inline-flex items-center gap-1 font-mono text-base-content/45 hover:text-primary transition-colors cursor-pointer"
				class:text-primary={refresh.running}
				title={refreshTitle}
				onclick={() => void refresh.triggerNow()}
			>
				<RefreshCw class="w-3 h-3 {refresh.running ? 'animate-spin' : ''}" />
				<span>{refreshLabel}</span>
			</button>
			<span class="text-base-content/20">·</span>
			<PomodoroTimer />
			<span class="font-mono">{time}</span>
		</div>
	</div>
</footer>
