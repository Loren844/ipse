import { expect, test, type Page } from '@playwright/test';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { serveVault, startIpse, type Running } from './ipse.ts';

// Encrypting a sensitive category (decision 0021). Keys go to a file of the test's
// own, as a test machine has no keychain to unlock.
const DOCTOR =
	'---\nid: 01jcx8m2p4q6r8t0v2w4y6z801\ntype: person\ncategory: health\ncreated: 2026-11-01T09:00:00+01:00\nupdated: 2026-11-01T09:00:00+01:00\nname: Dr Martin\n---\n\n## Faits\n\n- Cardiologue. ^f-2bge\n';

let ipse: Running;
let others: Running[] = [];
let secrets: string;
test.beforeEach(async () => {
	secrets = join(mkdtempSync(join(tmpdir(), 'ipse-keys-')), 'secrets.json');
	process.env.IPSE_TEST_SECRETS = secrets;
	ipse = await startIpse('Inès Roux', 'fr', false, (vault) => writeFileSync(join(vault, 'people/dr-martin.md'), DOCTOR));
});
test.afterEach(() => {
	for (const other of others) other.stop();
	others = [];
	ipse.stop();
	delete process.env.IPSE_TEST_SECRETS;
});

const doctor = () => readFileSync(join(ipse.vault, 'people/dr-martin.md'), 'utf8');
const healthRow = (page: Page) => page.getByTestId('categories').getByRole('listitem').filter({ hasText: 'Santé' });

/** Encrypts Santé from Connected AIs, writing the phrase down; returns it. */
async function encryptHealth(page: Page): Promise<string[]> {
	await page.goto(ipse.url);
	await page.getByRole('navigation').getByRole('link', { name: 'IA connectées' }).click();
	// No AI yet: the categories are folded under their heading (issue #364).
	await page.getByText('Catégories', { exact: true }).click();
	await healthRow(page).getByRole('button', { name: 'Chiffrer' }).click();
	const dialog = page.getByRole('dialog', { name: 'Chiffrer Santé' });
	await expect(dialog).toContainText('Le nom des fichiers reste visible');
	await expect(dialog).toContainText('envoient ce qu’elles lisent à leur éditeur');
	await dialog.getByRole('button', { name: 'Chiffrer Santé' }).click();
	const phraseDialog = page.getByRole('dialog', { name: 'Votre phrase de secours' });
	await expect(phraseDialog).toContainText('Ipse ne peut pas retrouver une phrase perdue');
	const words = await phraseDialog.getByTestId('phrase').locator('.word').allTextContents();
	expect(words).toHaveLength(24);
	return words;
}

async function giveWords(page: Page, words: (at: number) => string) {
	const dialog = page.getByRole('dialog', { name: 'Votre phrase de secours' });
	for (const input of await dialog.getByRole('textbox').all()) {
		const at = Number((await input.getAttribute('id'))!.replace('phrase-word-', ''));
		await input.fill(words(at));
	}
	await dialog.getByRole('button', { name: 'Chiffrer Santé' }).click();
}

test('encrypt a sensitive category with its recovery phrase, forget its history, decrypt it', async ({ page }) => {
	const words = await encryptHealth(page);

	// A wrong word encrypts nothing.
	await giveWords(page, () => 'notaword');
	await expect(page.getByRole('alert')).toContainText('rien n’a été chiffré');
	expect(doctor()).toBe(DOCTOR);

	await giveWords(page, (at) => words[at - 1]);
	await expect(page.getByRole('status')).toContainText('Santé est chiffrée.');
	await expect(page.getByTestId('encrypted-health')).toHaveText('Chiffrée');
	expect(doctor()).toContain('encrypted: age');
	expect(doctor()).not.toContain('Martin');
	expect(readFileSync(secrets, 'utf8')).toContain('memory-key:age1');

	// Ipse still reads it, in clear.
	await page.goto(`${ipse.origin}/memory/people`);
	await expect(page.getByRole('main')).toContainText('Dr Martin');

	// Forgetting the earlier versions asks first, and says it cannot be undone.
	await page.getByRole('navigation').getByRole('link', { name: 'IA connectées' }).click();
	await healthRow(page).getByRole('button', { name: 'Oublier les anciennes versions' }).click();
	const forget = page.getByRole('dialog', { name: 'Oublier les anciennes versions de Santé ?' });
	await expect(forget).toContainText('C’est définitif');
	await forget.getByRole('button', { name: 'Oublier, définitivement' }).click();
	await expect(page.getByRole('status')).toContainText('Les anciennes versions en clair de Santé sont oubliées.');

	await healthRow(page).getByRole('button', { name: 'Déchiffrer' }).click();
	await page.getByRole('dialog', { name: 'Déchiffrer Santé ?' }).getByRole('button', { name: 'Déchiffrer' }).click();
	await expect(page.getByRole('status')).toContainText('Santé est de nouveau en clair.');
	expect(doctor()).toBe(DOCTOR);
});

test('another computer asks for the recovery phrase once, then opens the encrypted files', async ({ page }) => {
	const words = await encryptHealth(page);
	await giveWords(page, (at) => words[at - 1]);
	await expect(page.getByRole('status')).toContainText('Santé est chiffrée.');

	// The same memory on a computer whose keychain does not have the key.
	process.env.IPSE_TEST_SECRETS = join(mkdtempSync(join(tmpdir(), 'ipse-keys-')), 'secrets.json');
	const elsewhere = await serveVault(ipse.vault);
	others.push(elsewhere);
	await page.goto(elsewhere.url);
	const unlock = page.getByTestId('unlock');
	await expect(unlock).toContainText('Cette mémoire a des catégories chiffrées');
	await page.goto(`${elsewhere.origin}/memory/people`);
	await expect(page.getByRole('main')).toContainText('Inès Roux');
	await expect(page.getByRole('main')).not.toContainText('Dr Martin');

	await unlock.getByLabel('Phrase de secours (24 mots)').fill(['abandon', ...words.slice(1)].join(' '));
	await unlock.getByRole('button', { name: 'Ouvrir les fichiers chiffrés' }).click();
	await expect(unlock.getByRole('alert')).toContainText('Cette phrase n’ouvre pas cette mémoire');

	await unlock.getByLabel('Phrase de secours (24 mots)').fill(words.join(' '));
	await unlock.getByRole('button', { name: 'Ouvrir les fichiers chiffrés' }).click();
	// Once opened, the first screen no longer asks.
	await expect(page.getByTestId('unlock')).toHaveCount(0);
	await page.reload();
	await expect(page.getByRole('main')).toContainText('Inès Roux');
	await expect(page.getByTestId('unlock')).toHaveCount(0);
	await expect(page.getByRole('main')).toContainText('Dr Martin');
});
