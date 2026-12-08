import { invoke, isTauri } from './tauri';
import type {
	AskTrackerRecord,
	DbDomainCounts,
	DbMetadataAndChangelog,
	ResetTrackersReport,
	SetTrackerAskTriageInput,
	SetTrackerTopicTriageInput,
	TrackerAskRecord,
	TrackerDashboardState,
	TrackerExportReport,
	TrackerImportReport,
	TrackerPersonInput,
	TrackerTopicTriageRecord,
	UpsertAskTrackerInput
} from '$lib/types/trackers';

export async function listAskTrackers(
	dbPath: string,
	activeOnly = false
): Promise<AskTrackerRecord[]> {
	if (!isTauri()) return [];
	return invoke<AskTrackerRecord[]>('tracker_list', { dbPath, activeOnly });
}

export async function upsertAskTracker(
	dbPath: string,
	input: UpsertAskTrackerInput
): Promise<AskTrackerRecord> {
	return invoke<AskTrackerRecord>('tracker_upsert', { dbPath, input });
}

export async function deleteAskTracker(dbPath: string, slug: string): Promise<boolean> {
	return invoke<boolean>('tracker_delete', { dbPath, slug });
}

export async function getTrackerState(
	dbPath: string,
	trackerSlug?: string | null
): Promise<TrackerDashboardState> {
	return invoke<TrackerDashboardState>('tracker_get_state', {
		dbPath,
		trackerSlug: trackerSlug ?? null
	});
}

export async function setTrackerAskTriage(
	dbPath: string,
	input: SetTrackerAskTriageInput
): Promise<TrackerAskRecord> {
	return invoke<TrackerAskRecord>('tracker_set_ask_triage', { dbPath, input });
}

export async function setTrackerTopicTriage(
	dbPath: string,
	input: SetTrackerTopicTriageInput
): Promise<TrackerTopicTriageRecord> {
	return invoke<TrackerTopicTriageRecord>('tracker_set_topic_triage', { dbPath, input });
}

export async function setTrackerPersonGroup(
	dbPath: string,
	person: TrackerPersonInput
): Promise<number> {
	return invoke<number>('tracker_set_person_group', { dbPath, person });
}

export async function importTrackerJson(
	dbPath: string,
	sourceDir: string,
	trackerSlug?: string | null
): Promise<TrackerImportReport> {
	return invoke<TrackerImportReport>('tracker_import_json', {
		dbPath,
		sourceDir,
		trackerSlug: trackerSlug ?? null
	});
}

export async function exportTrackerJson(
	dbPath: string,
	exportPath: string,
	trackerSlug?: string | null
): Promise<TrackerExportReport> {
	return invoke<TrackerExportReport>('tracker_export_json', {
		dbPath,
		exportPath,
		trackerSlug: trackerSlug ?? null
	});
}

export async function resetTrackerData(
	dbPath: string,
	trackerSlug?: string | null
): Promise<ResetTrackersReport> {
	return invoke<ResetTrackersReport>('tracker_reset_data', {
		dbPath,
		trackerSlug: trackerSlug ?? null
	});
}

export async function getDbDomainCounts(dbPath: string): Promise<DbDomainCounts | null> {
	if (!isTauri()) return null;
	return invoke<DbDomainCounts>('db_get_domain_counts', { dbPath });
}

export async function getDbMetadataAndChangelog(
	dbPath: string,
	limit = 25
): Promise<DbMetadataAndChangelog | null> {
	if (!isTauri()) return null;
	return invoke<DbMetadataAndChangelog>('db_get_metadata_and_changelog', { dbPath, limit });
}
