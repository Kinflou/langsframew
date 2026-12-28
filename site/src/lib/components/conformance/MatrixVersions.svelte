<script lang="ts">
	// A matrix's verdicts at each of the versions `?v=`, side by side.
	import type { UrlState } from '#lib/url.svelte.ts';
	import { columnId, loadVersions, valueAt, versionsAt, type MatrixData } from '#lib/conformance.ts';
	import { labelOf } from '#lib/pick.ts';
	import PickList from '#lib/components/shared/PickList.svelte';
	import PinnedScroll from '#lib/components/shared/PinnedScroll.svelte';
	import Verdict from './Verdict.svelte';

	let { m, url }: { m: MatrixData; url: UrlState } = $props();

	let keys = $derived((url.get('v') ?? '').split(',').filter((k) => m.items.some((i) => i.key === k)));
	let shown = $derived(keys.map((key) => ({ key, vs: versionsAt(m, key) })));
	$effect(() => {
		for (const { vs } of shown) loadVersions(m, vs);
	});
</script>

<PickList items={m.items} {keys} {url} />
<PinnedScroll>
	<table class="table matrix">
		<thead>
			<tr>
				<th class="pin">feature</th><th>column</th>{#each keys as k (k)}<th>{labelOf(m.items, k)}</th>{/each}
			</tr>
		</thead>
		<tbody>
			{#each m.rows as f (f.id)}
				{#each m.columns.filter((c) => c.rows.has(f.id)) as c (columnId(c))}
					<tr>
						<th class="pin">{f.title}</th>
						<td>{c.title}</td>
						{#each shown as { key, vs } (key)}
							<td><span class="state"><Verdict v={valueAt(c, f.id, vs[c.k])} none="–" /></span></td>
						{/each}
					</tr>
				{/each}
			{/each}
		</tbody>
	</table>
</PinnedScroll>
