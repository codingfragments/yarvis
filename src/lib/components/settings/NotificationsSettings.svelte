<script lang="ts">
	import { Bell, Send } from 'lucide-svelte';
	import { getSettingsStore } from '$lib/stores/settings.svelte';
	import { sendTestNotification } from '$lib/services/tray';

	const settings = getSettingsStore();

	let sendingTest = $state(false);
	let testFeedback = $state<{ ok: boolean; text: string } | null>(null);

	async function handleTestNotification() {
		sendingTest = true;
		testFeedback = null;
		try {
			await sendTestNotification();
			testFeedback = {
				ok: true,
				text: 'Test notification sent! If you do not see it, allow Yarvis in macOS System Settings → Notifications.'
			};
		} catch (e) {
			testFeedback = { ok: false, text: String(e) };
		} finally {
			sendingTest = false;
		}
	}
</script>

<section class="bg-base-200/40 rounded-lg p-5 flex flex-col gap-4 border border-base-content/5">
	<div class="flex items-center justify-between gap-2">
		<div class="flex items-center gap-2">
			<Bell class="w-4 h-4 text-primary" />
			<h2 class="text-sm font-semibold text-base-content">Notifications &amp; Menu Bar Tray</h2>
		</div>
		<button
			type="button"
			class="btn btn-xs btn-outline gap-1.5"
			onclick={handleTestNotification}
			disabled={sendingTest}
		>
			<Send class="w-3 h-3" />
			{sendingTest ? 'Sending…' : 'Send Test Notification'}
		</button>
	</div>

	{#if testFeedback}
		<p class="text-xs {testFeedback.ok ? 'text-success' : 'text-error'}">
			{testFeedback.text}
		</p>
	{/if}

	<!-- Master Notifications Toggle -->
	<label class="flex items-center justify-between gap-3 cursor-pointer">
		<div>
			<div class="text-xs font-medium text-base-content">System Notifications</div>
			<div class="text-xs text-base-content/50">
				Alert via macOS Notification Center when high-priority updates arrive in SQLite (works even when hidden in the menu bar).
			</div>
		</div>
		<input
			type="checkbox"
			class="toggle toggle-primary toggle-sm"
			checked={settings.current.notifications_enabled}
			onchange={(e) => settings.update({ notifications_enabled: e.currentTarget.checked })}
		/>
	</label>

	<!-- Individual trigger switches -->
	<div class="pl-3 border-l-2 border-base-content/10 flex flex-col gap-2.5 {!settings.current.notifications_enabled ? 'opacity-45 pointer-events-none' : ''}">
		<label class="flex items-center justify-between gap-3 cursor-pointer">
			<div>
				<div class="text-xs font-medium text-base-content/90">Critical Actions &amp; Todos</div>
				<div class="text-xs text-base-content/50">New open action items with urgency = critical.</div>
			</div>
			<input
				type="checkbox"
				class="checkbox checkbox-xs checkbox-primary"
				checked={settings.current.notify_critical_actions}
				onchange={(e) => settings.update({ notify_critical_actions: e.currentTarget.checked })}
			/>
		</label>

		<label class="flex items-center justify-between gap-3 cursor-pointer">
			<div>
				<div class="text-xs font-medium text-base-content/90">Critical / VIP Slack &amp; Email Messages</div>
				<div class="text-xs text-base-content/50">
					New critical Act-Today emails, critical Slack DMs, or messages in urgent / critical VIP channels.
				</div>
			</div>
			<input
				type="checkbox"
				class="checkbox checkbox-xs checkbox-primary"
				checked={settings.current.notify_vip_messages}
				onchange={(e) => settings.update({ notify_vip_messages: e.currentTarget.checked })}
			/>
		</label>

		<label class="flex items-center justify-between gap-3 cursor-pointer">
			<div>
				<div class="text-xs font-medium text-base-content/90">New Unresolved Schedule Conflicts</div>
				<div class="text-xs text-base-content/50">Newly detected overlapping calendar events for today or tomorrow.</div>
			</div>
			<input
				type="checkbox"
				class="checkbox checkbox-xs checkbox-primary"
				checked={settings.current.notify_conflicts}
				onchange={(e) => settings.update({ notify_conflicts: e.currentTarget.checked })}
			/>
		</label>
	</div>

	<div class="divider my-0"></div>

	<!-- Hide to tray on close -->
	<label class="flex items-center justify-between gap-3 cursor-pointer">
		<div>
			<div class="text-xs font-medium text-base-content">Hide to Menu Bar Tray on Close</div>
			<div class="text-xs text-base-content/50">
				Closing the main window keeps Yarvis running in the menu bar for instant search and live notifications. Use <kbd class="kbd kbd-xs">⌘Q</kbd> or right-click tray → Quit to exit.
			</div>
		</div>
		<input
			type="checkbox"
			class="toggle toggle-primary toggle-sm"
			checked={settings.current.hide_to_tray_on_close}
			onchange={(e) => settings.update({ hide_to_tray_on_close: e.currentTarget.checked })}
		/>
	</label>
</section>
