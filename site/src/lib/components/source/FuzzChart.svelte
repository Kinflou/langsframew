<script lang="ts">
	import RangeSelect from '#lib/components/chart/RangeSelect.svelte';
	import { Locations } from '#lib/locations.svelte.ts';
	import { untrack } from 'svelte';
	import Chart, { type SeriesSpec } from '#lib/components/chart/Chart.svelte';
	import VerdictStrip from '#lib/components/chart/VerdictStrip.svelte';
	import FileLink from '#lib/components/shared/FileLink.svelte';
	import type { Source } from '#lib/source.svelte.ts';
	import { fmtNum } from '#lib/format.ts';
	import { MAX_SERIES, SERIES, freeSlot } from '#lib/pick.ts';
	import { ChartRange } from '#lib/range.svelte.ts';
	import type { Ctx } from './SourcePage.svelte';

	let { src, ctx }: { src: Source<'fuzz'>; ctx: Ctx } = $props();
	const S = untrack(() => src);
	const versions = S.index.versions;
	const metrics = S.index.metrics;
	const xs = versions.map((_, i) => i);
	const xLabel = (x: number) => versions[Math.round(x)]?.label ?? '';

	const targets = [
		...new Set(metrics.filter((m) => m.type === 'number' && m.key !== 'proptest').map((m) => m.key))
	].sort();
	const kinds = ['executions', 'corpus', 'findings', 'seconds'].filter((k) => metrics.some((m) => m.metric === k));

	let kind = $state(kinds[0] ?? 'executions');
	let slots = $state<Record<string, number>>({});
	function toggle(t: string) {
		if (t in slots) delete slots[t];
		else {
			const free = freeSlot(Object.values(slots));
			if (free >= 0) slots[t] = free;
		}
	}
	targets.slice(0, 4).forEach(toggle);
	/** What the page's group and filter leave. */
	let matching = $derived(S.matching(ctx.group, ctx.text, (m) => m.key));
	let shownTargets = $derived.by(() => {
		const keys = new Set(matching.map((i) => metrics[i].key));
		return targets.filter((t) => keys.has(t));
	});
	let properties = $derived(matching.filter((i) => metrics[i].type === 'verdict'));
	let selected = $derived(Object.entries(slots).sort((x, y) => x[1] - y[1]));

	const range = new ChartRange(S, () => ctx.marked);

	// Nulls stay null: a night that didn't run is a gap, never a zero.
	let ys = $derived(
		(void src.rev,
		selected.map(([t]) => {
			const i = S.find(t, kind);
			return i === undefined ? xs.map(() => null) : (src.columns[i].slice() as (number | null)[]);
		}))
	);
	let series = $derived<SeriesSpec[]>(selected.map(([t, s]) => ({ label: t, color: SERIES[s] })));
	let marks = $derived(src.releaseIdx.map((i) => ({ x: i, label: versions[i].release! })));
	let pins = $derived(ctx.marked.map((i) => ({ x: i, label: versions[i].label })));
	let strip = $derived.by(() => {
		void src.rev;
		const [lo, last] = range.shown;
		const hi = Math.min(versions.length - 1, last);
		const vs = Array.from({ length: hi - lo + 1 }, (_, k) => lo + k);
		return {
			vs,
			rows: properties.map((i) => ({
				name: metrics[i].key.replace(/^proptest\//, ''),
				vals: vs.map((v) => src.columns[i][v])
			}))
		};
	});
	const unit = (k: string) => metrics.find((m) => m.metric === k)?.unit ?? k;
	// Each target's file at the opened version, else the newest (DATA.md "Locations").
	let at = $derived(ctx.at ?? versions.length - 1);
	const locs = new Locations(
		() => src,
		() => at
	);
</script>

<div class="row">
	<label>
		measure
		<select bind:value={kind}>
			{#each kinds as k (k)}<option value={k}>{k}</option>{/each}
		</select>
	</label>
	<RangeSelect cycles={src.index.cycles} value={range.selected} onpick={range.pick} />
	<span class="muted">
		{#if pins.length}Solid lines: the chosen versions, their points ringed.{' '}{/if}Gaps are runs where the target
		didn't run. Click a point to open that version.
	</span>
</div>

<div class="panel">
	<Chart
		{xs}
		{ys}
		{series}
		{xLabel}
		{marks}
		{pins}
		xRange={range.shown}
		onrange={range.zoom}
		yLabel={unit(kind)}
		onpick={(x) => ctx.open(x)}
	/>
</div>

<details open={targets.length <= 12}>
	<summary>targets ({selected.length}/{MAX_SERIES} on the chart, {targets.length} in all)</summary>
	<div class="targets">
		{#each shownTargets as t (t)}
			<label>
				<input
					type="checkbox"
					checked={t in slots}
					disabled={!(t in slots) && selected.length >= MAX_SERIES}
					onchange={() => toggle(t)}
				/>
				{#if t in slots}<span class="swatch" style:background="var({SERIES[slots[t]]})"></span>{/if}
				{t}
				<FileLink loc={locs.of[t]} />
			</label>
		{/each}
	</div>
</details>

{#if properties.length}
	<h2>Property tests</h2>
	<p class="muted small">
		<span class="state"><span class="swatch s-pass"></span>pass</span>
		<span class="state"><span class="swatch s-fail"></span>fail</span>
		<span class="state"><span class="swatch s-none"></span>no verdict</span>
		· {strip.vs.length} versions in the chart's range
	</p>
	<VerdictStrip
		rows={strip.rows.map((r) => ({
			name: r.name,
			cells: r.vals.map((v, k) => ({ v, vi: strip.vs[k], label: versions[strip.vs[k]].label }))
		}))}
		onpick={(vi) => ctx.open(vi)}
	/>
{/if}
{#if ctx.at !== null}
	<p class="muted small">
		cases at {versions[ctx.at].label}: {fmtNum(src.columns[S.find('proptest', 'cases') ?? -1]?.[ctx.at])}
	</p>
{/if}

<style>
	.targets {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
		gap: 2px 12px;
		padding: 6px 0;
		max-height: 220px;
		overflow: auto;
	}
	.targets label {
		display: flex;
		gap: 6px;
		align-items: center;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
</style>
