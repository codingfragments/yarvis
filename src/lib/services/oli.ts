import { invoke, isTauri } from './tauri';
import type {
	DbDomainCounts,
	OliAskRecord,
	OliDashboardState,
	OliExportReport,
	OliImportReport,
	OliPersonInput,
	OliSetAskTriageInput,
	OliSetTopicTriageInput,
	OliTopicTriageRecord,
	ResetOliReport
} from '$lib/types/oli';

export async function getOliState(dbPath: string): Promise<OliDashboardState> {
	return invoke<OliDashboardState>('oli_get_state', { dbPath });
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
	sourceDir: string
): Promise<OliImportReport> {
	return invoke<OliImportReport>('oli_import_json_dir', { dbPath, sourceDir });
}

export async function exportOliJsonFile(
	dbPath: string,
	exportPath: string
): Promise<OliExportReport> {
	return invoke<OliExportReport>('oli_export_json_file', { dbPath, exportPath });
}

export async function resetOliData(dbPath: string): Promise<ResetOliReport> {
	return invoke<ResetOliReport>('oli_reset_data', { dbPath });
}

export async function getDbDomainCounts(dbPath: string): Promise<DbDomainCounts | null> {
	if (!isTauri()) return null;
	return invoke<DbDomainCounts>('db_get_domain_counts', { dbPath });
}
