<script lang="ts">
	// What an app asks for in separate fields (issue #387): an address, a variable or a
	// header's key and value, each named and copied on its own.
	import Copy from './Copy.svelte';
	let { rows, label }: { rows: { name: string; value: string }[]; label: string } = $props();
</script>

<dl class="pairs" aria-label={label}>
	{#each rows as row (row.name)}
		<div class="pair">
			<dt>{row.name}</dt>
			<dd><Copy text={row.value} label="{label} · {row.name}" /></dd>
		</div>
	{/each}
</dl>
