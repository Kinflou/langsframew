<script lang="ts">
	import CiPage from '#lib/components/source/CiPage.svelte';
	import type { PageProps } from './$types';

	let { params }: PageProps = $props();
</script>

{#key params.source}
	<CiPage id={params.source} />
{/key}
