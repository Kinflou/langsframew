<script lang="ts">
	// /component/<id>/: everything that is one binary's or library's own (DATA.md
	// "Components"). Its features by group, each column's verdict with the tests that
	// prove it; then, per source, the newest value of each of its benchmarks, fuzz
	// targets, artifacts, crates and workflows. Every row links to its source's page.
	import { onMount, untrack } from 'svelte';
	import { page } from '$app/state';
	import LoadErrors from '#lib/components/shared/LoadErrors.svelte';
	import VirtualTable from '#lib/components/shared/VirtualTable.svelte';
	import Tests from '#lib/components/conformance/Tests.svelte';
	import Flags from '#lib/components/conformance/Flags.svelte';
	import Verdict from '#lib/components/conformance/Verdict.svelte';
	import FileLink from '#lib/components/shared/FileLink.svelte';
	import type { ComponentInfo, ConformanceShard, Kind, Locations, Metric, Value } from '#lib/dataset.ts';
	import { KINDS, kindLabel } from '#lib/kinds.ts';
	import { featureHref, under } from '#lib/links.ts';
	import { loadManifest, loadMembers, errText } from '#lib/load.ts';
	import { isKind, openSource, type Source } from '#lib/source.svelte.ts';
	import { fmtUnit, shortDate } from '#lib/format.ts';
	import {
		catalogOf, columnId, columnsOf, countable, groupOf, listedAt, matrixHref, parentsIn, provenOf, tally, titleIn,
		totalOf, valueAt, type Column
	} from '#lib/conformance.ts';

	interface Row {
		id: string;
		title: string;
		description: string | null;
		retired: boolean;
		/** It has parts among the shown features. */
		parts: boolean;
	}
	interface Table {
		label: string;
		metrics: string[];
		rows: { key: string; at: (number | undefined)[] }[];
	}
	type Section =
		| {
				kind: 'conformance';
				id: string;
				matrix: string;
				cols: Column[];
				groups: { name: string; feats: Row[] }[];
		  }
		| { kind: Exclude<Kind, 'conformance'>; id: string; src: Source; tables: Table[] };

	let { id }: { id: string } = $props();
	let info = $state<ComponentInfo | null>(null);
	let members = $state<Record<string, string[]>>({});
	const project = $derived(page.data.projects.find((p) => p.id === info?.project));
	let srcs = $state<Source[]>([]);
	/** Each source's newest shard: a conformance source's claims, and every source's locations but ci's, which has none. */
	let claims = $state<Record<string, ConformanceShard['subjects']>>({});
	let locs = $state<Record<string, Locations>>({});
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
						openSource(sid).then(
							(s) => {
								void s.tryShard(s.latest()).then((x) => {
									if (x && 'subjects' in x) claims[sid] = x.subjects;
									if (x && 'locations' in x) locs[sid] = x.locations;
								});
								return s;
							},
							(e) => (problems.push(errText(e)), null)
						)
					)
				);
				srcs = ok.filter((x): x is Source => !!x);
				loaded = true;
			})
			.catch((e) => (err = errText(e)));
	});

	const ROW_LABEL: Record<string, string> = {
		bench: 'benchmark',
		fuzz: 'target',
		size: 'artifact',
		compile: 'crate',
		coverage: 'unit',
		ci: 'workflow'
	};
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
	function conformance(matrix: string, sl: Source<'conformance'>[]): Section {
		const mine = new Map(sl.map((s) => [s, new Set(members[s.index.id])]));
		const cols = columnsOf(sl, (s, key) => mine.get(s)!.has(key)).filter((c) => listedAt(c, c.s.latest()));
		// The catalogs' features, in their order, that a column has a claim for; then the retired ones it has.
		const catalog = catalogOf(sl);
		const have = new Set(cols.flatMap((c) => [...c.rows.keys()]));
		const shownParents = new Set([...have].map((id) => catalog[id]?.parent));
		const feats = [...new Set([...Object.keys(catalog), ...have])]
			.filter((id) => have.has(id))
			.map((id): Row => ({
				id,
				title: titleIn(catalog, id),
				description: catalog[id]?.description ?? null,
				retired: catalog[id]?.retired ?? true,
				parts: shownParents.has(id)
			}))
			.sort((a, b) => Number(a.retired) - Number(b.retired));
		// Grouped as on the matrix.
		const parents = parentsIn(catalog);
		const groups = new Map<string, Row[]>();
		for (const f of feats) {
			const g = groupOf(catalog, parents, f.id);
			if (!groups.has(g)) groups.set(g, []);
			groups.get(g)!.push(f);
		}
		return {
			kind: 'conformance',
			id: `conformance:${matrix}`,
			matrix,
			cols,
			groups: [...groups].map(([name, feats]) => ({ name, feats }))
		};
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
		const onMatrix = srcs.filter((s) => isKind(s, 'conformance'));
		for (const m of new Set(onMatrix.map((s) => s.index.matrix)))
			out.push(
				conformance(
					m,
					onMatrix.filter((s) => s.index.matrix === m)
				)
			);
		for (const k of KINDS)
			if (k.kind !== 'conformance')
				for (const s of srcs.filter((x) => x.index.kind === k.kind))
					out.push({ kind: k.kind, id: s.index.id, src: s, tables: tables(s) });
		return out;
	});

	/** Counted as on the matrix, over the claims listed. */
	function provenText(cols: Column[], feats: Row[]) {
		const ids = countable(feats);
		const ts = cols.map((c) => tally(c, ids, c.s.latest()));
		const sum = (f: (t: Map<string, number>) => number) => ts.reduce((n, t) => n + f(t), 0);
		return `${sum(provenOf)} of ${sum((t) => totalOf(t) - (t.get('none') ?? 0))} proven`;
	}

	/** A metric's newest loaded value, and the version it's from. */
	function newest(s: Source, i: number | undefined): { v: Value; vi: number } | null {
		if (i === undefined) return null;
		void s.rev;
		const col = s.columns[i];
		for (let vi = col.length - 1; vi >= 0; vi--)
			if (col[vi] !== undefined && col[vi] !== null) return { v: col[vi] as Value, vi };
		return null;
	}
	function rowHref(s: Source, key: string, ms: string[]) {
		const base = under(`/${s.index.kind}/${s.index.id}/`);
		if (!CHARTED.has(s.index.kind)) return base;
		const series = s.multiMetric ? ms.map((m) => `${key}~${m}`) : [key];
		return `${base}?s=${series.map(encodeURIComponent).join(',')}`;
	}
	const metricOf = (s: Source, i: number | undefined): Metric | undefined =>
		i === undefined ? undefined : s.index.metrics[i];
</script>

<svelte:head><title>{info?.title ?? id} · {page.data.site.title}</title></svelte:head>

<p class="muted crumbs">
	<a href={under('/component/')}>Components</a> / {info?.type ?? ''}{#if project}{' · '}part of {project.title}{/if}
</p>
<h1>{info?.title ?? id}</h1>
{#if info?.description}<p class="secondary">{info.description}</p>{/if}
{#if err}<p class="error">{err}</p>{/if}
{#each problems as p (p)}<p class="error">{p}</p>{/each}
<LoadErrors {srcs} />
{#if !loaded && !err}<p class="muted">loading…</p>{/if}
{#if loaded && !sections.length && !problems.length}<p class="muted">Nothing of it is published yet.</p>{/if}

{#each sections as sec (sec.id)}
	<section data-section={sec.id}>
		{#if sec.kind === 'conformance'}
			{const all = $derived(sec.groups.flatMap((g) => g.feats))}
			<h2>Features and tests · <a href={under(`/conformance/${sec.matrix}/`)}>{sec.matrix}</a></h2>
			<p class="muted">
				{provenText(sec.cols, all)} at each source's newest version ({sec.cols
					.map((c) => `${c.s.index.title} ${c.s.index.versions[c.s.latest()].label}`)
					.filter((x, k, a) => a.indexOf(x) === k)
					.join(', ')}).
			</p>
			<div class="scroll">
				<table class="claims">
					<thead>
						<tr>
							<th>feature</th>
							{#each sec.cols as c (columnId(c))}
								<th title={c.s.index.title}>
									{c.name}{#each c.axes as [k, v] (k)}{' '}<span class="axis" title={k}>
											{v}
										</span>{/each}
								</th>
							{/each}
						</tr>
					</thead>
					<tbody>
						{#each sec.groups as g (g.name)}
							{#if sec.groups.length > 1}
								<tr class="group">
									<th colspan={sec.cols.length + 1}>
										{g.name || '(no group)'}
										<span class="muted">· {provenText(sec.cols, g.feats)}</span>
									</th>
								</tr>
							{/if}
							{#each g.feats as f (f.id)}
								<tr class={{ retired: f.retired }}>
									<td
										class="feat"
										title={[f.description, f.retired && 'retired: no longer in the catalog']
											.filter(Boolean)
											.join('\n') || undefined}
									>
										<a class="flink" href={featureHref(sec.matrix, f.id)}>{f.title}</a>
										<div class="muted mono">{f.id}</div>
									</td>
									{#each sec.cols as c (columnId(c))}
										{const v = $derived(
											c.rows.has(f.id) ? valueAt(c, f.id, c.s.latest()) : undefined
										)}
										{const claim = $derived(claims[c.s.index.id]?.[c.subject]?.[f.id])}
										<td>
											{#if v === undefined}
												<span class="muted">–</span>
											{:else}
												<a class="state" href={matrixHref(sec.matrix, c, f.id)}>
													<Verdict {v} /><Flags flags={Object.keys(claim?.flags ?? {})} />
												</a>
												<Tests {claim} locs={locs[c.s.index.id]} />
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
			{const s = $derived(sec.src)}
			{const last = $derived(s.index.versions[s.latest()])}
			<h2>{kindLabel(sec.kind)} · <a href={under(`/${s.index.kind}/${s.index.id}/`)}>{s.index.title}</a></h2>
			<p class="muted">Newest values; the newest version is {last.label} ({shortDate(last.date)}).</p>
			{#each sec.tables as t (t.metrics.join(','))}
				<VirtualTable rows={t.rows} height={Math.min(420, 28 * (t.rows.length + 1) + 4)}>
					{#snippet header()}
						<tr>
							<th>{t.label}</th>{#each t.metrics as m (m)}<th class="num">{m}</th>{/each}<th>version</th>
						</tr>
					{/snippet}
					{#snippet row(r: Table['rows'][number])}
						{const vals = $derived(r.at.map((i) => newest(s, i)))}
						{const vi = $derived(Math.max(-1, ...vals.map((x) => x?.vi ?? -1)))}
						{const loc = $derived(locs[s.index.id]?.[r.key])}
						<tr>
							<td title={r.key}>
								<a href={rowHref(s, r.key, t.metrics)}>{r.key}</a>{' '}<FileLink {loc} />
							</td>
							{#each vals as x, k (k)}
								{const m = $derived(metricOf(s, r.at[k]))}
								<td class="num">
									{#if x && m?.type === 'verdict'}<span class="state">
											<Verdict v={x.v} />
										</span>{:else}{fmtUnit(x?.v, m?.unit ?? null)}{/if}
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
	.claims tr.retired {
		opacity: 0.55;
	}
	.claims tr.group th {
		background: var(--surface-2);
		font-weight: 600;
	}
	.feat {
		min-width: 200px;
	}
	section :global(.vt) {
		margin-top: 8px;
	}
</style>
