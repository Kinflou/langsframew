<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import { SvelteSet } from 'svelte/reactivity';
	import { page } from '$app/state';
	import { UrlState } from '#lib/url.svelte.ts';
	import type { Claim, ConformanceShard, Locations, Parts, Unpublished, Value } from '#lib/dataset.ts';
	import { featureHref, under, implementationHref } from '#lib/links.ts';
	import { errText } from '#lib/load.ts';
	import { loadSource, type Source } from '#lib/source.svelte.ts';
	import { shortCommit, shortDate } from '#lib/format.ts';
	import { markCompared } from '#lib/perf.ts';
	import {
		FLAGS, FLAG_NAMES, VERDICTS, testMatches, whyText, catalogOf, changesOf, columnId, columnsOf, countable,
		flagsAt, groupOf, listedAt, loadMatrix, measuredAt, parentsIn, provenOf, tally, titleIn, totalOf, valueAt,
		type Column
	} from '#lib/conformance.ts';
	import LoadErrors from '#lib/components/shared/LoadErrors.svelte';
	import VersionPicker, { type PickItem } from '#lib/components/shared/VersionPicker.svelte';
	import VirtualTable from '#lib/components/shared/VirtualTable.svelte';
	import AckLink from './AckLink.svelte';
	import CodeList from '#lib/components/shared/CodeList.svelte';
	import Tracking from './Tracking.svelte';
	import { locationsAt } from '#lib/locations.svelte.ts';
	import Flags from './Flags.svelte';
	import Verdict from './Verdict.svelte';
	import VerdictHistory, { VERDICT_FILL } from './VerdictHistory.svelte';

	// A matrix (/conformance/<matrix>/), or with `source` one implementation on it
	// (/implementation/<source>/): that source's columns only, one per target.
	let { matrix, source }: { matrix: string; source?: string } = $props();
	const url = new UrlState(['at', 'a', 'b', 'v', 'cell']);
	const project = $derived(
		page.data.projects.find((p) => p.id === page.data.matrices.find((m) => m.id === matrix)?.project)
	);
	let srcs = $state<Source<'conformance'>[]>([]);
	let unpublished = $state<Unpublished[]>([]);
	/** The sources that didn't load, and why. */
	let failed = $state<string[]>([]);
	/** The ids of the published sources. */
	let published = new Set<string>();
	let err = $state('');
	let loaded = $state(false);

	onMount(() => {
		loadMatrix(
			untrack(() => matrix),
			(s) => s.loadInitial(),
			untrack(() => source)
		).then(
			(x) => {
				({ srcs, unpublished, failed, published } = x);
				loaded = true;
			},
			(e) => (err = errText(e))
		);
	});

	// Columns: every subject of every source on this matrix. The matrix itself leaves out those
	// their source doesn't list at the version shown: a renamed subject's old column, say.
	let allColumns = $derived(columnsOf(srcs));
	let columns = $derived.by(() =>
		mode !== 'matrix'
			? allColumns
			: allColumns.filter((c) => {
					const vi = atVs[c.k];
					return vi === null || listedAt(c, vi);
				})
	);
	let catalog = $derived(catalogOf(srcs));
	// Header spans: neighbouring columns of one name share it, each showing only its axes.
	let spans = $derived.by(() => {
		const out: { name: string; id: string; n: number }[] = [];
		for (const c of columns) {
			const last = out.at(-1);
			if (last?.name === c.name && last.id === c.s.index.id) last.n++;
			else out.push({ name: c.name, id: c.s.index.id, n: 1 });
		}
		return out;
	});
	let hasAxes = $derived(columns.some((c) => c.axes.length));
	let features = $derived.by(() => {
		// A retired feature (no longer in the catalog) comes after the catalog's.
		const all = Object.entries(catalog).sort(([, a], [, b]) => Number(a.retired) - Number(b.retired));
		const rows = all.map(([id, f]) => ({
			id,
			retired: f.retired,
			title: titleIn(catalog, id),
			description: [
				f.description,
				f.requires && `proven at "${f.requires}" or above (${f.levels!.join(' < ')})`,
				f.optional && "optional: an implementation may leave it out, so it doesn't decide its parent",
				f.retired && 'retired: no longer in the catalog'
			]
				.filter(Boolean)
				.join('\n'),
			requires: f.requires,
			tests: f.tests,
			parent: f.parent,
			optional: f.optional
		}));
		// Parts under their parent, depth first (DATA.md "Composition"); `parts` marks a parent,
		// whose verdict comes from them.
		const ids = new Set(rows.map((f) => f.id));
		const kids = new Map<string, typeof rows>();
		for (const f of rows) if (f.parent && ids.has(f.parent)) kids.set(f.parent, [...(kids.get(f.parent) ?? []), f]);
		const out: ((typeof rows)[number] & { depth: number; parts: boolean })[] = [];
		const visit = (f: (typeof rows)[number], depth: number) => {
			out.push({ ...f, depth, parts: kids.has(f.id) });
			for (const k of kids.get(f.id) ?? []) visit(k, depth + 1);
		};
		for (const f of rows) if (!f.parent || !ids.has(f.parent)) visit(f, 0);
		return out;
	});

	// Versions of every source, merged by date. A matrix version is a point in time:
	// each source at its newest version published by then.
	let items = $derived.by(() => {
		const all: PickItem[] = [];
		for (const s of srcs)
			for (const v of s.index.versions)
				all.push({
					key: `${s.index.id}:${v.label}`,
					label: v.label,
					date: v.date,
					commit: v.commit,
					release: !!v.release,
					cycle: v.cycle,
					repoUrl: s.index.repo_url,
					note: srcs.length > 1 ? s.index.title : undefined
				});
		return all.sort((x, y) => (x.date < y.date ? -1 : x.date > y.date ? 1 : 0));
	});
	function dateOf(key: string | null): string | null {
		if (!key) return null;
		return items.find((i) => i.key === key)?.date ?? null;
	}
	function versionAt(s: Source<'conformance'>, t: string | null): number | null {
		const vs = s.index.versions;
		if (t === null) return vs.length - 1;
		let lo = 0,
			hi = vs.length - 1,
			ans = -1;
		while (lo <= hi) {
			const mid = (lo + hi) >> 1;
			if (vs[mid].date <= t) {
				ans = mid;
				lo = mid + 1;
			} else hi = mid - 1;
		}
		return ans < 0 ? null : ans;
	}
	let mode = $derived(
		url.get('a') !== null || url.get('b') !== null ? 'compare' : url.get('v') !== null ? 'multi' : 'matrix'
	);
	// While the slider is dragged its version shows at once; the URL follows on release,
	// so a drag leaves one history entry.
	let scrub = $state<number | null>(null);
	let atKey = $derived((scrub !== null ? items[scrub]?.key : null) ?? url.get('at') ?? items.at(-1)?.key ?? null);
	let atVs = $derived(srcs.map((s) => versionAt(s, dateOf(atKey))));
	let aVs = $derived(srcs.map((s) => versionAt(s, dateOf(url.get('a')))));
	let bVs = $derived(srcs.map((s) => versionAt(s, dateOf(url.get('b')))));
	let multiKeys = $derived((url.get('v') ?? '').split(',').filter((k) => items.some((i) => i.key === k)));

	$effect(() => {
		const want: [Source<'conformance'>, number | null][] = [];
		srcs.forEach((s, k) => {
			want.push([s, atVs[k]]);
			if (mode === 'compare') want.push([s, aVs[k]], [s, bVs[k]]);
		});
		if (mode === 'multi')
			for (const key of multiKeys) srcs.forEach((s) => want.push([s, versionAt(s, dateOf(key))]));
		for (const [s, v] of want) if (v !== null) void s.loadVersion(v);
	});

	// The matrix's rows at `at`: the catalog's features, plus any other (a renamed or
	// dropped one, from older reports) that a column has a value for there.
	let atFeatures = $derived(
		features.filter((f) => !f.retired || columns.some((c) => valueAt(c, f.id, atVs[c.k]) !== null))
	);

	// Rows grouped as `groupOf` says, in catalog order; a catalog with one group is shown flat.
	// A group named after a feature has no heading of its own: that feature's row is one.
	let groups = $derived.by(() => {
		const parents = parentsIn(catalog);
		const by = new Map<string, typeof atFeatures>();
		for (const f of atFeatures) {
			const g = groupOf(catalog, parents, f.id);
			if (!by.has(g)) by.set(g, []);
			by.get(g)!.push(f);
		}
		const grouped = by.size > 1;
		return [...by].map(([name, feats]) => ({ name, feats, heading: grouped && !feats.some((f) => f.id === name) }));
	});
	/** One implementation: the features whose verdict isn't the same in each of its columns. */
	let differing = $derived(
		source && columns.length > 1
			? atFeatures.filter((f) => new Set(columns.map((c) => valueAt(c, f.id, atVs[c.k]) ?? null)).size > 1)
			: []
	);
	let heading = $derived(
		source ? (srcs[0]?.index.title ?? unpublished[0]?.title ?? source) : `Conformance: ${matrix}`
	);
	/** Folded groups, by name, and parents, by `f:<id>`. */
	const folded = new SvelteSet<string>();
	let parentOf = $derived(new Map(features.map((f) => [f.id, f.parent])));
	/** Whether a folded parent hides feature `f`. */
	function hidden(f: { parent: string | null }) {
		for (let p = f.parent; p; p = parentOf.get(p) ?? null) if (folded.has(`f:${p}`)) return true;
		return false;
	}
	const GLYPH: Record<string, string> = {
		proven: '✓',
		unproven: '○',
		regressed: '↓',
		partial: '◐',
		ignored: '–',
		unsupported: '✕',
		'n/a': '·',
		none: ''
	};
	// Each column's tally at every loaded version (releases and the newest cycle at first),
	// on one y scale.
	let histories = $derived.by(() => {
		const ids = countable(features);
		return columns.map((c) => {
			void c.s.rev;
			return c.s.index.versions.map((_, vi) => (c.s.hasVersion(vi) ? tally(c, ids, vi) : null));
		});
	});
	let historyMax = $derived(
		Math.max(
			1,
			...histories.flat().map((t) => (t ? [...t].reduce((n, [k, v]) => n + (k in VERDICT_FILL ? v : 0), 0) : 0))
		)
	);

	// The opened cell: "<column id>/<feature>"
	let cell = $derived.by(() => {
		const c = url.get('cell');
		if (!c) return null;
		const cut = c.indexOf('/');
		const col = allColumns.find((x) => columnId(x) === c.slice(0, cut));
		return col ? { col, feat: c.slice(cut + 1) } : null;
	});
	function openCell(c: Column, feat: string) {
		url.set({ cell: `${columnId(c)}/${feat}` });
	}
	let cellShard = $state<Claim | null>(null);
	/** The version the cell's column was checked against, when it says. */
	let cellAgainst = $state<string | null>(null);
	/** The role the cell's column fills, when it names one. */
	let cellRole = $state<string | null>(null);
	let cellLocs = $state<Locations>({});
	/** The cell's counted parts, when its feature is a parent. */
	let cellParts = $state<Parts | null>(null);
	/** The cell's fuzz and bench keys' files: fuzz at the version its checks read, bench at the newest. */
	let cellEvLocs = $state<{ fuzz: Locations; bench: Locations }>({ fuzz: {}, bench: {} });
	/** The sources of those, and why one's index didn't load. */
	let cellEvSrcs = $state<Source[]>([]);
	let cellEvErrs = $state<string[]>([]);
	let cellShardFor = $state('');
	let cellErr = $state('');
	$effect(() => {
		cellErr = '';
		if (!cell) return;
		const s = cell.col.s,
			vi = atVs[cell.col.k];
		if (vi === null) return;
		const key = `${s.index.id}/${vi}/${cell.col.subject}/${cell.feat}`;
		const { subject } = cell.col,
			feat = cell.feat;
		// Another cell or version was picked since: this one's shard is no longer wanted.
		let current = true;
		s.shard(vi).then(
			(sh) => {
				if (!current) return;
				cellShard = sh.subjects[subject]?.[feat] ?? null;
				cellAgainst = sh.against[subject] ?? null;
				cellRole = sh.roles[subject] ?? null;
				cellParts = sh.parts?.[subject]?.[feat] ?? null;
				cellLocs = sh.locations;
				cellShardFor = key;
				cellEvLocs = { fuzz: {}, bench: {} };
				cellEvSrcs = [];
				cellEvErrs = [];
				for (const kind of ['fuzz', 'bench'] as const) {
					const id = s.index.evidence[kind];
					if (!id || !published.has(id)) continue;
					loadSource(id, kind).then(
						async (e) => {
							if (cellShardFor !== key) return;
							cellEvSrcs.push(e);
							const at =
								kind === 'fuzz' && sh.evidence.fuzz
									? e.index.versions.findIndex((v) => v.id === sh.evidence.fuzz)
									: e.latest();
							if (at < 0) return;
							const locs = await locationsAt(e, at);
							if (cellShardFor === key) cellEvLocs[kind] = locs;
						},
						(e) => cellShardFor === key && cellEvErrs.push(errText(e))
					);
				}
			},
			(e) => current && (cellErr = errText(e))
		);
		void s.loadAll(); // the timeline needs every version
		return () => (current = false);
	});
	let timeline = $derived(cell ? changesOf(cell.col, cell.feat) : []);

	// Compare: changed cells plus proven_by case ids added / removed.
	interface Diff {
		col: string;
		feat: string;
		sa: Value;
		sb: Value;
		added: string[];
		removed: string[];
	}
	let shardsAB = $state<{ key: string; a: (ConformanceShard | null)[]; b: (ConformanceShard | null)[] } | null>(null);
	$effect(() => {
		if (mode !== 'compare') return;
		let current = true;
		const key = JSON.stringify([aVs, bVs]);
		const get = async (s: Source<'conformance'>, v: number | null) => (v === null ? null : s.tryShard(v));
		const ss = srcs;
		const av = aVs,
			bv = bVs;
		void Promise.all([
			Promise.all(ss.map((s, k) => get(s, av[k]))),
			Promise.all(ss.map((s, k) => get(s, bv[k])))
		]).then(([a, b]) => current && (shardsAB = { key, a, b }));
		return () => (current = false);
	});
	let diffs = $derived.by(() => {
		if (mode !== 'compare') return [];
		const out: Diff[] = [];
		const sh = shardsAB && shardsAB.key === JSON.stringify([aVs, bVs]) ? shardsAB : null;
		for (const c of columns) {
			// A side that has a version whose shard didn't load says nothing about its cases.
			const read = sh && (aVs[c.k] === null || sh.a[c.k]) && (bVs[c.k] === null || sh.b[c.k]);
			for (const f of features) {
				if (!c.rows.has(f.id)) continue;
				const sa = valueAt(c, f.id, aVs[c.k]),
					sb = valueAt(c, f.id, bVs[c.k]);
				if (sa === undefined || sb === undefined) continue;
				const pa = new Set(read ? sh.a[c.k]?.subjects[c.subject]?.[f.id]?.proven_by : []);
				const pb = new Set(read ? sh.b[c.k]?.subjects[c.subject]?.[f.id]?.proven_by : []);
				const added = [...pb].filter((x) => !pa.has(x)),
					removed = [...pa].filter((x) => !pb.has(x));
				if (sa !== sb || added.length || removed.length)
					out.push({ col: c.title, feat: f.title, sa, sb, added, removed });
			}
		}
		return out;
	});
	$effect(() => {
		void diffs;
		if (mode === 'compare') markCompared();
	});

	function setMode(m: string) {
		const last = items.at(-1)?.key ?? null;
		if (m === 'matrix') url.set({ a: null, b: null, v: null });
		else if (m === 'compare') {
			const rels = items.filter((i) => i.release && i.key !== last);
			url.set({
				a: url.get('a') ?? rels.at(-1)?.key ?? items.at(-2)?.key ?? last,
				b: url.get('b') ?? last,
				v: null
			});
		} else {
			const rels = items.filter((i) => i.release).map((i) => i.key);
			url.set({ a: null, b: null, v: [...new Set([...rels, last])].join(',') });
		}
	}
	function itemLabel(key: string | null) {
		const i = items.find((x) => x.key === key);
		return i ? i.label + (i.note ? ` (${i.note})` : '') : '';
	}
</script>

<svelte:head><title>{source ? heading : matrix} conformance · {page.data.site.title}</title></svelte:head>

{#if source}
	<p class="muted crumbs">
		<a href={under('/conformance/')}>Conformance</a> / <a href={under(`/conformance/${matrix}/`)}>{matrix}</a>
	</p>
{:else if project}<p class="muted crumbs">{project.title}</p>{/if}
<h1>{heading}</h1>
<p class="secondary">
	{#if source}
		This implementation alone, a column per target it was measured on. <a href={under(`/conformance/${matrix}/`)}>
			Compare it with the others
		</a>.
	{:else}
		{page.data.matrices.find((m) => m.id === matrix)?.description ?? ''}
	{/if}
	Each cell is a verdict: what the implementation claims, checked against the evidence its own run reached.
</p>
{#if err}<p class="error">{err}</p>{/if}
{#each unpublished as u (u.id)}
	<p class="muted">{u.title}: not published yet ({u.reason})</p>
{/each}
{#each failed as f (f)}<p class="error">{f}</p>{/each}
<LoadErrors {srcs} />

<div class="row" role="tablist">
	<button
		role="tab"
		class={{ on: mode === 'matrix' }}
		aria-selected={mode === 'matrix'}
		onclick={() => setMode('matrix')}
	>
		Matrix
	</button>
	<button
		role="tab"
		class={{ on: mode === 'compare' }}
		aria-selected={mode === 'compare'}
		onclick={() => setMode('compare')}
	>
		Compare A / B
	</button>
	<button
		role="tab"
		class={{ on: mode === 'multi' }}
		aria-selected={mode === 'multi'}
		onclick={() => setMode('multi')}
	>
		N versions
	</button>
</div>

<p class="legend muted">
	{#each VERDICTS as st (st)}<span class="state"><span class="tile small s-{st}">{GLYPH[st]}</span>{st}</span>{/each}
	<span class="state"><span class="tile small s-none"></span>not listed</span>
	{#each FLAG_NAMES as fl (fl)}<span class="state" title={FLAGS[fl].text}><Flags flags={[fl]} />{fl}</span>{/each}
</p>

{#snippet partsOf(c: Column, p: Parts)}
	<dt>parts</dt>
	<dd>
		{p.proven.length} of {p.proven.length + p.missing.length} proven
		<div class="muted small">
			optional parts, and those newer than the version checked against or outside the column's role, don't count
		</div>
		{#if p.missing.length}
			<div class="small">
				not proven: {#each p.missing as id, i (id)}{#if i}{', '}{/if}<button
						class="link"
						onclick={() => openCell(c, id)}
					>
						{features.find((f) => f.id === id)?.title ?? id}
					</button>{/each}
			</div>
		{/if}
	</dd>
{/snippet}

{#snippet impl(name: string, id: string)}
	{#if source}{name}{:else}<a class="flink" href={implementationHref(id)}>{name}</a>{/if}
{/snippet}

{#snippet rollup(t: Map<string, number>)}
	<span class="rollup" title={[...t].map(([k, v]) => `${v} ${k === 'none' ? 'not listed' : k}`).join(', ')}>
		<span class="bar">
			{#each Object.entries(VERDICT_FILL) as [k, fill] (k)}{#if t.get(k)}<i
						class={{ regressed: k === 'regressed' }}
						style:background={fill}
						style:flex-grow={t.get(k)}
					></i>{/if}{/each}
		</span>
		{provenOf(t)}/{totalOf(t)}
	</span>
{/snippet}

{#snippet kept(c: Column)}
	{const commit = $derived(measuredAt(c, atVs[c.k]))}
	{#if commit}<a
			class="kept mono"
			data-testid="kept"
			href="{c.s.index.repo_url}/commit/{commit}"
			title="Measured at an earlier commit: this version has no newer result for this column"
		>
			at {shortCommit(commit)}
		</a>{/if}
{/snippet}

{#if !loaded}
	{#if !err}<p class="muted">loading…</p>{/if}
{:else if srcs.length === 0}
	{#if !failed.length}<p class="muted">No source on this matrix is published yet.</p>{/if}
{:else if mode === 'matrix'}
	<div class="at">
		<div class="row">
			<span>at</span>
			<VersionPicker name="at" {items} value={atKey} onpick={(k) => url.set({ at: k })} />
			{#each srcs as s, k (s.index.id)}
				{#if atVs[k] !== null}
					{const v = $derived(s.index.versions[atVs[k]])}
					<span class="muted">
						{s.index.title}: {v.label} ·
						<a class="mono" href="{s.index.repo_url}/commit/{v.commit}">{shortCommit(v.commit)}</a>
					</span>
				{:else}
					<span class="muted">{s.index.title}: nothing published yet</span>
				{/if}
			{/each}
		</div>
		<!-- on a line of its own, so nothing beside it moves the thumb while it's dragged -->
		<input
			class="scrub"
			type="range"
			aria-label="version"
			min="0"
			max={items.length - 1}
			value={items.findIndex((i) => i.key === atKey)}
			oninput={(e) => (scrub = +e.currentTarget.value)}
			onchange={(e) => {
				url.set({ at: items[+e.currentTarget.value].key });
				scrub = null;
			}}
		/>
	</div>
	{#if source && columns.length > 1}
		<p class="secondary" data-testid="differing">
			{#if differing.length}
				Not the same in every column: {#each differing as f, i (f.id)}{#if i}{', '}{/if}<a
						href={featureHref(matrix, f.id)}
					>
						{f.title}
					</a>{/each}.
			{:else}
				Every feature has the same verdict in all {columns.length} columns.
			{/if}
		</p>
	{/if}
	<div class="histories">
		{#each columns as c, j (columnId(c))}
			{const s = $derived(c.s)}
			<VerdictHistory
				title={c.name}
				axes={c.axes}
				versions={s.index.versions}
				counts={histories[j]}
				max={historyMax}
				at={atVs[c.k]}
				onpick={(vi) => url.set({ at: `${s.index.id}:${s.index.versions[vi].label}` })}
			/>
		{/each}
	</div>
	<div class="scroll">
		<table class="matrix">
			<thead>
				{#if hasAxes}
					<tr>
						<th class="feat" rowspan="2">feature</th>
						{#each spans as sp, j (j)}<th class="span" colspan={sp.n}>
								{@render impl(sp.name, sp.id)}
							</th>{/each}
					</tr>
					<tr>
						{#each columns as c (columnId(c))}
							<th>
								<span class="colhead">
									{#each c.axes as [k, v] (k)}<span class="axis" title="{k}: {v}">{v}</span>{/each}
									{@render kept(c)}
									{@render rollup(tally(c, countable(atFeatures), atVs[c.k]))}
								</span>
							</th>
						{/each}
					</tr>
				{:else}
					<tr>
						<th class="feat">feature</th>
						{#each columns as c (columnId(c))}<th>
								<span class="colhead">
									{@render impl(c.name, c.s.index.id)}{@render kept(c)}{@render rollup(
										tally(c, countable(atFeatures), atVs[c.k])
									)}
								</span>
							</th>{/each}
					</tr>
				{/if}
			</thead>
			<tbody>
				{#each groups as g (g.name)}
					{const open = $derived(!folded.has(g.name))}
					{#if g.heading}
						<tr class="grp">
							<th>
								<button
									class="fold"
									aria-expanded={open}
									aria-label="{open ? 'hide' : 'show'} the features of {g.name || 'other'}"
									onclick={() => (open ? folded.add(g.name) : folded.delete(g.name))}
								>
									<span class="caret">▾</span>
								</button>{#if g.name}<a class="flink" href={featureHref(matrix, g.name)}>
										{g.name}
									</a>{:else}<strong> other </strong>{/if}{' '}<span class="muted">
									{countable(g.feats).length}
								</span>
							</th>
							{#each columns as c (columnId(c))}<td>
									{@render rollup(tally(c, countable(g.feats), atVs[c.k]))}
								</td>{/each}
						</tr>
					{/if}
					{#if open}
						{#each g.feats.filter((f) => !hidden(f)) as f (f.id)}
							{const shut = $derived(folded.has(`f:${f.id}`))}
							<tr class={{ retired: f.retired, grp: f.id === g.name }}>
								<th
									style:padding-left="{8 + 16 * (f.depth + Number(g.heading)) + (f.parts ? 0 : 16)}px"
									title={f.description}
								>
									{#if f.parts}<button
											class="fold"
											aria-expanded={!shut}
											aria-label="{shut ? 'show' : 'hide'} the parts of {f.title}"
											onclick={() =>
												shut ? folded.delete(`f:${f.id}`) : folded.add(`f:${f.id}`)}
										>
											<span class="caret">▾</span>
										</button>{/if}<a class="flink" href={featureHref(matrix, f.id)}>
										{f.title}
									</a>{#if f.optional}<span class="opt"> optional </span>{/if}
								</th>
								{#each columns as c (columnId(c))}
									{const st = $derived(valueAt(c, f.id, atVs[c.k]))}
									{const lv = $derived(valueAt(c, f.id, atVs[c.k], 'level'))}
									{const fls = $derived(flagsAt(c, f.id, atVs[c.k]))}
									{const label = $derived(
										`${f.title}, ${c.title}: ${st ?? 'not listed'}${lv ? `, ${lv}` : ''}${fls.map((fl) => `, ${fl}`).join('')}`
									)}
									<td>
										<button
											class={['cellbtn', { open: cell?.col === c && cell?.feat === f.id }]}
											onclick={() => openCell(c, f.id)}
											title={label}
											aria-label={label}
										>
											<span class="tile s-{st ?? 'none'}">
												{GLYPH[String(st ?? 'none')] ?? ''}<Flags flags={fls} />
											</span>
										</button>
									</td>
								{/each}
							</tr>
						{/each}
					{/if}
				{/each}
			</tbody>
		</table>
	</div>

	{#if cell}
		{const s = $derived(cell.col.s)}
		{const vi = $derived(atVs[cell.col.k])}
		{const key = $derived(`${s.index.id}/${vi}/${cell.col.subject}/${cell.feat}`)}
		{const acks = $derived(
			(s.index.ledger ?? []).filter((e) => e.subject === cell.col.subject && e.feature === cell.feat)
		)}
		<section class="panel" data-testid="cell-detail">
			<div class="row" style="justify-content: space-between">
				<h2 style="margin: 0">
					{cell.feat} · {cell.col.title}{vi !== null ? ` at ${s.index.versions[vi].label}` : ''}
				</h2>
				<span class="row">
					<a href={featureHref(matrix, cell.feat)}>every column →</a>
					<button onclick={() => url.set({ cell: null })}>close</button>
				</span>
			</div>
			{#if cellErr}
				<p class="error">{cellErr}</p>
			{:else if cellShardFor !== key}
				<p class="muted">loading…</p>
			{:else if !cellShard && cellRole && s.index.roles[cellRole] && !s.index.roles[cellRole].features.includes(cell.feat)}
				{const role = $derived(s.index.roles[cellRole])}
				{#if valueAt(cell.col, cell.feat, vi) === 'regressed'}
					<p class="muted">
						regressed: proven before this column took the role <strong title={role.description}>
							{role.title}
						</strong>, which leaves this feature out. Acknowledge the drop in the ledger to make it n/a.
					</p>
				{:else}
					<p class="muted">
						n/a: outside this column's role, <strong title={role.description}>{role.title}</strong>.
					</p>
				{/if}
			{:else if !cellShard && valueAt(cell.col, cell.feat, vi) === 'n/a'}
				<p class="muted">n/a: added after {cellAgainst}, the version this column was checked against.</p>
			{:else if !cellShard && cellParts}
				{const vd = $derived(valueAt(cell.col, cell.feat, vi, 'verdict'))}
				<dl>
					<dt>verdict</dt>
					<dd class="state">
						<Verdict v={vd} none="–" /><span class="muted">(from its parts: no claim of its own)</span>
					</dd>
					{@render partsOf(cell.col, cellParts)}
				</dl>
			{:else if !cellShard}
				<p class="muted">Not listed at this version.</p>
			{:else}
				{const vd = $derived(valueAt(cell.col, cell.feat, vi, 'verdict'))}
				{const feat = $derived(features.find((f) => f.id === cell.feat))}
				{const req = $derived(feat?.requires)}
				<dl>
					<dt>verdict</dt>
					<dd class="state"><Verdict v={vd} none="–" /></dd>
					{#if measuredAt(cell.col, vi)}<dt>measured at</dt>
						<dd>
							{@render kept(cell.col)}
							<span class="muted">(kept: this version has no newer result for this column)</span>
						</dd>{/if}
					{#if cellAgainst}<dt>checked against</dt>
						<dd>{cellAgainst}</dd>{/if}
					{#if cellRole}<dt>role</dt>
						<dd title={s.index.roles[cellRole]?.description}>
							{s.index.roles[cellRole]?.title ?? cellRole}
						</dd>{/if}
					{#each Object.entries(cellShard.flags ?? {}) as [fl, ids] (fl)}
						<dt>{fl}</dt>
						<dd>
							<span class="state">
								<Flags flags={[fl]} />{FLAGS[fl as keyof typeof FLAGS]?.text ?? ''}
							</span>
							{#if ids?.length}<div class="small"><CodeList {ids} locs={cellLocs} /></div>{/if}
						</dd>
					{/each}
					{#if feat?.tests}
						{const tests = $derived(feat.tests)}
						{const failing = $derived(
							(cellShard.failing ?? []).filter((t) => tests.some((p) => testMatches(p, t)))
						)}
						{const passed = $derived(
							(cellShard.proven_by ?? []).filter(
								(t) => !failing.includes(t) && tests.some((p) => testMatches(p, t))
							)
						)}
						{const absent = $derived(cellShard.absent ?? [])}
						<dt>tests</dt>
						<dd>
							{passed.length + failing.length + absent.length} required: {passed.length} passed, {failing.length}
							failing, {absent.length} absent
							<div class="muted small">the catalog's: <CodeList ids={tests} /></div>
						</dd>
						{#if absent.length}<dt>absent</dt>
							<dd><CodeList ids={absent} locs={cellLocs} /></dd>{/if}
					{/if}
					{#if cellParts}{@render partsOf(cell.col, cellParts)}{/if}
					<dt>state</dt>
					<dd>{cellShard.state ?? '–'}</dd>
					<dt>level</dt>
					<dd>
						{cellShard.level ?? '–'}{#if req}{' '}<span class="muted">(proven at {req})</span>{/if}
						{#if cellShard.lowered}<div class="lowered">
								claimed {cellShard.lowered.from}; {cellShard.lowered.level} not reached: {whyText(
									cellShard.lowered
								)}
							</div>{/if}
					</dd>
					<dt>proven by</dt>
					<dd><CodeList ids={cellShard.proven_by} locs={cellLocs} /></dd>
					<dt>fuzzed by</dt>
					<dd><CodeList ids={cellShard.fuzzed_by} locs={cellEvLocs.fuzz} /></dd>
					<dt>benched by</dt>
					<dd><CodeList ids={cellShard.benched_by} locs={cellEvLocs.bench} /></dd>
					<dt>note</dt>
					<dd>{cellShard.note ?? '–'}</dd>
					<dt>tracking</dt>
					<dd>
						{#if cellShard.tracking}<Tracking text={cellShard.tracking} />{:else}–{/if}
					</dd>
					<dt>failing</dt>
					<dd><CodeList ids={cellShard.failing} locs={cellLocs} /></dd>
				</dl>
			{/if}
			{#each cellEvErrs as e (e)}<p class="error">{e}</p>{/each}
			<LoadErrors srcs={cellEvSrcs} />
			{#if acks.length}
				<h2>Acknowledged</h2>
				<ul class="timeline" data-testid="acknowledged">
					{#each acks as a, j (j)}
						<li>
							{#if a.version !== null}<button
									class="link"
									onclick={() =>
										url.set({ at: `${s.index.id}:${s.index.versions[a.version!].label}` })}
								>
									{s.index.versions[a.version].label}
								</button>{:else}<span class="muted">not measured yet</span>{/if}
							<span>{a.reason ?? 'no reason given'} (<AckLink ack={a} src={s} />)</span>
						</li>
					{/each}
				</ul>
			{/if}
			<h2>Verdict changes</h2>
			<ol class="timeline">
				{#each timeline as t (t.vi)}
					{const v = $derived(s.index.versions[t.vi])}
					<li>
						<button class="link" onclick={() => url.set({ at: `${s.index.id}:${v.label}` })}>
							{v.label}
						</button>
						<span class="muted">{shortDate(v.date)}</span>
						{#if t.from !== undefined}<span class="state"><Verdict v={t.from} /></span> →{/if}
						<span class="state"><Verdict v={t.to} /></span>
					</li>
				{/each}
			</ol>
		</section>
	{/if}
{:else if mode === 'compare'}
	<div class="row">
		<span>A</span>
		<VersionPicker name="a" {items} value={url.get('a')} onpick={(k) => url.set({ a: k })} />
		<span>B</span>
		<VersionPicker name="b" {items} value={url.get('b')} onpick={(k) => url.set({ b: k })} />
	</div>
	<p class="muted">
		Cells whose verdict or proving cases changed between {itemLabel(url.get('a'))} and {itemLabel(url.get('b'))}.
	</p>
	<div data-testid="delta-table">
		<VirtualTable
			rows={diffs}
			height={480}
			empty="No cell changed{srcs.some((s) => s.errors.size) ? ' in what loaded' : ''}."
		>
			{#snippet header()}<tr>
					<th>column</th><th>feature</th><th>A</th><th>B</th><th>cases added</th><th>cases removed</th>
				</tr>{/snippet}
			{#snippet row(d: Diff)}
				<tr>
					<td>{d.col}</td>
					<td>{d.feat}</td>
					<td><span class="state"><Verdict v={d.sa} none="–" /></span></td>
					<td><span class="state"><Verdict v={d.sb} none="–" /></span></td>
					<td title={d.added.join(', ')}>{d.added.length ? '+ ' + d.added.join(', ') : ''}</td>
					<td title={d.removed.join(', ')}>{d.removed.length ? '− ' + d.removed.join(', ') : ''}</td>
				</tr>
			{/snippet}
		</VirtualTable>
	</div>
{:else}
	<div class="row">
		<button
			onclick={() =>
				url.set({
					v:
						items
							.filter((i) => i.release)
							.map((i) => i.key)
							.join(',') ||
						(items.at(-1)?.key ?? null)
				})}
		>
			all releases
		</button>
		<span>add</span>
		<VersionPicker
			name="add"
			{items}
			value={null}
			onpick={(k) =>
				url.set({
					v: [...new Set([...multiKeys, k])]
						.sort((x, y) => ((dateOf(x) ?? '') < (dateOf(y) ?? '') ? -1 : 1))
						.join(',')
				})}
		/>
	</div>
	<div class="scroll">
		<table class="matrix">
			<thead>
				<tr>
					<th class="feat">feature</th><th>column</th>{#each multiKeys as k (k)}<th>{itemLabel(k)}</th>{/each}
				</tr>
			</thead>
			<tbody>
				{#each features as f (f.id)}
					{#each columns.filter((c) => c.rows.has(f.id)) as c (columnId(c))}
						<tr>
							<th>{f.title}</th>
							<td>{c.title}</td>
							{#each multiKeys as k (k)}
								{const st = $derived(valueAt(c, f.id, versionAt(c.s, dateOf(k))))}
								<td><span class="state"><Verdict v={st} none="–" /></span></td>
							{/each}
						</tr>
					{/each}
				{/each}
			</tbody>
		</table>
	</div>
{/if}

<style>
	.legend {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 14px;
		font-size: 12px;
	}
	.matrix {
		border-collapse: collapse;
		width: 100%;
	}
	.matrix th,
	.matrix td {
		padding: 2px 8px;
		border-bottom: 1px solid var(--grid);
		text-align: left;
		white-space: nowrap;
		font-weight: normal;
	}
	.matrix thead th {
		position: sticky;
		top: 0;
		background: var(--surface-2);
		font-weight: 600;
	}
	.matrix thead th {
		vertical-align: bottom;
	}
	.matrix thead th:not(.feat) {
		text-align: center;
	}
	.matrix thead th.span {
		border-bottom: 1px solid var(--axis);
		padding-top: 6px;
	}
	.matrix tbody th {
		position: sticky;
		background: var(--surface-1);
	}
	/* The feature column stays put, and over the tiles that scroll under it. */
	.matrix .feat,
	.matrix tbody th {
		left: 0;
		z-index: 1;
	}
	.matrix tbody td {
		text-align: center;
	}
	.kept {
		font-size: 11px;
		font-weight: normal;
	}
	.lowered {
		color: var(--serious);
		font-size: 12px;
	}
	.grp .flink {
		font-weight: 600;
	}
	.fold {
		border: 0;
		background: none;
		padding: 0 6px 0 0;
	}
	.opt {
		margin-left: 6px;
		font-size: 11px;
		color: var(--text-muted);
	}
	/* No longer in the catalog: shown while a version has a claim on it. */
	.matrix tr.retired {
		opacity: 0.55;
	}
	.matrix .grp th,
	.matrix .grp td {
		padding-top: 8px;
		background: var(--surface-2);
	}
	.caret {
		display: inline-block;
		width: 10px;
		color: var(--text-muted);
		transition: transform 0.12s;
	}
	[aria-expanded='false'] > .caret {
		transform: rotate(-90deg);
	}
	.colhead,
	.rollup {
		display: inline-grid;
		gap: 3px;
		justify-items: center;
	}
	.rollup {
		font-size: 11px;
		font-weight: normal;
		color: var(--text-muted);
		font-variant-numeric: tabular-nums;
	}
	.bar {
		display: flex;
		gap: 1px;
		width: 96px;
		height: 8px;
		border-radius: 2px;
		overflow: hidden;
		background: var(--grid);
	}
	.bar i {
		flex-basis: 0;
	}
	/* Ringed as its tile is: unsupported is the same red. */
	.bar .regressed {
		border: 2px solid var(--warning);
	}
	.at {
		position: sticky;
		top: 0;
		z-index: 2;
		padding: 2px 0 8px;
		background: var(--page);
		border-bottom: 1px solid var(--border);
	}
	.scrub {
		display: block;
		width: 100%;
		margin: 0;
		accent-color: var(--text-secondary);
	}
	.histories {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
		gap: 12px;
		margin: 12px 0;
	}
	/* A verdict's colour (the global .s-* classes) and a glyph, so none is told by colour alone. */
	.tile {
		display: inline-grid;
		place-items: center;
		box-sizing: border-box;
		width: 22px;
		height: 22px;
		padding: 0;
		border-radius: 4px;
		font-size: 12px;
		font-weight: 700;
		line-height: 1;
		color: var(--surface-1);
	}
	.tile {
		position: relative;
	}
	.tile :global(.flag) {
		position: absolute;
		top: -5px;
		right: -5px;
		box-shadow: 0 0 0 1px var(--surface-1);
	}
	.tile :global(.flag + .flag) {
		right: 8px;
	}
	.tile.small {
		width: 16px;
		height: 16px;
		font-size: 10px;
	}
	.tile.s-unproven {
		color: var(--good);
	}
	.tile.s-partial {
		color: #0b0b0b;
	}
	.tile.s-ignored {
		color: var(--text-secondary);
	}
	.cellbtn {
		display: inline-flex;
		border: 0;
		background: none;
		padding: 2px;
		border-radius: 6px;
	}
	.cellbtn.open {
		outline: 2px solid var(--text-primary);
	}
	dl {
		display: grid;
		grid-template-columns: max-content 1fr;
		gap: 4px 12px;
	}
	dt {
		color: var(--text-muted);
	}
	dd {
		margin: 0;
	}
	.timeline {
		padding-left: 18px;
	}
	.timeline li {
		display: flex;
		gap: 10px;
		align-items: center;
		flex-wrap: wrap;
	}
</style>
