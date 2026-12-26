<script lang="ts">
	import { page } from '$app/state';
	import RatioPage from '#lib/components/ratio/RatioPage.svelte';
	import { isRatioKind } from '#lib/data.svelte.ts';
	let kind = $derived(page.params.kind ?? '');
	let id = $derived(page.params.id ?? '');
</script>

{#key `${kind}/${id}`}
	{#if isRatioKind(kind)}<RatioPage {id} {kind} />{:else}<p class="error">no kind of ratio "{kind}"</p>{/if}
{/key}
