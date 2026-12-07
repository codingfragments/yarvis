<script lang="ts">
	import {
		Calendar,
		CheckSquare,
		Compass,
		LayoutDashboard,
		Mail,
		MessageSquare
	} from 'lucide-svelte';
	import type { V2TabKey } from '$lib/stores/dashboardV2.svelte';
	import type { DayCountsV2 } from '$lib/types/dashboardV2';

	interface Props {
		activeTab: V2TabKey;
		counts: DayCountsV2 | null;
		onSelect: (tab: V2TabKey) => void;
	}

	let { activeTab, counts, onSelect }: Props = $props();

	const tabs = $derived([
		{
			key: 'summary' as V2TabKey,
			label: 'Summary',
			icon: LayoutDashboard,
			count: counts?.pending_questions ?? 0,
			accent: (counts?.pending_questions ?? 0) > 0
		},
		{
			key: 'calendar' as V2TabKey,
			label: 'Calendar',
			icon: Calendar,
			count: counts?.calendar ?? 0,
			accent: (counts?.conflicts ?? 0) > 0
		},
		{
			key: 'email' as V2TabKey,
			label: 'Email',
			icon: Mail,
			count: counts?.email ?? 0,
			accent: (counts?.email_act_today ?? 0) > 0
		},
		{
			key: 'slack' as V2TabKey,
			label: 'Slack',
			icon: MessageSquare,
			count: (counts?.slack_channels ?? 0) + (counts?.slack_dms ?? 0),
			accent: false
		},
		{
			key: 'research' as V2TabKey,
			label: 'Research',
			icon: Compass,
			count: counts?.research ?? 0,
			accent: false
		},
		{
			key: 'tasks' as V2TabKey,
			label: 'Tasks & Qs',
			icon: CheckSquare,
			count: (counts?.open_actions ?? 0) + (counts?.pending_questions ?? 0),
			accent: (counts?.pending_questions ?? 0) > 0
		}
	]);
</script>

<nav
	class="flex items-center gap-1 border-b border-base-content/10 overflow-x-auto"
	aria-label="Dashboard sections"
>
	{#each tabs as item (item.key)}
		{@const Icon = item.icon}
		{@const isActive = activeTab === item.key}
		<button
			type="button"
			class="flex items-center gap-1.5 px-3 py-2 text-xs font-medium border-b-2 transition-colors whitespace-nowrap cursor-pointer {isActive
				? 'border-primary text-primary'
				: 'border-transparent text-base-content/60 hover:text-base-content/90'}"
			onclick={() => onSelect(item.key)}
		>
			<Icon class="w-3.5 h-3.5" />
			<span>{item.label}</span>
			{#if item.count > 0}
				<span
					class="px-1.5 py-0.2 rounded-full font-mono text-[11px] {isActive
						? 'bg-primary/15 text-primary'
						: item.accent
							? 'bg-warning/15 text-warning'
							: 'bg-base-content/10 text-base-content/60'}"
				>
					{item.count}
				</span>
			{/if}
		</button>
	{/each}
</nav>
