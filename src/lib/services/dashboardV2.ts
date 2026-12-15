import { invoke, isTauri } from './tauri';
import type { ThingsAddResult } from './things';
import type {
	ActionItemPreviewV2,
	ActivityLogQuery,
	ActivityLogResponse,
	BackupEntryV2,
	BackupMaintenanceReportV2,
	BackupReportV2,
	CalendarEventDetailV2,
	ClaudeInstructionV2,
	CompressBackupReportV2,
	ConfigExportReportV2,
	ConfigImportReportV2,
	ConflictRecordV2,
	CreateClaudeInstructionInputV2,
	CreateManualActionInputV2,
	DayOverviewResponseV2,
	DbStatus,
	DbUpdatedPayload,
	DocumentContentV2,
	FilterPresetRecordV2,
	HarnessConfigV2,
	HarnessRulesInputV2,
	PeriodSummaryV2,
	PruneLogOptions,
	PruneLogReport,
	QuestionPreviewV2,
	RelatedContextV2,
	ResetDataReportV2,
	RestoreReportV2,
	SearchHitV2,
	SeedReportV2,
	TagRecordV2,
	TrackedTopicDetailV2,
	TrackedTopicRecordV2,
	UpsertTrackedTopicInputV2,
	UpsertVipChannelInputV2,
	VipSlackChannelV2,
	YamlImportReportV2
} from '$lib/types/dashboardV2';

export async function getDbStatus(dbPath: string): Promise<DbStatus> {
	return invoke<DbStatus>('dashboard_v2_status', { dbPath });
}

export async function getDayOverview(
	dbPath: string,
	date?: string | null,
	tagIds?: number[],
	managedDocsDir?: string | null
): Promise<DayOverviewResponseV2> {
	return invoke<DayOverviewResponseV2>('dashboard_v2_overview', {
		dbPath,
		managedDocsDir: managedDocsDir ?? null,
		date: date ?? null,
		tagIds: tagIds && tagIds.length > 0 ? tagIds : null
	});
}

export async function getRelatedContext(
	dbPath: string,
	entityType: string,
	entityId: number
): Promise<RelatedContextV2> {
	return invoke<RelatedContextV2>('dashboard_v2_related_context', {
		dbPath,
		entityType,
		entityId
	});
}

export async function listClaudeInstructions(
	dbPath: string,
	entityType?: string | null,
	entityId?: number | null,
	status?: string | null
): Promise<ClaudeInstructionV2[]> {
	if (!isTauri()) return [];
	return invoke<ClaudeInstructionV2[]>('dashboard_v2_list_instructions', {
		dbPath,
		entityType: entityType ?? null,
		entityId: entityId ?? null,
		status: status ?? null
	});
}

export async function createClaudeInstruction(
	dbPath: string,
	input: CreateClaudeInstructionInputV2
): Promise<ClaudeInstructionV2> {
	return invoke<ClaudeInstructionV2>('dashboard_v2_create_instruction', {
		dbPath,
		input
	});
}

export async function dismissClaudeInstruction(
	dbPath: string,
	id: number
): Promise<ClaudeInstructionV2> {
	return invoke<ClaudeInstructionV2>('dashboard_v2_dismiss_instruction', {
		dbPath,
		id
	});
}

export async function deleteClaudeInstruction(dbPath: string, id: number): Promise<boolean> {
	return invoke<boolean>('dashboard_v2_delete_instruction', {
		dbPath,
		id
	});
}

export async function getPeriodSummary(
	dbPath: string,
	managedDocsDir: string | null | undefined,
	fromDate: string,
	toDate: string,
	tagIds?: number[]
): Promise<PeriodSummaryV2> {
	return invoke<PeriodSummaryV2>('dashboard_v2_period_summary', {
		dbPath,
		managedDocsDir: managedDocsDir ?? null,
		fromDate,
		toDate,
		tagIds: tagIds && tagIds.length > 0 ? tagIds : null
	});
}

export async function listTopics(
	dbPath: string,
	managedDocsDir?: string | null,
	activeOnly = false
): Promise<TrackedTopicRecordV2[]> {
	return invoke<TrackedTopicRecordV2[]>('dashboard_v2_list_topics', {
		dbPath,
		managedDocsDir: managedDocsDir ?? null,
		activeOnly
	});
}

export async function getTopicDetail(
	dbPath: string,
	managedDocsDir: string | null | undefined,
	topicId: number
): Promise<TrackedTopicDetailV2 | null> {
	return invoke<TrackedTopicDetailV2 | null>('dashboard_v2_topic_detail', {
		dbPath,
		managedDocsDir: managedDocsDir ?? null,
		topicId
	});
}

export async function upsertTopic(
	dbPath: string,
	managedDocsDir: string | null | undefined,
	input: UpsertTrackedTopicInputV2
): Promise<TrackedTopicRecordV2> {
	return invoke<TrackedTopicRecordV2>('dashboard_v2_upsert_topic', {
		dbPath,
		managedDocsDir: managedDocsDir ?? null,
		input
	});
}

export async function setTopicActive(
	dbPath: string,
	managedDocsDir: string | null | undefined,
	topicId: number,
	active: boolean
): Promise<TrackedTopicRecordV2> {
	return invoke<TrackedTopicRecordV2>('dashboard_v2_set_topic_active', {
		dbPath,
		managedDocsDir: managedDocsDir ?? null,
		topicId,
		active
	});
}

export async function reorderTopics(dbPath: string, orderedIds: number[]): Promise<void> {
	return invoke<void>('dashboard_v2_reorder_topics', { dbPath, orderedIds });
}

export async function deleteTopic(dbPath: string, topicId: number): Promise<void> {
	return invoke<void>('dashboard_v2_delete_topic', { dbPath, topicId });
}

export async function getHarnessConfig(
	dbPath: string,
	managedDocsDir?: string | null,
	activeOnly = false
): Promise<HarnessConfigV2> {
	return invoke<HarnessConfigV2>('dashboard_v2_get_harness_config', {
		dbPath,
		managedDocsDir: managedDocsDir ?? null,
		activeOnly
	});
}

export async function upsertVipChannel(
	dbPath: string,
	input: UpsertVipChannelInputV2
): Promise<VipSlackChannelV2> {
	return invoke<VipSlackChannelV2>('dashboard_v2_upsert_vip_channel', { dbPath, input });
}

export async function setVipChannelActive(
	dbPath: string,
	id: number,
	active: boolean
): Promise<VipSlackChannelV2> {
	return invoke<VipSlackChannelV2>('dashboard_v2_set_vip_channel_active', { dbPath, id, active });
}

export async function deleteVipChannel(dbPath: string, id: number): Promise<void> {
	return invoke<void>('dashboard_v2_delete_vip_channel', { dbPath, id });
}

export async function saveHarnessRules(
	dbPath: string,
	managedDocsDir: string | null | undefined,
	input: HarnessRulesInputV2
): Promise<HarnessConfigV2> {
	return invoke<HarnessConfigV2>('dashboard_v2_save_harness_rules', {
		dbPath,
		managedDocsDir: managedDocsDir ?? null,
		input
	});
}

export async function importConfigYaml(
	dbPath: string,
	managedDocsDir: string | null | undefined,
	yamlPath: string
): Promise<YamlImportReportV2> {
	return invoke<YamlImportReportV2>('dashboard_v2_import_config_yaml', {
		dbPath,
		managedDocsDir: managedDocsDir ?? null,
		yamlPath
	});
}

export async function getEventDetail(
	dbPath: string,
	eventId: number
): Promise<CalendarEventDetailV2 | null> {
	return invoke<CalendarEventDetailV2 | null>('dashboard_v2_event_detail', {
		dbPath,
		eventId
	});
}

export async function setConflictResolved(
	dbPath: string,
	conflictId: number,
	resolved: boolean
): Promise<ConflictRecordV2> {
	return invoke<ConflictRecordV2>('dashboard_v2_set_conflict_resolved', {
		dbPath,
		conflictId,
		resolved
	});
}

export async function createAction(
	dbPath: string,
	input: CreateManualActionInputV2
): Promise<ActionItemPreviewV2> {
	return invoke<ActionItemPreviewV2>('dashboard_v2_create_action', { dbPath, input });
}

export async function listFilterPresets(dbPath: string): Promise<FilterPresetRecordV2[]> {
	return invoke<FilterPresetRecordV2[]>('dashboard_v2_list_filter_presets', { dbPath });
}

export async function saveFilterPreset(
	dbPath: string,
	name: string,
	tagIds: number[]
): Promise<FilterPresetRecordV2> {
	return invoke<FilterPresetRecordV2>('dashboard_v2_save_filter_preset', {
		dbPath,
		name,
		tagIds
	});
}

export async function deleteFilterPreset(dbPath: string, id: number): Promise<void> {
	return invoke<void>('dashboard_v2_delete_filter_preset', { dbPath, id });
}

export async function setActionStatus(
	dbPath: string,
	actionId: number,
	status: 'open' | 'done' | 'dismissed'
): Promise<ActionItemPreviewV2> {
	return invoke<ActionItemPreviewV2>('dashboard_v2_set_action_status', {
		dbPath,
		actionId,
		status
	});
}

export async function setActionThingsKey(
	dbPath: string,
	actionId: number,
	dedupKey: string
): Promise<ActionItemPreviewV2> {
	return invoke<ActionItemPreviewV2>('dashboard_v2_set_action_things_key', {
		dbPath,
		actionId,
		dedupKey
	});
}

export async function sendV2ActionToThings(
	dbPath: string,
	action: ActionItemPreviewV2
): Promise<ThingsAddResult> {
	const dedupKey = action.things_dedup_key ?? `yarvis-v2-action-${action.id}`;
	const noteParts: string[] = [];
	if (action.details) noteParts.push(action.details);
	noteParts.push(`Source: ${action.source} (since ${action.first_seen_date})`);
	const tags = action.tags.map((t) => `${t.namespace}:${t.slug}`);

	const res = await invoke<ThingsAddResult>('add_to_things', {
		title: action.title,
		notes: noteParts.join('\n'),
		deadline: action.due_date,
		tags,
		dedupKey
	});
	await setActionThingsKey(dbPath, action.id, dedupKey);
	return res;
}

export async function answerQuestion(
	dbPath: string,
	questionId: number,
	answer: string
): Promise<QuestionPreviewV2> {
	return invoke<QuestionPreviewV2>('dashboard_v2_answer_question', {
		dbPath,
		questionId,
		answer
	});
}

export async function closeQuestion(
	dbPath: string,
	questionId: number,
	status: 'dismissed' | 'expired' = 'dismissed'
): Promise<QuestionPreviewV2> {
	return invoke<QuestionPreviewV2>('dashboard_v2_close_question', {
		dbPath,
		questionId,
		status
	});
}

export async function listAllQuestions(dbPath: string): Promise<QuestionPreviewV2[]> {
	return invoke<QuestionPreviewV2[]>('dashboard_v2_list_all_questions', { dbPath });
}

export async function deleteQuestion(dbPath: string, questionId: number): Promise<void> {
	return invoke<void>('dashboard_v2_delete_question', { dbPath, questionId });
}

export async function purgeQuestions(
	dbPath: string,
	olderThan: string,
	includePending = false
): Promise<number> {
	return invoke<number>('dashboard_v2_purge_questions', {
		dbPath,
		olderThan,
		includePending
	});
}

export async function searchFts(
	dbPath: string,
	query: string,
	date?: string | null,
	limit = 25
): Promise<SearchHitV2[]> {
	return invoke<SearchHitV2[]>('dashboard_v2_search', {
		dbPath,
		query,
		date: date ?? null,
		limit
	});
}

export async function readDocument(dbPath: string, docId: number): Promise<DocumentContentV2> {
	return invoke<DocumentContentV2>('dashboard_v2_read_document', {
		dbPath,
		docId
	});
}

export async function readMemoryDocument(
	dbPath: string,
	docsDir?: string | null
): Promise<DocumentContentV2> {
	return invoke<DocumentContentV2>('dashboard_v2_read_memory', {
		dbPath,
		docsDir: docsDir ?? null
	});
}

export interface CalendarSyncStatusV2 {
	running: boolean;
	last_sync_at: string | null;
	last_events_synced: number;
	last_conflicts: number;
	last_error: string | null;
}

export async function calendarSyncNow(tz?: string | null): Promise<CalendarSyncStatusV2> {
	return invoke<CalendarSyncStatusV2>('calendar_sync_now', { tz: tz ?? null });
}

export async function getCalendarSyncStatus(): Promise<CalendarSyncStatusV2> {
	return invoke<CalendarSyncStatusV2>('calendar_sync_status');
}

export async function listenCalendarSynced(
	onEvent: (status: CalendarSyncStatusV2) => void
): Promise<() => void> {
	if (!isTauri()) return () => {};
	const { listen } = await import('@tauri-apps/api/event');
	const unlisten = await listen<CalendarSyncStatusV2>('calendar:synced', (ev) => {
		onEvent(ev.payload);
	});
	return unlisten;
}

export async function openDocumentExternal(
	dbPath: string,
	docId: number,
	reveal = false
): Promise<void> {
	return invoke<void>('dashboard_v2_open_document', {
		dbPath,
		docId,
		reveal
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

export async function setTagArchived(
	dbPath: string,
	tagId: number,
	archived: boolean
): Promise<TagRecordV2> {
	return invoke<TagRecordV2>('dashboard_v2_set_tag_archived', {
		dbPath,
		tagId,
		archived
	});
}

export async function updateTag(
	dbPath: string,
	tagId: number,
	label?: string | null,
	color?: string | null
): Promise<TagRecordV2> {
	return invoke<TagRecordV2>('dashboard_v2_update_tag', {
		dbPath,
		tagId,
		label: label ?? null,
		color: color ?? null
	});
}

export async function deleteTag(dbPath: string, tagId: number): Promise<void> {
	return invoke<void>('dashboard_v2_delete_tag', { dbPath, tagId });
}

export async function resetBriefingData(dbPath: string): Promise<ResetDataReportV2> {
	return invoke<ResetDataReportV2>('dashboard_v2_reset_data', { dbPath });
}

export async function backupDb(
	dbPath: string,
	targetPath?: string | null,
	compress?: boolean | null
): Promise<BackupReportV2> {
	return invoke<BackupReportV2>('dashboard_v2_backup_db', {
		dbPath,
		targetPath: targetPath ?? null,
		compress: compress ?? null
	});
}

export async function listBackups(dbPath: string): Promise<BackupEntryV2[]> {
	return invoke<BackupEntryV2[]>('dashboard_v2_list_backups', { dbPath });
}

export async function compressBackup(
	dbPath: string,
	backupPath: string
): Promise<CompressBackupReportV2> {
	return invoke<CompressBackupReportV2>('dashboard_v2_compress_backup', {
		dbPath,
		backupPath
	});
}

export async function deleteBackup(dbPath: string, backupPath: string): Promise<number> {
	return invoke<number>('dashboard_v2_delete_backup', {
		dbPath,
		backupPath
	});
}

export async function runBackupMaintenance(
	dbPath: string,
	opts: {
		keepDaily: number;
		keepWeekly: number;
		keepMonthly: number;
		compressKept: boolean;
		dryRun: boolean;
	}
): Promise<BackupMaintenanceReportV2> {
	return invoke<BackupMaintenanceReportV2>('dashboard_v2_backup_maintenance', {
		dbPath,
		keepDaily: opts.keepDaily,
		keepWeekly: opts.keepWeekly,
		keepMonthly: opts.keepMonthly,
		compressKept: opts.compressKept,
		dryRun: opts.dryRun
	});
}

export async function restoreDb(dbPath: string, backupPath: string): Promise<RestoreReportV2> {
	return invoke<RestoreReportV2>('dashboard_v2_restore_db', { dbPath, backupPath });
}

export async function queryActivityLog(
	dbPath: string,
	query?: ActivityLogQuery
): Promise<ActivityLogResponse> {
	return invoke<ActivityLogResponse>('activity_log_query', {
		dbPath,
		query: query ?? null
	});
}

export async function pruneActivityLog(
	dbPath: string,
	opts: PruneLogOptions
): Promise<PruneLogReport> {
	return invoke<PruneLogReport>('activity_log_prune', {
		dbPath,
		opts
	});
}

export async function exportConfigJson(
	dbPath: string,
	managedDocsDir: string | null | undefined,
	targetPath: string
): Promise<ConfigExportReportV2> {
	return invoke<ConfigExportReportV2>('dashboard_v2_export_config', {
		dbPath,
		managedDocsDir: managedDocsDir ?? null,
		targetPath
	});
}

export async function importConfigJson(
	dbPath: string,
	managedDocsDir: string | null | undefined,
	sourcePath: string
): Promise<ConfigImportReportV2> {
	return invoke<ConfigImportReportV2>('dashboard_v2_import_config', {
		dbPath,
		managedDocsDir: managedDocsDir ?? null,
		sourcePath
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
