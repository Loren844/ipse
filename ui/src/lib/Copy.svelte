<script lang="ts">
	// Text to copy as it is: a code, a configuration, a command.
	import { i18n } from './i18n.svelte.ts';
	let { text, label }: { text: string; label: string } = $props();
	let said: 'copy' | 'copied' | 'press' = $state('copy');
	let shown: HTMLPreElement | undefined = $state();

	/** Through a selection first, still inside the click, as web views ask; then
	    through the Clipboard API, missing outside a secure context (issue #386). */
	function select(): boolean {
		const area = document.createElement('textarea');
		area.value = text;
		area.setAttribute('readonly', '');
		area.style.position = 'fixed';
		area.style.opacity = '0';
		document.body.append(area);
		area.select();
		let done = false;
		try {
			done = document.execCommand('copy');
		} catch {
			done = false;
		}
		area.remove();
		return done;
	}

	async function write(): Promise<boolean> {
		if (select()) return true;
		try {
			await navigator.clipboard.writeText(text);
			return true;
		} catch {
			return false;
		}
	}

	async function copy() {
		if (await write()) {
			said = 'copied';
			setTimeout(() => (said = 'copy'), 2000);
			return;
		}
		// Nothing worked: the text is selected for the person to copy themselves.
		if (shown) getSelection()?.selectAllChildren(shown);
		said = 'press';
	}
</script>

<div class="copy">
	<pre aria-label={label} bind:this={shown}>{text}</pre>
	<button type="button" class="button small" onclick={copy} aria-label="{i18n.t.copy} ({label})">
		<span aria-live="polite">{said === 'copied' ? i18n.t.copied : said === 'press' ? i18n.t.copyPress : i18n.t.copy}</span>
	</button>
</div>
