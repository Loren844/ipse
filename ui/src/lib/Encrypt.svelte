<script lang="ts">
	import { actionFailed } from './app.svelte.ts';
	// Encrypting a sensitive category (decision 0021): what it does and does not hide,
	// then, the first time, the recovery phrase shown once and three of its words asked
	// back before anything is encrypted.
	import { tick } from 'svelte';
	import { api, Conflict, type AisView, type KeyState, type PhraseView } from './api.ts';
	import { i18n } from './i18n.svelte.ts';

	let {
		category,
		label,
		key,
		ondone,
		oncancel
	}: { category: string; label: string; key: KeyState; ondone: (view: AisView) => void; oncancel: () => void } = $props();

	let dialog: HTMLDialogElement | undefined = $state();
	let first: HTMLButtonElement | undefined = $state();
	let phrase: PhraseView | null = $state(null);
	let words: string[] = $state(['', '', '']);
	let busy = $state(false);
	let problem: string | null = $state(null);

	$effect(() => {
		if (dialog && !dialog.open) {
			dialog.showModal();
			tick().then(() => first?.focus());
		}
	});

	async function next() {
		problem = null;
		if (key === 'none' && !phrase) {
			busy = true;
			try {
				phrase = await api.recoveryPhrase();
				words = ['', '', ''];
			} catch {
				problem = actionFailed();
			}
			busy = false;
			return;
		}
		await encrypt();
	}

	async function encrypt() {
		busy = true;
		problem = null;
		try {
			const given: [number, string][] = phrase ? phrase.ask.map((at, i) => [at, words[i].trim()]) : [];
			const view = await api.encryptCategory(category, given);
			dialog?.close();
			ondone(view);
		} catch (error) {
			problem = error instanceof Conflict && phrase ? i18n.t.wrongWords : error instanceof Conflict && error.message ? error.message : actionFailed();
		}
		busy = false;
	}

	function cancel() {
		dialog?.close();
		oncancel();
	}
</script>

<dialog
	class="confirm encrypt"
	bind:this={dialog}
	aria-labelledby="encrypt-title"
	data-testid="encrypt-dialog"
	oncancel={(e) => {
		e.preventDefault();
		cancel();
	}}
>
	{#if !phrase}
		<h2 id="encrypt-title">{i18n.t.encryptTitle(label)}</h2>
		<ul class="encrypt-notes">
			{#each i18n.t.encryptNotes as note (note)}
				<li>{note}</li>
			{/each}
		</ul>
	{:else}
		<h2 id="encrypt-title">{i18n.t.phraseTitle}</h2>
		<p>{i18n.t.phraseLead}</p>
		<ol class="phrase" data-testid="phrase">
			{#each phrase.words as word, i (i)}
				<li><span class="at">{i + 1}</span> <span class="word">{word}</span></li>
			{/each}
		</ol>
		<p>{i18n.t.phraseCheck}</p>
		<div class="phrase-check">
			{#each phrase.ask as at, i (at)}
				<div class="form-field">
					<label for="phrase-word-{at}">{i18n.t.phraseWord(at)}</label>
					<input id="phrase-word-{at}" type="text" bind:value={words[i]} autocomplete="off" autocapitalize="off" spellcheck="false" />
				</div>
			{/each}
		</div>
	{/if}
	{#if problem}<p class="problem" role="alert">{problem}</p>{/if}
	<div class="actions">
		<button type="button" class="button" bind:this={first} onclick={cancel}>{i18n.t.cancelForm}</button>
		<button type="button" class="button primary" disabled={busy || (phrase !== null && words.some((w) => !w.trim()))} onclick={next}>
			{i18n.t.encryptConfirm(label)}
		</button>
	</div>
</dialog>
