<script lang="ts">
	// One card per comparison of one kind: a bar per side, its ratio to the reference. Each links to its page.
	import Card from '#lib/components/shared/Card.svelte';
	import { onMount } from 'svelte';
	import type { Comparison, Summary } from '#lib/dataset.ts';
	import { RATIOS } from '#lib/kinds.ts';
	import { errText, loadSummary } from '#lib/load.ts';
	import { fmtRatio, hue } from '#lib/ratio.ts';

	const MAX = 12;

	let { comparisons }: { comparisons: Comparison[] } = $props();
	let ratios = $state<Summary['ratios'] | null>(null);
	let err = $state('');
	onMount(() => {
		loadSummary().then(
			(x) => (ratios = x.ratios),
			(e) => (err = errText(e))
		);
	});

	/** A comparison's sides, the lowest first and those without a ratio last; and where a ratio is on the card's
	 * logarithmic scale, in percent. */
	function bars(c: Comparison) {
		const sides = c.sources.map((s, i) => ({ name: s.name, of: ratios?.[c.id]?.[i] ?? null }));
		sides.sort((a, b) => (a.of?.ratio ?? Infinity) - (b.of?.ratio ?? Infinity) || 0);
		const logs = [0, ...sides.flatMap((s) => (s.of ? [Math.log(s.of.ratio)] : []))];
		const [lo, hi] = [Math.min(...logs), Math.max(...logs)];
		return { sides, at: (r: number) => (100 * (Math.log(r) - lo)) / (hi - lo || 1) };
	}
</script>

{#if err}<p class="error">{err}</p>{/if}
<div class="ratios">
	{#each comparisons as c (c.id)}
		{const { sides, at } = $derived(bars(c))}
		<Card
			href="{RATIOS[c.kind].path}{c.id}/"
			kind="ratio"
			title={c.title}
			sub="vs {c.against.name}"
			data-comparison={c.id}
		>
			<div class="sides">
				{#each sides.slice(0, MAX) as s (s.name)}
					<div class="side" data-side={s.name}>
						<span class="secondary">{s.name}</span>
						<span class="bar" style:--one="{at(1)}%">
							{#if s.of}
								{const x = $derived(at(s.of.ratio))}
								<span
									class={{ less: s.of.ratio < 1 }}
									style:left="{Math.min(x, at(1))}%"
									style:width="{Math.abs(x - at(1))}%"
									style:background={hue(s.of.ratio, s.of.better)}
								></span>
							{/if}
						</span>
						<span class="ratio">{s.of ? fmtRatio(s.of.ratio) : '–'}</span>
					</div>
				{/each}
			</div>
			{#if sides.length > MAX}<div class="muted small">{sides.length - MAX} more</div>{/if}
		</Card>
	{/each}
</div>
<p class="muted small">
	{comparisons[0]?.kind === 'compile' ? "The whole build's time" : 'Geometric means over what they have in common'},
	on a logarithmic scale that starts at the side compared with. Each card has its own scale.
</p>

<style>
	/* Cards of very different heights: in columns, not rows. */
	.ratios {
		columns: 3 260px;
		column-gap: 12px;
		margin-top: 8px;
	}
	.ratios > :global(.card) {
		break-inside: avoid;
		margin-bottom: 12px;
	}
	.sides {
		display: grid;
		grid-template-columns: fit-content(62%) minmax(50px, 1fr) auto;
		gap: 4px 10px;
		align-items: center;
		margin-top: 4px;
		font-size: 13px;
	}
	.side {
		display: contents;
	}
	.bar {
		position: relative;
		height: 14px;
	}
	/* The side compared with, at 1×. */
	.bar::before {
		content: '';
		position: absolute;
		inset: 0 auto 0 var(--one);
		width: 1px;
		background: var(--text-muted);
	}
	.bar span {
		position: absolute;
		top: 3px;
		height: 8px;
		min-width: 2px;
		border-radius: 0 4px 4px 0;
	}
	.bar .less {
		border-radius: 4px 0 0 4px;
	}
	.ratio {
		text-align: right;
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
</style>
