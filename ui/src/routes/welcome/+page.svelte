<script lang="ts">
	// The welcome of a new memory (issue #356), full screen, before the rest of the app:
	// a hello, a few questions one at a time written into the owner's own file, one or
	// two sources, then what the memory already knows, and in. The step is in the
	// address, so that coming back from the Sources screen lands on the right one.
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { fly } from 'svelte/transition';
	import { api, Conflict, SessionEnded, type AboutView, type MemoryView, type SourcesChange, type SourcesView } from '#lib/api.ts';
	import { actionFailed, app } from '#lib/app.svelte.ts';
	import { birthday as birthdayText } from '#lib/format.ts';
	import { i18n } from '#lib/i18n.svelte.ts';
	import { icons } from '#lib/icons.ts';
	import ListInput from '#lib/ListInput.svelte';
	import Mark from '#lib/Mark.svelte';
	import { CALM, still } from '#lib/motion.ts';
	import Notice from '#lib/Notice.svelte';

	const STEPS = ['hello', 'birthday', 'city', 'work', 'projects', 'interests', 'sources', 'ready'] as const;
	type Step = (typeof STEPS)[number];
	const QUESTIONS: Step[] = ['birthday', 'city', 'work', 'projects', 'interests'];
	const step: Step = $derived.by(() => {
		const asked = page.url.searchParams.get('step') as Step | null;
		return asked && STEPS.includes(asked) ? asked : 'hello';
	});
	/** Where the thread is: you, your sources, ready. */
	const part = $derived(step === 'sources' ? 1 : step === 'ready' ? 2 : 0);
	const go = (to: Step) => goto(`/welcome?step=${to}`);
	const next = (from: Step) => STEPS[STEPS.indexOf(from) + 1] ?? 'ready';
	/** The step before, for the way back (issue #384): none from the hello, nor once ready. */
	const previous = $derived(step === 'hello' || step === 'ready' ? null : STEPS[STEPS.indexOf(step) - 1]);

	const info = $derived(app.state.kind === 'ready' ? app.state.info : null);
	const firstName = $derived((info?.name ?? '').trim().split(/\s+/)[0] ?? '');

	// The answers, kept while the person goes from one question to the next.
	let answers = $state({ birthday: '', city: '', work: '', projects: [''] as string[], interests: '' });
	let kept: AboutView | null = $state(null);
	let saving = $state(false);
	let failed: string | null = $state(null);

	async function answer(event: SubmitEvent) {
		event.preventDefault();
		if (step !== 'interests') return go(next(step));
		saving = true;
		failed = null;
		try {
			kept = await api.aboutMe(answers);
			await go('sources');
		} catch (error) {
			if (error instanceof SessionEnded) app.state = { kind: 'ended' };
			failed = error instanceof Conflict && error.message ? error.message : actionFailed();
		}
		saving = false;
	}

	/** The last question skipped still saves what came before it. */
	function skip() {
		if (step === 'interests') {
			answers.interests = '';
			document.querySelector<HTMLFormElement>('form.welcome-question')?.requestSubmit();
		} else go(next(step));
	}

	// Sources.
	let sources: SourcesView | null = $state(null);
	$effect(() => {
		if (step === 'sources' || step === 'ready') api.sources().then((v) => (sources = v)).catch(() => {});
	});
	let working: 'file' | 'google' | 'microsoft' | null = $state(null);
	let outcome: { tone: 'done' | 'warn'; text: string } | null = $state(null);
	let picker: HTMLInputElement | undefined = $state();
	const signIns = $derived((['google', 'microsoft'] as const).filter((p) => (sources?.sign_in ?? []).includes(p)));
	const connected = (provider: string) => (sources?.sources ?? []).some((s) => s.connector === provider);

	function told(change: SourcesChange) {
		sources = change.sources;
		const words = i18n.t.sourceOutcomes[change.outcome];
		outcome =
			change.outcome === 'imported' || change.outcome === 'connected'
				? { tone: 'done', text: i18n.t.welcome.added }
				: { tone: 'warn', text: words ?? actionFailed() };
	}

	async function importFile(files: FileList | null | undefined) {
		const file = files?.[0];
		if (!file || working) return;
		working = 'file';
		outcome = null;
		try {
			told(await api.importFile(file));
		} catch (error) {
			if (error instanceof SessionEnded) app.state = { kind: 'ended' };
			outcome = { tone: 'warn', text: actionFailed() };
		}
		working = null;
		if (picker) picker.value = '';
	}

	let signInPage: string | null = $state(null);
	async function signIn(provider: 'google' | 'microsoft') {
		if (working) return;
		working = provider;
		outcome = null;
		try {
			const change = await api.signIn(provider);
			if (change.outcome !== 'signing_in') {
				told(change);
				working = null;
				return;
			}
			signInPage = change.detail;
			for (;;) {
				await new Promise((resolve) => setTimeout(resolve, 2000));
				const status = await api.signInStatus(provider);
				if (status.outcome === 'signing_in') continue;
				if (status.outcome !== 'idle') told(status);
				if (status.outcome === 'connected') await app.refresh();
				break;
			}
		} catch (error) {
			if (error instanceof SessionEnded) app.state = { kind: 'ended' };
			outcome = { tone: 'warn', text: actionFailed() };
		}
		working = null;
		signInPage = null;
	}

	// Ready: what the memory already holds.
	let memory: MemoryView | null = $state(null);
	$effect(() => {
		if (step === 'ready') api.memory().then((v) => (memory = v)).catch(() => {});
	});
	const count = (kind: string) => memory?.kinds.find((k) => k.kind === kind)?.count ?? 0;
	// The owner's own file counts among the people.
	const people = $derived(Math.max(count('person') - 1, 0));
	const events = $derived(count('event'));

	/** The welcome does not open again, finished or put off. */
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
		if (step === 'ready') settle();
	});
	async function enter() {
		await settle();
		await goto('/');
	}

	/** Each screen comes in from the right, gently; not at all for less motion. */
	const slide = (node: Element) => fly(node, { x: still() ? 0 : 24, duration: still() ? 0 : CALM });

	/** The first field of each question takes the focus, as a conversation would. */
	function focusFirst(node: HTMLElement) {
		node.querySelector<HTMLInputElement>('input')?.focus();
	}
</script>

<svelte:head><title>{i18n.t.welcome.title} · Ipse</title></svelte:head>

<div class="welcome-screen">
	<header class="welcome-top">
		<span class="welcome-brand"><Mark size={28} /><span class="wordmark">ipse</span></span>
		<ol class="welcome-thread" aria-label={i18n.t.welcome.stepOf(part + 1, 3)}>
			{#each i18n.t.welcome.parts as name, i (name)}
				<li class:done={i < part} class:now={i === part} aria-current={i === part ? 'step' : undefined}>
					<span>{name}</span>
				</li>
			{/each}
		</ol>
		{#if step !== 'ready'}
			<button type="button" class="link-button welcome-later" onclick={enter}>{i18n.t.welcome.later}</button>
		{/if}
	</header>

	{#key step}
		<section class="welcome-card" in:slide data-step={step} data-testid="welcome-{step}">
			{#if previous}
				<a class="welcome-previous" href="/welcome?step={previous}">
					<span aria-hidden="true">←</span>
					{i18n.t.back}
				</a>
			{/if}
			{#if step === 'hello'}
				<p class="welcome-kicker">{i18n.t.welcome.kicker}</p>
				<h1>{i18n.t.welcome.hello(firstName)}</h1>
				<p class="welcome-lead">{i18n.t.welcome.helloText}</p>
				<ul class="welcome-promises">
					{#each i18n.t.welcome.promises as promise (promise)}<li>{promise}</li>{/each}
				</ul>
				<div class="actions">
					<button type="button" class="button primary big" onclick={() => go('birthday')}>{i18n.t.welcome.start}</button>
				</div>
			{:else if QUESTIONS.includes(step)}
				{@const q = i18n.t.welcome.questions[step]}
				<p class="welcome-kicker">{i18n.t.welcome.questionOf(QUESTIONS.indexOf(step) + 1, QUESTIONS.length)}</p>
				<form class="welcome-question editor" onsubmit={answer} use:focusFirst>
					{#if step === 'projects'}
						<h1 id="welcome-q">{q.title}</h1>
						<p class="welcome-lead">{q.hint}</p>
						<ListInput bind:values={answers.projects} id="welcome-project" label={q.title} add={i18n.t.welcome.addProject} />
					{:else}
						<h1><label for="welcome-answer">{q.title}</label></h1>
						<p class="welcome-lead" id="welcome-hint">{q.hint}</p>
						{#if step === 'birthday'}
							<input id="welcome-answer" type="date" bind:value={answers.birthday} autocomplete="bday" aria-describedby="welcome-hint" />
						{:else if step === 'city'}
							<input id="welcome-answer" type="text" bind:value={answers.city} autocomplete="address-level2" placeholder={q.example} aria-describedby="welcome-hint" />
						{:else if step === 'work'}
							<input id="welcome-answer" type="text" bind:value={answers.work} autocomplete="organization-title" placeholder={q.example} aria-describedby="welcome-hint" />
						{:else}
							<input id="welcome-answer" type="text" bind:value={answers.interests} placeholder={q.example} aria-describedby="welcome-hint" />
						{/if}
					{/if}
					<div class="live" role="status" aria-live="polite">
						{#if failed}<Notice tone="warn">{failed}</Notice>{/if}
					</div>
					<div class="actions">
						<button type="submit" class="button primary big" disabled={saving}>
							{saving ? i18n.t.welcome.saving : i18n.t.welcome.next}
						</button>
						<button type="button" class="link-button" disabled={saving} onclick={skip}>{i18n.t.welcome.skip}</button>
					</div>
				</form>
				<p class="welcome-private">{i18n.t.welcome.private}</p>
			{:else if step === 'sources'}
				<p class="welcome-kicker">{i18n.t.welcome.parts[1]}</p>
				<h1>{i18n.t.welcome.sourcesTitle}</h1>
				<p class="welcome-lead">{i18n.t.welcome.sourcesText}</p>
				<ul class="welcome-sources">
					{#each signIns as provider (provider)}
						{@const words = i18n.t.sourceCards[provider]}
						<li>
							<button type="button" class="source-card" disabled={working !== null} onclick={() => signIn(provider)}>
								<svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true"><path d={icons.agenda} /></svg>
								<span class="card-text">
									<span class="card-name">{words.name}</span>
									<span class="quiet">{words.line}</span>
								</span>
								{#if connected(provider)}<span class="badge">{i18n.t.sourceConnected}</span>{/if}
							</button>
						</li>
					{/each}
					<li>
						<label class="source-card" class:busy={working === 'file'}>
							<svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true"><path d={icons.sources} /></svg>
							<span class="card-text">
								<span class="card-name">{i18n.t.welcome.fileName}</span>
								<span class="quiet">{i18n.t.welcome.fileLine}</span>
							</span>
							<input
								class="visually-hidden"
								type="file"
								accept=".vcf,.vcard,.ics,.ical,.json"
								bind:this={picker}
								disabled={working !== null}
								onchange={(e) => importFile(e.currentTarget.files)}
							/>
						</label>
					</li>
					<li>
						<a class="source-card" href="/sources?add=account&from=welcome">
							<svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true"><path d={icons.people} /></svg>
							<span class="card-text">
								<span class="card-name">{i18n.t.sourceCards.account.name}</span>
								<span class="quiet">{i18n.t.sourceCards.account.line}</span>
							</span>
						</a>
					</li>
				</ul>
				<div class="live" role="status" aria-live="polite">
					{#if working === 'file'}
						<p class="quiet">{i18n.t.welcome.importing}</p>
					{:else if working}
						<p class="quiet">
							{i18n.t.cloud.waiting}
							{#if signInPage}<a href={signInPage} target="_blank" rel="noopener noreferrer">{i18n.t.cloud.notOpened}</a>.{/if}
						</p>
					{:else if outcome}
						<Notice tone={outcome.tone}>{outcome.text}</Notice>
					{/if}
				</div>
				<div class="actions">
					<button type="button" class="button primary big" disabled={working !== null} onclick={() => go('ready')}>
						{sources?.sources.length ? i18n.t.welcome.next : i18n.t.welcome.notNow}
					</button>
				</div>
				<p class="welcome-private">{i18n.t.welcome.sourcesPrivate}</p>
			{:else}
				<h1>{i18n.t.welcome.readyTitle(firstName)}</h1>
				{#if people || events}
					<p class="welcome-lead">{i18n.t.welcome.knows(people, events)}</p>
				{:else}
					<p class="welcome-lead">{i18n.t.welcome.readyText}</p>
				{/if}
				{#if kept && (kept.facts.length || kept.birthday)}
					<div class="welcome-kept">
						<h2>{i18n.t.welcome.kept}</h2>
						<ul>
							{#if kept.birthday}<li>{i18n.t.welcome.born(birthdayText(kept.birthday))}</li>{/if}
							{#each kept.facts as fact (fact)}<li>{fact}</li>{/each}
						</ul>
					</div>
				{/if}
				<p class="welcome-lead">{i18n.t.welcome.nextUp}</p>
				<div class="actions">
					<button type="button" class="button primary big" onclick={enter}>{i18n.t.welcome.enter}</button>
				</div>
			{/if}
		</section>
	{/key}
</div>
