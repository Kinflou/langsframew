<script lang="ts">
	// CI (DATA.md `ci`): one version per workflow run. Per workflow: pass rate,
	// a verdict strip with reruns ringed, and duration over time.
	import { page } from '$app/state';
	import Chart, { type SeriesSpec } from '#lib/components/chart/Chart.svelte';
	import VerdictStrip from '#lib/components/chart/VerdictStrip.svelte';
	import LoadState from '#lib/components/shared/LoadState.svelte';
	import LoadErrors from '#lib/components/shared/LoadErrors.svelte';
	import { Loading } from '#lib/loading.svelte.ts';
	import { openSource, type Source } from '#lib/source.svelte.ts';
	import { fmtAxis, fmtUnit, shortCommit, shortDate } from '#lib/format.ts';
	import { SERIES } from '#lib/pick.ts';
	import { UrlState } from '#lib/url.svelte.ts';

	let { id }: { id: string } = $props();
	const url = new UrlState(['range']);
	const source = new Loading(() => openSource(id, 'ci'));
	let src = $derived(source.value);

	const RANGES = [
		['30', 'last 30 days'],
		['90', 'last 90 days'],
		['all', 'all runs']
	] as const;
	let range = $derived(url.get('range') ?? '30');

	/** [lo, hi] version indexes in the range, counted back from the newest run. */
	let span = $derived.by<[number, number]>(() => {
		if (!src) return [0, 0];
		const vs = src.index.versions;
		const hi = vs.length - 1;
		if (range === 'all' || hi < 0) return [0, hi];
		const from = Date.parse(vs[hi].date) - Number(range) * 86400e3;
		let lo = hi;
		while (lo > 0 && Date.parse(vs[lo - 1].date) >= from) lo--;
		return [lo, hi];
	});
	$effect(() => {
		if (src) void src.loadRange(span[0], span[1]);
	});

	interface Wf {
		name: string;
		conclusion?: number;
		duration?: number;
		attempts?: number;
	}
	/** Metric `i`'s value at version `vi`; none when the workflow has no such metric. */
	const at = (s: Source, i: number | undefined, vi: number) => (i === undefined ? null : s.columns[i][vi]);
	let workflows = $derived.by<Wf[]>(() => {
		if (!src) return [];
		const s = src;
		return [...new Set(s.index.metrics.map((m) => m.key))]
			.sort((a, b) => a.localeCompare(b))
			.map((name) => ({
				name,
				conclusion: s.find(name, 'conclusion'),
				duration: s.find(name, 'duration_s'),
				attempts: s.find(name, 'attempts')
			}));
	});

	interface Row {
		w: Wf;
		runs: number[];
		pass: number;
		fail: number;
		reruns: number;
		medianS: number | null;
	}
	let rows = $derived.by<Row[]>(() => {
		if (!src) return [];
		void src.rev;
		const s = src;
		return workflows.map((w) => {
			const runs: number[] = [];
			let pass = 0,
				fail = 0,
				reruns = 0;
			const ds: number[] = [];
			for (let v = span[0]; v <= span[1]; v++) {
				const c = at(s, w.conclusion, v);
				const d = at(s, w.duration, v);
				const a = at(s, w.attempts, v);
				// A version belongs to this workflow when any of its rows has a value.
				if (c == null && d == null && a == null) continue;
				runs.push(v);
				if (c === 'pass') pass++;
				else if (c === 'fail') fail++;
				if (typeof a === 'number' && a > 1) reruns++;
				if (typeof d === 'number') ds.push(d);
			}
			ds.sort((x, y) => x - y);
			return { w, runs, pass, fail, reruns, medianS: ds.length ? ds[Math.floor(ds.length / 2)] : null };
		});
	});
	let loading = $derived(
		(void src?.rev, !!src && !src.errors.size && !(src.hasVersion(span[0]) && src.hasVersion(span[1])))
	);

	function rate(r: Row) {
		const n = r.pass + r.fail;
		return n ? (r.pass / n) * 100 : null;
	}

	// Duration chart: x = run index, one series per workflow (first 8), joined across other workflows' runs.
	let shown = $derived(rows.slice(0, SERIES.length));
	let xs = $derived(src ? Array.from({ length: src.index.versions.length }, (_, i) => i) : []);
	let ys = $derived(
		(void src?.rev,
		src
			? shown.map((r) =>
					r.w.duration !== undefined
						? (src.columns[r.w.duration].slice() as (number | null)[])
						: xs.map(() => null)
				)
			: [])
	);
	let series = $derived<SeriesSpec[]>(shown.map((r, k) => ({ label: r.w.name, color: SERIES[k] })));
	const xLabel = (x: number) => shortDate(src?.index.versions[Math.round(x)]?.date ?? null);
	let marks = $derived(src ? src.releaseIdx.map((i) => ({ x: i, label: src.index.versions[i].release! })) : []);

	function openRun(vi: number) {
		const r = src?.index.versions[vi]?.run;
		if (r) window.open(r, '_blank', 'noopener');
	}
	function cells(r: Row) {
		const s = src!;
		return r.runs.map((v) => {
			const ver = s.index.versions[v];
			const a = at(s, r.w.attempts, v);
			const d = at(s, r.w.duration, v);
			return {
				v: at(s, r.w.conclusion, v),
				vi: v,
				label: `${shortDate(ver.date)} ${shortCommit(ver.commit)}, ${fmtUnit(d, 's')}${typeof a === 'number' && a > 1 ? `, attempt ${a}` : ''}`,
				ring: typeof a === 'number' && a > 1
			};
		});
	}
</script>

<svelte:head><title>CI{src ? `: ${src.index.title}` : ''} · {page.data.site.title}</title></svelte:head>

<h1>CI{src ? `: ${src.index.title}` : ''}</h1>
{#if src}
	<p class="secondary">
		<a href={src.index.repo_url}>{src.index.repo}</a> · workflow runs on the default branch · {src.index.versions
			.length} runs, {workflows.length} workflows
	</p>
{/if}
{#if src}<LoadErrors srcs={[src]} />{/if}

<div class="row">
	<label>
		range
		<select
			value={range}
			onchange={(e) => url.set({ range: e.currentTarget.value === '30' ? null : e.currentTarget.value })}
		>
			{#each RANGES as [k, l] (k)}<option value={k}>{l}</option>{/each}
		</select>
	</label>
	{#if src && src.index.versions.length}
		<span class="muted">
			counted back from the newest run ({shortDate(src.index.versions.at(-1)!.date)}){loading
				? ' · loading…'
				: ''}
		</span>
	{/if}
</div>

{#if !src}
	<LoadState of={source} />
{:else}
	<table class="wf panel" data-testid="ci-workflows">
		<thead>
			<tr>
				<th>workflow</th><th class="num">runs</th><th class="num">pass rate</th><th class="num">failed</th><th
					class="num"
				>
					reruns
				</th><th class="num"> median duration </th>
			</tr>
		</thead>
		<tbody>
			{#each rows as r (r.w.name)}
				{const p = $derived(rate(r))}
				<tr>
					<td>{r.w.name}</td>
					<td class="num">{r.runs.length}</td>
					<td class="num">{p === null ? '–' : `${p.toFixed(1)}%`}</td>
					<td class="num">{r.fail}</td>
					<td class="num">{r.reruns}</td>
					<td class="num">{fmtUnit(r.medianS, 's')}</td>
				</tr>
			{/each}
		</tbody>
	</table>
	<p class="muted small">
		Pass rate counts runs that passed or failed; cancelled and skipped runs have no verdict and are left out.
	</p>

	<h2>Runs</h2>
	<p class="muted small">
		<span class="state"><span class="swatch s-pass"></span>pass</span>
		<span class="state"><span class="swatch s-fail"></span>fail</span>
		<span class="state"><span class="swatch s-none"></span>no verdict</span>
		<span class="state"><span class="swatch ring"></span>rerun (attempt &gt; 1)</span>
		· oldest left; click a run to open it on GitHub
	</p>
	<VerdictStrip rows={rows.map((r) => ({ name: r.w.name, cells: cells(r) }))} onpick={openRun} ringLabel="rerun" />

	<h2>Duration</h2>
	<div class="panel">
		<Chart
			{xs}
			{ys}
			{series}
			{xLabel}
			{marks}
			xRange={[span[0], Math.max(span[1], span[0] + 1)]}
			yLabel="seconds"
			fmtY={(v) => fmtAxis(v, 's')}
			fmtV={(v) => fmtUnit(v, 's')}
			spanGaps
			onpick={openRun}
		/>
	</div>
	{#if rows.length > shown.length}<p class="muted small">The first {shown.length} workflows are drawn.</p>{/if}
{/if}

<style>
	.wf {
		width: 100%;
		border-collapse: collapse;
	}
	.wf th,
	.wf td {
		padding: 4px 8px;
		text-align: left;
	}
	.wf .num {
		text-align: right;
	}
	.swatch.ring {
		outline: 2px solid var(--text-primary);
		outline-offset: -2px;
	}
</style>
