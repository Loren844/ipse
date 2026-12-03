import { expect, test } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { startIpse, type Running } from './ipse.ts';

// The welcome guide of a new memory (issue #356): contacts and calendar, a few
// questions written into the owner's file, then on to the home screen.
let ipse: Running;
test.afterEach(() => ipse.stop());

const FIXTURES = resolve(import.meta.dirname, '../../crates/ipse/tests/fixtures');
const owner = () => readFileSync(join(ipse.vault, 'people/ines-roux.md'), 'utf8');
const guide = () => JSON.parse(readFileSync(join(ipse.vault, '.ipse/guide.json'), 'utf8'));

test('a new memory opens its welcome guide, and the answers go into the owner’s file', async ({ page }) => {
	ipse = await startIpse('Inès Roux', 'fr', false, () => {}, true);
	await page.goto(ipse.url);
	await expect(page).toHaveURL(/\/welcome$/);
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('Bienvenue dans votre mémoire');
	await expect(page.locator('.welcome-progress li[aria-current="step"]')).toHaveText('Contacts et agenda');

	// Contacts from a file, on the Sources screen, then back to the guide.
	const sources = page.getByTestId('welcome-sources');
	await sources.getByRole('link', { name: /Un fichier/ }).click();
	await expect(page).toHaveURL(/\/sources\?add=file&from=welcome$/);
	await page.getByLabel('choisissez-le').setInputFiles(join(FIXTURES, 'contacts/google-v3.vcf'));
	await expect(page.getByRole('status')).toHaveText('Fichier importé.');
	await page.getByRole('link', { name: 'Revenir au guide' }).click();
	await expect(sources).toContainText('Une source est connectée.');
	await sources.getByRole('button', { name: 'Continuer' }).click();

	// A few questions, all optional.
	const about = page.getByTestId('welcome-about');
	await expect(about.getByRole('heading', { level: 2 })).toHaveText('Faisons connaissance');
	await about.getByLabel('Votre date de naissance').fill('1991-04-12');
	await about.getByLabel('Où vivez-vous ?').fill('Lyon');
	await about.getByLabel('Que faites-vous dans la vie ?').fill('Infirmière de nuit');
	await about.getByRole('textbox', { name: 'Sur quoi travaillez-vous en ce moment ? 1' }).fill('Courir un semi-marathon');
	await about.getByRole('button', { name: 'Ajouter un projet' }).click();
	await about.getByRole('textbox', { name: 'Sur quoi travaillez-vous en ce moment ? 2' }).fill('Repeindre la cuisine');
	await about.getByLabel('Ce qui vous passionne').fill('Escalade, jazz');
	await about.getByRole('button', { name: 'Enregistrer et continuer' }).click();

	const done = page.getByTestId('welcome-done');
	await expect(done.getByRole('heading', { level: 2 })).toHaveText('Votre mémoire a une base');
	await expect(done.getByRole('listitem')).toHaveCount(6);
	await expect(done).toContainText('Vit à Lyon');
	const file = owner();
	expect(file).toContain('birthday: 1991-04-12');
	for (const fact of ['Vit à Lyon', 'Travail : Infirmière de nuit', ': Courir un semi-marathon', ': Repeindre la cuisine', 'Centres d’intérêt : Escalade, jazz'])
		expect(file).toContain(fact);
	expect(file).toMatch(/Projet en cours \(\p{L}+ \d{4}\) : Courir un semi-marathon/u);
	await expect.poll(() => guide().welcomed).toBe(true);

	// On to the home screen, which stays the first screen from now on.
	await done.getByRole('link', { name: 'Aller à l’accueil' }).click();
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('Ce qui vient');
	await page.reload();
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('Ce qui vient');
	// The guide can be opened again from the first steps.
	await page.getByTestId('first-steps').getByRole('link', { name: 'Guide de démarrage' }).click();
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('Bienvenue dans votre mémoire');
});

test('the guide put off does not come back, and writes nothing', async ({ page }) => {
	ipse = await startIpse('Inès Roux', 'en', false, () => {}, true);
	const before = owner();
	await page.goto(ipse.url);
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('Welcome to your memory');
	await page.getByRole('button', { name: 'Finish later' }).click();
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('Coming up');
	await page.reload();
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('Coming up');
	expect(guide().welcomed).toBe(true);
	expect(owner()).toBe(before);
});

test('one answer is enough, written in the vault’s language', async ({ page }) => {
	ipse = await startIpse('Inès Roux', 'en', false, () => {}, true);
	await page.goto(ipse.url);
	await page.getByRole('button', { name: 'Skip this step' }).click();
	const about = page.getByTestId('welcome-about');
	await about.getByLabel('What do you do?').fill('Night nurse');
	await about.getByRole('button', { name: 'Save and continue' }).click();
	await expect(page.getByTestId('welcome-done')).toContainText('Work: Night nurse');
	expect(owner()).toContain('Work: Night nurse');
});
