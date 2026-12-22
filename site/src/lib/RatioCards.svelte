<script lang="ts">
	// One card per declared comparison: its ratio and which side it favours, linking to the ratio page.
	import Card from './Card.svelte';
	import { onMount } from 'svelte';
	import { fmtNum, fmtRatio, errText, loadSummary, pairHref, pairId, pairLabel, pairUnit, ratioText, type Comparison, type Summary } from './data.svelte';

	let { comparisons }: { comparisons: Comparison[] } = $props();
	let ratios = $state<Summary['ratios'] | null>(null);
	let err = $state('');
	onMount(() => {
		loadSummary().then(
			(x) => (ratios = x.ratios),
			(e) => (err = errText(e))
		);
	});
</script>

{#if err}<p class="error">{err}</p>{/if}
<div class="cards">
	{#each comparisons as c (pairId(c))}
		{@const r = ratios?.[pairId(c)]}
		<Card href={pairHref(c)} kind="ratio" title={pairLabel(c)} tall data-comparison={pairId(c)}>
			{#if r}
				<div><span class="ratio">{fmtRatio(r.ratio)}</span> the {pairUnit(c)}</div>
				<div class="secondary small">{ratioText(c, r.ratio, r.better)}</div>
				<div class="muted small foot">Geometric mean of {fmtNum(r.keys)} {r.keys === 1 ? 'benchmark' : 'benchmarks'}</div>
			{:else if ratios}
				<div class="muted">No benchmarks in common.</div>
			{:else if !err}
				<div class="muted">loading…</div>
			{/if}
		</Card>
	{/each}
</div>

<style>
	.ratio {
		font-size: 32px;
		font-weight: 700;
		line-height: 1.2;
		font-variant-numeric: tabular-nums;
	}
</style>
