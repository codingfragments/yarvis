<script lang="ts">
	import { getSettingsStore } from '$lib/stores/settings.svelte';
	import { COMMON_TIMEZONES, getLocalTimeZone, isValidTimeZone } from '$lib/dashboard/timezone';
	import SettingsSection from './SettingsSection.svelte';
	import SettingsTextField from './SettingsTextField.svelte';
	import SettingsRangeField from './SettingsRangeField.svelte';

	const settings = getSettingsStore();
	const localZone = getLocalTimeZone();

	const pinnedValid = $derived(isValidTimeZone(settings.current.pinned_timezone));
</script>

<SettingsSection title="Dashboard (SQLite)">
	<SettingsTextField
		label="SQLite Database Path"
		value={settings.current.db_path}
		onChange={(v) => settings.update({ db_path: v })}
	>
		{#snippet hint()}
			WAL-mode SQLite file shared with <code>yarvis</code> CLI and <code>yarvis mcp</code> (default:
			<code>~/.yarvis/yarvis.db</code>)
		{/snippet}
	</SettingsTextField>

	<SettingsTextField
		label="Managed Markdown Docs Directory"
		value={settings.current.managed_docs_dir}
		onChange={(v) => settings.update({ managed_docs_dir: v })}
	>
		{#snippet hint()}
			Folder for dashboard-owned prep/topic Markdown files (external notes stay where they live and
			are referenced by full path)
		{/snippet}
	</SettingsTextField>

	<div class="flex flex-col gap-2 py-1">
		<div class="flex items-center justify-between gap-3">
			<div>
				<div class="text-xs font-medium text-base-content/90">Display Timezone Mode</div>
				<div class="text-xs text-base-content/50">
					All DB timestamps are stored in UTC; switch anytime from the dashboard header.
				</div>
			</div>
			<div class="join">
				<button
					type="button"
					class="btn btn-xs join-item {settings.current.timezone_mode !== 'pinned'
						? 'btn-primary'
						: 'btn-ghost border border-base-content/15'}"
					onclick={() => settings.update({ timezone_mode: 'local' })}
				>
					Local ({localZone})
				</button>
				<button
					type="button"
					class="btn btn-xs join-item {settings.current.timezone_mode === 'pinned'
						? 'btn-primary'
						: 'btn-ghost border border-base-content/15'}"
					onclick={() => settings.update({ timezone_mode: 'pinned' })}
				>
					Pinned
				</button>
			</div>
		</div>

		<div class="flex flex-col gap-1.5">
			<label class="text-xs font-medium text-base-content/80" for="pinned-tz-input">
				Pinned IANA Timezone
			</label>
			<div class="flex items-center gap-2">
				<input
					id="pinned-tz-input"
					type="text"
					list="common-iana-timezones"
					class="input input-xs input-bordered font-mono flex-1 {!pinnedValid ? 'input-error' : ''}"
					value={settings.current.pinned_timezone}
					oninput={(e) => settings.update({ pinned_timezone: e.currentTarget.value })}
					placeholder="e.g. Europe/Berlin, America/New_York, UTC"
				/>
				<datalist id="common-iana-timezones">
					{#each COMMON_TIMEZONES as tz}
						<option value={tz}></option>
					{/each}
				</datalist>
			</div>
			{#if !pinnedValid}
				<span class="text-xs text-error">
					Not a recognized IANA timezone — will fall back to UTC until valid.
				</span>
			{:else}
				<span class="text-xs text-base-content/50">
					Quick-toggle between Local and <code>{settings.current.pinned_timezone}</code> in the
					dashboard header.
				</span>
			{/if}
		</div>
	</div>

	<SettingsRangeField
		label="Action done grace period"
		display={settings.current.action_done_grace_seconds === 0
			? 'Off'
			: `${settings.current.action_done_grace_seconds}s`}
		value={settings.current.action_done_grace_seconds}
		min={0}
		max={15}
		onChange={(v) => settings.update({ action_done_grace_seconds: v })}
	/>

	<div class="pt-2 border-t border-base-content/10 flex flex-col gap-2.5">
		<div class="flex items-center justify-between gap-3">
			<div>
				<div class="text-xs font-medium text-base-content/90">
					Briefing Setup (Projects, Deals, Slack Channels & Rules)
				</div>
				<div class="text-xs text-base-content/50">
					Configure projects & keywords, VIP Slack patterns, lookback windows, and import legacy
					<code>briefing_config.yaml</code>.
				</div>
			</div>
			<a href="/dashboard/config" class="btn btn-xs btn-primary btn-outline shrink-0">
				Open Setup →
			</a>
		</div>

		<div class="flex items-center justify-between gap-3">
			<div>
				<div class="text-xs font-medium text-base-content/90">Tracked Topics Watchlist</div>
				<div class="text-xs text-base-content/50">
					Configure topics, LLM tracking prompts, update cadences, and managed vs external Markdown
					brief paths.
				</div>
			</div>
			<a href="/dashboard/topics" class="btn btn-xs btn-ghost border border-base-content/15 shrink-0">
				Manage Topics →
			</a>
		</div>
	</div>
</SettingsSection>
