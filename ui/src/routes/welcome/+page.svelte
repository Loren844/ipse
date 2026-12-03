<script lang="ts">
	// The welcome guide of a new memory (issue #356): contacts and calendar, a few
	// questions written into the owner's own file, then what comes next. The step is in
	// the address, so that coming back from the Sources screen lands on the right one.
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api, Conflict, SessionEnded, type AboutView, type SourcesView } from '#lib/api.ts';
	import { actionFailed, app } from '#lib/app.svelte.ts';
	import { birthday as birthdayText } from '#lib/format.ts';
	import { i18n } from '#lib/i18n.svelte.ts';
	import { icons } from '#lib/icons.ts';
	import ListInput from '#lib/ListInput.svelte';
	import Notice from '#lib/Notice.svelte';
	import { Loader } from '#lib/remote.svelte.ts';

	const sources = new Loader<SourcesView>();
	sources.load(() => api.sources());
	const view = $derived(sources.state.kind === 'ready' ? sources.state.value : null);

	const step = $derived(Math.min(Math.max(Number(page.url.searchParams.get('step')) || 1, 1), 3));
	const go = (n: number) => goto(`/welcome?step=${n}`);

	type Card = 'google' | 'microsoft' | 'account' | 'file';
	const ICONS: Record<Card, string> = { google: icons.agenda, microsoft: icons.agenda, account: icons.people, file: icons.sources };
	/** Google and Microsoft only when this copy of Ipse can sign in to them. */
	const cards = $derived(
		(['google', 'microsoft', 'account', 'file'] as Card[]).filter(
			(card) => (card !== 'google' && card !== 'microsoft') || (view?.sign_in ?? []).includes(card)
		)
	);
	const connected = (card: Card) =>
		(view?.sources ?? []).some((s) => (card === 'account' ? s.connector === 'dav' : card === 'file' ? false : s.connector === card));

	let birthday = $state('');
	let city = $state('');
	let work = $state('');
	let projects: string[] = $state(['']);
	let interests = $state('');
	let saving = $state(false);
	let failed: string | null = $state(null);
	let kept: AboutView | null = $state(null);

	async function save(event: SubmitEvent) {
		event.preventDefault();
		saving = true;
		failed = null;
		try {
			kept = await api.aboutMe({ birthday, city, work, projects, interests });
			await go(3);
		} catch (error) {
			if (error instanceof SessionEnded) app.state = { kind: 'ended' };
			failed = error instanceof Conflict && error.message ? error.message : actionFailed();
		}
		saving = false;
	}

	/** The guide does not open again, finished or put off. */
	let settled = false;
	async function settle() {
		if (settled) return;
		settled = true;
		try {
			await api.welcomed();
		} catch {
			// It opens again at the next visit: nothing is lost.
			settled = false;
		}
	}
	$effect(() => {
		if (step === 3) settle();
	});

	async function later() {
		await settle();
		await goto('/');
	}

	const me = $derived(app.state.kind === 'ready' ? app.state.info.me : null);
</script>

<svelte:head><title>{i18n.t.welcome.title} · Ipse</title></svelte:head>

<div class="screen welcome">
	<header class="page-head">
		<h1>{i18n.t.welcome.title}</h1>
		<p class="intro">{i18n.t.welcome.lead}</p>
	</header>

	<div class="welcome-progress">
		<ol aria-label={i18n.t.welcome.stepOf(step, 3)}>
			{#each i18n.t.welcome.steps as name, i (name)}
				<li class:done={i + 1 < step} class:now={i + 1 === step} aria-current={i + 1 === step ? 'step' : undefined}>
					<span>{name}</span>
				</li>
			{/each}
		</ol>
		{#if step < 3}
			<button type="button" class="link-button" onclick={later}>{i18n.t.welcome.later}</button>
		{/if}
	</div>

	{#if step === 1}
		<section class="welcome-step" aria-labelledby="welcome-sources" data-testid="welcome-sources">
			<h2 id="welcome-sources">{i18n.t.welcome.sourcesTitle}</h2>
			<p class="quiet">{i18n.t.welcome.sourcesText}</p>
			{#if view && view.sources.length}
				<Notice tone="done">{i18n.t.welcome.sourcesDone(view.sources.length)}</Notice>
			{/if}
			<ul class="cards">
				{#each cards as card (card)}
					{@const words = i18n.t.sourceCards[card]}
					<li>
						<a class="source-card" href={`/sources?add=${card}&from=welcome`}>
							<svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true"><path d={ICONS[card]} /></svg>
							<span class="card-text">
								<span class="card-name">{words.name}</span>
								<span class="quiet">{words.line}</span>
							</span>
							{#if connected(card)}<span class="badge">{i18n.t.sourceConnected}</span>{/if}
						</a>
					</li>
				{/each}
			</ul>
			<div class="actions">
				<button type="button" class="button primary" onclick={() => go(2)}>
					{view && view.sources.length ? i18n.t.welcome.next : i18n.t.welcome.skip}
				</button>
			</div>
		</section>
	{:else if step === 2}
		<section class="welcome-step" aria-labelledby="welcome-about" data-testid="welcome-about">
			<h2 id="welcome-about">{i18n.t.welcome.aboutTitle}</h2>
			<p class="quiet">{i18n.t.welcome.aboutText}</p>
			<form class="editor welcome-form" onsubmit={save}>
				<div class="form-field">
					<label for="welcome-birthday">{i18n.t.welcome.birthday}</label>
					<input id="welcome-birthday" type="date" bind:value={birthday} autocomplete="bday" max="2100-12-31" />
				</div>
				<div class="form-field">
					<label for="welcome-city">{i18n.t.welcome.city}</label>
					<input
						id="welcome-city"
						type="text"
						bind:value={city}
						autocomplete="address-level2"
						placeholder={i18n.t.welcome.cityExample}
						aria-describedby="welcome-city-hint"
					/>
					<p class="hint" id="welcome-city-hint">{i18n.t.welcome.cityHint}</p>
				</div>
				<div class="form-field">
					<label for="welcome-work">{i18n.t.welcome.work}</label>
					<input
						id="welcome-work"
						type="text"
						bind:value={work}
						autocomplete="organization-title"
						placeholder={i18n.t.welcome.workExample}
						aria-describedby="welcome-work-hint"
					/>
					<p class="hint" id="welcome-work-hint">{i18n.t.welcome.workHint}</p>
				</div>
				<div class="form-field">
					<ListInput bind:values={projects} id="welcome-project" label={i18n.t.welcome.projects} add={i18n.t.welcome.addProject} />
					<p class="hint">{i18n.t.welcome.projectsHint}</p>
				</div>
				<div class="form-field">
					<label for="welcome-interests">{i18n.t.welcome.interests}</label>
					<input id="welcome-interests" type="text" bind:value={interests} placeholder={i18n.t.welcome.interestsExample} />
				</div>
				<div class="live" role="status" aria-live="polite">
					{#if failed}<Notice tone="warn">{failed}</Notice>{/if}
				</div>
				<div class="actions">
					<button type="submit" class="button primary" disabled={saving}>
						{saving ? i18n.t.welcome.saving : i18n.t.welcome.save}
					</button>
					<button type="button" class="button" disabled={saving} onclick={() => go(3)}>{i18n.t.welcome.skip}</button>
				</div>
			</form>
		</section>
	{:else}
		<section class="welcome-step" aria-labelledby="welcome-done" data-testid="welcome-done">
			<h2 id="welcome-done">{i18n.t.welcome.doneTitle}</h2>
			<p class="quiet">{i18n.t.welcome.doneText}</p>
			{#if kept && (kept.facts.length || kept.birthday)}
				<h3>{i18n.t.welcome.kept}</h3>
				<ul class="welcome-kept">
					{#if kept.birthday}<li>{i18n.t.welcome.born(birthdayText(kept.birthday))}</li>{/if}
					{#each kept.facts as fact (fact)}<li>{fact}</li>{/each}
				</ul>
			{:else}
				<p class="quiet">{i18n.t.welcome.nothingKept}</p>
			{/if}
			<div class="actions">
				<a class="button primary" href="/ais">{i18n.t.welcome.connectAi}</a>
				<a class="button" href="/">{i18n.t.welcome.toHome}</a>
				{#if me}<a class="quiet-link" href="/people/{me}">{i18n.t.welcome.openFile}</a>{/if}
			</div>
		</section>
	{/if}
</div>
