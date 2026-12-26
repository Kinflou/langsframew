<script lang="ts">
	// /ratio/<kind>/: every declared comparison of a kind as a card that links to its page.
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import RatioCards from './RatioCards.svelte';
	import type { Comparison, RatioKind } from '#lib/dataset.ts';
	import { RATIOS } from '#lib/kinds.ts';
	import { under } from '#lib/links.ts';
	import { errText, loadManifest } from '#lib/load.ts';

	let { kind }: { kind: RatioKind } = $props();
	let comparisons = $state<Comparison[] | null>(null);
	let err = $state('');
	onMount(() => {
		loadManifest().then(
			(m) => (comparisons = m.comparisons.filter((c) => c.kind === kind)),
			(e) => (err = errText(e))
		);
	});
</script>

<svelte:head><title>{RATIOS[kind].label} · {page.data.site.title}</title></svelte:head>

<p class="muted crumbs"><a href={under('/ratio/')}>Ratios</a></p>
<h1>{RATIOS[kind].label}</h1>
{#if err}
	<p class="error">{err}</p>
{:else if !comparisons}
	<p class="muted">loading…</p>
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
