<script lang="ts">
	import Matrix from '#lib/components/conformance/Matrix.svelte';
	import type { PageProps } from './$types';

	let { params }: PageProps = $props();
</script>

{#key params.matrix}
	<Matrix matrix={params.matrix} />
{/key}
