<script lang="ts">
	import '../app.css';
	import { page } from '$app/state';
	import { afterNavigate } from '$app/navigation';
	import { onMount } from 'svelte';
	import type { ComponentInfo, Kind, Manifest, ManifestSource } from '#lib/dataset.ts';
	import BuiltFrom from '#lib/components/shared/BuiltFrom.svelte';
	import { ago } from '#lib/format.ts';
	import { byType, isRatioKind, kindLabel, RATIOS, sourcePath } from '#lib/kinds.ts';
	import { under } from '#lib/links.ts';
	import { loadManifest } from '#lib/load.ts';
	import { Loading } from '#lib/loading.svelte.ts';

	let { children } = $props();
	// Without it there is only the overview's link; the page says why.
	const manifest = new Loading(loadManifest);

	type Item = { href: string; label: string; note?: string };
	/** `below` is a section in the same column. */
	type Section = { label?: string; href?: string; items: Item[]; below?: Section };
	/** A header entry: a link, a menu, or both. `prefixes` are the routes it is active on. */
	type Entry = { label: string; href?: string; prefixes: string[]; sections: Section[] };

	// Kinds that read together share a menu; a group with one section is that section.
	const GROUPS: { label: string; kinds: Kind[] }[] = [
		{ label: 'Performance', kinds: ['bench', 'size', 'compile'] },
		{ label: 'Testing', kinds: ['conformance', 'fuzz', 'coverage'] },
		{ label: 'CI', kinds: ['ci'] }
	];

	// A kind's menu section: its index, then each source (conformance: each matrix, and the sources below them).
	function section(m: Manifest, kind: Kind): Section {
		const sources = m.sources.filter((s) => s.kind === kind);
		const matrices = new Set(sources.map((s) => s.matrix).filter((x) => x !== null));
		const item = (s: ManifestSource): Item => ({
			href: sourcePath(s),
			label: s.title,
			note: s.status === 'ok' ? undefined : s.status
		});
		const heading = { label: kindLabel(kind), href: `/${kind}/` };
		if (kind !== 'conformance') return { ...heading, items: sources.map(item) };
		return {
			...heading,
			items: [...matrices].map((x) => ({ href: `/conformance/${x}/`, label: x })),
			below: { label: 'Implementations', href: '/implementation/', items: sources.map(item) }
		};
	}

	// A kind's column: its section, and below it the comparisons declared of it.
	function column(m: Manifest, kind: Kind): Section {
		if (!isRatioKind(kind)) return section(m, kind);
		const { label, path } = RATIOS[kind];
		const items = m.comparisons
			.filter((c) => c.kind === kind)
			.map((c) => ({ href: `${path}${c.id}/`, label: c.title }));
		return { ...section(m, kind), below: items.length ? { label, href: path, items } : undefined };
	}

	// The components' sections: libraries and binaries, or one plain list when all are of one type.
	function componentSections(components: ComponentInfo[]): Section[] {
		const groups = byType(components).map((g) => ({
			label: g.label,
			href: `/component/#${g.id}`,
			items: g.list.map((c) => ({ href: `/component/${c.id}/`, label: c.title }))
		}));
		return groups.length > 1 ? groups : groups.map(({ items }) => ({ items }));
	}

	let nav = $derived.by(() => {
		const entries: Entry[] = [{ label: 'Overview', href: '/', prefixes: [], sections: [] }];
		const m = manifest.value;
		if (!m) return entries;
		if (m.components.length)
			entries.push({
				label: 'Components',
				href: '/component/',
				prefixes: ['/component/'],
				sections: componentSections(m.components)
			});
		for (const g of GROUPS) {
			const kinds = g.kinds.filter((k) => m.sources.some((s) => s.kind === k));
			const prefixes = kinds.flatMap((k) =>
				isRatioKind(k)
					? [`/${k}/`, '/ratio/']
					: k === 'conformance'
						? ['/conformance/', '/implementation/']
						: [`/${k}/`]
			);
			const all = kinds.map((k) => column(m, k));
			if (all.length === 1 && !all[0].below) {
				const { label, href, items } = all[0];
				entries.push({ label: label!, href, prefixes, sections: [{ items }] });
			} else if (all.length) {
				entries.push({ label: g.label, prefixes, sections: all });
			}
		}
		return entries;
	});

	// The route, without the base path, its kind filled in: `/[kind=table]/[source]` → `/size/[source]/`.
	let path = $derived(
		!page.route.id || page.route.id === '/'
			? '/'
			: `${page.route.id.replace(/\[kind=\w+\]/, page.params.kind ?? '')}/`
	);
	const active = (e: Entry) => (e.href === '/' ? path === '/' : e.prefixes.some((p) => path.startsWith(p)));

	// The open menu: hover opens it where there is hover, the caret toggles it, Escape,
	// a click outside, leaving it by keyboard, or navigating closes it.
	let open = $state<string | null>(null);
	// Opened by hover: the click that usually follows keeps it open rather than closing it.
	let hovered = false;
	afterNavigate(() => (open = null));
	function hover(e: PointerEvent, label: string | null) {
		if (e.pointerType !== 'mouse') return;
		open = label;
		hovered = label !== null;
	}
	function toggle(label: string) {
		open = open === label && !hovered ? null : label;
		hovered = false;
	}
	function leave(e: FocusEvent, label: string) {
		const to = e.relatedTarget as Node | null;
		if (open === label && !(e.currentTarget as Node).contains(to)) open = null;
	}
	function outside(e: MouseEvent) {
		if (open && !(e.target as Element).closest?.('.entry')) open = null;
	}

	// The menu of when the site was built, and from what.
	const UPDATED = 'Updated';
	let now = $state(Date.now());
	onMount(() => {
		const timer = setInterval(() => (now = Date.now()), 60_000);
		return () => clearInterval(timer);
	});

	// What sticks or is scrolled to goes below the header, whose height is by how many lines it wraps to.
	let height = $state(0);
	$effect(() => document.documentElement.style.setProperty('--header', `${height}px`));

	// Dark unless the viewer chose light (app.html applies it before paint).
	let light = $state(false);
	onMount(() => (light = document.documentElement.dataset.theme === 'light'));
	function toggleTheme() {
		light = !light;
		if (light) document.documentElement.dataset.theme = 'light';
		else delete document.documentElement.dataset.theme;
		try {
			if (light) localStorage.setItem('theme', 'light');
			else localStorage.removeItem('theme');
		} catch {
			// Storage is blocked: the choice lasts until the page is left.
		}
	}
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && (open = null)} onclick={outside} />

{#snippet list(s: Section)}
	<div class="section">
		{#if s.label}<a class="heading" href={under(s.href!)}>{s.label}</a>{/if}
		{#each s.items as it (it.href)}
			<a href={under(it.href)} class={{ current: page.url.pathname === under(it.href) }}>
				{it.label}{#if it.note}<span class="note">{it.note}</span>{/if}
			</a>
		{/each}
	</div>
{/snippet}

<header bind:offsetHeight={height}>
	<a class="brand" href={under('/')}>{page.data.site.title}</a>
	<nav>
		{#each nav as e (e.label)}
			{const menu = $derived(e.sections.some((s) => s.items.length))}
			<div
				class={['entry', { active: active(e), open: open === e.label }]}
				role="none"
				onpointerenter={(ev) => menu && hover(ev, e.label)}
				onpointerleave={(ev) => menu && hover(ev, null)}
				onfocusout={(ev) => leave(ev, e.label)}
			>
				{#if e.href}<a href={under(e.href)}>{e.label}</a>{/if}
				{#if menu}
					<button
						class={['toggle', { labelled: !e.href }]}
						aria-expanded={open === e.label}
						aria-label={e.href ? `${e.label} menu` : undefined}
						onclick={() => toggle(e.label)}
					>
						{#if !e.href}{e.label}{/if}<span class="caret" aria-hidden="true">▾</span>
					</button>
					{#if open === e.label}
						<div class="menu">
							{#each e.sections as s, i (i)}
								<div class="column">
									{@render list(s)}
									{#if s.below}{@render list(s.below)}{/if}
								</div>
							{/each}
						</div>
					{/if}
				{/if}
			</div>
		{/each}
	</nav>
	<div class="end">
		{#if manifest.value}
			<div
				class={['entry', { open: open === UPDATED }]}
				role="none"
				onpointerenter={(ev) => hover(ev, UPDATED)}
				onpointerleave={(ev) => hover(ev, null)}
				onfocusout={(ev) => leave(ev, UPDATED)}
			>
				<button class="toggle updated" aria-expanded={open === UPDATED} onclick={() => toggle(UPDATED)}>
					Updated {ago(manifest.value.generated, now)}<span class="caret" aria-hidden="true">▾</span>
				</button>
				{#if open === UPDATED}
					<div class="menu built"><BuiltFrom manifest={manifest.value} {now} /></div>
				{/if}
			</div>
		{/if}
		<button
			class="theme"
			onclick={toggleTheme}
			aria-label={light ? 'Switch to dark theme' : 'Switch to light theme'}
		>
			{light ? 'Dark' : 'Light'}
		</button>
	</div>
</header>
<main>
	{@render children()}
</main>

<style>
	/* Over the page and its popups, under a tip. */
	header {
		position: sticky;
		top: 0;
		z-index: 25;
		display: flex;
		flex-wrap: wrap;
		gap: 4px 20px;
		align-items: center;
		padding: 10px 16px;
		border-bottom: 1px solid var(--border);
		background: var(--surface-1);
	}
	.brand {
		font-weight: 700;
		color: var(--text-primary);
		text-decoration: none;
	}
	nav {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 14px;
	}
	.entry {
		position: relative;
		display: flex;
		align-items: center;
		gap: 4px;
		border-bottom: 2px solid transparent;
	}
	.entry.active {
		border-bottom-color: var(--series-1);
	}
	.entry > a,
	.toggle {
		color: var(--text-secondary);
		text-decoration: none;
		padding: 2px 0;
	}
	.entry.active > a,
	.entry.active .toggle.labelled,
	.entry.open > a,
	.entry.open .toggle {
		color: var(--text-primary);
	}
	.toggle {
		font: inherit;
		background: none;
		border: none;
		cursor: pointer;
		display: flex;
		align-items: center;
		gap: 4px;
	}
	.caret {
		font-size: 0.75em;
		color: var(--text-muted);
		transition: transform 0.15s;
	}
	.entry.open .caret {
		transform: rotate(180deg);
	}
	/* Below the entry, with no gap, so the pointer can cross into it. */
	.menu {
		position: absolute;
		top: 100%;
		left: -12px;
		z-index: 10;
		display: flex;
		gap: 4px 24px;
		min-width: 200px;
		max-width: calc(100vw - 32px);
		max-height: 70vh;
		overflow: auto;
		margin-top: 2px;
		padding: 8px;
		background: var(--surface-1);
		border: 1px solid var(--border);
		border-radius: 8px;
		box-shadow: 0 8px 24px rgba(0, 0, 0, 0.3);
	}
	.column {
		display: flex;
		flex-direction: column;
		gap: 12px;
	}
	.section {
		display: flex;
		flex-direction: column;
		min-width: 160px;
	}
	.menu a {
		display: flex;
		justify-content: space-between;
		gap: 12px;
		padding: 4px 8px;
		border-radius: 4px;
		color: var(--text-secondary);
		text-decoration: none;
		white-space: nowrap;
	}
	.menu a:hover,
	.menu a:focus-visible {
		background: var(--surface-2);
		color: var(--text-primary);
	}
	.menu a.current {
		color: var(--text-primary);
		box-shadow: inset 2px 0 var(--series-1);
	}
	.menu a.heading {
		font-size: 0.8em;
		font-weight: 600;
		text-transform: uppercase;
		letter-spacing: 0.04em;
		color: var(--text-muted);
	}
	.note {
		font-size: 0.85em;
		color: var(--text-muted);
	}
	.end {
		display: flex;
		align-items: center;
		gap: 14px;
		margin-left: auto;
	}
	.updated {
		font-size: 0.85em;
	}
	/* The last entry's menu opens towards the page. */
	.menu.built {
		flex-direction: column;
		left: auto;
		right: -12px;
		width: max-content;
	}
	/* Narrow: the menu spans the header's width, its sections stacked. */
	@media (max-width: 640px) {
		.entry {
			position: static;
		}
		.menu,
		.menu.built {
			flex-direction: column;
			left: 16px;
			right: 16px;
			width: auto;
			max-width: none;
		}
	}
	.theme {
		font: inherit;
		font-size: 0.85em;
		color: var(--text-secondary);
		background: var(--surface-2);
		border: 1px solid var(--border);
		border-radius: 6px;
		padding: 2px 10px;
		cursor: pointer;
	}
	main {
		max-width: 1200px;
		margin: 0 auto;
		padding: 16px;
	}
</style>
