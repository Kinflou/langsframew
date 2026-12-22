<script lang="ts">
	import Chart, { type Dot, type SeriesSpec } from './Chart.svelte';
	import VirtualTable from './VirtualTable.svelte';
	import FileLink from './FileLink.svelte';
	import VersionPicker from './VersionPicker.svelte';
	import { fetchData, fmtAxis, fmtPct, fmtUnit, unitLabel, type LedgerEntry, type Location, type Source, type Step as IndexStep } from './data.svelte';
	import { MAX_SERIES, SERIES, pickItems } from './pick';
	import type { Ctx } from './SourcePage.svelte';
	import { UrlState } from './url.svelte';

	import { untrack } from 'svelte';

	let { src, ctx }: { src: Source; ctx: Ctx } = $props();
	// The source is fixed for this component's lifetime (its parent is keyed by id).
	const S = untrack(() => src);
	const versions = S.index.versions;
	const metrics = S.index.metrics;
	const xs = versions.map((_, i) => i);
	const xLabel = (x: number) => versions[Math.round(x)]?.label ?? '';

	// Chart state in the URL (shareable; back/forward work): `?s=` the series
	// (keys, or `.<index>` when the keys would make a long URL), `?x=` the
	// visible range as `<from label>..<to label>`.
	const url = new UrlState(['s', 'x']);
	const keyOf = (i: number) => (S.multiMetric ? `${metrics[i].key}~${metrics[i].metric}` : metrics[i].key);
	const byKey = new Map(metrics.map((_, i) => [keyOf(i), i]));
	function decodeS(v: string | null): number[] {
		if (v === null) return metrics.slice(0, 3).map((_, i) => i);
		if (v === '~') return [];
		const out: number[] = [];
		for (const k of v.split(',')) {
			const i = /^\.\d+$/.test(k) ? Number(k.slice(1)) : byKey.get(k);
			if (i !== undefined && i < metrics.length && !out.includes(i)) out.push(i);
		}
		return out.slice(0, MAX_SERIES);
	}
	function encodeS(is: number[]): string {
		if (!is.length) return '~';
		const keys = is.map(keyOf).join(',');
		return keys.length <= 240 ? keys : is.map((i) => `.${i}`).join(',');
	}

	// Series → colour slot; a series keeps its colour while it stays selected.
	let slots: Record<number, number> = {};
	let wanted = $derived(decodeS(url.get('s')));
	let selected = $derived.by(() => {
		const keep: Record<number, number> = {};
		for (const i of wanted) if (i in slots) keep[i] = slots[i];
		const used = new Set(Object.values(keep));
		for (const i of wanted)
			if (!(i in keep)) {
				const free = SERIES.findIndex((_, k) => !used.has(k));
				if (free < 0) break;
				keep[i] = free;
				used.add(free);
			}
		slots = keep;
		return wanted.filter((i) => i in keep).map((i) => [i, keep[i]] as const);
	});
	let slotOf = $derived(Object.fromEntries(selected) as Record<number, number>);
	function toggle(i: number) {
		const cur = selected.map(([j]) => j);
		const next = cur.includes(i) ? cur.filter((j) => j !== i) : [...cur, i];
		url.set({ s: encodeS(next) });
	}

	let filtered = $derived.by(() => {
		const t = ctx.text.toLowerCase();
		const g = ctx.group;
		const out: number[] = [];
		metrics.forEach((m, i) => {
			if (g && m.group !== g && !(m.group ?? '').startsWith(g + '/')) return;
			if (t && !S.nameOf(m).toLowerCase().includes(t)) return;
			out.push(i);
		});
		return out;
	});

	// The visible range starts on the newest cycle (loaded with the page).
	function cycleRange(ci: number): [number, number] {
		const [lo, hi] = src.cycleRange(ci);
		return hi > lo ? [lo, hi] : [Math.max(0, lo - 1), Math.max(hi, 1)];
	}
	const newest = S.index.cycles.length - 1;
	// With chosen versions, the default range widens to take them all in.
	function defaultRange(): [number, number] {
		const [lo, hi] = cycleRange(newest);
		const m = ctx.marked;
		return m.length ? clampR(Math.min(lo, ...m), Math.max(hi, ...m)) : [lo, hi];
	}
	const clampR = (lo: number, hi: number): [number, number] => [Math.max(0, lo), Math.min(versions.length - 1, Math.max(hi, lo + 1))];
	let range = $derived.by<[number, number]>(() => {
		const x = url.get('x');
		const m = x?.match(/^(.+)\.\.(.+)$/);
		const lo = m ? src.byLabel.get(m[1]) : undefined;
		const hi = m ? src.byLabel.get(m[2]) : undefined;
		return lo !== undefined && hi !== undefined && hi > lo ? clampR(lo, hi) : defaultRange();
	});
	let rangeSel = $derived.by(() => {
		const [lo, hi] = range;
		if (lo === 0 && hi === Math.max(1, versions.length - 1) && url.get('x') !== null) return 'all';
		for (let ci = 0; ci < S.index.cycles.length; ci++) {
			const [a, b] = cycleRange(ci);
			if (a === lo && b === hi) return String(ci);
		}
		return 'zoom';
	});
	$effect(() => {
		src.loadRange(range[0], range[1]);
	});
	function setX(lo: number, hi: number) {
		const [a, b] = defaultRange();
		url.set({ x: lo === a && hi === b ? null : `${versions[lo].label}..${versions[hi].label}` });
	}
	function setRange(v: string) {
		if (v === 'all') setX(0, Math.max(1, versions.length - 1));
		else if (v !== 'zoom') setX(...cycleRange(Number(v)));
	}
	function onrange(lo: number, hi: number) {
		const r = clampR(lo, hi);
		if (r[0] === range[0] && r[1] === range[1]) return;
		setX(r[0], r[1]);
	}

	let ys = $derived((void src.rev, selected.map(([i]) => src.columns[i].slice() as (number | null)[])));
	let spreads = $derived((void src.rev, selected.map(([i]) => src.spreads[i]?.slice() ?? null)));
	let series = $derived<SeriesSpec[]>(selected.map(([i, s]) => ({ label: S.nameOf(metrics[i]), color: SERIES[s] })));
	let marks = $derived(src.releaseIdx.map((i) => ({ x: i, label: versions[i].release! })));
	// N versions: the chosen versions (`?v=`) overlaid on the chart.
	let pins = $derived(ctx.marked.map((i) => ({ x: i, label: versions[i].label })));
	let at = $derived(ctx.at ?? versions.length - 1);
	// Each key's file at `at` (DATA.md "Locations").
	let locs = $state<{ at: number; of: Record<string, Location> }>({ at: -1, of: {} });
	$effect(() => {
		const v = at;
		S.shard<{ locations?: Record<string, Location> }>(v).then(
			(sh) => {
				if (v === at) locs = { at: v, of: sh.locations ?? {} };
			},
			() => {}
		);
	});
	// The axis unit: the first selected series' (a source's numbers share one unit per kind).
	let unit = $derived(selected.length ? metrics[selected[0][0]].unit : (metrics[0]?.unit ?? null));
	let fmtY = $derived((v: number) => fmtAxis(v, unit));
	let fmtV = $derived((v: number) => fmtUnit(v, unit));

	// Steps (DATA.md "Steps"): moves beyond the ledger's limits, as the
	// collector found them, within the visible range. Their file can be large,
	// so it's fetched once the chart is drawn.
	type Status = IndexStep['status'];
	interface Step {
		i: number;
		v: number;
		from: number;
		to: number;
		pct: number;
		limit: number;
		status: Status;
		entry: LedgerEntry | undefined;
	}
	let byMetric = $state.raw(new Map<number, Step[]>());
	function loadSteps() {
		if (!S.index.steps) return;
		const metricOf = new Map(metrics.map((m, i) => [`${m.key}\u0000${m.metric}`, i]));
		const ledger = (S.index.ledger ?? []) as LedgerEntry[];
		fetchData<{ steps: IndexStep[] }>(S.index.steps).then(
			(f) => {
				const by = new Map<number, Step[]>();
				for (const s of f.steps) {
					const i = metricOf.get(`${s.bench}\u0000${s.metric}`);
					if (i === undefined) continue;
					const entry = s.entry === null ? undefined : ledger[s.entry];
					const step = { i, v: s.version, from: s.from, to: s.to, pct: s.percent, limit: s.limit, status: s.status, entry };
					const of = by.get(i);
					if (of) of.push(step);
					else by.set(i, [step]);
				}
				byMetric = by;
			},
			() => {}
		);
	}
	const stepsOf = (i: number, lo: number, hi: number) => (byMetric.get(i) ?? []).filter((s) => s.v >= lo && s.v <= hi);
	let steps = $derived.by(() => {
		const out: Step[] = [];
		for (const i of filtered) out.push(...stepsOf(i, range[0], range[1]));
		return out.sort((x, y) => y.v - x.v || Math.abs(y.pct) - Math.abs(x.pct));
	});
	const DOT: Record<Status, { color: string; fill: boolean }> = {
		unexplained: { color: '--critical', fill: true },
		accepted: { color: '--text-secondary', fill: false },
		improvement: { color: '--good', fill: false }
	};
	let dots = $derived<Dot[]>(selected.flatMap(([i], s) => stepsOf(i, range[0], range[1]).map((st) => ({ x: st.v, s, ...DOT[st.status] }))));
	let counts = $derived({
		unexplained: steps.filter((s) => s.status === 'unexplained').length,
		accepted: steps.filter((s) => s.status === 'accepted').length
	});

	// Payload-size view: families whose rows have a numeric param, one line per
	// metric (instructions and wall time never share a line).
	const families = (() => {
		const f = new Map<string, number[]>();
		metrics.forEach((m, i) => {
			const k = `${m.metric}\u0000${m.group}`;
			if (m.param !== null && m.group) f.set(k, [...(f.get(k) ?? []), i]);
		});
		for (const v of f.values()) v.sort((x, y) => metrics[x].param! - metrics[y].param!);
		return f;
	})();
	// Metrics with payload families; those without a runner first (the default).
	const pMetrics = [...new Set([...families.keys()].map((k) => k.split('\u0000')[0]))].sort(
		(a, b) => Number(a.includes('@')) - Number(b.includes('@')) || a.localeCompare(b)
	);
	let pMetric = $state(untrack(() => pMetrics[0] ?? ''));
	let familyNames = $derived(
		[...families.keys()]
			.filter((k) => k.startsWith(pMetric + '\u0000'))
			.map((k) => k.slice(pMetric.length + 1))
			.filter((g) => !ctx.group || g === ctx.group || g.startsWith(ctx.group + '/'))
	);
	let family = $state('');
	let fam = $derived(familyNames.includes(family) ? family : (familyNames[0] ?? ''));
	let payloadAt = $state<string | null>(null);
	let pv = $derived(payloadAt !== null ? (src.byLabel.get(payloadAt) ?? at) : at);
	$effect(() => {
		src.loadVersion(pv);
		for (const v of ctx.marked) src.loadVersion(v);
	});
	let pVersions = $derived(ctx.marked.length ? ctx.marked.slice(0, MAX_SERIES) : [pv]);
	let pRows = $derived(families.get(`${pMetric}\u0000${fam}`) ?? []);
	let pUnit = $derived(pRows.length ? metrics[pRows[0]].unit : unit);
	let pxs = $derived(pRows.map((i) => metrics[i].param!));
	let pys = $derived((void src.rev, pVersions.map((v) => pRows.map((i) => src.columns[i][v] as number | null))));
	let pseries = $derived(pVersions.map((v, k) => ({ label: versions[v].label, color: SERIES[k] })));
	const items = pickItems(S);
</script>

<div class="row">
	<label>range
		<select value={rangeSel} onchange={(e) => setRange(e.currentTarget.value)}>
			{#each src.index.cycles as c, ci (c.id)}
				<option value={String(ci)}>{c.id === 'unreleased' ? 'unreleased (since the last release)' : `cycle → ${c.id}`}</option>
			{/each}
			<option value="all">all history</option>
			{#if rangeSel === 'zoom'}<option value="zoom">zoomed</option>{/if}
		</select>
	</label>
	<span class="muted">{#if pins.length}Solid lines: the chosen versions, their points ringed.{' '}{/if}{#if src.spreads.some((x) => x)}Shaded bands: the run-to-run spread.{' '}{/if}Drag on the chart to zoom, double-click to reset; click a point to open that version.</span>
</div>

<div class="panel">
	{#if selected.length === 0}<p class="muted">Select series in the table below.</p>{/if}
	<Chart {xs} {ys} {series} {xLabel} {marks} {pins} {dots} {spreads} xRange={range} {onrange} yLabel={unitLabel(unit)} {fmtY} {fmtV} onpick={(x) => ctx.open(x)} onrendered={loadSteps} />
</div>

{#if pins.length && selected.length}
	<table class="at-pins" data-testid="pin-values">
		<thead>
			<tr>
				<th>series at the chosen versions</th>
				{#each pins as p (p.x)}<th class="num"><button class="link" onclick={() => ctx.open(p.x)}>{p.label}</button></th>{/each}
			</tr>
		</thead>
		<tbody>
			{#each selected as [i, s] (i)}
				<tr>
					<td title={S.nameOf(metrics[i])}><span class="swatch" style:background="var({SERIES[s]})"></span>{S.nameOf(metrics[i])}</td>
					{#each pins as p (p.x)}<td class="num">{(void src.rev, fmtUnit(src.columns[i][p.x], metrics[i].unit))}</td>{/each}
				</tr>
			{/each}
		</tbody>
	</table>
{/if}

<VirtualTable rows={filtered} height={300}>
	{#snippet header()}
		<tr><th style="width: 2em"></th><th>series ({selected.length}/{MAX_SERIES} on the chart)</th><th class="num">at {versions[at].label}</th></tr>
	{/snippet}
	{#snippet row(i: number)}
		<tr>
			<td>
				<input
					type="checkbox"
					aria-label="show {S.nameOf(metrics[i])}"
					checked={i in slotOf}
					disabled={!(i in slotOf) && selected.length >= MAX_SERIES}
					onchange={() => toggle(i)}
				/>
			</td>
			<td title={S.nameOf(metrics[i])}>
				{#if i in slotOf}<span class="swatch" style:background="var({SERIES[slotOf[i]]})"></span>{/if}
				{S.nameOf(metrics[i])}
				<FileLink loc={locs.of[metrics[i].key]} />
			</td>
			<td class="num">{(void src.rev, fmtUnit(src.columns[i][at], metrics[i].unit))}</td>
		</tr>
	{/snippet}
</VirtualTable>

{#if S.index.kind === 'bench'}
	<h2>Steps</h2>
	{#if S.index.steps}
		<p class="secondary">
			Moves beyond the ledger's limits from the previous version, in the shown range:
			{counts.unexplained} unexplained rises, {counts.accepted} accepted by the ledger,
			{steps.length - counts.unexplained - counts.accepted} drops.
			On the chart: <span class="key"><span class="dot fill"></span>unexplained</span>
			<span class="key"><span class="dot acc"></span>accepted</span> <span class="key"><span class="dot imp"></span>drop</span>.
		</p>
	{:else}
		<p class="secondary">
			A step is a move beyond a limit the benchmark ledger names; {#if S.index.ledger}this source's ledger names none{:else}this
				source has no ledger{/if}, so nothing is marked.
		</p>
	{/if}
	{#if steps.length}
		<div data-testid="steps">
			<VirtualTable rows={steps} height={Math.min(300, 36 + steps.length * 28)}>
				{#snippet header()}
					<tr><th>version</th><th>series</th><th class="num">from</th><th class="num">to</th><th class="num">Δ%</th><th class="num">limit</th><th>status</th></tr>
				{/snippet}
				{#snippet row(st: Step)}
					<tr>
						<td><button class="link" onclick={() => ctx.open(st.v)}>{versions[st.v].label}</button></td>
						<td title={S.nameOf(metrics[st.i])}>{S.nameOf(metrics[st.i])}</td>
						<td class="num">{fmtUnit(st.from, metrics[st.i].unit)}</td>
						<td class="num">{fmtUnit(st.to, metrics[st.i].unit)}</td>
						<td class="num {st.pct > 0 ? 'up-bad' : 'down-good'}">{fmtPct(st.pct)}</td>
						<td class="num">{st.limit}%</td>
						<td title={st.entry?.reason ?? ''}>
							{#if st.status === 'accepted' && st.entry}
								accepted (ledger: {st.entry.reason ?? 'no reason'}, <a href="{S.index.repo_url}/pull/{st.entry.pr}">#{st.entry.pr}</a>)
							{:else if st.status === 'unexplained'}
								<strong>unexplained</strong>
							{:else}
								drop
							{/if}
						</td>
					</tr>
				{/snippet}
			</VirtualTable>
		</div>
	{/if}
{/if}

{#if families.size}
	<h2>Payload size</h2>
	<div class="row">
		{#if pMetrics.length > 1}
			<label>metric
				<select bind:value={pMetric}>
					{#each pMetrics as m (m)}<option value={m}>{m}</option>{/each}
				</select>
			</label>
		{/if}
		<label>family
			<select value={fam} onchange={(e) => (family = e.currentTarget.value)}>
				{#each familyNames as f (f)}<option value={f}>{f}</option>{/each}
			</select>
		</label>
		{#if ctx.marked.length}
			<span class="muted">showing the {pVersions.length} chosen versions</span>
		{:else}
			<span>at</span>
			<VersionPicker name="payload" {items} value={versions[pv].label} onpick={(k) => (payloadAt = k)} />
		{/if}
	</div>
	<div class="panel">
		<Chart xs={pxs} ys={pys} series={pseries} xLabel={(x) => `${x} B`} logX logY yLabel={unitLabel(pUnit)} fmtY={(v) => fmtAxis(v, pUnit)} fmtV={(v) => fmtUnit(v, pUnit)} height={260} />
	</div>
{/if}

<style>
	.key {
		display: inline-flex;
		align-items: center;
		gap: 4px;
	}
	.dot {
		display: inline-block;
		width: 10px;
		height: 10px;
		border-radius: 50%;
		border: 2px solid var(--text-secondary);
		box-sizing: border-box;
	}
	.dot.fill {
		background: var(--critical);
		border-color: var(--critical);
	}
	.dot.imp {
		border-color: var(--good);
	}
	.at-pins {
		width: 100%;
		border-collapse: collapse;
		margin: 0 0 12px;
		font-size: 13px;
		table-layout: fixed;
	}
	.at-pins th,
	.at-pins td {
		padding: 3px 8px;
		border-bottom: 1px solid var(--border);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		text-align: left;
	}
	.at-pins .swatch {
		margin-right: 6px;
	}
	.at-pins th:first-child {
		width: 40%;
	}
	.at-pins .num {
		text-align: right;
		font-variant-numeric: tabular-nums;
	}
	.at-pins th {
		color: var(--text-secondary);
		font-weight: 600;
	}
	button.link {
		border: 0;
		padding: 0;
		background: none;
		color: var(--link);
		cursor: pointer;
		font: inherit;
	}
</style>
