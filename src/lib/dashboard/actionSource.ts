import { goto } from '$app/navigation';
import { openUrl } from '$lib/services/tauri';

export interface ResolvedActionSource {
	url: string;
	label: string;
	external: boolean;
}

interface ActionLike {
	source?: string | null;
	source_url?: string | null;
	source_label?: string | null;
	details?: string | null;
}

function extractUrlFromText(text: string | null | undefined): string | null {
	if (!text) return null;
	const m = text.match(/(?:https?:\/\/|obsidian:\/\/|slack:\/\/)\S+/i);
	if (!m) return null;
	return m[0].replace(/[),.;>\]]+$/, '');
}

function inferLabelFromUrl(url: string, fallbackSource?: string | null): string {
	const lower = url.toLowerCase();
	if (lower.includes('slack.com') || lower.startsWith('slack://')) return 'Slack';
	if (lower.includes('mail.google.com')) return 'Gmail';
	if (lower.includes('docs.google.com/document')) return 'Google Doc';
	if (lower.includes('docs.google.com/spreadsheets')) return 'Sheet';
	if (lower.includes('docs.google.com/presentation')) return 'Slides';
	if (lower.includes('drive.google.com')) return 'Drive';
	if (lower.includes('notes.granola.ai')) return 'Granola';
	if (lower.includes('github.com')) return 'GitHub';
	if (lower.includes('linear.app')) return 'Linear';
	if (lower.includes('notion.so') || lower.includes('notion.site')) return 'Notion';
	if (lower.includes('calendar.google.com')) return 'Calendar';
	if (lower.startsWith('obsidian://')) return 'Obsidian';
	if (lower.startsWith('/trackers/')) return 'Tracker';
	if (lower.startsWith('/dashboard')) return 'Dashboard';
	const src = (fallbackSource || '').trim().toLowerCase();
	if (src === 'slack') return 'Slack';
	if (src === 'email') return 'Email';
	if (src === 'calendar') return 'Calendar';
	if (src === 'doc') return 'Doc';
	if (src === 'tracker') return 'Tracker';
	return 'Source';
}

export function resolveActionSource(action: ActionLike): ResolvedActionSource | null {
	const rawUrl = action.source_url?.trim() || extractUrlFromText(action.details);
	if (!rawUrl) return null;
	const label = action.source_label?.trim() || inferLabelFromUrl(rawUrl, action.source);
	return {
		url: rawUrl,
		label,
		external: !rawUrl.startsWith('/')
	};
}

export async function openActionSource(source: ResolvedActionSource): Promise<void> {
	if (source.external) {
		await openUrl(source.url);
	} else {
		await goto(source.url);
	}
}
