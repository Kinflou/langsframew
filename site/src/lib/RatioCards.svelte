<script lang="ts">
	// One card per bench source compared against the baseline: its ratio, linking to the ratio page.
	import Card from './Card.svelte';
	import { onMount } from 'svelte';
	import { fmtNum, fmtRatio, errText, loadSummary, type Comparison, type Summary } from './data.svelte';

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
	{#each comparisons as c (c.href)}
		{@const r = ratios?.[c.other]}
		<Card href={c.href} kind="ratio" title={c.label} tall data-comparison={c.other}>
			{#if r}
				<div class="ratio">{fmtRatio(r.ratio)}</div>
				<div class="muted small foot">instructions vs {c.reference}, geometric mean of {fmtNum(r.keys)} {r.keys === 1 ? 'benchmark' : 'benchmarks'}</div>
			{:else if ratios}
				<div class="muted">No instruction counts in common.</div>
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
