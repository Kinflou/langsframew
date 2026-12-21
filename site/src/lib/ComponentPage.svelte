<script lang="ts">
	// /component/<id>/: everything that is one binary's or library's own (DATA.md
	// "Components"). Its features by group, each column's verdict with the tests that
	// prove it; then, per source, the newest value of each of its benchmarks, fuzz
	// targets, artifacts, crates and workflows. Every row links to its source's page.
	import { onMount, untrack } from 'svelte';
	import { page } from '$app/state';
	import VirtualTable from './VirtualTable.svelte';
	import Code from './Code.svelte';
	import FileLink from './FileLink.svelte';
	import { KINDS, featureHref, fmtUnit, kindLabel, loadManifest, loadMembers, loadSource, parseSubject, shortDate, under, type ComponentInfo, type Kind, type Location, type Metric, type Source, type Value } from './data.svelte';

	type ConfShard = { subjects: Record<string, Record<string, { proven_by: string[] | null; failing: string[] | null }>>; locations?: Record<string, Location> };
	interface Column {
		src: Source;
		subject: string;
		name: string;
		axes: [string, string][];
		/** feature → the metric index of its verdict (its state in a dataset without verdicts) */
		rows: Map<string, number>;
	}
	interface Feature {
		id: string;
		title: string;
		description: string | null;
	}
	interface Table {
		label: string;
		metrics: string[];
		rows: { key: string; at: (number | undefined)[] }[];
	}
	type Section =
		| { kind: 'conformance'; id: string; matrix: string; cols: Column[]; groups: { name: string; feats: Feature[] }[] }
		| { kind: Exclude<Kind, 'conformance'>; id: string; src: Source; tables: Table[] };

	let { id }: { id: string } = $props();
	let info = $state<ComponentInfo | null>(null);
	let members = $state<Record<string, string[]>>({});
	let srcs = $state<Source[]>([]);
	let shards = $state<Record<string, ConfShard>>({});
	let problems = $state<string[]>([]);
	let err = $state('');
	let loaded = $state(false);

	onMount(() => {
		const want = untrack(() => id);
		loadManifest()
			.then(async (m) => {
				const c = m.components.find((x) => x.id === want);
				if (!c) throw new Error(`no component "${want}" in the manifest`);
				info = c;
				members = await loadMembers(c);
				const ok = await Promise.all(
					c.sources.map((sid) =>
						loadSource(sid).then(
							async (s) => {
								await s.loadInitial();
								// The newest shard: a conformance source's claims, and every source's locations.
								if (s.index.kind !== 'ci')
									s.shard<ConfShard>(s.latest()).then(
										(x) => {
											shards[sid] = x;
										},
										(e) => problems.push(`${s.index.title}: ${e}`)
									);
								return s;
							},
							(e) => (problems.push(String(e.message ?? e)), null)
						)
					)
				);
				srcs = ok.filter((x): x is Source => !!x);
				loaded = true;
			})
			.catch((e) => (err = String(e.message ?? e)));
	});

	const ROW_LABEL: Record<string, string> = { bench: 'benchmark', fuzz: 'target', size: 'artifact', compile: 'crate', coverage: 'unit', ci: 'workflow' };
	const CHARTED = new Set(['bench', 'size', 'compile', 'coverage']); // pages with a `?s=` series selection

	/** Per key, the metric index of each of its metrics. */
	function rowsOf(s: Source, keys: string[]) {
		const want = new Set(keys);
		const by = new Map<string, Map<string, number>>();
		s.index.metrics.forEach((m, i) => {
			if (!want.has(m.key)) return;
			if (!by.has(m.key)) by.set(m.key, new Map());
			by.get(m.key)!.set(m.metric, i);
		});
		return by;
	}

	/** Conformance: one section per matrix, its columns the component's subjects in each source on it. */
	function conformance(matrix: string, sl: Source[]): Section {
		const cols: Column[] = [];
		for (const s of sl) {
			const subjects = new Map<string, Map<string, number>>();
			for (const [key, ms] of rowsOf(s, members[s.index.id] ?? [])) {
				const cut = key.indexOf('/');
				const subject = key.slice(0, cut);
				const i = ms.get('verdict') ?? ms.get('state');
				if (i === undefined) continue;
				if (!subjects.has(subject)) subjects.set(subject, new Map());
				subjects.get(subject)!.set(key.slice(cut + 1), i);
			}
			for (const [subject, rows] of subjects) cols.push({ src: s, subject, ...parseSubject(subject), rows });
		}
		// The catalogs' features, in their order, that a column has a claim for; then any other it has.
		const have = new Set(cols.flatMap((c) => [...c.rows.keys()]));
		const seen = new Map<string, Feature>();
		for (const s of sl)
			for (const [fid, f] of Object.entries(s.index.features ?? {}))
				if (have.has(fid) && !seen.has(fid)) seen.set(fid, { id: fid, title: (f.title ?? fid).replaceAll('`', ''), description: f.description });
		for (const fid of have) if (!seen.has(fid)) seen.set(fid, { id: fid, title: fid, description: null });
		// Grouped by the id's first segment, as on the matrix.
		const groups = new Map<string, Feature[]>();
		for (const f of seen.values()) {
			const cut = f.id.indexOf('/');
			const g = cut < 0 ? '' : f.id.slice(0, cut);
			if (!groups.has(g)) groups.set(g, []);
			groups.get(g)!.push(f);
		}
		return { kind: 'conformance', id: `conformance:${matrix}`, matrix, cols, groups: [...groups].map(([name, feats]) => ({ name, feats })) };
	}

	/** Any other kind: the source's rows, one table per set of metrics (fuzz targets apart from properties). */
	function tables(s: Source): Table[] {
		const by = new Map<string, Table>();
		for (const [key, ms] of rowsOf(s, members[s.index.id] ?? [])) {
			const metrics = [...ms.keys()];
			const sig = metrics.join(',');
			if (!by.has(sig)) {
				const prop = s.index.kind === 'fuzz' && key.startsWith('proptest');
				by.set(sig, { label: prop ? 'property test' : (ROW_LABEL[s.index.kind] ?? 'key'), metrics, rows: [] });
			}
			by.get(sig)!.rows.push({ key, at: metrics.map((m) => ms.get(m)) });
		}
		const prop = (t: Table) => (t.label === 'property test' ? 1 : 0);
		return [...by.values()].sort((a, b) => prop(a) - prop(b));
	}

	// Features first, then the kinds in navigation order; sources in the manifest's order.
	let sections = $derived.by(() => {
		const out: Section[] = [];
		const matrices = [...new Set(srcs.filter((s) => s.index.kind === 'conformance').map((s) => s.index.matrix ?? ''))];
		for (const m of matrices) out.push(conformance(m, srcs.filter((s) => s.index.kind === 'conformance' && s.index.matrix === m)));
		for (const k of KINDS)
			if (k.kind !== 'conformance')
				for (const s of srcs.filter((x) => x.index.kind === k.kind)) out.push({ kind: k.kind, id: s.index.id, src: s, tables: tables(s) });
		return out;
	});

	function verdict(c: Column, feat: string): Value | undefined {
		const i = c.rows.get(feat);
		if (i === undefined) return undefined;
		void c.src.rev;
		return c.src.columns[i][c.src.latest()];
	}
	const proven = (v: Value | undefined) => v === 'proven' || v === 'supported';
	function tally(cols: Column[], feats: Feature[]) {
		let n = 0,
			of = 0;
		for (const c of cols)
			for (const f of feats) {
				const v = verdict(c, f.id);
				if (v === undefined || v === null) continue;
				of++;
				if (proven(v)) n++;
			}
		return `${n} of ${of} proven`;
	}
	function cellHref(matrix: string, c: Column, feat: string) {
		return under(`/conformance/${matrix}/`) + `?cell=${encodeURIComponent(`${c.src.index.id}.${c.subject}/${feat}`)}`;
	}

	/** A metric's newest loaded value, and the version it's from. */
	function newest(s: Source, i: number | undefined): { v: Value; vi: number } | null {
		if (i === undefined) return null;
		void s.rev;
		const col = s.columns[i];
		for (let vi = col.length - 1; vi >= 0; vi--) if (col[vi] !== undefined && col[vi] !== null) return { v: col[vi] as Value, vi };
		return null;
	}
	function rowHref(s: Source, key: string, ms: string[]) {
		const base = under(`/${s.index.kind}/${s.index.id}/`);
		if (!CHARTED.has(s.index.kind)) return base;
		const series = s.multiMetric ? ms.map((m) => `${key}~${m}`) : [key];
		return `${base}?s=${series.map(encodeURIComponent).join(',')}`;
	}
	const metricOf = (s: Source, i: number | undefined): Metric | undefined => (i === undefined ? undefined : s.index.metrics[i]);
</script>

<svelte:head><title>{info?.title ?? id} · {page.data.project.title}</title></svelte:head>

<p class="muted crumbs"><a href={under('/component/')}>Components</a> / {info?.type ?? ''}</p>
<h1>{info?.title ?? id}</h1>
{#if info?.description}<p class="secondary">{info.description}</p>{/if}
{#if err}<p class="error">{err}</p>{/if}
{#each problems as p (p)}<p class="error">{p}</p>{/each}
{#if !loaded && !err}<p class="muted">loading…</p>{/if}
{#if loaded && !sections.length}<p class="muted">Nothing of it is published yet.</p>{/if}

{#each sections as sec (sec.id)}
	<section data-section={sec.id}>
		{#if sec.kind === 'conformance'}
			{@const all = sec.groups.flatMap((g) => g.feats)}
			<h2>Features and tests · <a href={under(`/conformance/${sec.matrix}/`)}>{sec.matrix}</a></h2>
			<p class="muted">
				{tally(sec.cols, all)} at each source's newest version ({sec.cols.map((c) => `${c.src.index.title} ${c.src.index.versions[c.src.latest()].label}`).filter((x, k, a) => a.indexOf(x) === k).join(', ')}).
			</p>
			<div class="scroll">
				<table class="features">
					<thead>
						<tr>
							<th>feature</th>
							{#each sec.cols as c (`${c.src.index.id}.${c.subject}`)}
								<th title={c.src.index.title}>
									{c.name}{#each c.axes as [k, v] (k)}{' '}<span class="axis" title={k}>{v}</span>{/each}
								</th>
							{/each}
						</tr>
					</thead>
					<tbody>
						{#each sec.groups as g (g.name)}
							{#if sec.groups.length > 1}
								<tr class="group"><th colspan={sec.cols.length + 1}>{g.name || '(no group)'} <span class="muted">· {tally(sec.cols, g.feats)}</span></th></tr>
							{/if}
							{#each g.feats as f (f.id)}
								<tr>
									<td class="feat" title={f.description ?? undefined}><a class="flink" href={featureHref(sec.matrix, f.id)}>{f.title}</a><div class="muted mono">{f.id}</div></td>
									{#each sec.cols as c (`${c.src.index.id}.${c.subject}`)}
										{@const v = verdict(c, f.id)}
										{@const claim = shards[c.src.index.id]?.subjects?.[c.subject]?.[f.id]}
										<td>
											{#if v === undefined}
												<span class="muted">–</span>
											{:else}
												<a class="state" href={cellHref(sec.matrix, c, f.id)}><span class="swatch s-{v ?? 'none'}"></span>{v ?? 'not listed'}</a>
												{#if claim?.proven_by?.length || claim?.failing?.length}
													{@const n = (claim.proven_by?.length ?? 0) + (claim.failing?.length ?? 0)}
													<div class="tests">
											{#each claim.proven_by ?? [] as t, i (t)}<span><Code text={t} loc={shards[c.src.index.id]?.locations?.[t]} />{#if i < n - 1},{/if}</span>{/each}
														{#each claim.failing ?? [] as t, i (t)}<span><Code text="✕ {t}" cls="failing" loc={shards[c.src.index.id]?.locations?.[t]} />{#if (claim.proven_by?.length ?? 0) + i < n - 1},{/if}</span>{/each}
													</div>
												{/if}
											{/if}
										</td>
									{/each}
								</tr>
							{/each}
						{/each}
					</tbody>
				</table>
			</div>
		{:else}
			{@const s = sec.src}
			{@const last = s.index.versions[s.latest()]}
			<h2>{kindLabel(sec.kind)} · <a href={under(`/${s.index.kind}/${s.index.id}/`)}>{s.index.title}</a></h2>
			<p class="muted">Newest values; the newest version is {last.label} ({shortDate(last.date)}).</p>
			{#each sec.tables as t (t.metrics.join(','))}
				<VirtualTable rows={t.rows} height={Math.min(420, 28 * (t.rows.length + 1) + 4)}>
					{#snippet header()}
						<tr><th>{t.label}</th>{#each t.metrics as m (m)}<th class="num">{m}</th>{/each}<th>version</th></tr>
					{/snippet}
					{#snippet row(r: Table['rows'][number])}
						{@const vals = r.at.map((i) => newest(s, i))}
						{@const vi = Math.max(-1, ...vals.map((x) => x?.vi ?? -1))}
						{@const loc = shards[s.index.id]?.locations?.[r.key]}
						<tr>
							<td title={r.key}>
								<a href={rowHref(s, r.key, t.metrics)}>{r.key}</a>{' '}<FileLink {loc} />
							</td>
							{#each vals as x, k (k)}
								{@const m = metricOf(s, r.at[k])}
								<td class="num">
									{#if x && m?.type === 'verdict'}<span class="state"><span class="swatch s-{x.v}"></span>{x.v}</span>{:else}{fmtUnit(x?.v, m?.unit ?? null)}{/if}
								</td>
							{/each}
							<td class="muted">{vi >= 0 ? s.index.versions[vi].label : '–'}</td>
						</tr>
					{/snippet}
				</VirtualTable>
			{/each}
		{/if}
	</section>
{/each}

<style>
	.crumbs {
		margin: 0 0 4px;
		font-size: 13px;
	}
	.scroll {
		overflow-x: auto;
		border: 1px solid var(--border);
		border-radius: 6px;
		background: var(--surface-1);
	}
	.features {
		width: 100%;
		border-collapse: collapse;
	}
	.features th,
	.features td {
		text-align: left;
		vertical-align: top;
		padding: 4px 8px;
		border-bottom: 1px solid var(--grid);
	}
	.features thead th {
		background: var(--surface-2);
		white-space: nowrap;
	}
	.features tr.group th {
		background: var(--surface-2);
		font-weight: 600;
	}
	.feat {
		min-width: 200px;
	}
	.flink {
		color: inherit;
		text-decoration: none;
	}
	.flink:hover {
		color: var(--link);
		text-decoration: underline;
	}
	.features a.state {
		color: inherit;
		text-decoration: none;
	}
	.features a.state:hover {
		text-decoration: underline;
	}
	.tests {
		display: flex;
		flex-wrap: wrap;
		gap: 2px 6px;
		margin-top: 2px;
		font-size: 12px;
	}
	section :global(.vt) {
		margin-top: 8px;
	}
</style>
