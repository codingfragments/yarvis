import * as settingsService from '$lib/services/settings';
import { isTauri } from '$lib/services/tauri';
import type { Settings } from '$lib/types';

const DEFAULT_SETTINGS: Settings = {
	theme: 'dark',
	accent_color: 'mauve',
	data_directory: '~/.yarvis',
	pixel_font_headings: true,
	window_opacity: 0.95,
	launch_at_startup: false,
	python_path: 'python3',
	briefings_dir: '~/claude-chats/briefings',
	briefings_max_days: 5,
	learning_dir: '~/claude-chats/learning',
	daily_dir: '~/claude-chats/briefings/daily',
	daily_src_dir: '~/claude-chats/src/daily',
	auto_refresh_enabled: true,
	auto_refresh_interval_minutes: 5,
	action_done_grace_seconds: 3,
	db_path: '~/.yarvis/yarvis.db',
	managed_docs_dir: '~/.yarvis/docs',
	timezone_mode: 'local',
	pinned_timezone: 'UTC',
	notifications_enabled: true,
	notify_critical_actions: true,
	notify_vip_messages: true,
	notify_conflicts: true,
	hide_to_tray_on_close: true,
	calendar_sync_enabled: true,
	calendar_sync_interval_minutes: 15,
	home_grid_layout: {},
	home_shortcuts: [],
	backup_compress_new: true,
	backup_keep_daily: 7,
	backup_keep_weekly: 4,
	backup_keep_monthly: 6,
	update_log_enabled: true
};

let settings = $state<Settings>({ ...DEFAULT_SETTINGS });
let loaded = $state(false);
let saving = $state(false);
let error = $state<string | null>(null);

export function getSettingsStore() {
	return {
		get current() { return settings; },
		get loaded() { return loaded; },
		get saving() { return saving; },
		get error() { return error; },

		async load() {
			if (!isTauri()) {
				settings = { ...DEFAULT_SETTINGS };
				loaded = true;
				return;
			}
			try {
				settings = await settingsService.getSettings();
				loaded = true;
				error = null;
			} catch (e) {
				error = String(e);
				settings = { ...DEFAULT_SETTINGS };
				loaded = true;
			}
		},

		async save() {
			if (!isTauri()) return;
			saving = true;
			error = null;
			try {
				await settingsService.saveSettings(settings);
			} catch (e) {
				error = String(e);
			} finally {
				saving = false;
			}
		},

		async reset() {
			if (!isTauri()) {
				settings = { ...DEFAULT_SETTINGS };
				return;
			}
			try {
				settings = await settingsService.getDefaultSettings();
				await settingsService.saveSettings(settings);
				error = null;
			} catch (e) {
				error = String(e);
			}
		},

		update(partial: Partial<Settings>) {
			settings = { ...settings, ...partial };
		}
	};
}
