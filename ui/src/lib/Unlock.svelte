<script lang="ts">
	// The recovery phrase given on a computer that does not have the memory's key yet
	// (decision 0021): once, then the key stays in this computer's keychain.
	import { api, Conflict, SessionEnded, type AisView } from './api.ts';
	import { app, actionFailed } from './app.svelte.ts';
	import { i18n } from './i18n.svelte.ts';
	import Notice from './Notice.svelte';

	let { onunlocked }: { onunlocked?: (view: AisView) => void } = $props();

	let phrase = $state('');
	let busy = $state(false);
	let problem: string | null = $state(null);
	let done = $state(false);

	async function unlock(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		problem = null;
		try {
			const view = await api.unlock(phrase);
			phrase = '';
			done = true;
			onunlocked?.(view);
			await app.refresh();
		} catch (error) {
			if (error instanceof SessionEnded) app.state = { kind: 'ended' };
			problem = error instanceof Conflict ? i18n.t.unlockRefused : actionFailed();
		}
		busy = false;
	}
</script>

{#if done}
	<Notice>{i18n.t.unlockedDone}</Notice>
{:else}
	<section class="unlock" aria-labelledby="unlock-title" data-testid="unlock">
		<h2 id="unlock-title">{i18n.t.unlockTitle}</h2>
		<p>{i18n.t.unlockLead}</p>
		<form class="form" onsubmit={unlock}>
			<div class="form-field">
				<label for="unlock-phrase">{i18n.t.unlockLabel}</label>
				<textarea id="unlock-phrase" rows="3" bind:value={phrase} autocomplete="off" autocapitalize="off" spellcheck="false" required></textarea>
			</div>
			{#if problem}<p class="problem" role="alert">{problem}</p>{/if}
			<div class="actions">
				<button type="submit" class="button primary" disabled={busy || !phrase.trim()}>{i18n.t.unlockAction}</button>
			</div>
		</form>
	</section>
{/if}
