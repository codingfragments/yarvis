<script lang="ts">
	import { page } from '$app/state';
	import AskTrackerWorkspace from '$lib/components/trackers/AskTrackerWorkspace.svelte';

	const slug = $derived(page.params.slug ?? 'oli');
</script>

<AskTrackerWorkspace lockedTracker={slug} />
