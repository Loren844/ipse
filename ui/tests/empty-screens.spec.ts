import { expect, test } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import { IPSE, startIpse, type Running } from './ipse.ts';

// Empty screens show their first action first (issue #364).
let ipse: Running;
test.afterEach(() => ipse.stop());

test('Connected AIs with no AI: connect one first, the categories folded', async ({ page }) => {
	ipse = await startIpse('Inès Roux', 'fr');
	await page.goto(ipse.url);
	await page.goto(`${ipse.origin}/ais`);
	await expect(page.getByRole('button', { name: 'Connecter une IA' })).toBeVisible();
	await expect(page.getByText('Aucune IA n’est connectée à votre mémoire.')).toBeVisible();
	await expect(page.getByTestId('first-visit')).toHaveCount(0);
	const fold = page.getByTestId('categories-fold');
	await expect(fold).not.toHaveAttribute('open');
	await expect(page.getByTestId('categories')).toBeHidden();
	await page.getByText('Catégories', { exact: true }).click();
	await expect(page.getByTestId('categories')).toBeVisible();

	// With an AI, the screen is as before: the categories open.
	execFileSync(IPSE, ['client', 'add', 'Claude', '--vault', ipse.vault]);
	await page.reload();
	await expect(fold).toHaveAttribute('open');
	await expect(page.getByTestId('categories')).toBeVisible();
});

test('the owner’s empty file invites to say who they are', async ({ page }) => {
	ipse = await startIpse('Inès Roux', 'en');
	await page.goto(ipse.url);
	await page.getByRole('button', { name: /^Memory of Inès Roux/ }).click();
	await page.getByRole('menuitem', { name: 'Your file' }).click();
	const invite = page.getByTestId('owner-invite');
	await expect(invite).toContainText('Tell your memory who you are.');
	await invite.getByRole('link', { name: 'Get to know each other' }).click();
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('When were you born?');
	await expect(page.getByLabel('When were you born?')).toBeFocused();
});
