<script lang="ts">
	// /ratio/: every declared comparison as a card; `?pair=<id>` opens one, `other` and `ref` pick its sides' versions.
	import { onMount } from 'svelte';
	import RatioCards from '#lib/RatioCards.svelte';
	import { UrlState } from '#lib/url.svelte.ts';
	import VersionPicker from '#lib/VersionPicker.svelte';
	import VirtualTable from '#lib/VirtualTable.svelte';
	import { pickItems } from '#lib/pick.ts';
	import { page } from '$app/state';
	import { fmtNum, fmtRatio, errText, inGroup, loadManifest, openSource, betterOf, pairLabel, RATIOS, ratioText, unitOf, workOf, type Manifest, type Source, under } from '#lib/data.svelte.ts';

	const url = new UrlState(['pair', 'ref', 'other', 'metric']);

	let manifest = $state<Manifest | null>(null);
	let err = $state('');
	let loaded = $state<Record<string, Source>>({});
	let group = $state('');
	let text = $state('');
	/** The family picked in the list: the table shows only its keys. */
	let picked = $state('');
	let sortBy = $state<'ratio' | 'key'>('ratio');
	let desc = $state(true);
	let showOnly = $state(false);

	onMount(() => {
		loadManifest().then(
			(m) => (manifest = m),
			(e) => (err = errText(e))
		);
	});

	/** `?ref=<source>:<label>`: the label is optional (the newest version). */
	function parse(v: string | null): [string, string | null] | null {
		if (!v) return null;
		const i = v.indexOf(':');
		return i < 0 ? [v, null] : [v.slice(0, i), v.slice(i + 1) || null];
	}
	let pairs = $derived(manifest?.comparisons ?? []);
	/** Whether the URL names a comparison: without one, the page lists them all. */
	let named = $derived(!!url.get('pair') || !!url.get('other') || !!url.get('ref'));
	/** The declared pair the URL names, by its id or by its sides' sources (either may be left out); undefined when it names none, or one that isn't declared. */
	let pair = $derived.by(() => {
		if (!named) return undefined;
		const id = url.get('pair');
		if (id) return pairs.find((c) => c.id === id);
		const [other, ref] = [parse(url.get('other'))?.[0], parse(url.get('ref'))?.[0]];
		return pairs.find((c) => (!other || c.source.source === other) && (!ref || c.against.source === ref));
	});
	let refId = $derived(pair?.against.source ?? '');
	let otherId = $derived(pair?.source.source ?? '');
	/** Both sides are of one source: one version picker sets both, so they are always of the same commit. */
	let within = $derived(!!pair && refId === otherId);
	/** The pair's sides without a published report. */
	let missing = $derived(
		pair ? [pair.source, pair.against].filter((x) => manifest!.sources.find((s) => s.id === x.source)?.status !== 'ok') : []
	);

	// Load whatever the URL names.
	$effect(() => {
		for (const id of new Set([refId, otherId])) {
			if (!id || missing.length || loaded[id]) continue;
			openSource(id).then(
				(s) => (loaded[id] = s),
				(e) => (err = errText(e))
			);
		}
	});

	let refSrc = $derived(loaded[refId]);
	let otherSrc = $derived(loaded[otherId]);
	function versionOf(s: Source | undefined, param: string | null): number | null {
		if (!s) return null;
		const l = parse(param)?.[1];
		return (l ? s.byLabel.get(l) : undefined) ?? s.latest();
	}
	let otherMetrics = $derived([...new Set(otherSrc?.index.metrics.map((m) => m.metric) ?? [])]);
	let metric = $derived.by(() => {
		const m = url.get('metric');
		if (m && otherMetrics.includes(m)) return m;
		return pair?.source.metric ?? '';
	});
	/** The reference's, which follows a pick when the sides are one source's and declared the same. */
	let refMetric = $derived(within && pair!.source.metric === pair!.against.metric ? metric : (pair?.against.metric ?? ''));
	/** Which way the metric improves. */
	let better = $derived.by(() => {
		const m = otherSrc?.index.metrics.find((m) => m.metric === metric);
		return m ? betterOf(m, 'bench') : null;
	});
	let refV = $derived(versionOf(refSrc, url.get(within ? 'other' : 'ref')));
	let otherV = $derived(versionOf(otherSrc, url.get('other')));

	$effect(() => {
		if (refSrc && refV !== null) refSrc.loadVersion(refV);
		if (otherSrc && otherV !== null) otherSrc.loadVersion(otherV);
	});

	function pickPair(id: string) {
		url.set({ pair: id, other: null, ref: null, metric: null });
	}
	function pickVersion(side: 'ref' | 'other', label: string) {
		url.set({ pair: pair!.id, [side]: `${side === 'ref' ? refId : otherId}:${label}` });
	}

	interface Row {
		key: string;
		metric: string;
		name: string;
		group: string | null;
		family: string;
		r: number;
		o: number;
		ratio: number;
		/** Its metric's index in each source. */
		ri: number;
		oi: number;
	}
	const family = (key: string) => key.split('/')[0];

	let ready = $derived(
		(void refSrc?.rev, void otherSrc?.rev, !!refSrc && !!otherSrc && refV !== null && otherV !== null && refSrc.hasVersion(refV) && otherSrc.hasVersion(otherV))
	);

	/** Every key both sides have a number for, plus the ones only one side has. */
	let joined = $derived.by(() => {
		const rows: Row[] = [];
		const onlyRef: string[] = [];
		const onlyOther: string[] = [];
		if (!ready || !refSrc || !otherSrc || refV === null || otherV === null) return { rows, onlyRef, onlyOther };
		void refSrc.rev, otherSrc.rev, metric;
		const theirs = new Map<string, { v: number; i: number }>();
		const have = new Set<string>();
		otherSrc.index.metrics.forEach((m, i) => {
			const v = otherSrc!.columns[i][otherV!];
			const name = m.metric === metric ? workOf(pair!.source, m.key) : null;
			if (name !== null && typeof v === 'number') theirs.set(name, { v, i });
		});
		refSrc.index.metrics.forEach((m, i) => {
			const name = m.metric === refMetric ? workOf(pair!.against, m.key) : null;
			if (name === null) return;
			have.add(name);
			const r = refSrc!.columns[i][refV!];
			if (typeof r !== 'number') return;
			const o = theirs.get(name);
			if (o === undefined) onlyRef.push(name);
			else if (r > 0) {
				rows.push({ key: name, metric, name, group: m.group, family: family(name), r, o: o.v, ratio: o.v / r, ri: i, oi: o.i });
			}
		});
		for (const k of theirs.keys()) if (!have.has(k)) onlyOther.push(k);
		return { rows, onlyRef, onlyOther };
	});

	function geomean(rs: Row[]) {
		let sum = 0,
			n = 0;
		for (const x of rs) if (x.ratio > 0) ((sum += Math.log(x.ratio)), n++);
		return n ? Math.exp(sum / n) : null;
	}
	let summary = $derived.by(() => {
		const fams = new Map<string, Row[]>();
		for (const r of joined.rows) (fams.get(r.family) ?? fams.set(r.family, []).get(r.family)!).push(r);
		return {
			all: geomean(joined.rows),
			families: [...fams].map(([name, rs]) => ({ name, n: rs.length, g: geomean(rs) }))
		};
	});
	let groups = $derived([...new Set(joined.rows.map((r) => r.group).filter((g): g is string => !!g))].sort());

	// A family the picked sources don't share filters nothing.
	let fam = $derived(summary.families.some((f) => f.name === picked) ? picked : '');

	// The list is in the table's order.
	let families = $derived.by(() => {
		const s = desc ? -1 : 1;
		const byName = (x: { name: string }, y: { name: string }) => x.name.localeCompare(y.name, undefined, { numeric: true });
		return [...summary.families].sort((x, y) => (sortBy === 'key' ? s * byName(x, y) : s * ((x.g ?? 0) - (y.g ?? 0)) || byName(x, y)));
	});

	/** A source's page with one benchmark on the chart. */
	const history = (s: Source, i: number) => under(`/bench/${s.index.id}/?s=${encodeURIComponent(s.seriesKey(i))}`);

	let rows = $derived.by(() => {
		const t = text.toLowerCase();
		const out = joined.rows.filter(
			(r) => (!fam || r.family === fam) && inGroup(r.group, group) && (!t || r.name.toLowerCase().includes(t))
		);
		const s = desc ? -1 : 1;
		out.sort((x, y) => (sortBy === 'key' ? s * x.name.localeCompare(y.name) : s * (x.ratio - y.ratio) || x.name.localeCompare(y.name)));
		return out;
	});

	function sort(by: 'ratio' | 'key') {
		if (sortBy === by) desc = !desc;
		else ((sortBy = by), (desc = by === 'ratio'));
	}
	const arrow = (by: string) => (sortBy === by ? (desc ? ' ▾' : ' ▴') : '');
</script>

<svelte:head><title>{RATIOS} · {page.data.site.title}</title></svelte:head>

<h1>{#if named}<a href={under('/ratio/')}>{RATIOS}</a>{:else}{RATIOS}{/if}</h1>
{#if err}<p class="error">{err}</p>{/if}

{#snippet picker()}
	<select value={pair?.id ?? ''} aria-label="comparison" onchange={(e) => pickPair(e.currentTarget.value)}>
		{#if !pair}<option value="" disabled>pick a comparison</option>{/if}
		{#each pairs as c (c.id)}<option value={c.id}>{pairLabel(c)}</option>{/each}
	</select>
{/snippet}

{#if !manifest || !url.ready}
	{#if !err}<p class="muted">loading…</p>{/if}
{:else if !pairs.length}
	<p class="secondary" data-testid="ratio-none">No comparisons are declared.</p>
{:else if !named}
	<p class="secondary">{pairs.length} {pairs.length === 1 ? 'comparison' : 'comparisons'}</p>
	<RatioCards comparisons={pairs} />
{:else if !pair}
	<p class="secondary" data-testid="ratio-undeclared">This comparison isn't declared.</p>
	<div class="row">{@render picker()}</div>
{:else if missing.length}
	<p class="secondary" data-testid="ratio-unpublished">
		{pairLabel(pair)}: {missing.map((x) => x.name).join(' and ')} {missing.length === 1 ? "hasn't" : "haven't"} published benchmarks yet.
	</p>
	{#if pairs.length > 1}<div class="row">{@render picker()}</div>{/if}
{:else}
	<p class="secondary" data-testid="ratio-text">
		{pair.source.name}'s {metric} over {pair.against.name}'s {refMetric}, on the same benchmarks.
		{#if summary.all !== null}
			<strong>{fmtRatio(summary.all)} the {unitOf(refMetric)}</strong>: {ratioText(pair, summary.all, better)}
		{/if}
	</p>
	{#if pair.note}<p class="muted note" data-testid="ratio-note">{pair.note}</p>{/if}

	<div class="row">
		{#if pairs.length > 1}{@render picker()}{/if}
		<span>{within ? 'version' : pair.source.name}</span>
		{#if otherSrc && otherV !== null}
			<VersionPicker name="other" items={pickItems(otherSrc)} value={otherSrc.index.versions[otherV].label} onpick={(l) => pickVersion('other', l)} />
		{/if}
		{#if !within}
			<span>{pair.against.name}</span>
			{#if refSrc && refV !== null}
				<VersionPicker name="ref" items={pickItems(refSrc)} value={refSrc.index.versions[refV].label} onpick={(l) => pickVersion('ref', l)} />
			{/if}
		{/if}
		{#if otherMetrics.length > 1 || !otherMetrics.includes(metric)}
			<label>metric
				<select value={metric} aria-label="other metric" onchange={(e) => url.set({ metric: e.currentTarget.value })}>
					{#if !otherMetrics.includes(metric)}<option value={metric}>{metric}</option>{/if}
					{#each otherMetrics as m (m)}<option value={m}>{m}</option>{/each}
				</select>
			</label>
		{/if}
	</div>

	{#if !ready}
		<p class="muted">loading…</p>
	{:else}
		<div class="row">
			<label>group
				<select bind:value={group}>
					<option value="">all</option>
					{#each groups as g (g)}<option value={g}>{g}</option>{/each}
				</select>
			</label>
			<label>filter <input type="text" bind:value={text} placeholder="name contains…" /></label>
			<span class="muted">Click a count to see that benchmark's history.</span>
		</div>

		<div class="split">
			<div class="families" role="group" aria-label="families" data-testid="ratio-summary">
				<button type="button" class="all" aria-pressed={!fam} onclick={() => (picked = '')}>
					<span class="name">all <span class="muted">{fmtNum(joined.rows.length)}</span></span>
					<span data-testid="ratio-geomean">{fmtRatio(summary.all)}</span>
				</button>
				{#each families as f (f.name)}
					<button type="button" aria-pressed={fam === f.name} title={f.name} onclick={() => (picked = fam === f.name ? '' : f.name)}>
						<span class="name">{f.name} <span class="muted">{fmtNum(f.n)}</span></span>
						<span>{fmtRatio(f.g)}</span>
					</button>
				{/each}
			</div>
			<div data-testid="ratio-table">
				<VirtualTable {rows} height={480} empty="No keys in common at these versions.">
					{#snippet header()}
						<tr>
							<th><button type="button" class="link" onclick={() => sort('key')}>key{arrow('key')}</button></th>
							<th class="num">{pair.against.name}</th>
							<th class="num">{pair.source.name}</th>
							<th class="num"><button type="button" class="link" onclick={() => sort('ratio')}>ratio{arrow('ratio')}</button></th>
						</tr>
					{/snippet}
					{#snippet row(r: Row)}
						<tr>
							<td title={r.name}>{r.name}</td>
							<td class="num"><a href={history(refSrc, r.ri)}>{fmtNum(r.r)}</a></td>
							<td class="num"><a href={history(otherSrc, r.oi)}>{fmtNum(r.o)}</a></td>
							<td class="num">{fmtRatio(r.ratio)}</td>
						</tr>
					{/snippet}
				</VirtualTable>
			</div>
		</div>
		<p class="muted small">A family is the first part of its benchmarks' names; its ratio is their geometric mean.</p>

		<p class="muted small" data-testid="ratio-only">
			{fmtNum(joined.onlyRef.length)} keys only in {pair.against.name}, {fmtNum(joined.onlyOther.length)} only in {pair.source.name}.
			{#if joined.onlyRef.length + joined.onlyOther.length}
				<button type="button" class="link" onclick={() => (showOnly = !showOnly)}>{showOnly ? 'hide' : 'show'}</button>
			{/if}
		</p>
		{#if showOnly}
			<div class="only">
				{#each [{ side: pair.against, list: joined.onlyRef }, { side: pair.source, list: joined.onlyOther }] as { side, list } (side)}
					{#if list.length}
						<details open>
							<summary>only in {side.name} ({list.length})</summary>
							<ul class="mono">
								{#each list as k (k)}<li>{k}</li>{/each}
							</ul>
						</details>
					{/if}
				{/each}
			</div>
		{/if}
	{/if}
{/if}

<style>
	h1 a {
		color: inherit;
		text-decoration: none;
	}
	h1 a:hover {
		text-decoration: underline;
	}
	.note {
		font-size: 13px;
		max-width: 80ch;
	}
	/* The families beside the table, each scrolling on its own; above it when narrow. */
	.split {
		display: grid;
		grid-template-columns: 240px minmax(0, 1fr);
		gap: 12px;
		align-items: start;
	}
	.families {
		display: flex;
		flex-direction: column;
		max-height: 480px;
		overflow-y: auto;
		background: var(--surface-1);
		border: 1px solid var(--border);
		border-radius: 8px;
	}
	.families button {
		display: flex;
		justify-content: space-between;
		gap: 12px;
		flex: none;
		padding: 4px 10px;
		font: inherit;
		color: inherit;
		text-align: left;
		background: var(--surface-1);
		border: 0;
		border-radius: 0;
		font-variant-numeric: tabular-nums;
		cursor: pointer;
	}
	.families button:hover {
		background: var(--surface-2);
	}
	.families button[aria-pressed='true'] {
		background: var(--surface-2);
		box-shadow: inset 3px 0 var(--series-1);
	}
	.families .all {
		position: sticky;
		top: 0;
		padding-block: 8px;
		font-size: 16px;
		font-weight: 700;
		border-bottom: 1px solid var(--border);
	}
	.name {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	@media (max-width: 760px) {
		.split {
			grid-template-columns: minmax(0, 1fr);
		}
		.families {
			max-height: 180px;
		}
	}
	.link {
		font-weight: 600;
		color: inherit;
		text-decoration: none;
	}
	.only ul {
		max-height: 240px;
		overflow: auto;
		font-size: 12px;
		margin: 4px 0 8px;
	}
</style>
