import type { TimezoneMode } from '$lib/types/dashboardV2';

export const COMMON_TIMEZONES = [
	'UTC',
	'Europe/Berlin',
	'Europe/London',
	'America/New_York',
	'America/Chicago',
	'America/Los_Angeles',
	'Asia/Tokyo',
	'Asia/Singapore'
] as const;

export function getLocalTimeZone(): string {
	try {
		return Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC';
	} catch {
		return 'UTC';
	}
}

export function isValidTimeZone(tz: string | null | undefined): boolean {
	if (!tz || !tz.trim()) return false;
	try {
		new Intl.DateTimeFormat('en-US', { timeZone: tz.trim() });
		return true;
	} catch {
		return false;
	}
}

export function getShortTimeZoneName(zone: string, refDate: Date = new Date()): string {
	try {
		const parts = new Intl.DateTimeFormat('en-US', {
			timeZone: zone,
			timeZoneName: 'short'
		}).formatToParts(refDate);
		return parts.find((p) => p.type === 'timeZoneName')?.value ?? zone;
	} catch {
		return zone;
	}
}

export interface ResolvedDisplayTimeZone {
	mode: TimezoneMode;
	zone: string;
	shortName: string;
	localZone: string;
	pinnedZone: string;
}

export function resolveDisplayTimeZone(
	mode: string | null | undefined,
	pinned: string | null | undefined
): ResolvedDisplayTimeZone {
	const localZone = getLocalTimeZone();
	const pinnedZone = isValidTimeZone(pinned) ? pinned!.trim() : 'UTC';
	const normalizedMode: TimezoneMode = mode === 'pinned' ? 'pinned' : 'local';
	const zone = normalizedMode === 'pinned' ? pinnedZone : localZone;
	return {
		mode: normalizedMode,
		zone,
		shortName: getShortTimeZoneName(zone),
		localZone,
		pinnedZone
	};
}

/** Convert a canonical UTC RFC3339 timestamp to HH:MM (24h) in the active display timezone. */
export function formatUtcTime(utcIso: string | null | undefined, zone: string): string {
	if (!utcIso) return '—';
	const d = new Date(utcIso);
	if (Number.isNaN(d.getTime())) return utcIso;
	try {
		return new Intl.DateTimeFormat('en-GB', {
			hour: '2-digit',
			minute: '2-digit',
			hour12: false,
			timeZone: zone
		}).format(d);
	} catch {
		return utcIso.slice(11, 16);
	}
}

/** Convert a canonical UTC RFC3339 timestamp to a compact clock + short TZ string. */
export function formatUtcClockWithZone(utcIso: string | null | undefined, zone: string): string {
	if (!utcIso) return '—';
	const d = new Date(utcIso);
	if (Number.isNaN(d.getTime())) return utcIso;
	const clock = formatUtcTime(utcIso, zone);
	const tz = getShortTimeZoneName(zone, d);
	return `${clock} ${tz}`;
}

/** Format a logical YYYY-MM-DD date string for display (e.g. "Tue, Dec 1"). */
export function formatLogicalDate(dateStr: string | null | undefined): string {
	if (!dateStr) return 'No date';
	const parts = dateStr.split('-').map(Number);
	if (parts.length !== 3 || parts.some(Number.isNaN)) return dateStr;
	const utcMidday = new Date(Date.UTC(parts[0], parts[1] - 1, parts[2], 12, 0, 0));
	return new Intl.DateTimeFormat('en-US', {
		weekday: 'short',
		month: 'short',
		day: 'numeric',
		timeZone: 'UTC'
	}).format(utcMidday);
}

/** Return today's YYYY-MM-DD logical date in the active display timezone. */
export function todayDateInZone(zone: string, refDate: Date = new Date()): string {
	try {
		return new Intl.DateTimeFormat('en-CA', {
			year: 'numeric',
			month: '2-digit',
			day: '2-digit',
			timeZone: zone
		}).format(refDate);
	} catch {
		return refDate.toISOString().slice(0, 10);
	}
}

/**
 * Format a UTC RFC3339 timestamp for display relative to a logical briefing date (YYYY-MM-DD).
 * Same-day timestamps return "HH:MM"; earlier days return e.g. "3d ago · 14:32".
 */
export function formatUtcTimeWithAge(
	utcIso: string | null | undefined,
	zone: string,
	referenceDateYmd?: string | null
): string {
	if (!utcIso) return '—';
	const d = new Date(utcIso);
	if (Number.isNaN(d.getTime())) return utcIso;
	const clock = formatUtcTime(utcIso, zone);
	const msgDay = todayDateInZone(zone, d);
	const refDay =
		referenceDateYmd && /^\d{4}-\d{2}-\d{2}$/.test(referenceDateYmd)
			? referenceDateYmd
			: todayDateInZone(zone);
	if (msgDay === refDay) return clock;
	const [my, mm, md] = msgDay.split('-').map(Number);
	const [ry, rm, rd] = refDay.split('-').map(Number);
	const diffDays = Math.round(
		(Date.UTC(ry, rm - 1, rd) - Date.UTC(my, mm - 1, md)) / 86_400_000
	);
	if (diffDays > 0 && diffDays <= 90) {
		return `${diffDays}d ago · ${clock}`;
	}
	try {
		const shortDate = new Intl.DateTimeFormat('en-US', {
			month: 'short',
			day: 'numeric',
			timeZone: zone
		}).format(d);
		return `${shortDate} · ${clock}`;
	} catch {
		return `${msgDay} · ${clock}`;
	}
}
