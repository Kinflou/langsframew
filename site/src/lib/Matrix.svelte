<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import { SvelteSet } from 'svelte/reactivity';
	import { page } from '$app/state';
	import { UrlState } from './url.svelte';
	import { FLAGS, FLAG_NAMES, VERDICTS, featureHref, testMatches, loadManifest, loadSource, mark, parseSubject, shortCommit, shortDate, whyText, type ManifestSource, type Source, type Value } from './data.svelte';
	import VersionPicker, { type PickItem } from './VersionPicker.svelte';
	import type { AckEntry, Claim, ConfShard, Feature, Location, Parts } from './data.svelte';
	import VirtualTable from './VirtualTable.svelte';
	import Code from './Code.svelte';
	import Flags from './Flags.svelte';
	import VerdictHistory, { VERDICT_FILL, provenOf } from './VerdictHistory.svelte';

	interface Column {
		k: number;
		subject: string;
		/** The subject's name (with its source's title where names could clash), its axes, and both as one line */
		name: string;
		axes: [string, string][];
		title: string;
		/** feature → the metric index of each of its rows (`state`, `verdict`, `level`) */
		rows: Map<string, Partial<Record<string, number>>>;
	}

	let { matrix }: { matrix: string } = $props();
	const url = new UrlState(['at', 'a', 'b', 'v', 'cell']);
	const project = $derived(page.data.projects.find((p) => p.id === page.data.matrices.find((m) => m.id === matrix)?.project));
	let srcs = $state<Source[]>([]);
	let unpublished = $state<ManifestSource[]>([]);
	let err = $state('');
	let loaded = $state(false);

	onMount(() => {
		const m = untrack(() => matrix);
		loadManifest()
			.then(async (man) => {
				const mine = man.sources.filter((s) => s.kind === 'conformance' && s.matrix === m);
				unpublished = mine.filter((s) => s.status !== 'ok');
				const ok = await Promise.all(
					mine
						.filter((s) => s.status === 'ok')
						.map((s) =>
							loadSource(s.id).then(
								async (x) => (await x.loadInitial(), x),
								(e) => ((unpublished = [...unpublished, { ...s, reason: String(e.message ?? e) }]), null)
							)
						)
				);
				srcs = ok.filter((x): x is Source => !!x);
				loaded = true;
			})
			.catch((e) => (err = String(e)));
	});

	// Columns: every subject of every source on this matrix.
	let columns = $derived.by(() => {
		const out: Column[] = [];
		srcs.forEach((s, k) => {
			const by = new Map<string, Map<string, Partial<Record<string, number>>>>();
			s.index.metrics.forEach((m, i) => {
				const cut = m.key.indexOf('/');
				const subj = m.key.slice(0, cut),
					feat = m.key.slice(cut + 1);
				if (!by.has(subj)) by.set(subj, new Map());
				const rows = by.get(subj)!;
				rows.set(feat, { ...rows.get(feat), [m.metric]: i });
			});
			for (const [subject, rows] of by) {
				const { name, axes } = parseSubject(subject);
				const shown = srcs.length > 1 && by.size > 1 ? `${name} (${s.index.title})` : name;
				out.push({ k, subject, name: shown, axes, title: [shown, ...axes.map(([, v]) => v)].join(' · '), rows });
			}
		});
		return out;
	});
	// Header spans: neighbouring columns of one name share it, each showing only its axes.
	let spans = $derived.by(() => {
		const out: { name: string; n: number }[] = [];
		for (const c of columns) {
			const last = out.at(-1);
			if (last?.name === c.name) last.n++;
			else out.push({ name: c.name, n: 1 });
		}
		return out;
	});
	let hasAxes = $derived(columns.some((c) => c.axes.length));
	let features = $derived.by(() => {
		const seen = new Map<string, Feature>();
		for (const s of srcs) for (const [id, f] of Object.entries(s.index.features ?? {})) if (!seen.has(id)) seen.set(id, f);
		for (const c of columns) for (const f of c.rows.keys()) if (!seen.has(f)) seen.set(f, { title: f, description: null, requires: null, levels: null, checks: null, tests: null, since: null, replaces: null, retired: true, parent: null, optional: false });
		// Titles may carry Markdown code spans; show them as plain text.
		const listed = new Set(srcs.flatMap((s) => Object.entries(s.index.features ?? {}).filter(([, f]) => !f.retired).map(([id]) => id)));
		// A retired feature (no longer in the catalog) comes after the catalog's.
		const all = [...seen.entries()].sort(([a], [b]) => Number(!listed.has(a)) - Number(!listed.has(b)));
		const rows = all.map(([id, f]) => ({
			id,
			listed: listed.has(id),
			retired: !listed.has(id),
			title: (f.title ?? id).replaceAll('`', ''),
			description: [
				f.description,
				f.requires && `proven at "${f.requires}" or above (${f.levels!.join(' < ')})`,
				f.optional && "optional: an implementation may leave it out, so it doesn't decide its parent",
				!listed.has(id) && 'retired: no longer in the catalog'
			]
				.filter(Boolean)
				.join('\n'),
			requires: f.requires,
			tests: f.tests,
			parent: f.parent ?? null,
			optional: !!f.optional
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
	function versionAt(s: Source, t: string | null): number | null {
		const vs = s.index.versions;
		if (t === null) return vs.length - 1;
		let lo = 0,
			hi = vs.length - 1,
			ans = -1;
		while (lo <= hi) {
			const mid = (lo + hi) >> 1;
			if (vs[mid].date <= t) ((ans = mid), (lo = mid + 1));
			else hi = mid - 1;
		}
		return ans < 0 ? null : ans;
	}
	let mode = $derived(url.get('a') !== null || url.get('b') !== null ? 'compare' : url.get('v') !== null ? 'multi' : 'matrix');
	// While the slider is dragged its version shows at once; the URL follows on release,
	// so a drag leaves one history entry.
	let scrub = $state<number | null>(null);
	let atKey = $derived((scrub !== null ? items[scrub]?.key : null) ?? url.get('at') ?? items.at(-1)?.key ?? null);
	let atVs = $derived(srcs.map((s) => versionAt(s, dateOf(atKey))));
	let aVs = $derived(srcs.map((s) => versionAt(s, dateOf(url.get('a')))));
	let bVs = $derived(srcs.map((s) => versionAt(s, dateOf(url.get('b')))));
	let multiKeys = $derived((url.get('v') ?? '').split(',').filter((k) => items.some((i) => i.key === k)));

	$effect(() => {
		const want: [Source, number | null][] = [];
		srcs.forEach((s, k) => {
			want.push([s, atVs[k]]);
			if (mode === 'compare') want.push([s, aVs[k]], [s, bVs[k]]);
		});
		if (mode === 'multi') for (const key of multiKeys) srcs.forEach((s) => want.push([s, versionAt(s, dateOf(key))]));
		for (const [s, v] of want) if (v !== null) s.loadVersion(v);
	});

	/** A cell's verdict, or its state for a dataset without verdicts; `metric` picks another row. */
	// The matrix's rows at `at`: the catalog's features, plus any other (a renamed or
	// dropped one, from older reports) that a column has a value for there.
	let atFeatures = $derived(features.filter((f) => f.listed || columns.some((c) => stateOf(c, f.id, atVs[c.k]) !== null)));
	function stateOf(c: Column, feat: string, vi: number | null, metric?: string): Value | undefined {
		if (vi === null) return null;
		const r = c.rows.get(feat);
		const i = metric ? r?.[metric] : (r?.verdict ?? r?.state);
		if (i === undefined) return null;
		void srcs[c.k].rev;
		return srcs[c.k].columns[i][vi];
	}

	/** The flags a cell carries at version `vi`, from its flag rows. */
	const flagsOf = (c: Column, feat: string, vi: number | null) => FLAG_NAMES.filter((fl) => stateOf(c, feat, vi, fl) === true);

	// Rows grouped by the feature id's first segment (`closures/upvalue-capture` → `closures`),
	// a part by its outermost parent's, in catalog order; a catalog with one group is shown flat.
	// A group named after a feature has no heading of its own: that feature's row is one.
	let groups = $derived.by(() => {
		const byId = new Map(features.map((f) => [f.id, f]));
		const by = new Map<string, typeof atFeatures>();
		for (const f of atFeatures) {
			let root = f;
			while (root.parent && byId.has(root.parent)) root = byId.get(root.parent)!;
			const cut = root.id.indexOf('/');
			const g = cut >= 0 ? root.id.slice(0, cut) : root.parts ? root.id : '';
			if (!by.has(g)) by.set(g, []);
			by.get(g)!.push(f);
		}
		const grouped = by.size > 1;
		return [...by].map(([name, feats]) => ({ name, feats, heading: grouped && !feats.some((f) => f.id === name) }));
	});
	/** How many of `feats` the rollups count: the catalog's, not the retired, and parts rather than their parents. */
	const live = (feats: { retired: boolean; parts: boolean }[]) => feats.filter((f) => !f.retired && !f.parts).length;
	/** Folded groups, by name, and parents, by `f:<id>`. */
	const folded = new SvelteSet<string>();
	let parentOf = $derived(new Map(features.map((f) => [f.id, f.parent])));
	/** Whether a folded parent hides feature `f`. */
	function hidden(f: { parent: string | null }) {
		for (let p = f.parent; p; p = parentOf.get(p) ?? null) if (folded.has(`f:${p}`)) return true;
		return false;
	}
	const GLYPH: Record<string, string> = { proven: '✓', supported: '✓', unproven: '○', regressed: '↓', partial: '◐', ignored: '–', unsupported: '✕', 'n/a': '·', none: '' };
	/** How many of `feats` column `c` has at each verdict at version `vi`; retired and `n/a` features don't
	 * count, nor parents, whose parts do. */
	function tally(c: Column, feats: { id: string; retired: boolean; parts: boolean }[], vi: number | null) {
		const n = new Map<string, number>();
		for (const f of feats) {
			if (f.retired || f.parts) continue;
			const st = String(stateOf(c, f.id, vi) ?? 'none');
			if (st === 'n/a') continue;
			n.set(st, (n.get(st) ?? 0) + 1);
		}
		return n;
	}
	// Each column's tally at every loaded version (releases and the newest cycle at first),
	// on one y scale.
	let histories = $derived(
		columns.map((c) => {
			const s = srcs[c.k];
			void s.rev;
			return s.index.versions.map((_, vi) => (s.hasVersion(vi) ? tally(c, features, vi) : null));
		})
	);
	let historyMax = $derived(Math.max(1, ...histories.flat().map((t) => (t ? [...t].reduce((n, [k, v]) => n + (k in VERDICT_FILL ? v : 0), 0) : 0))));

	// The opened cell: "<column index>/<feature>"
	let cell = $derived.by(() => {
		const c = url.get('cell');
		if (!c) return null;
		const cut = c.indexOf('/');
		const col = columns.find((x) => `${srcs[x.k].index.id}.${x.subject}` === c.slice(0, cut));
		return col ? { col, feat: c.slice(cut + 1) } : null;
	});
	function openCell(c: Column, feat: string) {
		url.set({ cell: `${srcs[c.k].index.id}.${c.subject}/${feat}` });
	}
	let cellShard = $state<Claim | null>(null);
	/** The version the cell's column was checked against, when it says. */
	let cellAgainst = $state<string | null>(null);
	/** The role the cell's column fills, when it names one. */
	let cellRole = $state<string | null>(null);
	let cellLocs = $state<Record<string, Location>>({});
	/** The cell's counted parts, when its feature is a parent. */
	let cellParts = $state<Parts | null>(null);
	/** The cell's fuzz and bench keys' files: fuzz at the version its checks read, bench at the newest. */
	let cellEvLocs = $state<{ fuzz: Record<string, Location>; bench: Record<string, Location> }>({ fuzz: {}, bench: {} });
	let cellShardFor = $state('');
	$effect(() => {
		if (!cell) return;
		const s = srcs[cell.col.k],
			vi = atVs[cell.col.k];
		if (vi === null) return;
		const key = `${s.index.id}/${vi}/${cell.col.subject}/${cell.feat}`;
		const { subject } = cell.col,
			feat = cell.feat;
		s.shard<ConfShard>(vi).then((sh) => {
			cellShard = sh.subjects?.[subject]?.[feat] ?? null;
			cellAgainst = sh.against?.[subject] ?? null;
			cellRole = sh.roles?.[subject] ?? null;
			cellParts = sh.parts?.[subject]?.[feat] ?? null;
			cellLocs = sh.locations ?? {};
			cellShardFor = key;
			cellEvLocs = { fuzz: {}, bench: {} };
			const ev = s.index.evidence;
			for (const kind of ['fuzz', 'bench'] as const) {
				const id = ev?.[kind];
				if (!id) continue;
				loadSource(id).then(
					async (e) => {
						const at = kind === 'fuzz' && sh.evidence?.fuzz ? e.index.versions.findIndex((v) => v.id === sh.evidence.fuzz) : e.latest();
						if (at < 0) return;
						const locs = (await e.shard<{ locations?: Record<string, Location> }>(at)).locations ?? {};
						if (cellShardFor === key) cellEvLocs[kind] = locs;
					},
					() => {}
				);
			}
		});
		s.loadAll(); // the timeline needs every version
	});
	let timeline = $derived.by(() => {
		if (!cell) return [];
		const s = srcs[cell.col.k];
		void s.rev;
		const r = cell.col.rows.get(cell.feat);
		const i = r?.verdict ?? r?.state;
		if (i === undefined) return [];
		const out: { vi: number; from: Value | undefined; to: Value | undefined }[] = [];
		let prev: Value | undefined = undefined;
		let seen = false;
		s.columns[i].forEach((v, vi) => {
			if (v === undefined) return;
			if (!seen || v !== prev) out.push({ vi, from: seen ? prev : undefined, to: v });
			prev = v;
			seen = true;
		});
		return out;
	});

	// Compare: changed cells plus proven_by case ids added / removed.
	interface Diff {
		col: string;
		feat: string;
		sa: Value | undefined;
		sb: Value | undefined;
		added: string[];
		removed: string[];
	}
	let shardsAB = $state<{ key: string; a: (ConfShard | null)[]; b: (ConfShard | null)[] } | null>(null);
	$effect(() => {
		if (mode !== 'compare') return;
		const key = JSON.stringify([aVs, bVs]);
		const get = (s: Source, v: number | null) => (v === null ? Promise.resolve(null) : s.shard<ConfShard>(v));
		const ss = srcs;
		const av = aVs,
			bv = bVs;
		Promise.all([Promise.all(ss.map((s, k) => get(s, av[k]))), Promise.all(ss.map((s, k) => get(s, bv[k])))]).then(([a, b]) => (shardsAB = { key, a, b }));
	});
	let diffs = $derived.by(() => {
		if (mode !== 'compare') return [];
		const out: Diff[] = [];
		const sh = shardsAB && shardsAB.key === JSON.stringify([aVs, bVs]) ? shardsAB : null;
		for (const c of columns)
			for (const f of features) {
				if (!c.rows.has(f.id)) continue;
				const sa = stateOf(c, f.id, aVs[c.k]),
					sb = stateOf(c, f.id, bVs[c.k]);
				const pa = new Set(sh?.a[c.k]?.subjects?.[c.subject]?.[f.id]?.proven_by ?? []);
				const pb = new Set(sh?.b[c.k]?.subjects?.[c.subject]?.[f.id]?.proven_by ?? []);
				const added = [...pb].filter((x) => !pa.has(x)),
					removed = [...pa].filter((x) => !pb.has(x));
				if ((sa ?? null) !== (sb ?? null) || added.length || removed.length) out.push({ col: c.title, feat: f.title, sa, sb, added, removed });
			}
		return out;
	});
	$effect(() => {
		void diffs;
		if (mode === 'compare' && performance.getEntriesByName('pick-input').length) {
			mark('compare-done');
			performance.measure('compare-switch', 'pick-input', 'compare-done');
			performance.clearMarks('pick-input');
		}
	});

	function setMode(m: string) {
		const last = items.at(-1)?.key ?? null;
		if (m === 'matrix') url.set({ a: null, b: null, v: null });
		else if (m === 'compare') {
			const rels = items.filter((i) => i.release && i.key !== last);
			url.set({ a: url.get('a') ?? rels.at(-1)?.key ?? items.at(-2)?.key ?? last, b: url.get('b') ?? last, v: null });
		} else {
			const rels = items.filter((i) => i.release).map((i) => i.key);
			url.set({ a: null, b: null, v: [...new Set([...rels, last])].join(',') });
		}
	}
	function itemLabel(key: string | null) {
		const i = items.find((x) => x.key === key);
		return i ? i.label + (i.note ? ` (${i.note})` : '') : '';
	}
	const isUrl = (s: string) => /^https?:\/\//.test(s);
</script>

<svelte:head><title>{matrix} conformance · {page.data.site.title}</title></svelte:head>

{#if project}<p class="muted crumbs">{project.title}</p>{/if}
<h1>Conformance: {matrix}</h1>
<p class="secondary">
	{page.data.matrices.find((m) => m.id === matrix)?.description ?? ''}
	Each cell is a verdict: what the implementation claims, checked against the evidence its own run reached.
</p>
{#if err}<p class="error">{err}</p>{/if}
{#each unpublished as u (u.id)}
	<p class="muted">{u.title}: not published yet ({u.reason})</p>
{/each}

<div class="row" role="tablist">
	<button role="tab" class:on={mode === 'matrix'} aria-selected={mode === 'matrix'} onclick={() => setMode('matrix')}>Matrix</button>
	<button role="tab" class:on={mode === 'compare'} aria-selected={mode === 'compare'} onclick={() => setMode('compare')}>Compare A / B</button>
	<button role="tab" class:on={mode === 'multi'} aria-selected={mode === 'multi'} onclick={() => setMode('multi')}>N versions</button>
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
		<div class="muted small">optional parts, and those newer than the version checked against or outside the column's role, don't count</div>
		{#if p.missing.length}
			<div class="small">not proven: {#each p.missing as id, i (id)}{#if i}{', '}{/if}<button class="link" onclick={() => openCell(c, id)}>{features.find((f) => f.id === id)?.title ?? id}</button>{/each}</div>
		{/if}
	</dd>
{/snippet}

{#snippet rollup(t: Map<string, number>)}
	{@const n = [...t.values()].reduce((a, b) => a + b, 0)}
	<span class="rollup" title={[...t].map(([k, v]) => `${v} ${k === 'none' ? 'not listed' : k}`).join(', ')}>
		<span class="bar">{#each Object.entries(VERDICT_FILL) as [k, fill] (k)}{#if t.get(k)}<i style:background={fill} style:flex-grow={t.get(k)}></i>{/if}{/each}</span>
		{provenOf(t)}/{n}
	</span>
{/snippet}

{#if !loaded}
	{#if !err}<p class="muted">loading…</p>{/if}
{:else if srcs.length === 0}
	<p class="muted">No source on this matrix is published yet.</p>
{:else if mode === 'matrix'}
	<div class="at">
		<div class="row">
			<span>at</span>
			<VersionPicker name="at" {items} value={atKey} onpick={(k) => url.set({ at: k })} />
			{#each srcs as s, k (s.index.id)}
				{#if atVs[k] !== null}
					{@const v = s.index.versions[atVs[k]!]}
					<span class="muted">{s.index.title}: {v.label} · <a class="mono" href="{s.index.repo_url}/commit/{v.commit}">{shortCommit(v.commit)}</a></span>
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
	<div class="histories">
		{#each columns as c, j (c.k + c.subject)}
			{@const s = srcs[c.k]}
			<VerdictHistory title={c.name} axes={c.axes} versions={s.index.versions} counts={histories[j]} max={historyMax} at={atVs[c.k]} onpick={(vi) => url.set({ at: `${s.index.id}:${s.index.versions[vi].label}` })} />
		{/each}
	</div>
	<div class="scroll">
		<table class="matrix">
			<thead>
				{#if hasAxes}
					<tr>
						<th class="feat" rowspan="2">feature</th>
						{#each spans as sp, j (j)}<th class="span" colspan={sp.n}>{sp.name}</th>{/each}
					</tr>
					<tr>
						{#each columns as c (c.k + c.subject)}
							<th>
								<span class="colhead">
									{#each c.axes as [k, v] (k)}<span class="axis" title="{k}: {v}">{v}</span>{/each}
									{@render rollup(tally(c, atFeatures, atVs[c.k]))}
								</span>
							</th>
						{/each}
					</tr>
				{:else}
					<tr>
						<th class="feat">feature</th>
						{#each columns as c (c.k + c.subject)}<th><span class="colhead">{c.name}{@render rollup(tally(c, atFeatures, atVs[c.k]))}</span></th>{/each}
					</tr>
				{/if}
			</thead>
			<tbody>
				{#each groups as g (g.name)}
					{@const open = !folded.has(g.name)}
					{#if g.heading}
						<tr class="grp">
							<th>
								<button class="fold" aria-expanded={open} aria-label="{open ? 'hide' : 'show'} the features of {g.name || 'other'}" onclick={() => (open ? folded.add(g.name) : folded.delete(g.name))}><span class="caret">▾</span></button>{#if g.name}<a class="flink" href={featureHref(matrix, g.name)}>{g.name}</a>{:else}<strong>other</strong>{/if}{' '}<span class="muted">{live(g.feats)}</span>
							</th>
							{#each columns as c (c.k + c.subject)}<td>{@render rollup(tally(c, g.feats, atVs[c.k]))}</td>{/each}
						</tr>
					{/if}
					{#if open}
						{#each g.feats.filter((f) => !hidden(f)) as f (f.id)}
							{@const shut = folded.has(`f:${f.id}`)}
							<tr class:retired={f.retired} class:grp={f.id === g.name}>
								<th style:padding-left="{8 + 16 * (f.depth + Number(g.heading)) + (f.parts ? 0 : 16)}px" title={f.description}>
									{#if f.parts}<button class="fold" aria-expanded={!shut} aria-label="{shut ? 'show' : 'hide'} the parts of {f.title}" onclick={() => (shut ? folded.delete(`f:${f.id}`) : folded.add(`f:${f.id}`))}><span class="caret">▾</span></button>{/if}<a class="flink" href={featureHref(matrix, f.id)}>{f.title}</a>{#if f.optional}<span class="opt">optional</span>{/if}
								</th>
								{#each columns as c (c.k + c.subject)}
									{@const st = stateOf(c, f.id, atVs[c.k])}
									{@const lv = stateOf(c, f.id, atVs[c.k], 'level')}
									{@const fls = flagsOf(c, f.id, atVs[c.k])}
									{@const label = `${f.title}, ${c.title}: ${st ?? 'not listed'}${lv ? `, ${lv}` : ''}${fls.map((fl) => `, ${fl}`).join('')}`}
									<td>
										<button class="cellbtn" class:open={cell?.col === c && cell?.feat === f.id} onclick={() => openCell(c, f.id)} title={label} aria-label={label}>
											<span class="tile s-{st ?? 'none'}">{GLYPH[String(st ?? 'none')] ?? ''}<Flags flags={fls} /></span>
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
		{@const s = srcs[cell.col.k]}
		{@const vi = atVs[cell.col.k]}
		{@const key = `${s.index.id}/${vi}/${cell.col.subject}/${cell.feat}`}
		{@const acks = (s.index.ledger ?? []).filter((e) => e.kind === 'acknowledged' && e.subject === cell!.col.subject && e.feature === cell!.feat) as AckEntry[]}
		<section class="panel" data-testid="cell-detail">
			<div class="row" style="justify-content: space-between">
				<h2 style="margin: 0">{cell.feat} · {cell.col.title}{vi !== null ? ` at ${s.index.versions[vi].label}` : ''}</h2>
				<span class="row">
					<a href={featureHref(matrix, cell.feat)}>every column →</a>
					<button onclick={() => url.set({ cell: null })}>close</button>
				</span>
			</div>
			{#if cellShardFor !== key}
				<p class="muted">loading…</p>
			{:else if !cellShard && cellRole && s.index.roles?.[cellRole] && !s.index.roles[cellRole].features.includes(cell.feat)}
				{@const role = s.index.roles[cellRole]}
				{#if stateOf(cell.col, cell.feat, vi) === 'regressed'}
					<p class="muted">regressed: proven before this column took the role <strong title={role.description}>{role.title}</strong>, which leaves this feature out. Acknowledge the drop in the ledger to make it n/a.</p>
				{:else}
					<p class="muted">n/a: outside this column's role, <strong title={role.description}>{role.title}</strong>.</p>
				{/if}
			{:else if !cellShard && stateOf(cell.col, cell.feat, vi) === 'n/a'}
				<p class="muted">n/a: added after {cellAgainst}, the version this column was checked against.</p>
			{:else if !cellShard && cellParts}
				{@const vd = stateOf(cell.col, cell.feat, vi, 'verdict')}
				<dl>
					<dt>verdict</dt><dd class="state"><span class="swatch s-{vd ?? 'none'}"></span>{vd ?? '–'}<span class="muted">(from its parts: no claim of its own)</span></dd>
					{@render partsOf(cell.col, cellParts)}
				</dl>
			{:else if !cellShard}
				<p class="muted">Not listed at this version.</p>
			{:else}
				{@const vd = stateOf(cell.col, cell.feat, vi, 'verdict')}
				{@const feat = features.find((f) => f.id === cell!.feat)}
				{@const req = feat?.requires}
				<dl>
					<dt>verdict</dt><dd class="state"><span class="swatch s-{vd ?? 'none'}"></span>{vd ?? '–'}</dd>
					{#if cellAgainst}<dt>checked against</dt><dd>{cellAgainst}</dd>{/if}
					{#if cellRole}<dt>role</dt><dd title={s.index.roles?.[cellRole]?.description}>{s.index.roles?.[cellRole]?.title ?? cellRole}</dd>{/if}
					{#each Object.entries(cellShard.flags ?? {}) as [fl, ids] (fl)}
						<dt>{fl}</dt>
						<dd>
							<span class="state"><Flags flags={[fl]} />{FLAGS[fl as keyof typeof FLAGS]?.text ?? ''}</span>
							{#if ids?.length}<div class="small">{#each ids as p, i (p)}{#if i}{', '}{/if}<Code text={p} loc={cellLocs[p]} />{/each}</div>{/if}
						</dd>
					{/each}
					{#if feat?.tests}
						{@const tests = feat.tests}
						{@const failing = (cellShard.failing ?? []).filter((t) => tests.some((p) => testMatches(p, t)))}
						{@const passed = (cellShard.proven_by ?? []).filter((t) => !failing.includes(t) && tests.some((p) => testMatches(p, t)))}
						{@const absent = cellShard.absent ?? []}
						<dt>tests</dt>
						<dd>
							{passed.length + failing.length + absent.length} required: {passed.length} passed, {failing.length} failing, {absent.length} absent
							<div class="muted small">the catalog's: {#each tests as p, i (p)}{#if i}{', '}{/if}<code>{p}</code>{/each}</div>
						</dd>
						{#if absent.length}<dt>absent</dt><dd>{#each absent as p, i (p)}{#if i}{', '}{/if}<Code text={p} loc={cellLocs[p]} />{/each}</dd>{/if}
					{/if}
					{#if cellParts}{@render partsOf(cell.col, cellParts)}{/if}
					<dt>state</dt><dd>{cellShard.state ?? '–'}</dd>
					<dt>level</dt>
					<dd>
						{cellShard.level ?? '–'}{#if req}{' '}<span class="muted">(proven at {req})</span>{/if}
						{#if cellShard.lowered}<div class="lowered">claimed {cellShard.lowered.from}; {cellShard.lowered.level} not reached: {whyText(cellShard.lowered)}</div>{/if}
					</dd>
					<dt>proven by</dt><dd>{#if cellShard.proven_by?.length}{#each cellShard.proven_by as p, i (p)}{#if i}{', '}{/if}<Code text={p} loc={cellLocs[p]} />{/each}{:else}–{/if}</dd>
					<dt>fuzzed by</dt><dd>{#if cellShard.fuzzed_by?.length}{#each cellShard.fuzzed_by as p, i (p)}{#if i}{', '}{/if}<Code text={p} loc={cellEvLocs.fuzz[p]} />{/each}{:else}–{/if}</dd>
					<dt>benched by</dt><dd>{#if cellShard.benched_by?.length}{#each cellShard.benched_by as p, i (p)}{#if i}{', '}{/if}<Code text={p} loc={cellEvLocs.bench[p]} />{/each}{:else}–{/if}</dd>
					<dt>note</dt><dd>{cellShard.note ?? '–'}</dd>
					<dt>tracking</dt><dd>{#if cellShard.tracking}{#if isUrl(cellShard.tracking)}<a href={cellShard.tracking}>{cellShard.tracking}</a>{:else}{cellShard.tracking}{/if}{:else}–{/if}</dd>
					<dt>failing</dt><dd>{#if cellShard.failing?.length}{#each cellShard.failing as p, i (p)}{#if i}{', '}{/if}<Code text={p} loc={cellLocs[p]} />{/each}{:else}–{/if}</dd>
				</dl>
			{/if}
			{#if acks.length}
				<h2>Acknowledged</h2>
				<ul class="timeline" data-testid="acknowledged">
					{#each acks as a, j (j)}
						<li>
							{#if a.version !== null}<button class="link" onclick={() => url.set({ at: `${s.index.id}:${s.index.versions[a.version!].label}` })}>{s.index.versions[a.version].label}</button>{:else}<span class="muted">not measured yet</span>{/if}
							<span>{a.reason ?? 'no reason given'} (<a href={a.pr !== null ? `${s.index.repo_url}/pull/${a.pr}` : `${s.index.repo_url}/commit/${a.commit}`}>{a.pr !== null ? `#${a.pr}` : shortCommit(a.commit!)}</a>)</span>
						</li>
					{/each}
				</ul>
			{/if}
			<h2>Verdict changes</h2>
			<ol class="timeline">
				{#each timeline as t (t.vi)}
					{@const v = s.index.versions[t.vi]}
					<li>
						<button class="link" onclick={() => url.set({ at: `${s.index.id}:${v.label}` })}>{v.label}</button>
						<span class="muted">{shortDate(v.date)}</span>
						{#if t.from !== undefined}<span class="state"><span class="swatch s-{t.from ?? 'none'}"></span>{t.from ?? 'not listed'}</span> →{/if}
						<span class="state"><span class="swatch s-{t.to ?? 'none'}"></span>{t.to ?? 'not listed'}</span>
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
	<p class="muted">Cells whose verdict or proving cases changed between {itemLabel(url.get('a'))} and {itemLabel(url.get('b'))}.</p>
	<div data-testid="delta-table">
		<VirtualTable rows={diffs} height={480} empty="No cell changed.">
			{#snippet header()}<tr><th>column</th><th>feature</th><th>A</th><th>B</th><th>cases added</th><th>cases removed</th></tr>{/snippet}
			{#snippet row(d: Diff)}
				<tr>
					<td>{d.col}</td>
					<td>{d.feat}</td>
					<td><span class="state"><span class="swatch s-{d.sa ?? 'none'}"></span>{d.sa ?? '–'}</span></td>
					<td><span class="state"><span class="swatch s-{d.sb ?? 'none'}"></span>{d.sb ?? '–'}</span></td>
					<td title={d.added.join(', ')}>{d.added.length ? '+ ' + d.added.join(', ') : ''}</td>
					<td title={d.removed.join(', ')}>{d.removed.length ? '− ' + d.removed.join(', ') : ''}</td>
				</tr>
			{/snippet}
		</VirtualTable>
	</div>
{:else}
	<div class="row">
		<button onclick={() => url.set({ v: items.filter((i) => i.release).map((i) => i.key).join(',') || (items.at(-1)?.key ?? null) })}>all releases</button>
		<span>add</span>
		<VersionPicker name="add" {items} value={null} onpick={(k) => url.set({ v: [...new Set([...multiKeys, k])].sort((x, y) => ((dateOf(x) ?? '') < (dateOf(y) ?? '') ? -1 : 1)).join(',') })} />
	</div>
	<div class="scroll">
		<table class="matrix">
			<thead>
				<tr><th>feature</th><th>column</th>{#each multiKeys as k (k)}<th>{itemLabel(k)}</th>{/each}</tr>
			</thead>
			<tbody>
				{#each features as f (f.id)}
					{#each columns.filter((c) => c.rows.has(f.id)) as c (c.k + c.subject)}
						<tr>
							<th>{f.title}</th>
							<td>{c.title}</td>
							{#each multiKeys as k (k)}
								{@const st = stateOf(c, f.id, versionAt(srcs[c.k], dateOf(k)))}
								<td><span class="state"><span class="swatch s-{st ?? 'none'}"></span>{st ?? '–'}</span></td>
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
	.scroll {
		overflow: auto;
		max-width: 100%;
		border: 1px solid var(--border);
		border-radius: 6px;
		background: var(--surface-1);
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
		left: 0;
		background: var(--surface-1);
	}
	.matrix tbody td {
		text-align: center;
	}
	.lowered {
		color: var(--serious);
		font-size: 12px;
	}
	.flink {
		color: inherit;
		text-decoration: none;
	}
	.flink:hover {
		color: var(--link);
		text-decoration: underline;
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
	.link {
		border: 0;
		background: none;
		color: var(--link);
		text-decoration: underline;
		padding: 0;
	}
</style>
