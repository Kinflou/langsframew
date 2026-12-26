<script lang="ts">
	import { page } from '$app/state';
	import RatioIndex from '#lib/components/ratio/RatioIndex.svelte';
	import { isRatioKind } from '#lib/data.svelte.ts';
	let kind = $derived(page.params.kind ?? '');
</script>

{#key kind}
	{#if isRatioKind(kind)}<RatioIndex {kind} />{:else}<p class="error">no kind of ratio "{kind}"</p>{/if}
{/key}
