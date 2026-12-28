<script lang="ts">
	// When the site was built, and the newest report of each repository it was built from.
	import type { Manifest } from '#lib/dataset.ts';
	import { ago, utcTime } from '#lib/format.ts';
	import Commit from './Commit.svelte';

	let { manifest, now }: { manifest: Manifest; now: number } = $props();
</script>

<p>
	Built {utcTime(manifest.generated)}{#if manifest.run}, by <a href={manifest.run}>this run</a>{/if}
</p>
{#if manifest.reports.length}
	<table>
		<thead>
			<tr><th>Newest report</th><th>measured</th><th>published</th></tr>
		</thead>
		<tbody>
			{#each manifest.reports as r (r.url)}
				<tr>
					<td><a href={r.url}>{r.repo}</a></td>
					<td><Commit repo={r.url} commit={r.commit} /></td>
					<td title={utcTime(r.published)}>{ago(r.published, now)}</td>
				</tr>
			{/each}
		</tbody>
	</table>
{/if}

<style>
	p {
		margin: 0;
		padding: 4px 8px;
		color: var(--text-secondary);
	}
	table {
		width: 100%;
		border-collapse: collapse;
	}
	th,
	td {
		padding: 4px 8px;
		text-align: left;
		white-space: nowrap;
		color: var(--text-secondary);
	}
	th {
		font-size: 0.85em;
		font-weight: 600;
		color: var(--text-muted);
	}
	/* A long name wraps on a narrow screen, rather than pushing the times out of sight. */
	td:first-child {
		white-space: normal;
		overflow-wrap: anywhere;
	}
	th:last-child,
	td:last-child {
		text-align: right;
	}
</style>
