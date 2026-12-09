<script lang="ts">
	import {
		Bookmark,
		BookOpen,
		Calendar,
		ExternalLink,
		FileText,
		Folder,
		Globe,
		GripVertical,
		Info,
		Layers,
		LayoutDashboard,
		Link,
		Mail,
		MessageSquare,
		MessageSquarePlus,
		Pencil,
		Rocket,
		Settings,
		Sparkles,
		Star,
		Target,
		Terminal,
		Trash2
	} from 'lucide-svelte';
	import { openUrl } from '$lib/services/tauri';
	import type { AppTileConfig } from '$lib/types';

	interface Props {
		tile: AppTileConfig;
		editMode?: boolean;
		selectedForMove?: boolean;
		isDragging?: boolean;
		onEditShortcut?: () => void;
		onDeleteShortcut?: () => void;
		onSelectForMove?: () => void;
		onStartPointerDrag?: (e: PointerEvent) => void;
	}

	let {
		tile,
		editMode = false,
		selectedForMove = false,
		isDragging = false,
		onEditShortcut,
		onDeleteShortcut,
		onSelectForMove,
		onStartPointerDrag
	}: Props = $props();

	const iconComponent = $derived.by(() => {
		if (tile.iconKey) {
			switch (tile.iconKey) {
				case 'globe':
					return Globe;
				case 'file':
					return FileText;
				case 'calendar':
					return Calendar;
				case 'mail':
					return Mail;
				case 'message':
					return MessageSquare;
				case 'folder':
					return Folder;
				case 'sparkles':
					return Sparkles;
				case 'bookmark':
					return Bookmark;
				case 'terminal':
					return Terminal;
				case 'rocket':
					return Rocket;
				case 'star':
					return Star;
				default:
					return Link;
			}
		}
		if (tile.id.startsWith('tracker:')) return Target;
		switch (tile.id) {
			case 'dashboard':
				return LayoutDashboard;
			case 'trackers':
				return Layers;
			case 'learning':
				return BookOpen;
			case 'feedback':
				return MessageSquarePlus;
			case 'about':
				return Info;
			case 'settings':
				return Settings;
			default:
				return null;
		}
	});

	function handleClick(e: MouseEvent) {
		if (editMode) {
			e.preventDefault();
			onSelectForMove?.();
			return;
		}
		if (tile.external) {
			e.preventDefault();
			void openUrl(tile.href);
		}
	}
</script>

{#if tile.available}
	{#if editMode}
		<!-- svelte-ignore a11y_no_static_element_interactions -->
		<!-- svelte-ignore a11y_click_events_have_key_events -->
		<div
			onpointerdown={(e) => onStartPointerDrag?.(e)}
			onclick={handleClick}
			class="tile-glow group relative flex flex-col items-center justify-center gap-2.5 h-full min-h-[124px]
				rounded-xl bg-base-200/45 p-4 border transition-all select-none touch-none {isDragging
				? 'opacity-35 scale-95 border-primary border-dashed cursor-grabbing'
				: selectedForMove
					? 'border-primary ring-2 ring-primary/40 bg-primary/10 cursor-grabbing'
					: 'border-dashed border-base-content/25 hover:border-primary/60 cursor-grab'}"
		>
			<span
				class="absolute top-2 left-2 text-base-content/40 group-hover:text-primary transition-colors"
				title="Drag to move or click then click target cell"
			>
				<GripVertical class="w-3.5 h-3.5" />
			</span>
			{#if tile.isShortcut}
				<div class="absolute top-1.5 right-1.5 flex items-center gap-0.5">
					<button
						type="button"
						data-no-drag="true"
						class="btn btn-ghost btn-xs btn-square h-6 w-6 min-h-6 text-base-content/60 hover:text-primary"
						title="Edit shortcut"
						onpointerdown={(e) => e.stopPropagation()}
						onclick={(e) => {
							e.preventDefault();
							e.stopPropagation();
							onEditShortcut?.();
						}}
					>
						<Pencil class="w-3 h-3" />
					</button>
					<button
						type="button"
						data-no-drag="true"
						class="btn btn-ghost btn-xs btn-square h-6 w-6 min-h-6 text-base-content/60 hover:text-error"
						title="Delete shortcut"
						onpointerdown={(e) => e.stopPropagation()}
						onclick={(e) => {
							e.preventDefault();
							e.stopPropagation();
							onDeleteShortcut?.();
						}}
					>
						<Trash2 class="w-3 h-3" />
					</button>
				</div>
			{/if}

			{#if iconComponent}
				{@const Icon = iconComponent}
				<div
					class="w-10 h-10 rounded-lg bg-base-300/60 border border-base-content/10 flex items-center justify-center"
					style:color={tile.accent}
				>
					<Icon class="w-5 h-5" />
				</div>
			{:else}
				<span class="text-3xl">{tile.icon}</span>
			{/if}
			<span class="text-sm font-medium text-base-content text-center leading-tight line-clamp-1">
				{tile.label}
			</span>
			<span class="text-xs text-base-content/50 text-center leading-snug line-clamp-1">
				{tile.description}
			</span>
		</div>
	{:else}
		<a
			href={tile.external ? undefined : tile.href}
			onclick={handleClick}
			class="tile-glow group relative flex flex-col items-center justify-center gap-2.5 h-full min-h-[124px]
				rounded-xl bg-base-200/45 p-4 no-underline
				border border-base-content/10 hover:border-primary/35 hover:bg-base-200/80 transition-all select-none cursor-pointer"
		>
			{#if tile.external}
				<span
					class="absolute top-2.5 right-2.5 text-base-content/30 group-hover:text-primary/80 transition-colors"
					title="Opens externally"
				>
					<ExternalLink class="w-3 h-3" />
				</span>
			{/if}

			{#if iconComponent}
				{@const Icon = iconComponent}
				<div
					class="w-10 h-10 rounded-lg bg-base-300/60 border border-base-content/10 flex items-center justify-center transition-transform group-hover:scale-105"
					style:color={tile.accent}
				>
					<Icon class="w-5 h-5" />
				</div>
			{:else}
				<span class="text-3xl transition-transform group-hover:scale-110">{tile.icon}</span>
			{/if}
			<span class="text-sm font-medium text-base-content text-center leading-tight line-clamp-1">
				{tile.label}
			</span>
			<span class="text-xs text-base-content/50 text-center leading-snug line-clamp-1">
				{tile.description}
			</span>
		</a>
	{/if}
{:else}
	<div
		class="flex flex-col items-center justify-center gap-2.5 h-full min-h-[124px]
			rounded-xl bg-base-200/25 p-4
			border border-base-content/5 opacity-40 cursor-not-allowed"
	>
		<span class="text-2xl">{tile.icon}</span>
		<span class="text-sm font-medium text-base-content/60">{tile.label}</span>
		<span class="text-[10px] text-base-content/30 font-pixel tracking-wider">SOON</span>
	</div>
{/if}
