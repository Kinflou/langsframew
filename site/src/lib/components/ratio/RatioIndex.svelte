<script lang="ts">
	// /ratio/<kind>/: every declared comparison of a kind as a card that links to its page.
	import { page } from '$app/state';
	import LoadState from '#lib/components/shared/LoadState.svelte';
	import RatioCards from './RatioCards.svelte';
	import type { RatioKind } from '#lib/dataset.ts';
	import { RATIOS } from '#lib/kinds.ts';
	import { under } from '#lib/links.ts';
	import { loadManifest } from '#lib/load.ts';
	import { Loading } from '#lib/loading.svelte.ts';

	let { kind }: { kind: RatioKind } = $props();
	const manifest = new Loading(loadManifest);
	let comparisons = $derived(manifest.value?.comparisons.filter((c) => c.kind === kind));
</script>

<svelte:head><title>{RATIOS[kind].label} · {page.data.site.title}</title></svelte:head>

<p class="muted crumbs"><a href={under('/ratio/')}>Ratios</a></p>
<h1>{RATIOS[kind].label}</h1>
{#if !comparisons}
	<LoadState of={manifest} />
{:else if !comparisons.length}
	<p class="secondary" data-testid="ratio-none">
		No comparisons of {{ bench: 'benchmarks', size: 'sizes', compile: 'compile times' }[kind]} are declared.
	</p>
{:else}
	<p class="secondary">
		{comparisons.length}
		{comparisons.length === 1 ? 'comparison' : 'comparisons'}, each with every side on one page.
	</p>
	<RatioCards {comparisons} />
{/if}
