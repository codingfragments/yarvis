import { invoke, isTauri } from './tauri';
import type {
	DayOverviewResponseV2,
	DbStatus,
	DbUpdatedPayload,
	SeedReportV2,
	TagRecordV2
} from '$lib/types/dashboardV2';

export async function getDbStatus(dbPath: string): Promise<DbStatus> {
	return invoke<DbStatus>('dashboard_v2_status', { dbPath });
}

export async function getDayOverview(
	dbPath: string,
	date?: string | null,
	tagIds?: number[]
): Promise<DayOverviewResponseV2> {
	return invoke<DayOverviewResponseV2>('dashboard_v2_overview', {
		dbPath,
		date: date ?? null,
		tagIds: tagIds && tagIds.length > 0 ? tagIds : null
	});
}

export async function listTags(
	dbPath: string,
	date?: string | null,
	includeArchived = false
): Promise<TagRecordV2[]> {
	return invoke<TagRecordV2[]>('dashboard_v2_list_tags', {
		dbPath,
		date: date ?? null,
		includeArchived
	});
}

export async function setTagPinned(
	dbPath: string,
	tagId: number,
	pinned: boolean
): Promise<TagRecordV2> {
	return invoke<TagRecordV2>('dashboard_v2_set_tag_pinned', {
		dbPath,
		tagId,
		pinned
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

export async function seedTagStress(dbPath: string, tagCount = 80): Promise<SeedReportV2> {
	return invoke<SeedReportV2>('dashboard_v2_seed_tag_stress', {
		dbPath,
		tagCount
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
