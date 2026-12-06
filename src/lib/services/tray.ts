import { invoke, isTauri } from './tauri';
import type { SearchHitV2 } from '$lib/types/dashboardV2';

export async function trayOpenRoute(route: string): Promise<void> {
	if (!isTauri()) {
		window.location.href = route;
		return;
	}
	await invoke<void>('tray_open_route', { route });
}

export async function trayOpenSearchHit(hit: SearchHitV2): Promise<void> {
	if (!isTauri()) {
		window.location.href = '/dashboard';
		return;
	}
	await invoke<void>('tray_open_search_hit', { hit });
}

export async function trayHidePopover(): Promise<void> {
	if (!isTauri()) return;
	await invoke<void>('tray_hide_popover');
}

export async function trayOpenFeedback(): Promise<void> {
	if (!isTauri()) {
		window.location.href = '/feedback';
		return;
	}
	await invoke<void>('tray_open_feedback');
}

export async function sendTestNotification(): Promise<void> {
	if (!isTauri()) {
		throw new Error('System notifications require the desktop Yarvis app.');
	}
	await invoke<void>('send_test_notification');
}
