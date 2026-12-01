import { invoke, isTauri } from './tauri';
import type {
	DayOverviewResponseV2,
	DbStatus,
	DbUpdatedPayload,
	SeedReportV2
} from '$lib/types/dashboardV2';

export async function getDbStatus(dbPath: string): Promise<DbStatus> {
	return invoke<DbStatus>('dashboard_v2_status', { dbPath });
}

export async function getDayOverview(
	dbPath: string,
	date?: string | null
): Promise<DayOverviewResponseV2> {
	return invoke<DayOverviewResponseV2>('dashboard_v2_overview', {
		dbPath,
		date: date ?? null
	});
}

export async function startDbWatch(dbPath: string): Promise<void> {
	return invoke<void>('dashboard_v2_watch', { dbPath });
}

export async function seedDemoData(
	dbPath: string,
	managedDocsDir: string,
	reset = false
): Promise<SeedReportV2> {
	return invoke<SeedReportV2>('dashboard_v2_seed_demo', {
		dbPath,
		managedDocsDir,
		reset
	});
}

export async function seedMiddayUpdate(
	dbPath: string,
	date?: string | null
): Promise<SeedReportV2> {
	return invoke<SeedReportV2>('dashboard_v2_seed_midday_update', {
		dbPath,
		date: date ?? null
	});
}

export async function listenDashboardUpdated(
	handler: (payload: DbUpdatedPayload) => void
): Promise<() => void> {
	if (!isTauri()) {
		return () => {};
	}
	const { listen } = await import('@tauri-apps/api/event');
	const unlisten = await listen<DbUpdatedPayload>('dashboard:updated', (event) => {
		handler(event.payload);
	});
	return unlisten;
}
