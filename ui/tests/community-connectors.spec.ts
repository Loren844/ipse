// Community connectors (issue #331): the kit's template installed from the Sources
// screen after its accesses were shown, importing its sample, marked as community in
// Sources and in the history, stopped when its manifest changes, removed in one click
// with what it brought left in the memory. Data invented (the kit's sample).
import { expect, test, type Locator, type Page } from '@playwright/test';
import { cpSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { startIpse, type Running } from './ipse.ts';

const TEMPLATE = resolve(import.meta.dirname, '../../kit/connector-template-python');

let ipse: Running;
/** A copy of the template, which a test may change. */
let folder: string;

test.beforeEach(async () => {
	folder = join(mkdtempSync(join(tmpdir(), 'ipse-community-')), 'csv-events');
	cpSync(TEMPLATE, folder, { recursive: true });
	ipse = await startIpse('Inès Roux', 'fr');
});
test.afterEach(() => ipse.stop());

/** Adds a host to the copy's manifest: an access the person has not seen. */
function addHost() {
	const manifest = join(folder, 'connector.toml');
	writeFileSync(manifest, readFileSync(manifest, 'utf8').replace('network = []', 'network = ["api.example.org"]'));
}

/** One row of what a connector can reach. */
function row(scope: Locator, label: string) {
	return scope.locator('dl > div').filter({ has: scope.page().getByRole('term').filter({ hasText: label }) });
}

async function look(page: Page) {
	await page.goto(`${ipse.url}`);
	await page.goto(new URL('/sources?add=community', ipse.url).href);
	await expect(page.getByRole('heading', { level: 2, name: 'Un connecteur de la communauté' })).toBeVisible();
	await page.getByLabel('Dossier du connecteur').fill(folder);
	await page.getByRole('button', { name: 'Voir ce qu’il demande' }).click();
}

test('install the kit’s template from the app, import its sample, remove it', async ({ page }) => {
	await page.goto(ipse.url);
	await page.getByRole('link', { name: 'Sources' }).first().click();
	await page.getByRole('group', { name: 'Communauté' }).getByRole('link', { name: /Un connecteur de la communauté/ }).click();
	await page.getByLabel('Dossier du connecteur').fill(folder);
	await page.getByRole('button', { name: 'Voir ce qu’il demande' }).click();

	// Everything it can access, before anything is installed.
	const offer = page.getByTestId('offer');
	await expect(offer.getByRole('heading', { name: /Événements d’un tableur|Événements d'un tableur/ })).toBeVisible();
	await expect(offer).toContainText('Version 0.1.0');
	await expect(offer).toContainText('pas vérifié par Ipse');
	await expect(row(offer, 'Ce qu’il lit')).toContainText('Un fichier que vous exportez');
	await expect(row(offer, 'Internet')).toContainText('Aucun accès');
	await expect(row(offer, 'Fichiers')).toContainText('Seulement ceux que vous lui donnez');
	await expect(row(offer, 'Secrets')).toContainText('Aucun');
	await expect(offer).toContainText('Des fiches dans la catégorie « agenda »');
	await offer.getByRole('button', { name: 'Installer' }).click();
	await expect(page.getByRole('status')).toContainText('est installé');

	const installed = page.getByTestId('community');
	await expect(installed.getByRole('heading', { level: 3 })).toContainText('Communauté');
	await expect(installed).toContainText('Version 0.1.0');

	// Its sample, from the app.
	await installed.locator('input[type=file]').setInputFiles(join(folder, 'sample/events.csv'));
	await expect(page.getByRole('status')).toContainText('Fichier importé.');
	const source = page.getByTestId('sources').getByRole('listitem').filter({ hasText: 'Communauté' });
	await expect(source).toHaveCount(1);
	await expect(source).toContainText('Importé');

	// Marked in the history.
	await page.goto(new URL('/history?view=runs', ipse.url).href);
	await expect(page.getByTestId('runs').getByRole('listitem').first()).toContainText('Communauté');

	// Removed in one click; what it brought stays.
	await page.goto(new URL('/sources', ipse.url).href);
	await page.getByTestId('community').getByRole('button', { name: 'Retirer' }).click();
	await page.getByRole('dialog').getByRole('button', { name: 'Retirer' }).click();
	await expect(page.getByRole('status')).toContainText('Ce qu’il a apporté reste dans votre mémoire.');
	await expect(page.getByTestId('community')).toHaveCount(0);
	const events = await (await page.request.get(new URL('/api/sources', ipse.url).href)).json();
	expect(events.community).toEqual([]);
	expect(events.sources.some((s: { instance: string }) => s.instance === 'csv-events')).toBe(true);
});

test('an access the person did not see is never granted', async ({ page }) => {
	// Changed between reading it and installing it: shown again, not installed.
	await look(page);
	await expect(row(page.getByTestId('offer'), 'Internet')).toContainText('Aucun accès');
	addHost();
	await page.getByTestId('offer').getByRole('button', { name: 'Installer' }).click();
	await expect(page.getByRole('status')).toContainText('a changé pendant que vous le regardiez');
	await expect(page.getByTestId('community')).toHaveCount(0);

	// Read again: the new host is shown; installed.
	await page.getByRole('button', { name: 'Voir ce qu’il demande' }).click();
	await expect(row(page.getByTestId('offer'), 'Internet')).toContainText('api.example.org');
	await page.getByTestId('offer').getByRole('button', { name: 'Installer' }).click();
	await expect(page.getByRole('status')).toContainText('est installé');

	// Changed after it was installed: it does not run until installed again.
	const manifest = join(folder, 'connector.toml');
	writeFileSync(manifest, readFileSync(manifest, 'utf8').replace('secrets = []', 'secrets = ["token"]'));
	await page.goto(new URL('/sources', ipse.url).href);
	const installed = page.getByTestId('community');
	await expect(installed).toContainText('Il a changé depuis que vous l’avez installé');
	await expect(installed.locator('input[type=file]')).toHaveCount(0);
});

test('a folder without a connector, or with a manifest to fix', async ({ page }) => {
	folder = mkdtempSync(join(tmpdir(), 'ipse-empty-'));
	await look(page);
	await expect(page.getByRole('status')).toContainText('Aucun connecteur dans ce dossier');

	folder = join(mkdtempSync(join(tmpdir(), 'ipse-community-')), 'calendar');
	cpSync(TEMPLATE, folder, { recursive: true });
	const manifest = join(folder, 'connector.toml');
	writeFileSync(manifest, readFileSync(manifest, 'utf8').replace('id = "csv-events"', 'id = "calendar"'));
	await look(page);
	await expect(page.getByTestId('offer')).toContainText('son auteur doit d’abord corriger son manifeste');
	await expect(page.getByTestId('offer').getByRole('button', { name: 'Installer' })).toHaveCount(0);
});
