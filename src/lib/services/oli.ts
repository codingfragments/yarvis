import { invoke, isTauri } from './tauri';
import type {
	AskTrackerRecord,
	DbDomainCounts,
	OliAskRecord,
	OliDashboardState,
	OliExportReport,
	OliImportReport,
	OliPersonInput,
	OliSetAskTriageInput,
	OliSetTopicTriageInput,
	OliTopicTriageRecord,
	ResetOliReport,
	UpsertAskTrackerInput
} from '$lib/types/oli';

export async function listAskTrackers(
	dbPath: string,
	activeOnly = false
): Promise<AskTrackerRecord[]> {
	if (!isTauri()) return [];
	return invoke<AskTrackerRecord[]>('ask_tracker_list', { dbPath, activeOnly });
}

export async function upsertAskTracker(
	dbPath: string,
	input: UpsertAskTrackerInput
): Promise<AskTrackerRecord> {
	return invoke<AskTrackerRecord>('ask_tracker_upsert', { dbPath, input });
}

export async function deleteAskTracker(dbPath: string, slug: string): Promise<boolean> {
	return invoke<boolean>('ask_tracker_delete', { dbPath, slug });
}

export async function getOliState(
	dbPath: string,
	trackerSlug?: string | null
): Promise<OliDashboardState> {
	return invoke<OliDashboardState>('oli_get_state', {
		dbPath,
		trackerSlug: trackerSlug ?? null
	});
}

export async function setOliAskTriage(
	dbPath: string,
	input: OliSetAskTriageInput
): Promise<OliAskRecord> {
	return invoke<OliAskRecord>('oli_set_ask_triage', { dbPath, input });
}

export async function setOliTopicTriage(
	dbPath: string,
	input: OliSetTopicTriageInput
): Promise<OliTopicTriageRecord> {
	return invoke<OliTopicTriageRecord>('oli_set_topic_triage', { dbPath, input });
}

export async function setOliPersonGroup(
	dbPath: string,
	person: OliPersonInput
): Promise<number> {
	return invoke<number>('oli_set_person_group', { dbPath, person });
}

export async function importOliJsonDir(
	dbPath: string,
	sourceDir: string,
	trackerSlug?: string | null
): Promise<OliImportReport> {
	return invoke<OliImportReport>('oli_import_json_dir', {
		dbPath,
		sourceDir,
		trackerSlug: trackerSlug ?? null
	});
}

export async function exportOliJsonFile(
	dbPath: string,
	exportPath: string,
	trackerSlug?: string | null
): Promise<OliExportReport> {
	return invoke<OliExportReport>('oli_export_json_file', {
		dbPath,
		exportPath,
		trackerSlug: trackerSlug ?? null
	});
}

export async function resetOliData(
	dbPath: string,
	trackerSlug?: string | null
): Promise<ResetOliReport> {
	return invoke<ResetOliReport>('oli_reset_data', {
		dbPath,
		trackerSlug: trackerSlug ?? null
	});
}

export async function getDbDomainCounts(dbPath: string): Promise<DbDomainCounts | null> {
	if (!isTauri()) return null;
	return invoke<DbDomainCounts>('db_get_domain_counts', { dbPath });
}
