<script lang="ts">
	import { onMount } from 'svelte';
	import { UrlState } from '#lib/url.svelte.ts';
	import VersionPicker from '#lib/VersionPicker.svelte';
	import VirtualTable from '#lib/VirtualTable.svelte';
	import { pickItems } from '#lib/pick.ts';
	import { page } from '$app/state';
	import { fmtNum, fmtRatio, loadManifest, loadSource, ratioTitle, type ManifestSource, type Source, under } from '#lib/data.svelte.ts';

	const REFERENCE = page.data.site.baseline?.source;
	const url = new UrlState(['ref', 'other', 'metric']);

	let benches = $state<ManifestSource[] | null>(null);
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
			(m) => (benches = m.sources.filter((s) => s.kind === 'bench' && s.status === 'ok')),
			(e) => (err = String(e.message ?? e))
		);
	});

	/** `?ref=<source>:<label>`: the label is optional (the newest version). */
	function parse(v: string | null): [string, string | null] | null {
		if (!v) return null;
		const i = v.indexOf(':');
		return i < 0 ? [v, null] : [v.slice(0, i), v.slice(i + 1) || null];
	}
	let ids = $derived(benches?.map((b) => b.id) ?? []);
	let refId = $derived.by(() => {
		const p = parse(url.get('ref'));
		return p && ids.includes(p[0]) ? p[0] : REFERENCE && ids.includes(REFERENCE) ? REFERENCE : (ids[0] ?? '');
	});
	let otherId = $derived.by(() => {
		const p = parse(url.get('other'));
		return p && ids.includes(p[0]) ? p[0] : (ids.find((i) => i !== refId) ?? '');
	});
	let enough = $derived(benches !== null && benches.length >= 2);

	// Load whatever the URL names.
	$effect(() => {
		for (const id of [refId, otherId]) {
			if (!id || !enough || loaded[id]) continue;
			loadSource(id).then(
				async (s) => {
					await s.loadInitial();
					loaded[id] = s;
				},
				(e) => (err = String(e.message ?? e))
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
		return otherMetrics.includes('instructions-opt') ? 'instructions-opt' : 'instructions';
	});
	let refV = $derived(versionOf(refSrc, url.get('ref')));
	let otherV = $derived(versionOf(otherSrc, url.get('other')));

	$effect(() => {
		if (refSrc && refV !== null) refSrc.loadVersion(refV);
		if (otherSrc && otherV !== null) otherSrc.loadVersion(otherV);
	});

	async function pickSource(side: 'ref' | 'other', id: string) {
		const s = await loadSource(id);
		await s.loadInitial();
		loaded[id] = s;
		url.set({ [side]: `${id}:${s.index.versions.at(-1)!.label}`, ...(side === 'other' ? { metric: null } : {}) });
	}
	function pickVersion(side: 'ref' | 'other', label: string) {
		url.set({ [side]: `${side === 'ref' ? refId : otherId}:${label}` });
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
		otherSrc.index.metrics.forEach((m, i) => {
			const v = otherSrc!.columns[i][otherV!];
			if (m.metric === metric && typeof v === 'number') theirs.set(m.key, { v, i });
		});
		refSrc.index.metrics.forEach((m, i) => {
			const r = refSrc!.columns[i][refV!];
			if (typeof r !== 'number') return;
			if (m.metric !== 'instructions') return;
			const o = theirs.get(m.key);
			const name = m.key;
			if (o === undefined) onlyRef.push(name);
			else if (r > 0) {
				rows.push({ key: m.key, metric, name, group: m.group, family: family(m.key), r, o: o.v, ratio: o.v / r, ri: i, oi: o.i });
			}
		});
		const have = new Set(refSrc.index.metrics.filter((m) => m.metric === 'instructions').map((m) => m.key));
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
			(r) => (!fam || r.family === fam) && (!group || r.group === group || (r.group ?? '').startsWith(group + '/')) && (!t || r.name.toLowerCase().includes(t))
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
	const titleOf = (id: string) => benches?.find((b) => b.id === id)?.title ?? id;
</script>

<svelte:head><title>{ratioTitle(page.data.site)} · {page.data.site.title}</title></svelte:head>

<h1>{ratioTitle(page.data.site)}</h1>
{#if err}<p class="error">{err}</p>{/if}

{#if benches === null}
	{#if !err}<p class="muted">loading…</p>{/if}
{:else if !enough}
	<p class="secondary" data-testid="ratio-unpublished">
		The second runtime hasn't published benchmarks yet, so there is nothing to compare. This page needs two published bench sources;
		{benches.length} {benches.length === 1 ? 'is' : 'are'} published.
	</p>
{:else}
	<p class="secondary">
		How many times more instructions another runtime spends than the reference, on the same workload (ratio = other ÷ reference).
	</p>
	<p class="muted note" data-testid="ratio-note">
		Both are instruction counts under callgrind. For a JIT runtime they are counted after warm-up, so compare orders of magnitude and
		trends rather than single-digit percentages. The reference side is its <span class="mono">instructions</span>. On the other side,
		<span class="mono">instructions-opt</span> is the optimizing JIT tier after warm-up (closest to real use); <span class="mono">instructions</span>
		is the interpreter only (exact, but far slower than what users see).
	</p>

	<div class="row">
		<span>Reference</span>
		<select value={refId} aria-label="reference source" onchange={(e) => pickSource('ref', e.currentTarget.value)}>
			{#each benches as b (b.id)}<option value={b.id} disabled={b.id === otherId}>{b.title}</option>{/each}
		</select>
		{#if refSrc && refV !== null}
			<VersionPicker name="ref" items={pickItems(refSrc)} value={refSrc.index.versions[refV].label} onpick={(l) => pickVersion('ref', l)} />
		{/if}
		<span>Other</span>
		<select value={otherId} aria-label="other source" onchange={(e) => pickSource('other', e.currentTarget.value)}>
			{#each benches as b (b.id)}<option value={b.id} disabled={b.id === refId}>{b.title}</option>{/each}
		</select>
		{#if otherSrc && otherV !== null}
			<VersionPicker name="other" items={pickItems(otherSrc)} value={otherSrc.index.versions[otherV].label} onpick={(l) => pickVersion('other', l)} />
		{/if}
		{#if otherMetrics.length > 1}
			<label>metric
				<select value={metric} aria-label="other metric" onchange={(e) => url.set({ metric: e.currentTarget.value })}>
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
							<th class="num">{titleOf(refId)}</th>
							<th class="num">{titleOf(otherId)}</th>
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
			{fmtNum(joined.onlyRef.length)} keys only in {titleOf(refId)}, {fmtNum(joined.onlyOther.length)} only in {titleOf(otherId)}.
			{#if joined.onlyRef.length + joined.onlyOther.length}
				<button type="button" class="link" onclick={() => (showOnly = !showOnly)}>{showOnly ? 'hide' : 'show'}</button>
			{/if}
		</p>
		{#if showOnly}
			<div class="only">
				{#each [[refId, joined.onlyRef], [otherId, joined.onlyOther]] as [id, list] (id)}
					{#if list.length}
						<details open>
							<summary>only in {titleOf(id as string)} ({list.length})</summary>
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
	.small {
		font-size: 12px;
	}
	.link {
		border: 0;
		background: transparent;
		padding: 0;
		font: inherit;
		font-weight: 600;
		color: inherit;
		cursor: pointer;
	}
	.only ul {
		max-height: 240px;
		overflow: auto;
		font-size: 12px;
		margin: 4px 0 8px;
	}
</style>
