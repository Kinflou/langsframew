<script lang="ts">
	// One card per bench source compared against the baseline: its ratio, linking to the ratio page.
	import { onMount } from 'svelte';
	import { fmtNum, fmtRatio, loadSummary, under, type Comparison, type Summary } from './data.svelte';

	let { comparisons }: { comparisons: Comparison[] } = $props();
	let ratios = $state<Summary['ratios'] | null>(null);
	let err = $state('');
	onMount(() => {
		loadSummary().then(
			(x) => (ratios = x.ratios),
			(e) => (err = String(e))
		);
	});
</script>

{#if err}<p class="error">{err}</p>{/if}
<div class="cards">
	{#each comparisons as c (c.href)}
		{@const r = ratios?.[c.other]}
		<a class="card" href={under(c.href)} data-comparison={c.other}>
			<div class="kind muted">ratio</div>
			<div class="title">{c.label}</div>
			{#if r}
				<div class="ratio">{fmtRatio(r.ratio)}</div>
				<div class="muted small">instructions vs {c.reference}, geometric mean of {fmtNum(r.keys)} {r.keys === 1 ? 'benchmark' : 'benchmarks'}</div>
			{:else if ratios}
				<div class="muted">No instruction counts in common.</div>
			{:else if !err}
				<div class="muted">loading…</div>
			{/if}
		</a>
	{/each}
</div>

<style>
	.cards {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
		gap: 12px;
		margin-top: 8px;
	}
	.card {
		display: flex;
		flex-direction: column;
		gap: 4px;
		padding: 12px 14px;
		background: var(--surface-1);
		border: 1px solid var(--border);
		border-radius: 8px;
		color: inherit;
		text-decoration: none;
		min-height: 174px;
	}
	.card:hover {
		border-color: var(--text-muted);
	}
	.kind {
		font-size: 12px;
		text-transform: uppercase;
		letter-spacing: 0.04em;
	}
	.title {
		font-weight: 600;
		font-size: 16px;
	}
	.ratio {
		font-size: 32px;
		font-weight: 700;
		line-height: 1.2;
		font-variant-numeric: tabular-nums;
	}
	.small {
		font-size: 12px;
		margin-top: auto;
	}
</style>
