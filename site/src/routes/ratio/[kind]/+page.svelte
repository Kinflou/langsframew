<script lang="ts">
	import { page } from '$app/state';
	import RatioIndex from '#lib/RatioIndex.svelte';
	import RatioMoved from '#lib/RatioMoved.svelte';
	import { isRatioKind } from '#lib/data.svelte.ts';
	let kind = $derived(page.params.kind ?? '');
</script>

{#key kind}
	{#if isRatioKind(kind)}<RatioIndex {kind} />{:else}<RatioMoved id={kind} />{/if}
{/key}
