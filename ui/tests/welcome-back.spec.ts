import { expect, test } from '@playwright/test';
import { startIpse, type Running } from './ipse.ts';

// The welcome guide's way back to the step before (issue #384).
let ipse: Running;
test.afterEach(() => ipse.stop());

test('each step after the hello goes back to the one before, answers kept (issue #384)', async ({ page }) => {
	ipse = await startIpse('Inès Roux', 'fr', false, () => {}, true);
	await page.goto(ipse.url);
	await expect(page.getByRole('link', { name: 'Retour' })).toHaveCount(0);
	await page.getByRole('button', { name: 'Commencer' }).click();
	await page.getByLabel('Quelle est votre date de naissance ?').fill('1991-04-12');
	await page.getByRole('button', { name: 'Continuer' }).click();
	await expect(page.getByText('Question 2 sur 5')).toBeVisible();
	await page.getByRole('link', { name: 'Retour' }).click();
	await expect(page.getByText('Question 1 sur 5')).toBeVisible();
	await expect(page.getByLabel('Quelle est votre date de naissance ?')).toHaveValue('1991-04-12');
	await page.getByRole('link', { name: 'Retour' }).click();
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('Bonjour Inès.');

	await page.goto(`${ipse.origin}/welcome?step=sources`);
	await page.getByRole('link', { name: 'Retour' }).click();
	await expect(page.getByLabel('Qu’est-ce qui vous passionne ?')).toBeVisible();
});
