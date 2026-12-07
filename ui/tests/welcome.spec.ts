import { expect, test } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { startIpse, type Running } from './ipse.ts';

// The welcome of a new memory (issue #356), full screen: a hello, questions one at a
// time written into the owner's file, one or two sources, then in.
let ipse: Running;
test.afterEach(() => ipse.stop());

const FIXTURES = resolve(import.meta.dirname, '../../crates/ipse/tests/fixtures');
const owner = () => readFileSync(join(ipse.vault, 'people/ines-roux.md'), 'utf8');
const guide = () => JSON.parse(readFileSync(join(ipse.vault, '.ipse/guide.json'), 'utf8'));

test('a new memory gets to know the person, adds a source, then opens the app', async ({ page }) => {
	ipse = await startIpse('Inès Roux', 'fr', false, () => {}, true);
	await page.goto(ipse.url);
	await expect(page).toHaveURL(/\/welcome$/);
	// Full screen: none of the app around it yet.
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('Bonjour Inès.');
	await expect(page.locator('.rail')).toHaveCount(0);
	await expect(page.locator('.welcome-thread li[aria-current="step"]')).toHaveText('Vous');
	await page.getByRole('button', { name: 'Commencer' }).click();

	// One question at a time, its field ready to type in.
	await expect(page.getByText('Question 1 sur 5')).toBeVisible();
	await page.getByLabel('Quelle est votre date de naissance ?').fill('1991-04-12');
	await page.getByRole('button', { name: 'Continuer' }).click();
	await expect(page.getByLabel('Où vivez-vous ?')).toBeFocused();
	await page.keyboard.type('Lyon');
	await page.keyboard.press('Enter');
	await page.getByLabel('Que faites-vous dans la vie ?').fill('Infirmière de nuit');
	await page.getByRole('button', { name: 'Continuer' }).click();
	await page.getByRole('textbox', { name: 'Sur quoi travaillez-vous en ce moment ? 1' }).fill('Courir un semi-marathon');
	await page.getByRole('button', { name: 'Ajouter un projet' }).click();
	await page.getByRole('textbox', { name: 'Sur quoi travaillez-vous en ce moment ? 2' }).fill('Repeindre la cuisine');
	await page.getByRole('button', { name: 'Continuer' }).click();
	await page.getByRole('button', { name: 'Passer' }).click();

	// What was said is in the owner's file; the skipped question wrote nothing.
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('Vos contacts et votre agenda');
	const file = owner();
	expect(file).toContain('birthday: 1991-04-12');
	for (const fact of ['Vit à Lyon', 'Travail : Infirmière de nuit', ': Courir un semi-marathon', ': Repeindre la cuisine'])
		expect(file).toContain(fact);
	expect(file).toMatch(/Projet en cours \(\p{L}+ \d{4}\) : Courir un semi-marathon/u);
	expect(file).not.toContain('Centres d’intérêt');

	// A contacts file, right here.
	await page.locator('input[type=file]').setInputFiles(join(FIXTURES, 'contacts/google-v3.vcf'));
	await expect(page.getByRole('status')).toHaveText('C’est ajouté. Un autre ?');
	await page.getByRole('button', { name: 'Continuer' }).click();

	await expect(page.getByRole('heading', { level: 1 })).toHaveText('C’est prêt, Inès.');
	await expect(page.getByText(/Votre mémoire connaît déjà \d+ personnes/)).toBeVisible();
	await expect(page.locator('.welcome-kept li')).toHaveCount(5);
	await expect.poll(() => guide().welcomed).toBe(true);

	await page.getByRole('button', { name: 'Entrer dans Ipse' }).click();
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('Ce qui vient');
	await expect(page.locator('.rail')).toBeVisible();
	await page.reload();
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('Ce qui vient');
});

test('put off, the welcome does not come back and writes nothing', async ({ page }) => {
	ipse = await startIpse('Inès Roux', 'en', false, () => {}, true);
	const before = owner();
	await page.goto(ipse.url);
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('Hello Inès.');
	await page.getByRole('button', { name: 'Finish later' }).click();
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('Coming up');
	await page.reload();
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('Coming up');
	expect(guide().welcomed).toBe(true);
	expect(owner()).toBe(before);
});

test('an account is added on the Sources screen, then back to the welcome', async ({ page }) => {
	ipse = await startIpse('Inès Roux', 'en', false, () => {}, true);
	await page.goto(`${ipse.url}`);
	await page.goto(`${ipse.origin}/welcome?step=work`);
	await page.getByLabel('What do you do?').fill('Night nurse');
	await page.keyboard.press('Enter');
	await page.getByRole('button', { name: 'Skip' }).click();
	await page.getByRole('button', { name: 'Skip' }).click();
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('Your contacts and calendar');
	expect(owner()).toContain('Work: Night nurse');

	await page.getByRole('link', { name: /calendars and contacts account/ }).click();
	await expect(page).toHaveURL(/\/sources\?add=account&from=welcome$/);
	// One way back, not two (issue #385).
	await expect(page.getByRole('link', { name: /Back to the welcome guide/ })).toHaveCount(1);
	await page.getByRole('link', { name: /Back to the welcome guide/ }).click();
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('Your contacts and calendar');
	await page.getByRole('button', { name: 'Not now' }).click();
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('All set, Inès.');
});

test('Sources opened from the welcome shows one way back to it (issue #385)', async ({ page }) => {
	ipse = await startIpse('Inès Roux', 'fr', false, () => {}, true);
	await page.goto(ipse.url);
	await page.goto(`${ipse.origin}/sources?add=account&from=welcome`);
	await expect(page.getByRole('link', { name: /Retour à la bienvenue/ })).toHaveCount(1);
	await page.goto(`${ipse.origin}/sources?from=welcome`);
	await expect(page.getByRole('link', { name: /Retour à la bienvenue/ })).toHaveCount(1);
	await page.getByRole('link', { name: /Retour à la bienvenue/ }).click();
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('Vos contacts et votre agenda');
});
