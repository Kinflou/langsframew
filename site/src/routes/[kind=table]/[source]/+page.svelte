<script lang="ts">
	import MetricPage from '#lib/components/source/MetricPage.svelte';
	import type { PageProps } from './$types';

	let { params }: PageProps = $props();
</script>

{#key `${params.kind}/${params.source}`}
	<MetricPage id={params.source} kind={params.kind} />
{/key}
