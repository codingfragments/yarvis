<script lang="ts">
	import type { OliAskRecord, OliUpdateRecord } from '$lib/types/oli';

	interface Props {
		asks: OliAskRecord[];
		updates: OliUpdateRecord[];
		startDateIso: string;
		todayIso: string;
	}

	let { asks, updates, startDateIso, todayIso }: Props = $props();

	const W = 132;
	const H = 20;
	const DAY = 86_400_000;

	const startMs = $derived(Date.parse(startDateIso + 'T12:00:00Z'));
	const endMs = $derived(Date.parse(todayIso + 'T12:00:00Z'));
	const spanDays = $derived(Math.max(1, Math.round((endMs - startMs) / DAY) + 1));

	function xPos(d: string): number {
		const ms = Date.parse(d + 'T12:00:00Z');
		if (Number.isNaN(ms)) return 0;
		const clamped = Math.max(0, Math.min(spanDays, Math.round((ms - startMs) / DAY)));
		return Math.max(4, Math.min(W - 4, ((clamped + 0.5) / spanDays) * W));
	}

	function stateColor(st: string): string {
		switch (st) {
			case 'open':
				return '#ed8796'; // Catppuccin red
			case 'in_progress':
				return '#eed49f'; // yellow
			case 'answered':
				return '#a6da95'; // green
			case 'passed':
				return '#8087a2'; // overlay1
			default:
				return '#8aadf4'; // blue (fyi)
		}
	}

	function groupColor(g: string): string {
		switch (g) {
			case 'corpdev':
				return '#c6a0f6';
			case 'product':
				return '#8aadf4';
			case 'eng':
				return '#8bd5ca';
			case 'sales':
				return '#f5a97f';
			default:
				return '#939ab7';
		}
	}

	const replies = $derived.by(() => {
		const out: Array<{ date: string; group: string }> = [];
		for (const a of asks) {
			for (const r of a.responses) {
				if (r.date) out.push({ date: r.date, group: r.group || a.owner_group });
			}
		}
		for (const u of updates) {
			if (u.update_date) out.push({ date: u.update_date, group: u.owner_group });
		}
		return out;
	});
</script>

<svg
	width={W}
	height={H}
	viewBox="0 0 {W} {H}"
	class="shrink-0 overflow-visible"
	aria-hidden="true"
>
	<line x1="2" x2={W - 2} y1={H / 2} y2={H / 2} stroke="currentColor" stroke-opacity="0.18" stroke-width="1" />
	{#each replies as rep}
		<rect
			x={xPos(rep.date) - 1}
			y={H / 2 + 2}
			width="2"
			height="6"
			rx="0.5"
			fill={groupColor(rep.group)}
			opacity="0.85"
		/>
	{/each}
	{#each asks as a (a.id)}
		<circle
			cx={xPos(a.ask_date)}
			cy={H / 2}
			r="3.4"
			fill={stateColor(a.state)}
		/>
		{#each a.followups as fu}
			<circle
				cx={xPos(fu)}
				cy={H / 2}
				r="2.8"
				fill="none"
				stroke="#c6a0f6"
				stroke-width="1.3"
			/>
		{/each}
	{/each}
</svg>
