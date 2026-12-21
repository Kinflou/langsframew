<script lang="ts">
	// /conformance/<matrix>/<feature>/: one feature of a matrix across every column on
	// it. What proves it, each column's claim at its newest version with the tests behind
	// it, how the verdicts moved, the components that claim it and the acknowledged drops.
	import { onMount, untrack } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import VerdictStrip from './VerdictStrip.svelte';
	import { loadManifest, loadMembers, loadSource, parseSubject, shortCommit, shortDate, under, type AckEntry, type ComponentInfo, type Feature, type ManifestSource, type Source, type Value } from './data.svelte';

	interface Claim {
		state: string | null;
		level: string | null;
		proven_by: string[] | null;
		note: string | null;
		tracking: string | null;
		failing: string[] | null;
	}
	type ConfShard = { subjects: Record<string, Record<string, Claim>> };

	interface Column {
		s: Source;
		subject: string;
		/** The subject's name (with its source's title where names could clash) and its axes, and both as one line */
		name: string;
		axes: [string, string][];
		title: string;
		/** The metric index of its `verdict` (its `state` in a dataset without verdicts) and `level` rows */
		verdict: number;
		level: number | undefined;
	}

	let { matrix, feature }: { matrix: string; feature: string } = $props();
	let srcs = $state<Source[]>([]);
	let unpublished = $state<ManifestSource[]>([]);
	let shards = $state<Record<string, ConfShard>>({});
	let components = $state<{ info: ComponentInfo; members: Record<string, string[]> }[]>([]);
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
								(x) => {
									x.loadAll(); // the history needs every version
									x.shard<ConfShard>(x.latest()).then(
										(sh) => {
										shards[s.id] = sh;
									},
										() => {}
									);
									return x;
								},
								(e) => ((unpublished = [...unpublished, { ...s, reason: String(e.message ?? e) }]), null)
							)
						)
				);
				srcs = ok.filter((x): x is Source => !!x);
				loaded = true;
				const ids = new Set(mine.map((s) => s.id));
				for (const c of man.components.filter((c) => c.sources.some((sid) => ids.has(sid))))
					loadMembers(c).then(
						(members) => (components = [...components, { info: c, members }].sort((a, b) => man.components.indexOf(a.info) - man.components.indexOf(b.info))),
						() => {}
					);
			})
			.catch((e) => (err = String(e.message ?? e)));
	});

	// Columns: every subject, of every source on the matrix, with a claim about this feature.
	let columns = $derived.by(() => {
		const out: Column[] = [];
		for (const s of srcs) {
			const by = new Map<string, Partial<Record<string, number>>>();
			s.index.metrics.forEach((m, i) => {
				const cut = m.key.indexOf('/');
				if (m.key.slice(cut + 1) !== feature) return;
				const subject = m.key.slice(0, cut);
				by.set(subject, { ...by.get(subject), [m.metric]: i });
			});
			for (const [subject, rows] of by) {
				const verdict = rows.verdict ?? rows.state;
				if (verdict === undefined) continue;
				const { name, axes } = parseSubject(subject);
				out.push({ s, subject, name, axes, title: '', verdict, level: rows.level });
			}
		}
		// A name two sources share gets its source's title.
		for (const c of out) {
			if (out.some((d) => d.s !== c.s && d.name === c.name)) c.name = `${c.name} (${c.s.index.title})`;
			c.title = [c.name, ...c.axes.map(([, v]) => v)].join(' · ');
		}
		return out;
	});
	let info = $derived.by((): Feature | null => {
		for (const s of srcs) if (s.index.features?.[feature]) return s.index.features[feature];
		return null;
	});
	let title = $derived((info?.title ?? feature).replaceAll('`', ''));
	let group = $derived(feature.includes('/') ? feature.slice(0, feature.indexOf('/')) : null);

	function value(c: Column, i: number | undefined, vi: number): Value | undefined {
		if (i === undefined) return undefined;
		void c.s.rev;
		return c.s.columns[i][vi];
	}
	/** The column's verdict at its newest version, and the version it has held it since. */
	function current(c: Column) {
		const vi = c.s.latest();
		const v = value(c, c.verdict, vi);
		let since = vi;
		while (since > 0 && value(c, c.verdict, since - 1) === v) since--;
		// `since` is only known once the versions before it are loaded.
		return { v, since: since > 0 && value(c, c.verdict, since - 1) === undefined ? null : since };
	}
	function matrixHref(c: Column, vi?: number) {
		const q = new URLSearchParams();
		if (vi !== undefined) q.set('at', `${c.s.index.id}:${c.s.index.versions[vi].label}`);
		q.set('cell', `${c.s.index.id}.${c.subject}/${feature}`);
		return `${under(`/conformance/${matrix}/`)}?${q}`;
	}
	const claimOf = (c: Column): Claim | undefined => shards[c.s.index.id]?.subjects?.[c.subject]?.[feature];
	const isUrl = (s: string) => /^https?:\/\//.test(s);

	let strip = $derived(
		columns.map((c) => ({
			name: c.title,
			cells: c.s.index.versions.map((v, vi) => ({ v: value(c, c.verdict, vi), label: v.label, vi }))
		}))
	);
	function pick(vi: number, name: string) {
		const c = columns.find((x) => x.title === name);
		if (c) goto(matrixHref(c, vi));
	}

	// Every column's verdict changes, newest first, from when it was first listed.
	let changes = $derived.by(() => {
		const out: { c: Column; vi: number; from: Value | undefined; to: Value | undefined }[] = [];
		for (const c of columns) {
			let prev: Value | undefined = undefined;
			let seen = false;
			c.s.index.versions.forEach((_, vi) => {
				const v = value(c, c.verdict, vi);
				if (v === undefined || (!seen && v === null)) return;
				if (!seen || v !== prev) out.push({ c, vi, from: seen ? prev : undefined, to: v });
				prev = v;
				seen = true;
			});
		}
		const date = (x: (typeof out)[number]) => x.c.s.index.versions[x.vi].date;
		return out.sort((a, b) => (date(a) < date(b) ? 1 : date(a) > date(b) ? -1 : 0));
	});

	let claimedBy = $derived(
		components
			.map(({ info, members }) => ({ info, cols: columns.filter((c) => members[c.s.index.id]?.includes(`${c.subject}/${feature}`)) }))
			.filter((x) => x.cols.length)
	);
	let acks = $derived(
		srcs.flatMap((s) =>
			((s.index.ledger ?? []).filter((e) => e.kind === 'acknowledged' && e.feature === feature) as AckEntry[]).map((a) => ({
				a,
				s,
				col: columns.find((c) => c.s === s && c.subject === a.subject)
			}))
		)
	);
</script>

<svelte:head><title>{title} · {matrix} conformance · {page.data.project.title}</title></svelte:head>

<p class="muted crumbs">
	<a href={under('/conformance/')}>Conformance</a> / <a href={under(`/conformance/${matrix}/`)}>{matrix}</a>{#if group}{' '}/ {group}{/if}
</p>
<h1>{title}</h1>
<p class="muted mono">{feature}</p>
{#if info?.description}<p class="secondary">{info.description}</p>{/if}
{#if err}<p class="error">{err}</p>{/if}
{#each unpublished as u (u.id)}
	<p class="muted">{u.title}: not published yet ({u.reason})</p>
{/each}

{#if !loaded}
	{#if !err}<p class="muted">loading…</p>{/if}
{:else if !columns.length && !info}
	<p class="muted">No feature "{feature}" on the {matrix} matrix.</p>
{:else}
	<section>
		<h2>What proves it</h2>
		{#if info?.levels}
			<ol class="ladder" aria-label="evidence levels, weakest first">
				{#each info.levels as l, i (l)}
					<li>
						{#if i}<span class="lt" aria-hidden="true">&lt;</span>{/if}<span class="level" class:req={l === info.requires}>{l}</span>
					</li>
				{/each}
			</ol>
		{/if}
		<p class="secondary">
			{#if info?.requires}
				A supported claim is proven once its evidence reaches <strong>{info.requires}</strong>; below it, the claim is unproven.
			{:else}
				Any supported claim counts as proven{#if info?.levels}; the level records how far its evidence went{/if}.
			{/if}
		</p>
	</section>

	<section>
		<h2>Support</h2>
		{#if columns.length}
			<div class="scroll">
				<table class="support">
					<thead>
						<tr><th>column</th><th>verdict</th><th>since</th><th>level</th><th>proven by</th><th>note</th></tr>
					</thead>
					<tbody>
						{#each columns as c (`${c.s.index.id}.${c.subject}`)}
							{@const cur = current(c)}
							{@const lv = value(c, c.level, c.s.latest())}
							{@const claim = claimOf(c)}
							{@const acked = acks.some((x) => x.col === c)}
							<tr>
								<th>
									{c.name}{#each c.axes as [k, v] (k)}{' '}<span class="axis" title={k}>{v}</span>{/each}
									<div class="muted small">{c.s.index.title} {c.s.index.versions[c.s.latest()].label}</div>
								</th>
								<td>
									<a class="state" href={matrixHref(c)}><span class="swatch s-{cur.v ?? 'none'}"></span>{cur.v ?? 'not listed'}</a>
									{#if acked}<div class="muted small" title="a drop of this claim is acknowledged in the ledger">acknowledged</div>{/if}
								</td>
								<td class="muted">{cur.since === null ? '…' : c.s.index.versions[cur.since].label}</td>
								<td class:below={cur.v === 'unproven'}>
									{lv ?? '–'}
								</td>
								<td>
									{#if claim?.proven_by?.length || claim?.failing?.length}
										<div class="tests">
											{#each claim.proven_by ?? [] as t (t)}<code>{t}</code>{/each}
											{#each claim.failing ?? [] as t (t)}<code class="failing" title="failing">✕ {t}</code>{/each}
										</div>
									{:else}<span class="muted">–</span>{/if}
								</td>
								<td>
									{claim?.note ?? ''}
									{#if claim?.tracking}
										<div class="small">
											{#if isUrl(claim.tracking)}<a href={claim.tracking}>{claim.tracking}</a>{:else}{claim.tracking}{/if}
										</div>
									{/if}
									{#if !claim?.note && !claim?.tracking}<span class="muted">–</span>{/if}
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{:else}
			<p class="muted">No column claims it yet.</p>
		{/if}
	</section>

	{#if columns.length}
		<section>
			<h2>History</h2>
			<p class="muted">Each column's verdict at every version, oldest first; a version opens it on the matrix.</p>
			<VerdictStrip rows={strip} onpick={pick} />
			<ol class="timeline">
				{#each changes as t (`${t.c.s.index.id}.${t.c.subject}.${t.vi}`)}
					{@const v = t.c.s.index.versions[t.vi]}
					<li>
						<span class="muted">{shortDate(v.date)}</span>
						<a href={matrixHref(t.c, t.vi)}>{v.label}</a>
						<span>{t.c.title}</span>
						{#if t.from !== undefined}<span class="state"><span class="swatch s-{t.from ?? 'none'}"></span>{t.from ?? 'not listed'}</span> →{/if}
						<span class="state"><span class="swatch s-{t.to ?? 'none'}"></span>{t.to ?? 'not listed'}</span>
					</li>
				{/each}
			</ol>
		</section>
	{/if}

	{#if claimedBy.length}
		<section>
			<h2>Components</h2>
			<ul class="plain">
				{#each claimedBy as x (x.info.id)}
					<li>
						<a href={under(`/component/${x.info.id}/`)}>{x.info.title}</a>
						<span class="muted">{x.info.type} · {x.cols.map((c) => c.title).join(', ')}</span>
					</li>
				{/each}
			</ul>
		</section>
	{/if}

	{#if acks.length}
		<section>
			<h2>Acknowledged</h2>
			<ul class="plain" data-testid="acknowledged">
				{#each acks as { a, s, col }, j (j)}
					<li>
						{#if a.version !== null && col}<a href={matrixHref(col, a.version)}>{s.index.versions[a.version].label}</a>{:else if a.version !== null}{s.index.versions[a.version].label}{:else}<span class="muted">not measured yet</span>{/if}
						<span>{col?.title ?? a.subject}: {a.reason ?? 'no reason given'}</span>
						<span>(<a href={a.pr !== null ? `${s.index.repo_url}/pull/${a.pr}` : `${s.index.repo_url}/commit/${a.commit}`}>{a.pr !== null ? `#${a.pr}` : shortCommit(a.commit!)}</a>)</span>
					</li>
				{/each}
			</ul>
		</section>
	{/if}
{/if}

<style>
	.crumbs {
		margin: 0 0 4px;
		font-size: 13px;
	}
	h1 + .mono {
		margin-top: -8px;
	}
	.small {
		font-size: 12px;
	}
	.ladder {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 4px;
		margin: 0 0 8px;
		padding: 0;
		list-style: none;
	}
	.lt {
		margin: 0 6px 0 2px;
		color: var(--text-muted);
	}
	.level {
		display: inline-block;
		padding: 2px 10px;
		border: 1px solid var(--border);
		border-radius: 12px;
		font-size: 13px;
		color: var(--text-secondary);
	}
	.level.req {
		color: var(--text-primary);
		border-color: var(--good);
		font-weight: 600;
	}
	.scroll {
		overflow-x: auto;
		border: 1px solid var(--border);
		border-radius: 6px;
		background: var(--surface-1);
	}
	.support {
		width: 100%;
		border-collapse: collapse;
	}
	.support th,
	.support td {
		text-align: left;
		vertical-align: top;
		padding: 4px 8px;
		border-bottom: 1px solid var(--grid);
		font-weight: normal;
	}
	.support thead th {
		background: var(--surface-2);
		font-weight: 600;
		white-space: nowrap;
	}
	.support tbody th {
		white-space: nowrap;
	}
	.support a.state {
		color: inherit;
		text-decoration: none;
	}
	.support a.state:hover {
		text-decoration: underline;
	}
	.below {
		color: var(--serious);
	}
	.tests {
		display: flex;
		flex-wrap: wrap;
		gap: 2px 6px;
		font-size: 12px;
	}
	.failing {
		color: var(--critical);
	}
	.timeline,
	.plain {
		padding: 0;
		list-style: none;
	}
	.timeline li,
	.plain li {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 10px;
		align-items: baseline;
		padding: 3px 0;
		border-bottom: 1px solid var(--grid);
	}
	.timeline {
		max-height: 320px;
		overflow: auto;
		margin-top: 12px;
	}
</style>
