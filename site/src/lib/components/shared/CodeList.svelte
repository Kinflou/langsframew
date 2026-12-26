<script lang="ts">
	// Keys or test ids, comma-separated, each linked to its file when `locs` has it; – for none.
	import Code from './Code.svelte';
	import type { Location } from '#lib/data.svelte.ts';

	let { ids, locs }: { ids: string[] | null | undefined; locs?: Record<string, Location> } = $props();
</script>

{#each ids ?? [] as id, i (id)}{#if i}{', '}{/if}<Code text={id} loc={locs?.[id]} />{:else}–{/each}
