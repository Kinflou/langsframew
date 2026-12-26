<script lang="ts">
	// /ratio/<kind>/<id>/: one comparison (DATA.md "Comparisons"). Every side against one of them, the reference: a row each on
	// a logarithmic scale, then a table of the benchmarks with a column each. In the URL, `ref` is the reference's name,
	// `part` the benchmarks shown, `v` the versions, `<source>:<label>` each, and `show=values` has the benchmarks' numbers
	// in place of their ratios.
	import { onMount } from 'svelte';
	import { SvelteSet } from 'svelte/reactivity';
	import { page } from '$app/state';
	import Tip from '#lib/components/shared/Tip.svelte';
	import { UrlState } from '#lib/url.svelte.ts';
	import LoadErrors from '#lib/components/shared/LoadErrors.svelte';
	import VersionPicker from '#lib/components/shared/VersionPicker.svelte';
	import VirtualTable from '#lib/components/shared/VirtualTable.svelte';
	import type { Comparison, RatioKind } from '#lib/dataset.ts';
	import { RATIOS } from '#lib/kinds.ts';
	import { under } from '#lib/links.ts';
	import { errText, loadManifest } from '#lib/load.ts';
	import { openSource, type Source } from '#lib/source.svelte.ts';
	import { fmtNum, fmtUnit } from '#lib/format.ts';
	import { pickItems } from '#lib/pick.ts';
	import {
		fmtRatio, fmtTick, hue, numbersOf, overall, partOf, ratiosTo, sidesOf, ticks, WHOLE, type Numbers
	} from '#lib/ratio.ts';

	/** The most parts that get a column each; more are picked from a menu. */
	const COLUMNS = 8;
	/** The most compared sides whose cells have room for both a benchmark's number and its ratio. */
	const BOTH = 3;
	const names = new Intl.Collator('en', { numeric: true });

	let { id, kind }: { id: string; kind: RatioKind } = $props();
	/** The key that is all of the others together: a compile source's whole build. */
	let whole = $derived(kind === 'compile' ? WHOLE : undefined);
	const url = new UrlState(['ref', 'part', 'v', 'show']);

	let comparison = $state<Comparison | null>(null);
	/** Its published sources, by id. */
	let srcs = $state<Record<string, Source<RatioKind>>>({});
	let loaded = $state(false);
	let err = $state('');
	onMount(async () => {
		try {
			const m = await loadManifest();
			const c = m.comparisons.find((c) => c.id === id && c.kind === kind);
			if (!c) throw new Error(`no ${kind} comparison "${id}" in the manifest`);
			comparison = c;
			const ids = new Set(sidesOf(c).map((s) => s.source));
			const ok = m.sources.filter((s) => ids.has(s.id) && s.status === 'ok');
			srcs = Object.fromEntries(
				await Promise.all(ok.map(async (s) => [s.id, await openSource(s.id, kind)] as const))
			);
			loaded = true;
		} catch (e) {
			err = errText(e);
		}
	});

	/** The versions the URL names, by source; the newest where it names none. */
	let picked = $derived(
		new Map(
			(url.get('v') ?? '')
				.split(',')
				.filter((x) => x.includes(':'))
				.map((x) => x.split(':') as [string, string])
		)
	);
	let versions = $derived(
		Object.fromEntries(
			Object.entries(srcs).map(([sid, s]) => [sid, s.byLabel.get(picked.get(sid) ?? '') ?? s.latest()])
		)
	);
	$effect(() => {
		for (const [sid, s] of Object.entries(srcs)) void s.loadVersion(versions[sid]);
	});
	let ready = $derived(loaded && Object.entries(srcs).every(([sid, s]) => (void s.rev, s.hasVersion(versions[sid]))));
	const pickVersion = (sid: string, label: string) =>
		url.set({ v: [...new Map(picked).set(sid, label)].map((x) => x.join(':')).join(',') });

	// The sides are told by their places here, the declared reference first.
	let sides = $derived(comparison ? sidesOf(comparison) : []);
	let published = $derived(sides.flatMap((s, i) => (srcs[s.source] ? [i] : [])));
	let ref = $derived(published.find((i) => sides[i].name === url.get('ref')) ?? published[0] ?? 0);
	let numbers = $derived(
		sides.map((s): Numbers =>
			ready && srcs[s.source] ? numbersOf(srcs[s.source], s, versions[s.source]) : new Map()
		)
	);
	let ratios = $derived(numbers.map((own) => ratiosTo(numbers[ref], own)));
	/** The sides with a benchmark in common with the reference. */
	let others = $derived(published.filter((i) => i !== ref && ratios[i].size));
	/** The sides that aren't shown, each with why; only the reference when it has nothing to compare with. */
	let leftOut = $derived(
		sides.flatMap((s, i) => {
			if (numbers[i].size && (ratios[i].size || !numbers[ref].size)) return [];
			return [
				`${s.name} (${!srcs[s.source] ? 'not published yet' : numbers[i].size ? `nothing in common with ${sides[ref].name}` : `no ${s.metric} at this version`})`
			];
		})
	);

	/** The reference's benchmarks that another side has too. */
	let benchmarks = $derived([...(numbers[ref]?.keys() ?? [])].filter((b) => others.some((i) => ratios[i].has(b))));
	/** The benchmarks by the first part of their names, when that groups them. */
	let parts = $derived.by(() => {
		const count = new Map<string, number>();
		for (const b of benchmarks) count.set(partOf(b), (count.get(partOf(b)) ?? 0) + 1);
		if (count.size < 2 || count.size === benchmarks.length) return [];
		return [...count].map(([name, n]) => ({ name, n })).sort((a, b) => names.compare(a.name, b.name));
	});
	/** The benchmarks but for the whole build, which is all of the others. */
	const counted = (list: string[]) => list.filter((b) => b !== whole).length;
	let all = $derived({ name: '', n: counted(benchmarks) });
	/** The part shown; all of them when none is picked, or one that isn't there. */
	let shown = $derived(parts.find((p) => p.name === url.get('part')) ?? all);
	let columns = $derived(parts.length > COLUMNS ? [shown] : [all, ...parts]);

	/** A row per side, the lowest first: its ratios over the shown benchmarks, over each column's, and over all. */
	let rows = $derived.by(() => {
		if (!others.length) return [];
		const rows = [ref, ...others].map((i) => {
			const own = [...ratios[i]];
			const over = (part: string) => overall(part ? own.filter(([b]) => partOf(b) === part) : own, whole);
			return {
				i,
				name: sides[i].name,
				n: counted(own.map(([b]) => b)),
				shown: over(shown.name),
				columns: columns.map((c) => over(c.name)),
				all: over('')
			};
		});
		return rows.sort((a, b) => (a.shown?.mean ?? Infinity) - (b.shown?.mean ?? Infinity) || a.i - b.i);
	});
	let compared = $derived(rows.filter((r) => r.i !== ref));
	/** Those of them with a ratio over the shown benchmarks: from the first to the last. */
	let ends = $derived(compared.filter((r) => r.shown));
	let most = $derived(Math.max(...compared.map((r) => r.n)));

	/** Which way the reference's metric improves. */
	let better = $derived.by(() => {
		const m = srcs[sides[ref]?.source]?.index.metrics.find((m) => m.metric === sides[ref].metric);
		return m?.better ?? null;
	});
	/** Whether the ratios over all are the whole build's rather than means. */
	let byWhole = $derived(whole !== undefined && benchmarks.includes(whole));
	const things = $derived({ bench: 'benchmark', size: 'artifact', compile: 'crate' }[kind]);
	const written = (n: number) => (kind === 'bench' ? fmtNum(n) : fmtUnit(n, kind === 'size' ? 'bytes' : 's'));
	/** What the sides' numbers are of: their metric, without its runner. A variant's name is longer (`instructions-opt`). */
	let unit = $derived(sides.map((s) => s.metric.split('@')[0]).sort((a, b) => a.length - b.length)[0]);
	/** What the lead says a side uses. */
	let used = $derived(kind === 'compile' ? 'build time' : unit);
	/** The farthest any benchmark is from 1×, which gets the deepest colour. */
	let far = $derived(
		Math.max(
			0.05,
			...compared.flatMap((r) => [r.all!.low[1], r.all!.mean, r.all!.high[1]]).map((r) => Math.abs(Math.log(r)))
		)
	);
	const tint = (r: number) => `${(48 * (Math.abs(Math.log(r)) / far) ** 0.6).toFixed(1)}%`;

	/** The logarithmic scale of the shown ratios, 1× always on it: where a ratio is, in percent, and the labels there is room for. */
	let width = $state(0);
	let scale = $derived.by(() => {
		const reach = rows.flatMap((r) => (r.shown ? [r.shown.low[1], r.shown.mean, r.shown.high[1]] : []));
		const [min, max] = [Math.min(...reach), Math.max(...reach)];
		const room = Math.max(max / min, 1.05) ** 0.03;
		const [lo, hi] = [min / room, max * room];
		const at = (r: number) => (100 * Math.log(r / lo)) / Math.log(hi / lo);
		const marks = [1];
		for (const t of ticks(lo, hi))
			if (marks.every((m) => (Math.abs(at(t) - at(m)) / 100) * width >= 58)) marks.push(t);
		return { at, marks };
	});

	// The benchmarks' table: with more sides than there is room for both, a cell has the ratio or the number.
	let both = $derived(compared.length <= BOTH);
	let values = $derived(!both && url.get('show') === 'values');
	/** The cells that have the other one: a side's place and the benchmark. */
	const switched = new SvelteSet<string>();
	function showValues(v: boolean) {
		switched.clear();
		url.set({ show: v ? 'values' : null });
	}

	// Sorted by how far apart the sides are, by name, or by what one side's column has.
	type Sort = { by: 'apart' | 'name' | number; desc: boolean };
	const APART: Sort = { by: 'apart', desc: true };
	let text = $state('');
	let sort = $state(APART);
	let sorted = $derived(typeof sort.by === 'number' && !rows.some((r) => r.i === sort.by) ? APART : sort);
	let listed = $derived.by(() => {
		const { by, desc } = sorted;
		const t = text.trim().toLowerCase();
		const value = (b: string) => {
			if (by === 'name') return 0;
			if (by !== 'apart')
				return (values || by === ref ? numbers[by].get(b)?.value : ratios[by].get(b)) ?? (desc ? 0 : Infinity); // one it lacks goes last
			const rs = [1, ...others.flatMap((i) => ratios[i].get(b) ?? [])];
			return Math.max(...rs) / Math.min(...rs);
		};
		return (
			benchmarks
				.filter((b) => (!shown.name || partOf(b) === shown.name) && b.toLowerCase().includes(t))
				.map((name) => ({ name, value: value(name) }))
				// The whole build first, whatever the order.
				.sort(
					(a, b) =>
						+(b.name === whole) - +(a.name === whole) ||
						(desc ? b.value - a.value : a.value - b.value) ||
						(by === 'name' && desc ? -1 : 1) * names.compare(a.name, b.name)
				)
				.map((b) => b.name)
		);
	});
	function sortBy(by: Sort['by']) {
		sort = { by, desc: sorted.by === by ? !sorted.desc : by !== 'name' };
	}
	const arrow = (by: Sort['by']) => (sorted.by === by ? (sorted.desc ? ' ▾' : ' ▴') : '');
	const ariaSort = (by: Sort['by']) => (sorted.by === by ? (sorted.desc ? 'descending' : 'ascending') : undefined);

	/** A side's number for a benchmark, its ratio, and where its history is; null when it lacks it. */
	function cell(i: number, name: string) {
		const [own, over, ratio] = [numbers[i].get(name), numbers[ref].get(name), ratios[i].get(name)];
		if (!own || !over || ratio === undefined) return null;
		const s = srcs[sides[i].source];
		const of = (side: number, value: number) =>
			`${sides[side].name}: ${kind === 'compile' ? written(value) : `${fmtNum(value)} ${unit}`}`;
		return {
			ratio,
			value: written(own.value),
			href: under(`/${kind}/${s.index.id}/?s=${encodeURIComponent(s.seriesKey(own.i))}`),
			tip: [fmtRatio(ratio), name, of(i, own.value), of(ref, over.value)].join('\n')
		};
	}

	/** The benchmarks without a counterpart: the reference's that no other side has, and each other's that it doesn't. */
	let alone = $derived(
		[ref, ...others]
			.map((i) => ({
				name: sides[i].name,
				list: [...numbers[i].keys()].filter((b) =>
					i === ref ? !others.some((o) => ratios[o].has(b)) : !ratios[i].has(b)
				)
			}))
			.filter((x) => x.list.length)
	);
	let showAlone = $state(false);

	const count = (n: number) => `${fmtNum(n)} ${things}${n === 1 ? '' : 's'}`;
</script>

<svelte:head><title>{comparison?.title ?? id} · {RATIOS[kind].label} · {page.data.site.title}</title></svelte:head>

<p class="muted crumbs">
	<a href={under('/ratio/')}>Ratios</a> / <a href={under(RATIOS[kind].path)}>{RATIOS[kind].label}</a>
</p>
<h1>{comparison?.title ?? id}</h1>
{#if err}
	<p class="error">{err}</p>
{:else if !loaded}
	<p class="muted">loading…</p>
{:else}
	<p class="lead" data-testid="ratio-lead">
		{#if ends.length}
			{const [first, last] = $derived([ends[0], ends[ends.length - 1]])}
			{#if first === last}
				{first.name}
				{kind === 'compile' ? 'takes' : 'uses'} <strong>{fmtRatio(first.shown!.mean)}</strong> the {used} of {sides[
					ref
				].name},
			{:else}
				From <strong>{fmtRatio(first.shown!.mean)}</strong> ({first.name}) to
				<strong>{fmtRatio(last.shown!.mean)}</strong>
				({last.name}) the {used} of {sides[ref].name},
			{/if}
			{byWhole ? 'for the whole build' : `over ${count(shown.n)}${shown.name && ` of ${shown.name}`}`}.
			{#if better}{better === 'lower' ? 'Lower' : 'Higher'} is better.{/if}
		{/if}
	</p>
	{#if comparison?.note}<p class="muted note" data-testid="ratio-note">{comparison.note}</p>{/if}

	<div class="row">
		<label>
			compared with
			<select value={sides[ref].name} onchange={(e) => url.set({ ref: e.currentTarget.value })}>
				{#each published as i (i)}<option value={sides[i].name}>{sides[i].name}</option>{/each}
			</select>
		</label>
		{#if parts.length > COLUMNS}
			<label>
				part
				<select value={shown.name} onchange={(e) => url.set({ part: e.currentTarget.value })}>
					<option value="">all</option>
					{#each parts as p (p.name)}<option value={p.name}>{p.name}</option>{/each}
				</select>
			</label>
		{/if}
		{#each Object.entries(srcs) as [sid, s] (sid)}
			<div class="version">
				<span>{Object.keys(srcs).length > 1 ? s.index.title : 'version'}</span>
				<VersionPicker
					name={sid}
					items={pickItems(s)}
					value={s.index.versions[versions[sid]].label}
					onpick={(l) => pickVersion(sid, l)}
				/>
			</div>
		{/each}
	</div>

	<LoadErrors srcs={Object.values(srcs)} />
	{#if !ready}
		{#if !Object.values(srcs).some((s) => s.errors.size)}<p class="muted">loading…</p>{/if}
	{:else}
		{#if leftOut.length}<p class="secondary small" data-testid="ratio-left-out">
				Left out: {leftOut.join(', ')}.
			</p>{/if}
		{#if !rows.length}
			<p class="secondary" data-testid="ratio-nothing">No {things}s in common.</p>
		{:else}
			<Tip>
				<div class="scroll">
					<table class="sides" data-testid="ratio-sides">
						<thead>
							<tr>
								<th scope="col" aria-label="side"></th>
								<th class="plot" scope="col" aria-label="lowest, mean and highest">
									<div class="ticks" aria-hidden="true" bind:clientWidth={width}>
										{#each scale.marks as t (t)}<span
												class={{ one: t === 1 }}
												style:left="{scale.at(t)}%"
											>
												{fmtTick(t)}
											</span>{/each}
									</div>
								</th>
								{#each columns as c (c.name)}
									<th class="num" scope="col">
										{#if columns.length > 1}
											<button
												type="button"
												class="part"
												aria-pressed={c === shown}
												onclick={() => url.set({ part: c.name })}
											>
												{c.name || 'all'} <small>{fmtNum(c.n)}</small>
											</button>
										{:else}
											{#if byWhole}whole build{:else}{c.name || 'all'}
												<small>{fmtNum(c.n)}</small>{/if}
										{/if}
									</th>
								{/each}
							</tr>
						</thead>
						<tbody>
							{#each rows as r (r.i)}
								{const x = $derived(r.shown)}
								<tr
									class={{ ref: r.i === ref }}
									data-side={r.name}
									data-tip={x && r.i !== ref
										? [
												fmtRatio(x.mean),
												r.name,
												`lowest ${fmtRatio(x.low[1])}, ${x.low[0]}`,
												`highest ${fmtRatio(x.high[1])}, ${x.high[0]}`
											].join('\n')
										: undefined}
								>
									<th scope="row">
										{r.name}
										{#if r.i === ref}<span class="tag muted">
												compared with
											</span>{:else if r.n < most}<span class="tag muted">
												{fmtNum(r.n)} of {fmtNum(most)}
											</span>{/if}
									</th>
									<td class="plot">
										<div
											class="track"
											role="img"
											aria-label={x
												? `from ${fmtRatio(x.low[1])} to ${fmtRatio(x.high[1])}`
												: `none of these ${things}s`}
										>
											{#each scale.marks as t (t)}<span
													class={['tick', { one: t === 1 }]}
													style:left="{scale.at(t)}%"
												></span>{/each}
											{#if x}
												<span
													class="line"
													style:left="{scale.at(x.low[1])}%"
													style:width="{scale.at(x.high[1]) - scale.at(x.low[1])}%"
												></span>
												<span
													class="dot"
													style:left="{scale.at(x.mean)}%"
													style:background={hue(x.mean, better)}
												></span>
											{/if}
										</div>
									</td>
									{#each r.columns as o, k (k)}
										<td
											class={['num', { tinted: o && r.i !== ref }]}
											style:--hue={o && hue(o.mean, better)}
											style:--tint={o && tint(o.mean)}
										>
											{o ? fmtRatio(o.mean) : '–'}
										</td>
									{/each}
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
				<p class="muted small">
					Dot: the {byWhole ? 'whole build' : 'geometric mean'}. Line: from the lowest {things} to the highest.
					Logarithmic scale, lowest first.
					{#if columns.length > 1}Pick a column to see only its {things}s.{/if}
				</p>

				<div class="row each">
					<h2>Each {things}</h2>
					<label>filter <input type="text" bind:value={text} placeholder="name contains…" /></label>
					<div class="view">
						{#if !both}
							<div class="switch" role="group" aria-label="numbers shown">
								<button type="button" aria-pressed={!values} onclick={() => showValues(false)}>
									ratio
								</button>
								<button type="button" aria-pressed={values} onclick={() => showValues(true)}>
									{unit}
								</button>
							</div>
						{/if}
						<span class="legend muted small" aria-hidden="true">
							lower <span style:--lower={hue(0.5, better)} style:--higher={hue(2, better)}></span> higher
						</span>
					</div>
				</div>
				<div class={['benchmarks', { many: !both }]} data-testid="ratio-table">
					<VirtualTable rows={listed} height={560} empty="No {things}'s name contains that.">
						{#snippet header()}
							<tr>
								<th class="corner" scope="col" aria-sort={ariaSort('name')}>
									<button type="button" class="link sort" onclick={() => sortBy('name')}>
										{things}{arrow('name')}
									</button>
								</th>
								<th class="num side" scope="col" aria-sort={ariaSort(ref)}>
									<button type="button" class="link sort" onclick={() => sortBy(ref)}>
										{sides[ref].name}{arrow(ref)}
									</button><br /><small>
										{unit}
									</small>
								</th>
								{#each compared as r (r.i)}
									<th class="num side" scope="col" aria-sort={ariaSort(r.i)}>
										<button type="button" class="link sort" onclick={() => sortBy(r.i)}>
											{r.name}{arrow(r.i)}
										</button>
									</th>
								{/each}
							</tr>
						{/snippet}
						{#snippet row(b: string)}
							{const base = $derived(cell(ref, b))}
							<tr>
								<th class="name" scope="row" title={b}>{b}</th>
								<td class="num">
									{#if base}<a class="whole muted" href={base.href}>{base.value}</a>{/if}
								</td>
								{#each compared as r (r.i)}
									{const x = $derived(cell(r.i, b))}
									{const key = $derived(`${r.i} ${b}`)}
									{#if x}
										<td
											class="num tinted"
											style:--hue={hue(x.ratio, better)}
											style:--tint={tint(x.ratio)}
											data-tip={x.tip}
										>
											{#if both}
												<a class="value secondary" href={x.href}>{x.value}</a>
												{fmtRatio(x.ratio)}
											{:else}
												<button
													type="button"
													class={['whole', { secondary: switched.has(key) }]}
													onclick={() => switched.delete(key) || switched.add(key)}
												>
													{switched.has(key) === values ? fmtRatio(x.ratio) : x.value}
												</button>
											{/if}
										</td>
									{:else}
										<td class="num muted">–</td>
									{/if}
								{/each}
							</tr>
						{/snippet}
					</VirtualTable>
				</div>
				<p class="muted small">
					{#if sorted.by === 'apart'}Largest differences first.{:else}<button
							type="button"
							class="link"
							onclick={() => (sort = APART)}
						>
							Largest differences first
						</button>.{/if}
					{#if both}
						The numbers link to their history.
					{:else}
						Click a number to switch it between ratio and {unit}. The numbers of {sides[ref].name} link to their
						history.
					{/if}
				</p>
			</Tip>
		{/if}

		{#if alone.length}
			<details bind:open={showAlone} data-testid="ratio-only">
				<summary class="muted small">
					{count(alone.reduce((n, a) => n + a.list.length, 0))} without a counterpart
				</summary>
				{#if showAlone}
					{#each alone as a (a.name)}
						<p class="small">only in {a.name} ({fmtNum(a.list.length)})</p>
						<ul class="mono">
							{#each a.list as b (b)}<li>{b}</li>{/each}
						</ul>
					{/each}
				{/if}
			</details>
		{/if}
	{/if}
{/if}

<style>
	.lead {
		min-height: 1.45em;
		max-width: 80ch;
		margin: 6px 0;
		font-size: 16px;
		color: var(--text-secondary);
	}
	.lead strong {
		color: var(--text-primary);
	}
	.note {
		max-width: 90ch;
		margin: 6px 0;
		font-size: 13px;
	}
	.version {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
		align-items: center;
	}
	small {
		font-size: 12px;
		font-weight: 400;
		color: var(--text-muted);
	}
	.num {
		text-align: right;
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	/* The farther from 1×, the deeper. */
	.tinted {
		background: color-mix(in oklab, var(--hue) var(--tint), transparent);
	}

	/* The sides, a row each; their names stay in sight while the rest scrolls sideways. */
	.sides {
		width: 100%;
		border-collapse: separate;
		border-spacing: 0;
	}
	.sides th,
	.sides td {
		padding: 5px 10px;
		border-bottom: 1px solid var(--grid);
	}
	.sides tbody tr:last-child > * {
		border-bottom: 0;
	}
	.sides thead th {
		font-weight: 600;
		vertical-align: bottom;
		background: var(--surface-2);
	}
	.sides tbody th {
		font-weight: 400;
		text-align: left;
		white-space: nowrap;
		background: var(--surface-1);
	}
	.sides th:first-child {
		position: sticky;
		left: 0;
		z-index: 1;
	}
	.sides .ref > * {
		background: var(--surface-2);
	}
	.tag {
		margin-left: 6px;
		font-size: 12px;
	}
	.part,
	.switch button {
		padding: 2px 6px;
		background: none;
		border: 0;
		border-radius: 5px;
	}
	.part {
		margin: -2px -6px;
		font-weight: 600;
	}
	.part:hover,
	.switch button:hover {
		background: var(--surface-1);
	}
	.part[aria-pressed='true'],
	.switch [aria-pressed='true'] {
		background: var(--surface-1);
		box-shadow: 0 0 0 1px var(--text-muted);
	}

	/* Their ratios on the scale: its labels, then per row its lines, the reach and the mean. */
	.sides .plot {
		width: 46%;
		min-width: 230px;
		padding-inline: 16px;
		overflow: hidden;
	}
	.ticks {
		position: relative;
		height: 18px;
		font-size: 12px;
		font-weight: 400;
		color: var(--text-muted);
	}
	.ticks span {
		position: absolute;
		transform: translateX(-50%);
		white-space: nowrap;
	}
	.ticks .one {
		font-weight: 600;
		color: var(--text-primary);
	}
	.track {
		position: relative;
		height: 20px;
	}
	.track span {
		position: absolute;
	}
	/* Past the cell's edges, which clip it: as tall as the row, however tall that is. */
	.tick {
		inset-block: -100px;
		width: 1px;
		background: var(--grid);
	}
	.tick.one {
		background: none;
		border-left: 1.5px dashed var(--text-secondary);
	}
	.line {
		top: 9px;
		height: 2px;
		border-radius: 1px;
		background: var(--text-muted);
	}
	.dot {
		top: 4px;
		width: 12px;
		height: 12px;
		margin-left: -6px;
		border-radius: 50%;
		box-shadow: 0 0 0 2px var(--surface-1);
	}
	.ref .dot {
		box-shadow: 0 0 0 2px var(--surface-2);
	}

	/* The benchmarks, a column per side. A cell's text is as tall as its row, so a link or a button can fill it. */
	.benchmarks :global(tbody) {
		line-height: 27px;
	}
	.each {
		margin-top: 24px;
	}
	.each h2 {
		margin: 0;
	}
	.view {
		display: flex;
		flex-wrap: wrap;
		gap: 8px 20px;
		align-items: center;
		margin-left: auto;
	}
	.switch {
		display: flex;
		gap: 6px;
		padding: 3px;
		background: var(--surface-2);
		border-radius: 8px;
	}
	.legend {
		display: flex;
		gap: 8px;
		align-items: center;
	}
	.legend span {
		width: 120px;
		height: 10px;
		border-radius: 3px;
		background: linear-gradient(
			90deg,
			color-mix(in oklab, var(--lower) 48%, transparent),
			transparent,
			color-mix(in oklab, var(--higher) 48%, transparent)
		);
	}
	.corner {
		left: 0;
		z-index: 2;
		vertical-align: bottom;
	}
	.side {
		min-width: 82px;
		white-space: normal;
		vertical-align: bottom;
	}
	.sort {
		font-weight: 600;
		text-align: inherit;
		color: inherit;
		text-decoration: none;
	}
	.name {
		position: sticky;
		left: 0;
		height: 27px;
		padding: 0 8px;
		font-weight: 400;
		text-align: left;
		white-space: nowrap;
		background: var(--surface-1);
		border-bottom: 1px solid var(--grid);
	}
	/* A link or a button that is its whole cell. */
	.whole {
		--pad: 8px;
		display: block;
		width: calc(100% + 2 * var(--pad));
		margin: 0 calc(-1 * var(--pad));
		padding: 0 var(--pad);
		text-align: right;
		text-decoration: none;
		outline-offset: -2px;
	}
	button.whole {
		background: none;
		border: 0;
		border-radius: 0;
	}
	button.whole:hover {
		box-shadow: inset 0 0 0 1px var(--text-muted);
	}
	.value {
		margin-right: 6px;
		text-decoration: none;
	}
	a.whole:hover,
	.value:hover {
		text-decoration: underline;
	}
	/* Many sides, closer together. */
	.many {
		font-size: 13px;
	}
	.many .num {
		padding-inline: 6px;
	}
	.many .side {
		min-width: 66px;
	}
	.many .whole {
		--pad: 6px;
	}

	details {
		margin: 12px 0;
	}
	summary {
		cursor: pointer;
	}
	details ul {
		max-height: 240px;
		margin: 4px 0 8px;
		overflow: auto;
	}

	@media (max-width: 640px) {
		.sides th:first-child {
			min-width: 32vw;
			max-width: 40vw;
			white-space: normal;
			overflow-wrap: break-word;
		}
		.tag {
			display: block;
			margin-left: 0;
		}
		.sides .plot {
			min-width: 140px;
			padding-inline: 10px;
		}
		.name {
			max-width: 40vw;
			overflow: hidden;
			text-overflow: ellipsis;
		}
		.view {
			margin-left: 0;
		}
	}
</style>
